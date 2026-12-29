#include "ararat/core/ararat_protected_media_record.h"

#include <algorithm>
#include <map>
#include <optional>

#include "ararat/core/ararat_protected_media_host.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "base/containers/fixed_flat_set.h"
#include "base/containers/span.h"
#include "base/files/file.h"
#include "base/files/file_path.h"
#include "base/functional/bind.h"
#include "base/no_destructor.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "base/strings/string_split.h"
#include "base/task/sequenced_task_runner.h"
#include "base/task/thread_pool.h"
#include "media/formats/hls/tag_name.h"
#include "net/base/data_url.h"
#include "third_party/re2/src/re2/re2.h"
#include "url/gurl.h"

namespace ararat {
namespace {

constexpr int kMaxLines = 2000;
constexpr int kMaxSessions = 3;
constexpr size_t kMaxNumberedHosts = 8;

constexpr auto kSharedHosts = base::MakeFixedFlatSet<std::string_view>({
    "audio-ak-spotify-com.akamaized.net",
    "audio-ak.spotifycdn.com",
    "audio-akp-spotify-com.akamaized.net",
    "audio-akp.spotifycdn.com",
    "audio-cf.spotifycdn.com",
    "audio-fa-tls13.spotifycdn.com",
    "audio-fa.scdn.co",
    "audio-fa.spotifycdn.com",
    "audio-gc.scdn.co",
    "audio4-ak-spotify-com.akamaized.net",
    "audio4-fa.scdn.co",
    "heads-ak-spotify-com.akamaized.net",
    "heads-fa-tls13.spotifycdn.com",
    "heads-fa.scdn.co",
    "heads4-ak-spotify-com.akamaized.net",
});

std::unique_ptr<ProtectedMediaRecord>& Current() {
  static base::NoDestructor<std::unique_ptr<ProtectedMediaRecord>> record;
  return *record;
}

std::string_view Known(std::string_view value,
                       std::initializer_list<std::string_view> known) {
  auto it = std::ranges::find(known, value);
  return it == known.end() ? "other" : *it;
}

std::string_view SchemeOf(std::string_view uri) {
  const GURL url(uri);
  return url.is_valid() ? Known(url.scheme(), {"https", "http", "skd", "data"})
                        : "relative";
}

std::string_view RangeOf(std::string_view range, int64_t& largest) {
  static const re2::LazyRE2 kRange = {R"((\d{1,18})(@\d{1,18})?)"};
  int64_t length = 0;
  std::string_view offset;
  if (!re2::RE2::FullMatch(range, *kRange, &length, &offset)) {
    return "other";
  }
  largest = std::max(largest, length);
  return offset.empty() ? "length" : "length@offset";
}

struct Line {
  std::string shape;
  std::string_view segment;
  int64_t range = 0;
};

Line DescribeAttributes(std::string_view tag, std::string_view attributes) {
  static const re2::LazyRE2 kAttribute = {
      R"re(([A-Z0-9-]+)=(?:"([^"]*)"|([^",]*))(?:,|$))re"};
  Line line = {std::string(tag)};
  std::string_view name, quoted, plain;
  while (re2::RE2::Consume(&attributes, *kAttribute, &name, &quoted, &plain)) {
    const std::string_view value = quoted.empty() ? plain : quoted;
    if (name == "METHOD") {
      base::StrAppend(
          &line.shape,
          {" METHOD=",
           Known(value, {"NONE", "AES-128", "SAMPLE-AES", "SAMPLE-AES-CTR"})});
    } else if (name == "URI") {
      base::StrAppend(&line.shape, {" URI=", SchemeOf(value)});
      if (tag == "EXT-X-MAP") {
        line.segment = value;
      }
    } else if (name == "KEYFORMAT") {
      base::StrAppend(
          &line.shape,
          {" KEYFORMAT=",
           Known(value, {"com.apple.streamingkeydelivery", "identity"})});
    } else if (name == "KEYFORMATVERSIONS") {
      base::StrAppend(&line.shape,
                      {" KEYFORMATVERSIONS=", Known(value, {"1"})});
    } else if (name == "BYTERANGE" && tag == "EXT-X-MAP") {
      base::StrAppend(&line.shape, {" BYTERANGE=", RangeOf(value, line.range)});
    } else {
      base::StrAppend(&line.shape, {name == "IV" ? " IV" : " other-attribute"});
    }
  }
  if (!attributes.empty()) {
    line.shape += " unreadable";
  }
  return line;
}

Line DescribeLine(std::string_view text) {
  if (!text.starts_with('#')) {
    return {base::StrCat({"uri ", SchemeOf(text)}), text};
  }
  if (!text.starts_with("#EXT")) {
    return {"comment"};
  }
  const size_t colon = text.find(':');
  const std::optional<media::hls::TagName> tag =
      media::hls::ParseTagName(text.substr(1, colon - 1));
  if (!tag) {
    return {"unknown-tag"};
  }
  const std::string_view name = media::hls::TagNameToString(*tag);
  const std::string_view value =
      colon == std::string_view::npos ? "" : text.substr(colon + 1);
  if (name == "EXT-X-KEY" || name == "EXT-X-MAP") {
    return DescribeAttributes(name, value);
  }
  Line line = {std::string(name)};
  if (name == "EXT-X-BYTERANGE") {
    base::StrAppend(&line.shape, {" ", RangeOf(value, line.range)});
  } else if (name == "EXT-X-PLAYLIST-TYPE") {
    base::StrAppend(&line.shape, {" ", Known(value, {"VOD", "EVENT"})});
  }
  return line;
}

bool IsSharedHost(std::string_view host) {
  return kSharedHosts.contains(host) ||
         GetProtectedMediaSources().hosts.contains(host);
}

}  // namespace

std::vector<std::string> DescribeProtectedMediaPlaylist(const GURL& data_url) {
  std::string mime_type, charset, source;
  if (!net::DataURL::Parse(data_url, &mime_type, &charset, &source)) {
    return {"playlist undecodable"};
  }
  std::map<std::string, int> shapes;
  std::map<std::string, size_t> numbers;
  std::map<std::string, int> hosts;
  int64_t largest = 0;
  int count = 0;
  for (std::string_view text : base::SplitStringPiece(
           source, "\r\n", base::KEEP_WHITESPACE, base::SPLIT_WANT_NONEMPTY)) {
    const Line line = DescribeLine(text);
    ++count;
    ++shapes[line.shape];
    largest = std::max(largest, line.range);
    if (const GURL url(line.segment); url.SchemeIsHTTPOrHTTPS()) {
      std::string host(url.host());
      if (!IsSharedHost(host)) {
        const size_t number =
            numbers.try_emplace(host, numbers.size() + 1).first->second;
        host = number > kMaxNumberedHosts
                   ? "more-hosts"
                   : "other-host-" + base::NumberToString(number);
      }
      ++hosts[host];
    }
  }
  std::vector<std::string> lines = {base::StrCat(
      {"playlist characters=", base::NumberToString(data_url.spec().size()),
       " lines=", base::NumberToString(count),
       " largest-range=", base::NumberToString(largest)})};
  for (const auto& [shape, times] : shapes) {
    lines.push_back(base::StrCat(
        {"playlist-line count=", base::NumberToString(times), " ", shape}));
  }
  for (const auto& [host, times] : hosts) {
    lines.push_back(base::StrCat(
        {"playlist-host count=", base::NumberToString(times), " ", host}));
  }
  return lines;
}

void ProtectedMediaRecord::Start(const base::FilePath& file,
                                 std::string_view engine) {
  Current() = std::make_unique<ProtectedMediaRecord>(file);
  Get()->Add(base::StrCat({"started engine=", engine}));
}

void ProtectedMediaRecord::Stop() {
  Current().reset();
}

ProtectedMediaRecord* ProtectedMediaRecord::Get() {
  return Current().get();
}

ProtectedMediaRecord::ProtectedMediaRecord(const base::FilePath& file)
    : file_(file.value()),
      writer_(base::ThreadPool::CreateSequencedTaskRunner(
          {base::MayBlock(), base::TaskShutdownBehavior::BLOCK_SHUTDOWN})) {}

ProtectedMediaRecord::~ProtectedMediaRecord() = default;

void ProtectedMediaRecord::Add(std::string_view event, Values values) {
  if (lines_ + 1 == kMaxLines) {
    Fail("record-full");
    return;
  }
  ++lines_;
  std::string line(event);
  for (const auto& [name, value] : values) {
    base::StrAppend(&line, {" ", name, "=", base::NumberToString(value)});
  }
  Write(line);
}

void ProtectedMediaRecord::Write(std::string_view line) {
  writer_->PostTaskAndReplyWithResult(
      FROM_HERE,
      base::BindOnce(
          [](const std::string& path, const std::string& text) {
            base::File file(base::FilePath(path),
                            base::File::FLAG_OPEN_ALWAYS |
                                base::File::FLAG_APPEND);
            return file.IsValid() &&
                   file.WriteAtCurrentPosAndCheck(base::as_byte_span(text));
          },
          file_,
          base::StrCat(
              {base::NumberToString(
                   (base::TimeTicks::Now() - started_).InMilliseconds()),
               " ", line, "\n"})),
      base::BindOnce(
          [](base::WeakPtr<ProtectedMediaRecord> record, bool written) {
            if (record && !written) {
              record->Fail("record-unwritten");
            }
          },
          weak_factory_.GetWeakPtr()));
}

void ProtectedMediaRecord::AddPlaylist(const GURL& data_url) {
  for (const std::string& line : DescribeProtectedMediaPlaylist(data_url)) {
    Add(line);
  }
}

void ProtectedMediaRecord::AddEnd(std::string_view why, bool waits_for_key) {
  constexpr auto kExpected = base::MakeFixedFlatSet<std::string_view>(
      {"closed", "left", "off", "replaced"});
  if (!kExpected.contains(why)) {
    Fail(why);
  } else if (waits_for_key) {
    Fail("key-abandoned");
  } else {
    Add(base::StrCat({"ended ", why}));
  }
}

void ProtectedMediaRecord::Fail(std::string_view why) {
  if (!std::exchange(failed_, true)) {
    Write(base::StrCat({"stopped ", why}));
    SetProtectedMediaPageFactory({});
  }
}

bool ProtectedMediaRecord::TakeSession() {
  return ++sessions_ <= kMaxSessions;
}

}  // namespace ararat
