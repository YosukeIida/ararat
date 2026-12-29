#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_WEBKIT_TEST_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_WEBKIT_TEST_H_

#import <WebKit/WebKit.h>

#include <map>
#include <memory>
#include <set>
#include <string>
#include <string_view>
#include <vector>

#include "base/functional/function_ref.h"
#include "base/synchronization/lock.h"
#include "base/test/scoped_feature_list.h"
#include "base/time/time.h"
#include "chrome/browser/headless/headless_mode_init.h"
#include "chrome/test/base/in_process_browser_test.h"
#include "content/public/test/browser_test_utils.h"
#include "net/test/embedded_test_server/embedded_test_server.h"

namespace ararat::protected_media_test {

inline constexpr char kPlayer[] = "https://open.spotify.com/player";
inline constexpr char kMedia[] = "https://media.example/media.mp4";
inline constexpr char kKey[] =
    "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://ararat-key\","
    "KEYFORMAT=\"com.apple.streamingkeydelivery\",KEYFORMATVERSIONS=\"1\"\n";
inline constexpr double kSegmentSeconds = 172 * 1024 / 44100.0;
inline constexpr int kMediaSegments = 1024;

std::string RangeOf(int segment);
std::string Playlist(int segments,
                     std::string_view media = kMedia,
                     std::string_view tags = "",
                     std::string_view map = "");

struct Asked {
  std::string host;
  std::string path;
  std::map<std::string, std::string> headers;

  std::string header(const std::string& name) const {
    auto it = headers.find(name);
    return it == headers.end() ? std::string() : it->second;
  }
};

struct Wire {
  std::set<std::string, std::less<>> reported;
  bool hold_states = false;
  bool holds_the_key = false;
  std::string load_instead;
  base::TimeTicks last_state;
  base::TimeDelta longest_silence;
  bool moving = false;
  int stops = 0;
};

class ProtectedMediaWebKitTest : public InProcessBrowserTest {
 public:
  ProtectedMediaWebKitTest();
  void SetUp() override;
  void SetUpCommandLine(base::CommandLine* command_line) override;
  void SetUpOnMainThread() override;
  void TearDownOnMainThread() override;

 protected:
  virtual void RouteHosts(base::CommandLine* command_line);
  content::WebContents* tab();
  void Open(std::string_view url);
  content::EvalJsResult Run(std::string_view script);
  void Start(const std::string& playlist, std::string_view options = "{}");
  double Time();
  std::string Seen();
  bool Wait(double seconds, base::FunctionRef<bool()> condition);
  void Pass(double seconds);
  bool WaitForTime(double time, double seconds = 15);
  bool WaitForError();
  static WKWebView* View();
  static std::vector<int> WebKitProcesses(
      std::string_view prefix = "com.apple.WebKit.WebContent.");
  void KillWebKit();
  static int PagePriority();
  static double InPage(std::string_view script);
  static std::string AskPage(std::string_view script);
  static double PageTime();
  bool PageRests();
  double Difference();
  bool HasNothingPending();
  std::vector<Asked> For(std::string_view url);
  size_t AskedOutsideThePlayer();

  net::EmbeddedTestServer server_{net::EmbeddedTestServer::TYPE_HTTPS};
  Wire wire_;
  bool record_requests_ = true;

  virtual std::unique_ptr<net::test_server::HttpResponse> Respond(
      const net::test_server::HttpRequest& request);

 private:
  void Record(const net::test_server::HttpRequest& request);

  base::test::ScopedFeatureList features_;
  std::unique_ptr<headless::HeadlessModeHandle> headless_;
  base::Lock lock_;
  std::vector<Asked> asked_ GUARDED_BY(lock_);
};

class ProtectedMediaBlobTest : public ProtectedMediaWebKitTest {
 protected:
  void StartBlob(const std::string& playlist, std::string_view attach);
  void StartPlainBlob(int segments, std::string_view attach);
  void PlayBlob(std::string_view blob, std::string_view attach);
  static constexpr char kSource[] = R"(
    const source = document.createElement('source');
    Object.assign(source, {type, src: url});
    element.append(source);
  )";
};

}

#endif
