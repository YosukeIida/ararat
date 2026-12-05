#ifndef ARARAT_CORE_ARARAT_ARC_DATABASE_H_
#define ARARAT_CORE_ARARAT_ARC_DATABASE_H_

#include "base/functional/function_ref.h"

namespace base {
class FilePath;
}
namespace sql {
class Database;
}

namespace ararat {

bool ReadArcDatabase(const base::FilePath& path,
                     bool copy_first,
                     base::FunctionRef<bool(sql::Database&)> read);

}  // namespace ararat

#endif  // ARARAT_CORE_ARARAT_ARC_DATABASE_H_
