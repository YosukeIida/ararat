#include "ararat/core/ararat_arc_favicons.h"

#include <array>
#include <map>
#include <utility>

#include "base/files/file.h"
#include "base/files/file_util.h"
#include "base/files/scoped_temp_dir.h"
#include "sql/database.h"
#include "sql/statement.h"

namespace ararat {
namespace {

std::optional<favicon_base::FaviconUsageDataList> ReadDatabase(
    const base::FilePath& path,
    bool verify_copy) {
  sql::Database db(
      sql::DatabaseOptions().set_read_only(true).set_exclusive_locking(false),
      "AraratArcFavicons");
  if (!db.Open(path)) {
    return std::nullopt;
  }
  if (verify_copy) {
    sql::Statement check(db.GetReadonlyStatement("PRAGMA integrity_check(1)"));
    if (!check.is_valid() || !check.Step() || check.ColumnStringView(0) != "ok" ||
        check.Step() || !check.Succeeded()) {
      return std::nullopt;
    }
  }
  sql::Statement rows(db.GetReadonlyStatement(
      "SELECT m.page_url, f.url, b.image_data "
      "FROM favicons f JOIN icon_mapping m ON m.icon_id = f.id "
      "JOIN favicon_bitmaps b ON b.id = ("
      " SELECT id FROM favicon_bitmaps WHERE icon_id = f.id "
      " AND width BETWEEN 16 AND 256 AND length(image_data) BETWEEN 1 AND 1048576 "
      " ORDER BY width DESC, id DESC LIMIT 1) "
      "WHERE f.icon_type = 1"));
  if (!rows.is_valid()) {
    return std::nullopt;
  }

  favicon_base::FaviconUsageDataList icons;
  std::map<GURL, size_t> indexes;
  while (rows.Step()) {
    GURL page(rows.ColumnString(0));
    GURL icon(rows.ColumnString(1));
    if (!page.SchemeIsHTTPOrHTTPS() || !icon.is_valid()) {
      continue;
    }
    auto [index, inserted] = indexes.try_emplace(icon, icons.size());
    if (inserted) {
      auto data = rows.ColumnBlob(2);
      auto& usage = icons.emplace_back();
      usage.favicon_url = std::move(icon);
      usage.png_data.assign(data.begin(), data.end());
    }
    icons[index->second].urls.insert(std::move(page));
  }
  if (!rows.Succeeded()) {
    return std::nullopt;
  }
  return icons;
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

std::optional<favicon_base::FaviconUsageDataList> ReadArcFavicons(
    const base::FilePath& path) {
  if (auto icons = ReadDatabase(path, /*verify_copy=*/false)) {
    return icons;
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
    return std::nullopt;
  }
  for (size_t i = 0; i < sources.size(); ++i) {
    if (stamps[i] &&
        !base::CopyFile(sources[i], temp.GetPath().Append(sources[i].BaseName()))) {
      return std::nullopt;
    }
  }
  for (size_t i = 0; i < sources.size(); ++i) {
    if (FileStamp(sources[i]) != stamps[i]) {
      return std::nullopt;
    }
  }
  return ReadDatabase(temp.GetPath().Append(path.BaseName()), /*verify_copy=*/true);
}

}  // namespace ararat
