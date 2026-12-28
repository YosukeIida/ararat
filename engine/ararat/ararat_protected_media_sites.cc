// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/common/webkit_player_features.{h,cc}.
// Changes: one host, matched by origin; one feature; no Edge, no per-site settings.

#include "ararat/core/ararat_protected_media_sites.h"

#include <algorithm>
#include <string_view>

#include "base/no_destructor.h"
#include "base/strings/string_util.h"
#include "url/gurl.h"
#include "url/origin.h"
#include "url/url_constants.h"

namespace ararat {

BASE_FEATURE(kProtectedMedia,
             "AraratProtectedMedia",
             base::FEATURE_DISABLED_BY_DEFAULT);
BASE_FEATURE(kProtectedMediaRecord,
             "AraratProtectedMediaRecord",
             base::FEATURE_DISABLED_BY_DEFAULT);

ProtectedMediaSources& GetProtectedMediaSources() {
  static base::NoDestructor<ProtectedMediaSources> sources;
  return *sources;
}

bool IsProtectedMediaOrigin(const url::Origin& origin) {
  return !origin.opaque() && origin.scheme() == url::kHttpsScheme &&
         origin.host() == "open.spotify.com" && origin.port() == 443;
}

bool IsProtectedMediaUrl(const GURL& url) {
  return url.SchemeIs(url::kHttpsScheme) &&
         IsProtectedMediaOrigin(url::Origin::Create(url));
}

bool IsHlsDataUrl(const GURL& url) {
  constexpr std::string_view kTypes[] = {
      "application/vnd.apple.mpegurl", "application/x-mpegurl",
      "audio/mpegurl", "audio/x-mpegurl"};
  if (!url.is_valid() || !url.SchemeIs(url::kDataScheme)) {
    return false;
  }
  const std::string_view content = std::string_view(url.spec()).substr(5);
  return std::ranges::any_of(kTypes, [content](std::string_view type) {
    return base::StartsWith(content, type,
                            base::CompareCase::INSENSITIVE_ASCII) &&
           content.size() > type.size() &&
           (content[type.size()] == ',' || content[type.size()] == ';');
  });
}

bool IsProtectedMediaSegmentUrl(const GURL& url) {
  return url.SchemeIs(url::kHttpsScheme) && !url.has_port() &&
         !url.has_username() && !url.has_password() &&
         GetProtectedMediaSources().hosts.contains(url.GetHost());
}

}  // namespace ararat
