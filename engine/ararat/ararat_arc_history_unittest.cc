#include "ararat/core/ararat_arc_history.h"

#include "base/files/scoped_temp_dir.h"
#include "base/time/time.h"
#include "sql/database.h"
#include "sql/test/test_helpers.h"
#include "testing/gtest/include/gtest/gtest.h"

namespace ararat {

TEST(ArcHistoryTest, MapsIndividualVisitsFromALockedProfile) {
  base::ScopedTempDir temp;
  ASSERT_TRUE(temp.CreateUniqueTempDir());
  const auto path = temp.GetPath().AppendASCII("History");
  sql::Database db(sql::test::kTestTag);
  ASSERT_TRUE(db.Open(path));
  ASSERT_TRUE(db.Execute(
      "CREATE TABLE urls(id INTEGER PRIMARY KEY, url TEXT, title TEXT, "
      "hidden INTEGER, last_visit_time INTEGER);"
      "CREATE TABLE visits(id INTEGER PRIMARY KEY, url INTEGER, visit_time INTEGER);"
      "INSERT INTO urls VALUES (1, 'https://example.test/', 'Example', 0, 1),"
      "(2, 'not a URL', 'Invalid', 0, 1);"
      "INSERT INTO visits VALUES (1, 1, 100), (2, 1, 200), (3, 2, 300), (4, 1, 0);"
      "BEGIN EXCLUSIVE"));
  const auto visits = ReadArcHistory(path);
  ASSERT_TRUE(visits);
  ASSERT_EQ(2u, visits->size());
  EXPECT_EQ("https://example.test/", (*visits)[0].url().spec());
  EXPECT_EQ(u"Example", (*visits)[0].title());
  EXPECT_EQ(base::Microseconds(100), (*visits)[0].last_visit().ToDeltaSinceWindowsEpoch());
  EXPECT_EQ(base::Microseconds(200), (*visits)[1].last_visit().ToDeltaSinceWindowsEpoch());
}

}  // namespace ararat
