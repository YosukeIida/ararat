#include "ararat/core/ararat_protected_media_playlist.h"

#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "ararat/core/ararat_protected_media_sites.h"
#include "base/base64.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "testing/gtest/include/gtest/gtest.h"

namespace ararat {
namespace {

constexpr char kKey[] =
    "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://a,b=1\","
    "KEYFORMAT=\"com.apple.streamingkeydelivery\",KEYFORMATVERSIONS=\"1\"\n";

class ProtectedMediaPlaylistTest : public testing::Test {
 public:
  ProtectedMediaPlaylistTest() {
    GetProtectedMediaSources().hosts = {"a.example", "b.example"};
  }
  ~ProtectedMediaPlaylistTest() override {
    GetProtectedMediaSources() = {};
  }

  static std::optional<ProtectedMediaPlaylist> Rebuild(std::string_view text) {
    return RebuildProtectedMediaPlaylist(
        GURL(base::StrCat({"data:application/vnd.apple.mpegurl;base64,",
                           base::Base64Encode(text)})),
        7);
  }

  static std::string Body(std::string_view body) {
    return base::StrCat({"#EXTM3U\n", body, "#EXT-X-ENDLIST\n"});
  }

  static std::string Listed(const ProtectedMediaPlaylist& playlist) {
    std::string out;
    for (const ProtectedMediaSegment& segment : playlist.segments) {
      base::StrAppend(&out,
                      {segment.url.spec(), " ",
                       segment.range ? segment.range->GetHeaderValue() : "all",
                       "\n"});
    }
    return out;
  }
};

TEST_F(ProtectedMediaPlaylistTest, KeepsTheTagsAndHidesTheSources) {
  const auto playlist = Rebuild(base::StrCat(
      {"#EXTM3U\r\n#EXT-X-VERSION:6\r\n#EXT-X-TARGETDURATION:10\n"
       "#EXT-X-MEDIA-SEQUENCE:3\n#EXT-X-PLAYLIST-TYPE:VOD\n"
       "#EXT-X-INDEPENDENT-SEGMENTS\n# a comment\n\n#EXT-X-KEY:METHOD=NONE\n"
       "#EXT-X-MAP:URI=\"https://a.example/i\",BYTERANGE=\"700@20\"\n"
       "#EXTINF:9.97523809523809,a title\n#EXT-X-BYTERANGE:100@720\nhttps://a.example/m\n",
       kKey,
       "#EXT-X-BYTERANGE:50\n#EXTINF:4,\nhttps://a.example/m\n"
       "#EXT-X-MAP:URI=\"https://b.example/i\",BYTERANGE=\"5\"\n"
       "#EXTINF:4,\nhttps://b.example/whole?x=1\n"
       "#EXT-X-MAP:URI=\"https://b.example/i2\"\n"
       "#EXTINF:4,\n#EXT-X-BYTERANGE:1@0\nhttps://a.example/m\n"
       "#EXT-X-ENDLIST"}));
  ASSERT_TRUE(playlist);
  EXPECT_EQ(playlist->text,
            base::StrCat({"#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-TARGETDURATION:10\n"
                          "#EXT-X-MEDIA-SEQUENCE:3\n#EXT-X-PLAYLIST-TYPE:VOD\n"
                          "#EXT-X-INDEPENDENT-SEGMENTS\n#EXT-X-KEY:METHOD=NONE\n"
                          "#EXT-X-MAP:URI=\"ararat-media://7/0\"\n"
                          "#EXTINF:9.97523809523809,\nararat-media://7/1\n",
                          kKey,
                          "#EXTINF:4,\nararat-media://7/2\n"
                          "#EXT-X-MAP:URI=\"ararat-media://7/3\"\n"
                          "#EXTINF:4,\nararat-media://7/4\n"
                          "#EXT-X-MAP:URI=\"ararat-media://7/5\"\n"
                          "#EXTINF:4,\nararat-media://7/6\n"
                          "#EXT-X-ENDLIST\n"}));
  EXPECT_EQ(Listed(*playlist),
            "https://a.example/i bytes=20-719\n"
            "https://a.example/m bytes=720-819\n"
            "https://a.example/m bytes=820-869\n"
            "https://b.example/i bytes=0-4\n"
            "https://b.example/whole?x=1 all\n"
            "https://b.example/i2 all\n"
            "https://a.example/m bytes=0-0\n");
}

TEST_F(ProtectedMediaPlaylistTest, RefusesWhatIsNotListed) {
  constexpr std::string_view kSegment = "#EXTINF:4,\nhttps://a.example/m\n";
  ASSERT_TRUE(Rebuild(Body(kSegment)));
  for (std::string_view tag :
       {"#EXT-X-GAP", "#EXT-X-DISCONTINUITY", "#EXT-X-PLAYLIST-TYPE:EVENT",
        "#EXT-X-VERSION:", "#EXT-X-VERSION:7 ", "#EXT-X-TARGETDURATION:4.5",
        "#EXT-X-DEFINE:NAME=\"a\",VALUE=\"b\"", "#EXT-X-I-FRAMES-ONLY",
        "#EXT-X-STREAM-INF:BANDWIDTH=1", "#EXT-X-MEDIA:TYPE=AUDIO",
        "#EXT-X-SESSION-KEY:METHOD=SAMPLE-AES,URI=\"skd://a\"",
        "#EXT-X-PART:DURATION=1,URI=\"https://a.example/p\"",
        "#EXT-X-PRELOAD-HINT:TYPE=PART,URI=\"https://a.example/p\"",
        "#EXT-X-KEY:METHOD=AES-128,URI=\"https://a.example/k\"",
        "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"https://a.example/k\"",
        "#EXT-X-KEY:METHOD=SAMPLE-AES", "#EXT-X-KEY:URI=\"skd://a\"",
        "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://a\",URI=\"skd://b\"",
        "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://a\",OTHER=1",
        "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://a\",KEYFORMAT=\"identity\"",
        "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://a\",",
        "#EXT-X-KEY:METHOD=NONE,URI=\"skd://a\"", "#EXT-X-MAP:URI=\"i\"",
        "#EXT-X-MAP:URI=\"https://c.example/i\"",
        "#EXT-X-MAP:URI=\"https://a.example/i\",BYTERANGE=\"0@1\"",
        "#EXT-X-MAP:URI=\"https://a.example/i\",OTHER=1", "#EXTM3U",
        "#EXTINF:4,", "#EXTINF:-1,", "#EXT-X-BYTERANGE:",
        "#EXT-X-BYTERANGE:10", "#EXT-X-BYTERANGE:0@0",
        "#EXT-X-BYTERANGE:4194305@0",
        "#EXT-X-BYTERANGE:4000000@999999999999999999999",
        "https://a.example/no-duration"}) {
    EXPECT_FALSE(Rebuild(Body(base::StrCat({tag, "\n", kSegment})))) << tag;
  }
  for (std::string_view url :
       {"https://c.example/m", "http://a.example/m", "https://a.example:8443/m",
        "https://user@a.example/m", "https://user:pass@a.example/m",
        "https://127.0.0.1/m", "https://[::1]/m", "https://a.example./m",
        "https://x.a.example/m", "m", "/m", "//a.example/m", "data:,m",
        "file:///m", "ararat-media://7/0", "{$url}"}) {
    EXPECT_FALSE(Rebuild(Body(base::StrCat({"#EXTINF:4,\n", url, "\n"}))))
        << url;
  }
  EXPECT_FALSE(Rebuild(""));
  EXPECT_FALSE(Rebuild("#EXTM3U\n"));
  EXPECT_FALSE(Rebuild("#EXTM3U\n#EXT-X-ENDLIST\n"));
  EXPECT_FALSE(Rebuild(base::StrCat({"#EXTM3U\n", kSegment})));
  EXPECT_FALSE(Rebuild(base::StrCat({kSegment, "#EXT-X-ENDLIST\n"})));
  EXPECT_FALSE(Rebuild(Body(kSegment) + std::string(kSegment)));
  EXPECT_FALSE(Rebuild(Body("#EXTINF:4,\n")));
}

TEST_F(ProtectedMediaPlaylistTest, AnOmittedStartNeedsTheSegmentBefore) {
  constexpr std::string_view kFirst =
      "#EXTINF:4,\n#EXT-X-BYTERANGE:10@5\nhttps://a.example/m\n";
  constexpr std::string_view kNext = "#EXTINF:4,\n#EXT-X-BYTERANGE:10\n";
  EXPECT_TRUE(
      Rebuild(Body(base::StrCat({kFirst, kNext, "https://a.example/m\n"}))));
  EXPECT_FALSE(
      Rebuild(Body(base::StrCat({kFirst, kNext, "https://a.example/n\n"}))));
  EXPECT_FALSE(Rebuild(Body(base::StrCat(
      {"#EXTINF:4,\nhttps://a.example/m\n", kNext, "https://a.example/m\n"}))));
}

TEST_F(ProtectedMediaPlaylistTest, HasALimitOfSegments) {
  std::string segments;
  for (int i = 0; i < 4096; ++i) {
    segments += "#EXTINF:1,\nhttps://a.example/m\n";
  }
  EXPECT_TRUE(Rebuild(Body(segments)));
  EXPECT_FALSE(Rebuild(Body(segments + "#EXTINF:1,\nhttps://a.example/m\n")));
}

TEST_F(ProtectedMediaPlaylistTest, TakesTheFormThatSpotifySends) {
  GetProtectedMediaSources() = {};
  constexpr std::string_view kUrl =
      "https://audio-ak.spotifycdn.com/audio/a?__token__=exp=1~hmac=2";
  constexpr std::string_view kSpotifyKey =
      "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://made-up\","
      "KEYFORMATVERSIONS=\"1\",KEYFORMAT=\"com.apple.streamingkeydelivery\"\n";
  for (int clear : {0, 1, 3}) {
    SCOPED_TRACE(clear);
    std::string sent = base::StrCat(
        {"#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-PLAYLIST-TYPE:VOD\n"
         "#EXT-X-TARGETDURATION:10\n#EXT-X-MEDIA-SEQUENCE:0\n"
         "#EXT-X-MAP:URI=\"",
         kUrl, "\",BYTERANGE=\"700@0\"\n"});
    std::string played =
        "#EXTM3U\n#EXT-X-VERSION:6\n#EXT-X-PLAYLIST-TYPE:VOD\n"
        "#EXT-X-TARGETDURATION:10\n#EXT-X-MEDIA-SEQUENCE:0\n"
        "#EXT-X-MAP:URI=\"ararat-media://7/0\"\n";
    std::string fetched = base::StrCat({kUrl, " bytes=0-699\n"});
    for (int i = 0; i < 36; ++i) {
      if (i == clear) {
        sent += kSpotifyKey;
        played += kSpotifyKey;
      }
      const int start = 700 + i * 163033;
      base::StrAppend(&sent, {"#EXTINF:9.98458,\n#EXT-X-BYTERANGE:163033@",
                              base::NumberToString(start), "\n", kUrl, "\n"});
      base::StrAppend(&played, {"#EXTINF:9.98458,\nararat-media://7/",
                                base::NumberToString(i + 1), "\n"});
      base::StrAppend(&fetched, {kUrl, " bytes=", base::NumberToString(start),
                                 "-", base::NumberToString(start + 163032),
                                 "\n"});
    }
    const auto playlist = Rebuild(sent + "#EXT-X-ENDLIST\n");
    ASSERT_TRUE(playlist);
    EXPECT_EQ(playlist->text, played + "#EXT-X-ENDLIST\n");
    EXPECT_EQ(Listed(*playlist), fetched);
  }
}

TEST_F(ProtectedMediaPlaylistTest, OnlyOneHostIsAllowed) {
  GetProtectedMediaSources() = {};
  EXPECT_TRUE(GetProtectedMediaSources().public_addresses_only);
  const auto allowed = [](std::string_view host) {
    return Rebuild(Body(base::StrCat({"#EXTINF:4,\nhttps://", host, "/m\n"})))
        .has_value();
  };
  EXPECT_TRUE(allowed("audio-ak.spotifycdn.com"));
  for (std::string_view host :
       {"spotifycdn.com", "x.audio-ak.spotifycdn.com",
        "audio-ak.spotifycdn.com.", "audio-ak.spotifycdn.com.a.example",
        "audio-ak-spotifycdn.com", "audio-akp.spotifycdn.com",
        "audio-fa.spotifycdn.com", "audio-ak-spotify-com.akamaized.net",
        "open.spotify.com"}) {
    EXPECT_FALSE(allowed(host)) << host;
  }
}

}  // namespace
}  // namespace ararat
