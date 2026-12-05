#include "ararat/core/ararat_arc_favicons.h"

#include <map>
#include <utility>

#include "ararat/core/ararat_arc_database.h"
#include "sql/database.h"
#include "sql/statement.h"

namespace ararat {
namespace {

std::optional<favicon_base::FaviconUsageDataList> ReadIcons(sql::Database& db) {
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

}  // namespace

std::optional<favicon_base::FaviconUsageDataList> ReadArcFavicons(
    const base::FilePath& path) {
  std::optional<favicon_base::FaviconUsageDataList> icons;
  ReadArcDatabase(path, /*copy_first=*/false, [&](sql::Database& db) {
    icons = ReadIcons(db);
    return icons.has_value();
  });
  return icons;
}

}  // namespace ararat
