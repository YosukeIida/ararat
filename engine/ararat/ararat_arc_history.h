#ifndef ARARAT_CORE_ARARAT_ARC_HISTORY_H_
#define ARARAT_CORE_ARARAT_ARC_HISTORY_H_

#include <optional>
#include <set>

#include "components/history/core/browser/history_types.h"

namespace base {
class FilePath;
}

namespace history {
class HistoryBackend;
class HistoryDatabase;
}

namespace ararat {

std::optional<history::URLRows> ReadArcHistory(const base::FilePath& path);

struct ArcHistoryImportResult {
  bool succeeded = false;
  size_t added = 0;
  size_t existing = 0;
  size_t expired = 0;
  std::set<GURL> page_urls;
};

ArcHistoryImportResult AddArcHistoryVisits(history::HistoryBackend& backend,
                                          history::HistoryDatabase& db,
                                          const history::URLRows& visits);

}  // namespace ararat

#endif  // ARARAT_CORE_ARARAT_ARC_HISTORY_H_
