#ifndef ARARAT_ARARAT_ENABLED_FEATURES_H_
#define ARARAT_ARARAT_ENABLED_FEATURES_H_

#include <string>
#include <string_view>
#include <vector>

namespace ararat {

std::string MergeEnabledFeatures(std::string_view features,
                                 std::vector<const char*>& arguments);

}  // namespace ararat

#endif  // ARARAT_ARARAT_ENABLED_FEATURES_H_
