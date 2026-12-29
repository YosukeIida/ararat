// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/common/webkit_player_features.{h,cc}.
// Changes: see the header.

#include "ararat/core/ararat_protected_media_sites.h"

#include <algorithm>
#include <iterator>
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

namespace {

constexpr std::string_view kWords[] = {
    "other",
    "layer", "click", "key", "key-system", "decoding-info", "webkit-keys",
    "webkit-keys-type", "create-keys", "certificate", "generate-request",
    "source-buffer", "type-supported", "can-play", "play", "element-error",
    "source-error", "source-object", "plays", "blob-is-playlist", "element",
    "set-keys", "webkit-set-keys", "session", "webkit-session", "encrypted",
    "webkitneedkey", "sourceopen", "sourceended", "sourceclose",
    "blob", "media-source", "managed-media-source", "media-source-handle",
    "ready-0", "ready-1", "ready-2", "ready-3", "ready-4",
    "network-0", "network-1", "network-2", "network-3", "set",
    "ready", "missing", "granted", "made", "answered", "added", "called",
    "started", "yes", "no", "maybe", "probably", "none",
    "AbortError", "InvalidAccessError", "InvalidStateError", "NotAllowedError",
    "NotSupportedError", "OperationError", "QuotaExceededError",
    "SecurityError", "TypeError",
    "1", "2", "3", "4",
    "com.apple.fps", "com.apple.fps.1_0", "com.apple.fps.2_0",
    "com.apple.fps.3_0", "com.microsoft.playready",
    "com.microsoft.playready.recommendation", "com.widevine.alpha",
    "com.widevine.alpha.experiment", "org.w3.clearkey",
    "cenc", "keyids", "sinf", "skd", "webm",
    "application/octet-stream", "application/vnd.apple.mpegurl",
    "application/x-mpegurl", "audio/aac", "audio/flac", "audio/mp3",
    "audio/mp4", "audio/mpeg", "audio/mpegurl", "audio/ogg", "audio/wav",
    "audio/webm", "audio/x-m4a", "audio/x-mp3", "audio/x-mpegurl",
    "text/plain", "video/mp2t", "video/mp4",
    "video/webm",
    "ac-3", "alac", "av01", "avc1", "ec-3", "fLaC", "flac", "hev1", "hvc1",
    "mp3", "mp4a", "mp4a.40.2", "mp4a.40.29", "mp4a.40.34", "mp4a.40.42",
    "mp4a.40.5", "mp4a.67", "opus", "vorbis", "vp09", "vp8", "vp9",
};

}  // namespace

base::span<const std::string_view> GetProtectedMediaWords() {
  return kWords;
}

uint8_t ProtectedMediaWordOf(std::string_view text) {
  auto it = std::ranges::find(kWords, text);
  if (it == std::end(kWords)) {
    it = std::ranges::find(kWords, text.substr(0, text.find('.')));
  }
  return it == std::end(kWords) ? 0 : std::distance(std::begin(kWords), it);
}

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
