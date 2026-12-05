#include "ararat/core/ararat_arc_history.h"

#include <utility>

#include "base/files/scoped_temp_dir.h"
#include "base/functional/bind.h"
#include "base/functional/callback_helpers.h"
#include "base/task/bind_post_task.h"
#include "base/test/task_environment.h"
#include "base/test/test_future.h"
#include "base/time/time.h"
#include "components/history/core/browser/expire_history_backend.h"
#include "components/history/core/browser/history_backend.h"
#include "components/history/core/browser/history_database.h"
#include "components/history/core/browser/history_database_params.h"
#include "components/history/core/browser/history_service.h"
#include "components/history/core/browser/url_database.h"
#include "components/version_info/channel.h"
#include "sql/database.h"
#include "sql/test/test_helpers.h"
#include "testing/gtest/include/gtest/gtest.h"

namespace ararat {

TEST(ArcHistoryTest, MapsVisibleVisitsFromTheCopiedDatabase) {
  base::ScopedTempDir temp;
  ASSERT_TRUE(temp.CreateUniqueTempDir());
  const auto path = temp.GetPath().AppendASCII("History");
  sql::Database db(sql::test::kTestTag);
  ASSERT_TRUE(db.Open(path));
  ASSERT_TRUE(db.Execute(
      "CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT, "
      "hidden INTEGER, typed_count INTEGER, last_visit_time INTEGER);"
      "CREATE TABLE visits(id INTEGER PRIMARY KEY, url INTEGER, visit_time INTEGER, "
      "transition INTEGER);"
      "INSERT INTO urls VALUES (1, 'https://example.test/', 'Example', 0, 7, 1),"
      "(2, 'not a URL', 'Invalid', 0, 0, 1),"
      "(3, 'arc://settings/', 'Arc', 0, 0, 1),"
      "(4, 'chrome-extension://example/', 'Extension', 0, 0, 1);"
      "INSERT INTO visits VALUES "
      "(1, 1, 100, 0x20000000), (2, 1, 200, 0x20000001), "
      "(3, 2, 300, 0x20000000), (4, 1, 0, 0x20000000), "
      "(5, 1, 150, 0x10000000), (6, 1, 151, 0x20000003), "
      "(7, 1, 152, 0x2000000A), (8, 3, 400, 0x20000000), "
      "(9, 4, 500, 0x20000000), (10, 1, 175, 0x20000009)"));
  const auto visits = ReadArcHistory(path);
  ASSERT_TRUE(visits);
  ASSERT_EQ(3u, visits->size());
  EXPECT_EQ("https://example.test/", (*visits)[0].url().spec());
  EXPECT_EQ(u"Example", (*visits)[0].title());
  EXPECT_EQ(7, (*visits)[0].typed_count());
  EXPECT_EQ(base::Microseconds(100),
            (*visits)[0].last_visit().ToDeltaSinceWindowsEpoch());
  EXPECT_EQ(base::Microseconds(175),
            (*visits)[1].last_visit().ToDeltaSinceWindowsEpoch());
  EXPECT_EQ(base::Microseconds(200),
            (*visits)[2].last_visit().ToDeltaSinceWindowsEpoch());
}

TEST(ArcHistoryTest, DeduplicatesStoredVisitTimesAndHonorsRetention) {
  base::test::TaskEnvironment tasks;
  base::ScopedTempDir temp;
  ASSERT_TRUE(temp.CreateUniqueTempDir());
  const int previous = history::g_ararat_history_retention_days.exchange(7);
  base::ScopedClosureRunner restore(base::BindOnce(
      [](int days) { history::g_ararat_history_retention_days.store(days); },
      previous));
  history::HistoryService service;
  service.Init(history::HistoryDatabaseParams(
      temp.GetPath(), 0, 0, version_info::Channel::UNKNOWN));
  base::test::TestFuture<void> finished;
  service.ScheduleDBTaskForUI(base::BindOnce(
      [](base::OnceClosure finished, history::HistoryBackend* backend,
         history::URLDatabase* db) {
        base::ScopedClosureRunner reply(std::move(finished));
        ASSERT_TRUE(db);
        auto& history_db = static_cast<history::HistoryDatabase&>(*db);
        const base::Time now = base::Time::Now();
        const GURL url("https://example.test/arc");
        history::URLRow older(url);
        older.set_last_visit(now - base::Days(1));
        older.set_visit_count(1);
        history::URLRow newer(url);
        newer.set_last_visit(now);
        newer.set_visit_count(1);
        newer.set_typed_count(4);
        history::URLRow expired(GURL("https://example.test/expired"));
        expired.set_last_visit(now - base::Days(8));

        auto first = AddArcHistoryVisits(*backend, history_db, {older, expired});
        ASSERT_TRUE(first.succeeded);
        EXPECT_EQ(1u, first.added);
        EXPECT_EQ(1u, first.expired);

        auto second = AddArcHistoryVisits(*backend, history_db, {older, newer, newer, expired});
        ASSERT_TRUE(second.succeeded);
        EXPECT_EQ(1u, second.added);
        EXPECT_EQ(2u, second.existing);
        EXPECT_EQ(1u, second.expired);
        EXPECT_EQ(std::set<GURL>{url}, second.page_urls);

        history::URLRow stored;
        ASSERT_NE(0, db->GetRowForURL(url, &stored));
        EXPECT_EQ(2, stored.visit_count());
        EXPECT_EQ(4, stored.typed_count());
        stored.set_last_visit(older.last_visit());
        ASSERT_TRUE(db->UpdateURLRow(stored.id(), stored));

        auto third = AddArcHistoryVisits(*backend, history_db, {older, newer});
        ASSERT_TRUE(third.succeeded);
        EXPECT_EQ(0u, third.added);
        EXPECT_EQ(2u, third.existing);
        auto visits = backend->QueryURLAndVisits(
            url, history::VisitQuery404sPolicy::kInclude404s);
        ASSERT_EQ(2u, visits.visits.size());
        for (const auto& visit : visits.visits) {
          history::VisitSource source;
          ASSERT_TRUE(backend->GetVisitSource(visit.visit_id, &source));
          EXPECT_EQ(history::SOURCE_ARC_IMPORTED, source);
        }
      },
      base::BindPostTaskToCurrentDefault(finished.GetCallback())));
  ASSERT_TRUE(finished.Wait());
  service.Shutdown();
  tasks.RunUntilIdle();
}

}  // namespace ararat
