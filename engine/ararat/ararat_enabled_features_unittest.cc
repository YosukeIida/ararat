#include "ararat/core/ararat_enabled_features.h"

#include "base/command_line.h"
#include "testing/gtest/include/gtest/gtest.h"

namespace ararat {
namespace {

TEST(EnabledFeaturesTest, TheOldSwitchCannotOptIntoSpotifyPlayback) {
  std::vector<const char*> arguments = {
      "Ararat",         "--enable-features=AraratProtectedMedia",
      "--user-data-dir=/somewhere", "--enable-features=One,Two",
      "https://a.example/", "--", "--enable-features=NotASwitch"};
  const std::string merged = MergeEnabledFeatures(
      "UniversalOptOutSettings,GlobalPrivacyControlApi", arguments, false);
  arguments.insert(arguments.begin() + 1, merged.c_str());
  EXPECT_EQ(arguments.size(), 6u);

  const base::CommandLine command_line(static_cast<int>(arguments.size()),
                                       arguments.data());
  EXPECT_EQ(command_line.GetSwitchValueASCII("enable-features"),
            "UniversalOptOutSettings,GlobalPrivacyControlApi,"
            "One,Two");
  EXPECT_EQ(command_line.GetSwitchValueASCII("user-data-dir"), "/somewhere");
  EXPECT_EQ(command_line.GetArgs(),
            (base::CommandLine::StringVector{"https://a.example/",
                                             "--enable-features=NotASwitch"}));
}

TEST(EnabledFeaturesTest, WithNothingPassedOnlyWhatAraratNeedsIsOn) {
  std::vector<const char*> arguments = {"Ararat", "--headless"};
  EXPECT_EQ(MergeEnabledFeatures("One", arguments, false), "--enable-features=One");
  EXPECT_EQ(arguments.size(), 2u);
}

TEST(EnabledFeaturesTest, OnlyTheSettingTurnsOnSpotifyPlayback) {
  std::vector<const char*> arguments = {
      "Ararat", "--enable-features=AraratProtectedMedia<Trial,AraratProtectedMediaRecord",
      "-enable-features=AraratProtectedMedia:Flag/1",
      " --enable-features=*AraratProtectedMedia "};
  EXPECT_EQ(MergeEnabledFeatures("One", arguments, false),
            "--enable-features=One,AraratProtectedMediaRecord");
  EXPECT_EQ(arguments.size(), 1u);
  EXPECT_EQ(MergeEnabledFeatures("One", arguments, true),
            "--enable-features=One,AraratProtectedMedia");
}

}  // namespace
}  // namespace ararat
