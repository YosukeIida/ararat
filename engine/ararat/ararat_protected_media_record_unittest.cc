#include "ararat/core/ararat_protected_media_record.h"

#include <string>
#include <string_view>
#include <vector>

#include "base/base64.h"
#include "base/files/file_util.h"
#include "base/files/scoped_temp_dir.h"
#include "base/strings/strcat.h"
#include "base/strings/string_util.h"
#include "base/test/task_environment.h"
#include "testing/gmock/include/gmock/gmock.h"
#include "testing/gtest/include/gtest/gtest.h"
#include "url/gurl.h"

namespace ararat {
namespace {

using ::testing::ElementsAre;

std::vector<std::string> Describe(std::string_view playlist) {
  std::vector<std::string> lines = DescribeProtectedMediaPlaylist(
      GURL(base::StrCat({"data:application/vnd.apple.mpegurl;base64,",
                         base::Base64Encode(playlist)})));
  EXPECT_TRUE(lines[0].starts_with("playlist characters=")) << lines[0];
  lines.erase(lines.begin());
  return lines;
}

TEST(ProtectedMediaRecordTest, NamesTheShapeOfAPlaylist) {
  EXPECT_THAT(
      Describe("#EXTM3U\n"
               "#EXT-X-PLAYLIST-TYPE:VOD\n"
               "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://SECRET\","
               "KEYFORMAT=\"com.apple.streamingkeydelivery\","
               "KEYFORMATVERSIONS=\"1\",IV=0xSECRET\n"
               "#EXT-X-MAP:URI=\"https://a.example/SECRET?t=SECRET\","
               "BYTERANGE=\"700@0\"\n"
               "#EXTINF:9.9,SECRET\n"
               "#EXT-X-BYTERANGE:12345@700\n"
               "https://a.example/SECRET?t=SECRET\n"
               "#EXTINF:9.9,\n"
               "#EXT-X-BYTERANGE:99\n"
               "https://b.example/SECRET\n"
               "#EXT-X-ENDLIST\n"),
      ElementsAre("playlist-line count=1 EXT-X-BYTERANGE length",
                  "playlist-line count=1 EXT-X-BYTERANGE length@offset",
                  "playlist-line count=1 EXT-X-ENDLIST",
                  "playlist-line count=1 EXT-X-KEY METHOD=SAMPLE-AES URI=skd "
                  "KEYFORMAT=com.apple.streamingkeydelivery "
                  "KEYFORMATVERSIONS=1 IV",
                  "playlist-line count=1 EXT-X-MAP URI=https "
                  "BYTERANGE=length@offset",
                  "playlist-line count=1 EXT-X-PLAYLIST-TYPE VOD",
                  "playlist-line count=2 EXTINF",
                  "playlist-line count=1 EXTM3U",
                  "playlist-line count=2 uri https",
                  "playlist-host count=2 a.example",
                  "playlist-host count=1 b.example"));
}

TEST(ProtectedMediaRecordTest, TurnsWhatItDoesNotKnowIntoAFixedWord) {
  const std::string secret = "SECRET";
  const std::string long_value(300000, 'S');
  for (const std::string& line : std::vector<std::string>{
           "media/SECRET.m4a",
           "//SECRET.example/SECRET",
           "SECRET:SECRET",
           "https://SECRET@/",
           "https://user:SECRET@a.example/SECRET?SECRET=SECRET#SECRET",
           "https://xn--SECRET_%53ECRET.example/",
           "#SECRET",
           "#EXTSECRET",
           "#EXT-X-SECRET:SECRET=\"SECRET\"",
           "#EXT-X-SESSION-DATA:DATA-ID=\"SECRET\",VALUE=\"SECRET\"",
           "#EXT-X-MAP:URI=\"https://a.example/x?SECRET=SECRET&BYTERANGE=1\"",
           "#EXT-X-MAP:URI=\"SECRET\",BYTERANGE=\"SECRET\",SECRET=\"SECRET\"",
           "#EXT-X-KEY:METHOD=SECRET,URI=\"SECRET:1\",KEYFORMAT=\"SECRET\","
           "KEYFORMATVERSIONS=\"SECRET\",IV=SECRET,SECRET=SECRET",
           "#EXT-X-KEY:SECRET",
           "#EXT-X-KEY:METHOD=\"SECRET",
           "#EXT-X-PLAYLIST-TYPE:SECRET",
           "#EXT-X-BYTERANGE:SECRET",
           "#EXT-X-TARGETDURATION:SECRET",
           "#EXTINF:SECRET,SECRET",
           long_value,
           "https://" + long_value + ".example/",
           "#EXT-X-KEY:METHOD=" + long_value,
           "#EXT-X-" + long_value}) {
    SCOPED_TRACE(line.substr(0, 80));
    const std::string text = base::JoinString(Describe(line), "\n");
    EXPECT_FALSE(base::ToLowerASCII(text).contains("secret")) << text;
    EXPECT_FALSE(base::ToLowerASCII(text).contains("sss"));
    EXPECT_LT(text.size(), 200u);
  }
}

TEST(ProtectedMediaRecordTest, SaysWhenAPlaylistCannotBeDecoded) {
  EXPECT_THAT(DescribeProtectedMediaPlaylist(
                  GURL("data:application/vnd.apple.mpegurl;base64,%%%SECRET")),
              ElementsAre("playlist undecodable"));
  EXPECT_THAT(DescribeProtectedMediaPlaylist(GURL("https://a.example/SECRET")),
              ElementsAre("playlist undecodable"));
}

TEST(ProtectedMediaRecordTest, ListsAFewHosts) {
  std::string playlist;
  for (int i = 0; i < 40; ++i) {
    base::StrAppend(&playlist, {"https://h", std::string(i + 1, 'x'),
                                ".example/\n"});
  }
  EXPECT_EQ(Describe(playlist).size(), 1u + 8u + 1u);
  EXPECT_EQ(Describe(playlist).back(), "playlist-host count=32 more");
}

class ProtectedMediaRecordFileTest : public testing::Test {
 protected:
  void SetUp() override { ASSERT_TRUE(folder_.CreateUniqueTempDir()); }

