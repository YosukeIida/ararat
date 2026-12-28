#include "ararat/core/ararat_protected_media_record.h"

#include <algorithm>
#include <map>
#include <optional>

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
constexpr size_t kMaxHosts = 8;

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

std::string_view RangeOf(std::string_view range) {
  static const re2::LazyRE2 kLength = {R"(\d{1,18})"};
  static const re2::LazyRE2 kBoth = {R"(\d{1,18}@\d{1,18})"};
  return re2::RE2::FullMatch(range, *kLength) ? "length"
         : re2::RE2::FullMatch(range, *kBoth) ? "length@offset"
                                              : "other";
}

std::string ShapeOfAttributes(std::string_view attributes) {
  static const re2::LazyRE2 kAttribute = {
      R"re(([A-Z0-9-]+)=(?:"([^"]*)"|([^",]*))(?:,|$))re"};
  std::string shape;
  std::string_view name, quoted, plain;
  while (re2::RE2::Consume(&attributes, *kAttribute, &name, &quoted, &plain)) {
    const std::string_view value = quoted.empty() ? plain : quoted;
    if (name == "METHOD") {
      base::StrAppend(&shape, {" METHOD=", Known(value, {"NONE", "AES-128",
                                                         "SAMPLE-AES",
                                                         "SAMPLE-AES-CTR"})});
    } else if (name == "URI") {
      base::StrAppend(&shape, {" URI=", SchemeOf(value)});
    } else if (name == "KEYFORMAT") {
      base::StrAppend(&shape,
                      {" KEYFORMAT=",
                       Known(value, {"com.apple.streamingkeydelivery",
                                     "identity"})});
    } else if (name == "KEYFORMATVERSIONS") {
      base::StrAppend(&shape, {" KEYFORMATVERSIONS=", Known(value, {"1"})});
    } else if (name == "BYTERANGE") {
      base::StrAppend(&shape, {" BYTERANGE=", RangeOf(value)});
    } else {
      base::StrAppend(&shape, {name == "IV" ? " IV" : " other-attribute"});
    }
  }
  return attributes.empty() ? shape : shape + " unreadable";
}

std::string ShapeOf(std::string_view line) {
  if (!line.starts_with('#')) {
    return base::StrCat({"uri ", SchemeOf(line)});
  }
  if (!line.starts_with("#EXT")) {
    return "comment";
  }
  const size_t colon = line.find(':');
  const std::optional<media::hls::TagName> tag =
      media::hls::ParseTagName(line.substr(1, colon - 1));
  if (!tag) {
    return "unknown-tag";
  }
  const std::string_view name = media::hls::TagNameToString(*tag);
  const std::string_view value =
      colon == std::string_view::npos ? "" : line.substr(colon + 1);
  if (name == "EXT-X-KEY" || name == "EXT-X-MAP") {
    return base::StrCat({name, ShapeOfAttributes(value)});
  }
  if (name == "EXT-X-BYTERANGE") {
    return base::StrCat({name, " ", RangeOf(value)});
  }
  if (name == "EXT-X-PLAYLIST-TYPE") {
    return base::StrCat({name, " ", Known(value, {"VOD", "EVENT"})});
  }
  return std::string(name);
}

std::string HostOf(std::string_view uri) {
  static const re2::LazyRE2 kHost = {R"([a-z0-9.-]{1,253})"};
  const GURL url(uri);
  if (!url.is_valid() || !url.SchemeIsHTTPOrHTTPS()) {
    return std::string();
  }
  const std::string host(url.host());
  return re2::RE2::FullMatch(host, *kHost) ? host : "other";
}

}  // namespace

std::vector<std::string> DescribeProtectedMediaPlaylist(const GURL& data_url) {
  static const re2::LazyRE2 kLength = {R"(BYTERANGE[:=]"?(\d{1,18}))"};
  static const re2::LazyRE2 kUri = {R"re(URI="([^"]*)")re"};
  std::string mime_type, charset, source;
  if (!net::DataURL::Parse(data_url, &mime_type, &charset, &source)) {
    return {"playlist undecodable"};
  }
  std::map<std::string, int> shapes;
  std::map<std::string, int> hosts;
  int64_t largest = 0;
  int count = 0;
  for (std::string_view line : base::SplitStringPiece(
           source, "\r\n", base::KEEP_WHITESPACE, base::SPLIT_WANT_NONEMPTY)) {
    ++count;
    ++shapes[ShapeOf(line)];
    int64_t length = 0;
    if (re2::RE2::PartialMatch(line, *kLength, &length)) {
      largest = std::max(largest, length);
    }
    std::string_view uri = line;
    if (!line.starts_with('#') || re2::RE2::PartialMatch(line, *kUri, &uri)) {
      if (std::string host = HostOf(uri); !host.empty()) {
        ++hosts[hosts.contains(host) || hosts.size() < kMaxHosts ? host
                                                                 : "more"];
      }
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
  if (++lines_ > kMaxLines) {
    return;
  }
  std::string line = base::StrCat(
      {base::NumberToString(
           (base::TimeTicks::Now() - started_).InMilliseconds()),
       " ", event});
  for (const auto& [name, value] : values) {
    base::StrAppend(&line, {" ", name, "=", base::NumberToString(value)});
  }
  writer_->PostTask(
      FROM_HERE,
      base::BindOnce(
          [](const std::string& path, const std::string& text) {
            base::File file(base::FilePath(path),
                            base::File::FLAG_OPEN_ALWAYS |
                                base::File::FLAG_APPEND);
            if (file.IsValid()) {
              file.WriteAtCurrentPos(base::as_byte_span(text));
            }
          },
          file_, line + "\n"));
}

void ProtectedMediaRecord::AddPlaylist(const GURL& data_url) {
  for (const std::string& line : DescribeProtectedMediaPlaylist(data_url)) {
    Add(line);
  }
}

void ProtectedMediaRecord::AddEnd(std::string_view why) {
  constexpr auto kExpected = base::MakeFixedFlatSet<std::string_view>(
      {"closed", "left", "replaced"});
  if (kExpected.contains(why)) {
    Add(base::StrCat({"ended ", why}));
  } else {
    failed_ = true;
    Add(base::StrCat({"stopped ", why}));
  }
}

bool ProtectedMediaRecord::TakeSession() {
  return ++sessions_ <= kMaxSessions;
}

}  // namespace ararat
