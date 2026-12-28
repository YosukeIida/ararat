// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/common/webkit_player_features.{h,cc}.
// Changes: one host, matched by origin; one feature; the words a record may hold; no
// Edge, no per-site settings.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_SITES_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_SITES_H_

#include <cstddef>
#include <cstdint>
#include <string>
#include <string_view>

#include "base/containers/flat_set.h"
#include "base/containers/span.h"
#include "base/feature_list.h"

class GURL;
namespace url { class Origin; }

namespace ararat {

BASE_DECLARE_FEATURE(kProtectedMedia);
BASE_DECLARE_FEATURE(kProtectedMediaRecord);

inline constexpr char kSafariUserAgent[] =
    "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_15_7) AppleWebKit/605.1.15 "
    "(KHTML, like Gecko) Version/26.1 Safari/605.1.15";
inline constexpr char kFairPlayKeySystem[] = "com.apple.fps";
inline constexpr char kProtectedMediaScheme[] = "ararat-media";
inline constexpr size_t kMaxProtectedMediaPlaylistUrl = 1024 * 1024;

struct ProtectedMediaSources {
  base::flat_set<std::string> hosts = {"audio-ak.spotifycdn.com"};
  bool public_addresses_only = true;
};
ProtectedMediaSources& GetProtectedMediaSources();

base::span<const std::string_view> GetProtectedMediaWords();
uint8_t ProtectedMediaWordOf(std::string_view text);

bool IsProtectedMediaOrigin(const url::Origin& origin);
bool IsProtectedMediaUrl(const GURL& url);
bool IsHlsDataUrl(const GURL& url);
bool IsProtectedMediaSegmentUrl(const GURL& url);

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_SITES_H_
