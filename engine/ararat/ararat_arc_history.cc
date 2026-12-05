#include "ararat/core/ararat_arc_history.h"

#include <utility>

#include "ararat/core/ararat_arc_database.h"
#include "base/time/time.h"
#include "sql/database.h"
#include "sql/statement.h"

namespace ararat {

std::optional<history::URLRows> ReadArcHistory(const base::FilePath& path) {
  history::URLRows visits;
  const bool read = ReadArcDatabase(path, /*copy_first=*/true, [&](sql::Database& db) {
    sql::Statement rows(db.GetReadonlyStatement(
        "SELECT urls.url, urls.title, urls.hidden, visits.visit_time "
        "FROM visits JOIN urls ON urls.id = visits.url "
        "ORDER BY urls.url, visits.visit_time"));
    if (!rows.is_valid()) {
      return false;
    }

    while (rows.Step()) {
      GURL url(rows.ColumnString(0));
      const int64_t time = rows.ColumnInt64(3);
      if (!url.is_valid() || time <= 0 || url.SchemeIs("wyciwyg") ||
          url.SchemeIs("place")) {
        continue;
      }
      auto& visit = visits.emplace_back(url);
      visit.set_title(rows.ColumnString16(1));
      visit.set_hidden(rows.ColumnBool(2));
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

}  // namespace ararat