  std::string Read(const base::FilePath& file) {
    environment_.RunUntilIdle();
    std::string text;
    base::ReadFileToString(file, &text);
    return text;
  }

  base::test::TaskEnvironment environment_{
      base::test::TaskEnvironment::TimeSource::MOCK_TIME};
  base::ScopedTempDir folder_;
};

TEST_F(ProtectedMediaRecordFileTest, AddsOneLineForEachEvent) {
  const base::FilePath file = folder_.GetPath().Append("record.txt");
  ProtectedMediaRecord::Start(file, "1.2.3");
  environment_.FastForwardBy(base::Milliseconds(1500));
  ProtectedMediaRecord::Get()->Add("segment", {{"whole", true}, {"net", -20}});
  ProtectedMediaRecord::Stop();
  EXPECT_EQ(ProtectedMediaRecord::Get(), nullptr);
  EXPECT_EQ(Read(file), "0 started engine=1.2.3\n1500 segment whole=1 net=-20\n");

  ProtectedMediaRecord::Start(file, "1.2.3");
  ProtectedMediaRecord::Stop();
  EXPECT_TRUE(Read(file).ends_with("net=-20\n0 started engine=1.2.3\n"));
}

TEST_F(ProtectedMediaRecordFileTest, StopsAtTwoThousandLines) {
  const base::FilePath file = folder_.GetPath().Append("record.txt");
  ProtectedMediaRecord record(file);
  for (int i = 0; i < 2100; ++i) {
    record.Add("x");
  }
  EXPECT_EQ(std::ranges::count(Read(file), '\n'), 2000);
}

TEST_F(ProtectedMediaRecordFileTest, GoesOnWithoutAFile) {
  const base::FilePath nowhere = folder_.GetPath().Append("no/record.txt");
  ProtectedMediaRecord record(nowhere);
  record.Add("document");
  record.AddPlaylist(GURL("data:,%"));
  record.AddEnd("replaced");
  EXPECT_FALSE(record.failed());
  record.AddEnd("segment");
  EXPECT_TRUE(record.failed());
  environment_.RunUntilIdle();
  EXPECT_FALSE(base::PathExists(nowhere));
}

}  // namespace
}  // namespace ararat
