#include "ararat/core/ararat_arc_database.h"

#include <array>
#include <optional>
#include <utility>

#include "base/files/file.h"
#include "base/files/file_util.h"
#include "base/files/scoped_temp_dir.h"
#include "sql/database.h"
#include "sql/statement.h"

namespace ararat {
namespace {

bool ReadDatabase(const base::FilePath& path,
                  bool verify_copy,
                  base::FunctionRef<bool(sql::Database&)> read) {
  sql::Database db(
      sql::DatabaseOptions().set_read_only(true).set_exclusive_locking(false),
      "AraratArcImport");
  if (!db.Open(path)) {
    return false;
  }
  if (verify_copy) {
    sql::Statement check(db.GetReadonlyStatement("PRAGMA integrity_check(1)"));
    if (!check.is_valid() || !check.Step() || check.ColumnStringView(0) != "ok" ||
        check.Step() || !check.Succeeded()) {
      return false;
    }
  }
  return read(db);
}

std::optional<std::pair<int64_t, base::Time>> FileStamp(
    const base::FilePath& path) {
  base::File::Info info;
  if (!base::GetFileInfo(path, &info) || info.is_directory) {
    return std::nullopt;
  }
  return std::pair(info.size, info.last_modified);
}

}  // namespace

bool ReadArcDatabase(const base::FilePath& path,
                     bool copy_first,
                     base::FunctionRef<bool(sql::Database&)> read) {
  if (!copy_first && ReadDatabase(path, /*verify_copy=*/false, read)) {
    return true;
  }

  // Arc may hold an exclusive SQLite lock. A changing file set can leave a
  // torn copy even when every file copy succeeds.
  const std::array sources{path, base::FilePath(path.value() + "-journal"),
                           base::FilePath(path.value() + "-wal"),
                           base::FilePath(path.value() + "-shm")};
  const std::array stamps{FileStamp(sources[0]), FileStamp(sources[1]),
                          FileStamp(sources[2]), FileStamp(sources[3])};
  base::ScopedTempDir temp;
  if (!stamps[0] || !temp.CreateUniqueTempDir()) {
    return false;
  }
  for (size_t i = 0; i < sources.size(); ++i) {
    if (stamps[i] &&
        !base::CopyFile(sources[i], temp.GetPath().Append(sources[i].BaseName()))) {
      return false;
    }
  }
  for (size_t i = 0; i < sources.size(); ++i) {
    if (FileStamp(sources[i]) != stamps[i]) {
      return false;
    }
  }
  return ReadDatabase(temp.GetPath().Append(path.BaseName()),
                      /*verify_copy=*/true, read);
}

}  // namespace ararat
