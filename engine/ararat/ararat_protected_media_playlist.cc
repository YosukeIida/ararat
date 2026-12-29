#include "ararat/core/ararat_protected_media_playlist.h"

#include <string_view>
#include <utility>

#include "ararat/core/ararat_protected_media_sites.h"
#include "base/containers/fixed_flat_set.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "base/strings/string_split.h"
#include "net/base/data_url.h"
#include "third_party/re2/src/re2/re2.h"

namespace ararat {
namespace {

constexpr size_t kMaxSegments = 4096;

std::optional<net::HttpByteRange> Range(int64_t offset, int64_t length) {
  if (length <= 0 || length > kMaxProtectedMediaSegment || offset < 0 ||
      offset > INT64_MAX - length) {
    return std::nullopt;
  }
  return net::HttpByteRange::Bounded(offset, offset + length - 1);
}

bool IsPlainTag(std::string_view line) {
  static const re2::LazyRE2 kPlain = {
      "#EXT-X-(VERSION:\\d{1,2}|TARGETDURATION:\\d{1,9}|"
      "MEDIA-SEQUENCE:\\d{1,18}|PLAYLIST-TYPE:VOD|INDEPENDENT-SEGMENTS)"};
  return re2::RE2::FullMatch(line, *kPlain);
}

bool IsKey(std::string_view attributes) {
  constexpr auto kAllowed = base::MakeFixedFlatSet<std::string_view>(
      {"IV", "KEYFORMAT", "KEYFORMATVERSIONS", "METHOD", "URI"});
  static const re2::LazyRE2 kAttribute = {
      R"(([A-Z-]+)=("[^"[:cntrl:]]*"|[A-Za-z0-9-]+)(,|$))"};
  static const re2::LazyRE2 kKeyUrl = {R"("skd://[^"]+")"};
  if (attributes == "METHOD=NONE") {
    return true;
  }
  bool sample_aes = false;
  bool skd = false;
  std::string_view name, value, comma = ",";
  while (!attributes.empty()) {
    if (!re2::RE2::Consume(&attributes, *kAttribute, &name, &value, &comma) ||
        !kAllowed.contains(name)) {
      return false;
    }
    if (name == "METHOD") {
      sample_aes = value == "SAMPLE-AES";
    } else if (name == "URI") {
      if (skd || !re2::RE2::FullMatch(value, *kKeyUrl)) {
        return false;
      }
      skd = true;
    } else if (name == "KEYFORMAT" &&
               value != "\"com.apple.streamingkeydelivery\"") {
      return false;
    }
  }
  return comma.empty() && sample_aes && skd;
}

}  // namespace

std::optional<ProtectedMediaPlaylist> RebuildProtectedMediaPlaylist(
    const GURL& data_url,
    int generation) {
  static const re2::LazyRE2 kDuration = {R"((\d{1,9}(?:\.\d+)?),.*)"};
  static const re2::LazyRE2 kRange = {R"((\d{1,18})(?:@(\d{1,18}))?)"};
  static const re2::LazyRE2 kMap = {
      R"re(URI="([^"]+)"(?:,BYTERANGE="(\d{1,18})(?:@(\d{1,18}))?")?)re"};

  std::string mime_type, charset, source;
  if (!net::DataURL::Parse(data_url, &mime_type, &charset, &source)) {
    return std::nullopt;
  }
  ProtectedMediaPlaylist playlist;
  const auto add = [&](std::string_view url,
                       std::optional<net::HttpByteRange> range) {
    playlist.segments.emplace_back(GURL(url), std::move(range));
    return base::StrCat({kProtectedMediaScheme, "://",
                         base::NumberToString(generation), "/",
                         base::NumberToString(playlist.segments.size() - 1)});
  };

  std::string_view duration;
  std::string_view byte_range;
  std::optional<ProtectedMediaSegment> previous;
  bool first = true;
  bool ended = false;
  for (std::string_view line : base::SplitStringPiece(
           source, "\n", base::KEEP_WHITESPACE, base::SPLIT_WANT_ALL)) {
    if (line.ends_with('\r')) {
      line.remove_suffix(1);
    }
    if (std::exchange(first, false)) {
      if (line != "#EXTM3U") {
        return std::nullopt;
      }
      playlist.text = "#EXTM3U\n";
      continue;
    }
    if (line.empty() || (line.starts_with('#') && !line.starts_with("#EXT"))) {
      continue;
    }
    if (ended || playlist.segments.size() > kMaxSegments) {
      return std::nullopt;
    }
    std::string_view value = line;
    int64_t length = 0;
    std::optional<int64_t> offset;
    if (IsPlainTag(line)) {
      base::StrAppend(&playlist.text, {line, "\n"});
    } else if (line == "#EXT-X-ENDLIST") {
      base::StrAppend(&playlist.text, {line, "\n"});
      ended = true;
    } else if (re2::RE2::Consume(&value, "#EXT-X-KEY:")) {
      if (!IsKey(value)) {
        return std::nullopt;
      }
      base::StrAppend(&playlist.text, {line, "\n"});
    } else if (re2::RE2::Consume(&value, "#EXT-X-MAP:")) {
      std::string_view url;
      std::optional<int64_t> map_length;
      if (!re2::RE2::FullMatch(value, *kMap, &url, &map_length, &offset) ||
          !IsProtectedMediaSegmentUrl(GURL(url))) {
        return std::nullopt;
      }
      std::optional<net::HttpByteRange> range;
      if (map_length &&
          !(range = Range(offset.value_or(0), *map_length))) {
        return std::nullopt;
      }
      base::StrAppend(&playlist.text,
                      {"#EXT-X-MAP:URI=\"", add(url, range), "\"\n"});
    } else if (re2::RE2::Consume(&value, "#EXTINF:")) {
      if (!duration.empty() ||
          !re2::RE2::FullMatch(value, *kDuration, &duration)) {
        return std::nullopt;
      }
    } else if (re2::RE2::Consume(&value, "#EXT-X-BYTERANGE:")) {
      if (!byte_range.empty() || value.empty()) {
        return std::nullopt;
      }
      byte_range = value;
    } else {
      const GURL url(line);
      if (duration.empty() || !IsProtectedMediaSegmentUrl(url)) {
        return std::nullopt;
      }
      std::optional<net::HttpByteRange> range;
      if (!byte_range.empty()) {
        if (!re2::RE2::FullMatch(byte_range, *kRange, &length, &offset)) {
          return std::nullopt;
        }
        if (!offset && previous && previous->range && previous->url == url) {
          offset = previous->range->last_byte_position() + 1;
        }
        if (!offset || !(range = Range(*offset, length))) {
          return std::nullopt;
        }
      }
      base::StrAppend(&playlist.text, {"#EXTINF:", duration, ",\n",
                                       add(line, range), "\n"});
      previous = playlist.segments.back();
      duration = byte_range = {};
    }
  }
  if (!ended || !previous || !duration.empty() || !byte_range.empty()) {
    return std::nullopt;
  }
  return playlist;
}

}  // namespace ararat
