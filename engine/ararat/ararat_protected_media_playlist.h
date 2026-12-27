#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_PLAYLIST_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_PLAYLIST_H_

#include <cstdint>
#include <optional>
#include <string>
#include <vector>

#include "net/http/http_byte_range.h"
#include "url/gurl.h"

namespace ararat {

inline constexpr int64_t kMaxProtectedMediaSegment = 4 * 1024 * 1024;

struct ProtectedMediaSegment {
  GURL url;
  std::optional<net::HttpByteRange> range;
};

struct ProtectedMediaPlaylist {
  std::string text;
  std::vector<ProtectedMediaSegment> segments;
};

std::optional<ProtectedMediaPlaylist> RebuildProtectedMediaPlaylist(
    const GURL& data_url,
    int generation);

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_PLAYLIST_H_
