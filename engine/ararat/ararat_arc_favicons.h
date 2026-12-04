#ifndef ARARAT_CORE_ARARAT_ARC_FAVICONS_H_
#define ARARAT_CORE_ARARAT_ARC_FAVICONS_H_

#include <optional>

#include "components/favicon_base/favicon_usage_data.h"

namespace base {
class FilePath;
}

namespace ararat {

std::optional<favicon_base::FaviconUsageDataList> ReadArcFavicons(
    const base::FilePath& path);

}  // namespace ararat

#endif  // ARARAT_CORE_ARARAT_ARC_FAVICONS_H_
