#include "ararat/core/ararat_arc_history.h"

#include <algorithm>
#include <map>

#include "ararat/core/ararat_arc_database.h"
#include "base/time/time.h"
#include "components/history/core/browser/history_backend.h"
#include "components/history/core/browser/history_database.h"
#include "sql/database.h"
#include "sql/statement.h"
#include "ui/base/page_transition_types.h"

namespace ararat {
namespace {

bool IsVisibleVisit(int32_t transition) {
  const auto type = ui::IsValidPageTransitionType(transition)
                        ? ui::PageTransitionFromInt(transition)
                        : ui::PAGE_TRANSITION_LINK;
  return (transition & ui::PAGE_TRANSITION_CHAIN_END) &&
         ui::PageTransitionIsMainFrame(type) &&
         !ui::PageTransitionCoreTypeIs(type, ui::PAGE_TRANSITION_KEYWORD_GENERATED);
}

}  // namespace

std::optional<history::URLRows> ReadArcHistory(const base::FilePath& path) {
  history::URLRows visits;
  const bool read = ReadArcDatabase(path, /*copy_first=*/true, [&](sql::Database& db) {
    sql::Statement rows(db.GetReadonlyStatement(
        "SELECT urls.url, urls.title, urls.hidden, urls.typed_count, "
        "visits.visit_time, visits.transition "
        "FROM visits JOIN urls ON urls.id = visits.url "
        "ORDER BY urls.url, visits.visit_time"));
    if (!rows.is_valid()) {
      return false;
    }

    while (rows.Step()) {
      const GURL url(rows.ColumnString(0));
      const int64_t time = rows.ColumnInt64(4);
      if (!url.is_valid() || time <= 0 || !IsVisibleVisit(rows.ColumnInt(5)) ||
          url.SchemeIs("wyciwyg") || url.SchemeIs("place") || url.SchemeIs("arc") ||
          url.SchemeIs("chrome-extension")) {
        continue;
      }
      auto& visit = visits.emplace_back(url);
      visit.set_title(rows.ColumnString16(1));
      visit.set_hidden(rows.ColumnBool(2));
      visit.set_typed_count(std::max(0, rows.ColumnInt(3)));
      visit.set_last_visit(base::Time::FromDeltaSinceWindowsEpoch(
          base::Microseconds(time)));
      visit.set_visit_count(1);
    }
    return rows.Succeeded();
  });
  if (!read) {
    return std::nullopt;
  }
  return visits;
}

ArcHistoryImportResult AddArcHistoryVisits(history::HistoryBackend& backend,
                                          history::HistoryDatabase& db,
                                          const history::URLRows& visits) {
  constexpr auto include_404s = history::VisitQuery404sPolicy::kInclude404s;
  struct VisitTimes {
    std::set<base::Time> stored;
    std::set<base::Time> pending;
  };
  ArcHistoryImportResult result;
  std::map<GURL, VisitTimes> by_url;
  history::URLRows pending;
  for (const auto& row : visits) {
    if (!backend.CanAddURL(row.url())) {
      continue;
    }
    if (backend.IsExpiredVisitTime(row.last_visit())) {
      ++result.expired;
      continue;
    }
    auto [position, first] = by_url.try_emplace(row.url());
    auto& times = position->second;
    if (first) {
      // The URL row's last_visit can lag the latest stored visit.
      history::URLRow stored_url;
      history::VisitVector stored_visits;
      if (db.GetRowForURL(row.url(), &stored_url) &&
          !db.GetVisitsForURL(stored_url.id(), &stored_visits)) {
        return result;
      }
      for (const auto& visit : stored_visits) {
        times.stored.insert(visit.visit_time);
      }
    }
    if (times.stored.contains(row.last_visit())) {
      ++result.existing;
      result.page_urls.insert(row.url());
    } else if (times.pending.insert(row.last_visit()).second) {
      pending.push_back(row);
    } else {
      ++result.existing;
    }
  }

  if (!pending.empty()) {
    backend.AddPagesWithDetails(pending, history::SOURCE_ARC_IMPORTED);
  }
  result.succeeded = true;
  for (auto& [url, times] : by_url) {
    if (times.pending.empty()) {
      continue;
    }
    for (const auto& visit : backend.QueryURLAndVisits(url, include_404s).visits) {
      if (times.pending.erase(visit.visit_time)) {
        ++result.added;
        result.page_urls.insert(url);
      }
    }
    result.succeeded &= times.pending.empty();
  }
  return result;
}

}  // namespace ararat
