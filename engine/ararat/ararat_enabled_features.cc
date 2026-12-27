#include "ararat/core/ararat_enabled_features.h"

#include <algorithm>
#include <optional>

#include "base/strings/strcat.h"
#include "base/strings/string_util.h"

namespace ararat {

std::string MergeEnabledFeatures(std::string_view features,
                                 std::vector<const char*>& arguments) {
  constexpr std::string_view kSwitch = "--enable-features=";
  std::string merged = base::StrCat({kSwitch, features});
  const auto end = std::ranges::find(arguments, std::string_view("--"),
                                     [](const char* argument) {
                                       return std::string_view(argument);
                                     });
  const auto kept =
      std::remove_if(arguments.begin(), end, [&](const char* argument) {
        const std::optional<std::string_view> passed =
            base::RemovePrefix(argument, kSwitch);
        if (passed) {
          base::StrAppend(&merged, {",", *passed});
        }
        return passed.has_value();
      });
  arguments.erase(kept, end);
  return merged;
}

}  // namespace ararat
