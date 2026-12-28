#include "ararat/core/ararat_enabled_features.h"

#include <algorithm>
#include <optional>

#include "base/strings/strcat.h"
#include "base/strings/string_split.h"
#include "base/strings/string_util.h"

namespace ararat {

std::string MergeEnabledFeatures(std::string_view features,
                                 std::vector<const char*>& arguments,
                                 bool spotify_playback) {
  constexpr std::string_view kSwitch = "--enable-features=";
  constexpr std::string_view kPlayback = "AraratProtectedMedia";
  std::string merged = base::StrCat({kSwitch, features});
  if (spotify_playback) base::StrAppend(&merged, {",", kPlayback});
  const auto end = std::ranges::find(arguments, std::string_view("--"),
                                     [](const char* argument) {
                                       return std::string_view(argument);
                                     });
  const auto kept =
      std::remove_if(arguments.begin(), end, [&](const char* argument) {
        const auto arg = base::TrimWhitespaceASCII(std::string_view(argument),
                                                    base::TRIM_ALL);
        const std::optional<std::string_view> passed = base::RemovePrefix(
            arg, arg.starts_with("--") ? kSwitch : kSwitch.substr(1));
        if (passed) {
          for (auto item : base::SplitStringPiece(*passed, ",", base::TRIM_WHITESPACE,
                                                   base::SPLIT_WANT_NONEMPTY)) {
            auto name = base::TrimWhitespaceASCII(
                item.substr(0, item.find_first_of("<:")), base::TRIM_ALL);
            if (name.starts_with('*')) name.remove_prefix(1);
            if (name != kPlayback) base::StrAppend(&merged, {",", item});
          }
        }
        return passed.has_value();
      });
  arguments.erase(kept, end);
  return merged;
}

}  // namespace ararat
