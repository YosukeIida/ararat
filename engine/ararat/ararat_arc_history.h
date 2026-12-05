#ifndef ARARAT_CORE_ARARAT_ARC_HISTORY_H_
#define ARARAT_CORE_ARARAT_ARC_HISTORY_H_

#include <optional>

#include "components/history/core/browser/history_types.h"

namespace base {
class FilePath;
}

namespace ararat {

std::optional<history::URLRows> ReadArcHistory(const base::FilePath& path);

}  // namespace ararat

#endif  // ARARAT_CORE_ARARAT_ARC_HISTORY_H_
