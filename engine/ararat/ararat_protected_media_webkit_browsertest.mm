#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#include <arpa/inet.h>
#include <signal.h>
#include <sys/socket.h>
#include <unistd.h>

#include <algorithm>
#include <atomic>
#include <map>
#include <memory>
#include <optional>
#include <set>
#include <string>
#include <string_view>
#include <tuple>
#include <utility>
#include <vector>

#include "ararat/core/ararat_hooks.h"
#include "ararat/core/ararat_protected_media_host.h"
#include "ararat/core/ararat_protected_media_page.h"
#include "ararat/core/ararat_protected_media_playlist.h"
#include "ararat/core/ararat_protected_media_record.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "ararat/core/ararat_protected_media_user_agent.h"
#include "base/base64.h"
#include "base/command_line.h"
#include "base/containers/extend.h"
#include "base/containers/to_vector.h"
#include "base/files/file_enumerator.h"
#include "base/files/file_util.h"
#include "base/files/scoped_temp_dir.h"
#include "base/functional/callback_helpers.h"
#include "base/json/json_reader.h"
#include "base/logging.h"
#include "base/memory/weak_ptr.h"
#include "base/no_destructor.h"
#include "base/numerics/byte_conversions.h"
#include "base/path_service.h"
#include "base/process/launch.h"
#include "base/process/process_handle.h"
#include "base/run_loop.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "base/strings/string_split.h"
#include "base/strings/string_util.h"
#include "base/strings/sys_string_conversions.h"
#include "base/strings/utf_string_conversions.h"
#include "base/synchronization/lock.h"
#include "base/task/single_thread_task_runner.h"
#include "base/task/thread_pool/thread_pool_instance.h"
#include "base/test/bind.h"
#include "base/test/scoped_feature_list.h"
#include "base/test/scoped_logging_settings.h"
#include "base/test/test_future.h"
#include "base/threading/thread_restrictions.h"
#include "base/time/time.h"
#include "base/timer/elapsed_timer.h"
#include "chrome/browser/extensions/chrome_test_extension_loader.h"
#include "chrome/browser/headless/headless_mode_init.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/lifetime/application_lifetime.h"
#include "chrome/browser/net/profile_network_context_service.h"
#include "chrome/browser/net/profile_network_context_service_factory.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/browser/profiles/profile_test_util.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/browser/ui/tabs/tab_strip_model.h"
#include "chrome/common/chrome_paths.h"
#include "chrome/test/base/in_process_browser_test.h"
#include "chrome/test/base/profile_destruction_waiter.h"
#include "chrome/test/base/ui_test_utils.h"
#include "components/prefs/pref_service.h"
#include "components/proxy_config/proxy_config_dictionary.h"
#include "components/proxy_config/proxy_config_pref_names.h"
#include "content/public/browser/media_session.h"
#include "content/public/browser/navigation_controller.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/web_contents.h"
#include "content/public/common/content_switches.h"
#include "content/public/test/browser_test.h"
#include "content/public/test/browser_test_utils.h"
#include "content/public/test/no_renderer_crashes_assertion.h"
#include "content/public/test/test_devtools_protocol_client.h"
#include "content/public/test/test_utils.h"
#include "extensions/common/extension.h"
#include "extensions/test/test_extension_dir.h"
#include "net/base/data_url.h"
#include "net/http/http_byte_range.h"
#include "net/http/http_util.h"
#include "net/socket/stream_socket.h"
#include "net/test/embedded_test_server/embedded_test_server.h"
#include "net/test/embedded_test_server/embedded_test_server_connection_listener.h"
#include "net/test/embedded_test_server/http_request.h"
#include "net/test/embedded_test_server/http_response.h"
#include "services/media_session/public/mojom/media_session.mojom.h"
#include "services/network/public/cpp/features.h"
#include "services/network/public/cpp/network_switches.h"
#include "third_party/re2/src/re2/re2.h"
#include "ui/gfx/switches.h"
#include "url/gurl.h"

namespace ararat {
namespace {

constexpr char kPlayer[] = "https://open.spotify.com/player";
constexpr char kMedia[] = "https://media.example/media.mp4";
constexpr char kMarker[] = "ARARAT-MARKER";
constexpr char kKey[] =
    "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://ararat-key\","
    "KEYFORMAT=\"com.apple.streamingkeydelivery\",KEYFORMATVERSIONS=\"1\"\n";
constexpr double kSegmentSeconds = 172 * 1024 / 44100.0;
constexpr int kInUse = 31;

constexpr char kInit[] =
    "AAAAHGZ0eXBpc281AAACAGlzbzVpc282bXA0MQAAAn9tb292AAAAbG12aGQAAAAAAAAAAA"
    "AAAAAAAKxEAAAAAAABAAABAAAAAAAAAAAAAAAAAQAAAAAAAAAAAAAAAAAAAAEAAAAAAAAA"
    "AAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAAACAAAB43RyYWsAAABcdG"
    "toZAAAAAMAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAAAAAAAAAQEAAAAAAQAAAAAAAAAA"
    "AAAAAAAAAAEAAAAAAAAAAAAAAAAAAEAAAAAAAAAAAAAAAAAAACRlZHRzAAAAHGVsc3QAAA"
    "AAAAAAAQAAAAAAAAAAAAEAAAAAAVttZGlhAAAAIG1kaGQAAAAAAAAAAAAAAAAAAKxEAAAA"
    "AFXEAAAAAAAtaGRscgAAAAAAAAAAc291bgAAAAAAAAAAAAAAAFNvdW5kSGFuZGxlcgAAAA"
    "EGbWluZgAAABBzbWhkAAAAAAAAAAAAAAAkZGluZgAAABxkcmVmAAAAAAAAAAEAAAAMdXJs"
    "IAAAAAEAAADKc3RibAAAAH5zdHNkAAAAAAAAAAEAAABubXA0YQAAAAAAAAABAAAAAAAAAA"
    "AAAgAQAAAAAKxEAAAAAAA2ZXNkcwAAAAADgICAJQABAASAgIAXQBUAAAAAAPoAAAD6AAWA"
    "gIAFEhBW5QAGgICAAQIAAAAUYnRydAAAAAAAAPoAAAD6AAAAABBzdHRzAAAAAAAAAAAAAA"
    "AQc3RzYwAAAAAAAAAAAAAAFHN0c3oAAAAAAAAAAAAAAAAAAAAQc3RjbwAAAAAAAAAAAAAA"
    "KG12ZXgAAAAgdHJleAAAAAAAAAABAAAAAQAAAAAAAAAAAAAAAA==";

constexpr char kPage[] = R"HTML(<!doctype html><title>player</title><script>
const start = (playlist, options = {}) => {
  const element = document.createElement('video');
  element.seen = [];
  for (const type of ['playing', 'pause', 'ended', 'error', 'webkitneedkey']) {
    element.addEventListener(type, () => element.seen.push(type));
  }
  element.addEventListener('webkitneedkey', (event) => {
    element.request = event.initData;
  });
  element.src = 'data:application/vnd.apple.mpegurl;base64,' + btoa(playlist);
  if (!options.paused) {
    element.outcome = element.play().then(() => 'played', (e) => e.name);
  }
  return element;
};
</script>)HTML";

std::string Box(std::string_view type, std::string_view body) {
  return base::StrCat(
      {base::as_string_view(base::U32ToBigEndian(body.size() + 8)), type,
       body});
}

std::string Big(uint32_t value) {
  return std::string(base::as_string_view(base::U32ToBigEndian(value)));
}

std::string Segment(int index) {
  constexpr int kFrames = 172;
  constexpr std::string_view kSilence("\x21\x10\x00\x00\x00\x1c", 6);
  const auto moof = [&](size_t offset) {
    return Box("moof",
               Box("mfhd", Big(0) + Big(index + 1)) +
                   Box("traf",
                       Box("tfhd", Big(0x020038) + Big(1) + Big(1024) + Big(6) +
                                       Big(0x02000000)) +
                           Box("tfdt", Big(0x01000000) + Big(0) +
                                           Big(index * kFrames * 1024)) +
                           Box("trun", Big(1) + Big(kFrames) + Big(offset))));
  };
  std::string frames;
  for (int i = 0; i < kFrames; ++i) {
    frames += kSilence;
  }
  return moof(moof(0).size() + 8) + Box("mdat", frames) + Box("free", kMarker);
}

const std::string& Init() {
  static const base::NoDestructor<std::string> init([] {
    std::string bytes;
    CHECK(base::Base64Decode(kInit, &bytes));
    return bytes;
  }());
  return *init;
}

const std::string& Media() {
  static const base::NoDestructor<std::string> media([] {
    std::string bytes = Init();
    for (int i = 0; i < 160; ++i) {
      bytes += Segment(i);
    }
    return bytes;
  }());
  return *media;
}

std::string RangeOf(int segment) {
  const size_t size = Segment(0).size();
  const size_t first = Init().size() + segment * size;
  return base::StrCat({"bytes=", base::NumberToString(first), "-",
                       base::NumberToString(first + size - 1)});
}

std::string Playlist(int segments,
                     std::string_view media = kMedia,
                     std::string_view tags = "",
                     std::string_view map = "") {
  const std::string size = base::NumberToString(Segment(0).size());
  std::string text = base::StrCat(
      {"#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:4\n"
       "#EXT-X-PLAYLIST-TYPE:VOD\n",
       tags, "#EXT-X-MAP:URI=\"",
       map.empty() ? base::StrCat({media, "\",BYTERANGE=\"",
                                   base::NumberToString(Init().size()), "@0"})
                   : std::string(map),
       "\"\n"});
  for (int i = 0; i < segments; ++i) {
    base::StrAppend(&text,
                    {"#EXTINF:", base::NumberToString(kSegmentSeconds),
                     ",\n#EXT-X-BYTERANGE:", size,
                     i == 0 ? "@" + base::NumberToString(Init().size()) : "",
                     "\n", media, "\n"});
  }
  return text + "#EXT-X-ENDLIST\n";
}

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
  std::vector<base::DictValue> reported;
  bool hold_states = false;
  bool holds_the_key = false;
  std::string load_instead;
  base::TimeTicks last_state;
  base::TimeDelta longest_silence;
};

class WatchedPage : public ProtectedMediaPage,
                    public ProtectedMediaPage::Client {
 public:
  WatchedPage(Wire& wire, content::BrowserContext* context, Client* client)
      : wire_(wire),
        client_(client),
        page_(CreateProtectedMediaPage(context, this)) {}

  void Post(const std::string& json) override {
    base::DictValue message = *base::JSONReader::ReadDict(json, 0);
    const std::string op = *message.FindString("op");
    if (op == "load" && !wire_->load_instead.empty()) {
      message.Set("url", wire_->load_instead);
    }
    if (!wire_->holds_the_key || !ActsAsFairPlay(op, message)) {
      page_->Post(base::WriteJson(message).value());
    }
  }
  void AnswerSegment(int task, std::optional<std::string> bytes) override {
    page_->AnswerSegment(task, std::move(bytes));
  }

  void OnPageReady() override { client_->OnPageReady(); }
  void OnPageMessage(std::string_view json) override {
    std::optional<base::DictValue> message =
        base::JSONReader::ReadDict(json, 0);
    if (*message->FindString("op") == "state") {
      const base::TimeTicks now = base::TimeTicks::Now();
      if (!wire_->last_state.is_null()) {
        wire_->longest_silence =
            std::max(wire_->longest_silence, now - wire_->last_state);
      }
      wire_->last_state = now;
      if (wire_->hold_states) {
        return;
      }
    }
    wire_->reported.push_back(std::move(*message));
    client_->OnPageMessage(json);
  }
  void OnPageGone() override { client_->OnPageGone(); }
  void OnSegmentRequested(int task, int generation, size_t segment) override {
    client_->OnSegmentRequested(task, generation, segment);
  }
  void OnSegmentCancelled(int task) override {
    client_->OnSegmentCancelled(task);
  }

 private:
  bool ActsAsFairPlay(const std::string& op, base::DictValue& message) {
    const auto tell = [&](base::DictValue answer) {
      answer.Set("generation", message.FindInt("generation").value());
      if (const std::string* session = message.FindString("session")) {
        answer.Set("session", *session);
      }
      base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
          FROM_HERE, base::BindOnce(&WatchedPage::OnPageMessage,
                                    weak_factory_.GetWeakPtr(),
                                    base::WriteJson(answer).value()));
    };
    if (op == "load") {
      std::string type, charset, playlist, uri;
      CHECK(net::DataURL::Parse(GURL(*message.FindString("url")), &type,
                                &charset, &playlist));
      CHECK(re2::RE2::PartialMatch(playlist, "URI=\"(skd://[^\"]+)\"", &uri));
      CHECK(re2::RE2::Replace(&playlist, "#EXT-X-KEY:.*\n", ""));
      message.Set("url",
                  base::StrCat({"data:application/vnd.apple.mpegurl;base64,",
                                base::Base64Encode(playlist)}));
      const std::u16string wide = base::ASCIIToUTF16(uri);
      std::vector<uint8_t> request =
          base::ToVector(base::U32ToLittleEndian(2 * wide.size()));
      base::Extend(request, base::as_byte_span(wide));
      tell(base::DictValue().Set("op", "needkey").Set(
          "data", base::Base64Encode(request)));
      return false;
    }
    if (op == "create" || op == "update") {
      tell(base::DictValue()
               .Set("op", "reply")
               .Set("seq", message.FindInt("seq").value())
               .Set("ok", true));
      tell(op == "create" ? base::DictValue().Set("op", "message").Set(
                                "data", base::Base64Encode(kMarker))
                          : base::DictValue().Set("op", "keys").Set("usable",
                                                                    true));
    }
    return op == "create" || op == "update" || op == "close" || op == "drop";
  }

  const raw_ref<Wire> wire_;
  const raw_ptr<Client> client_;
  std::unique_ptr<ProtectedMediaPage> page_;
  base::WeakPtrFactory<WatchedPage> weak_factory_{this};
};

class ProtectedMediaWebKitTest : public InProcessBrowserTest {
 public:
  ProtectedMediaWebKitTest() {
    features_.InitAndEnableFeature(kProtectedMedia);
    server_.SetCertHostnames({"open.spotify.com", "media.example",
                              "other.example", "audio-ak.spotifycdn.com"});
    server_.RegisterRequestMonitor(base::BindRepeating(
        &ProtectedMediaWebKitTest::Record, base::Unretained(this)));
    server_.RegisterRequestHandler(base::BindRepeating(&Respond));
    GetProtectedMediaSources() = {{"media.example"}, false};
  }

  void SetUp() override {
    ASSERT_TRUE(server_.InitializeAndListen());
    g_ararat_attach_web_contents_observers = &AttachProtectedMediaUserAgent;
    g_ararat_populate_frame_binders = &PopulateProtectedMediaBinders;
    SetProtectedMediaPageFactory(base::BindRepeating(
        [](Wire* wire, content::BrowserContext* context,
           ProtectedMediaPage::Client* client)
            -> std::unique_ptr<ProtectedMediaPage> {
          return std::make_unique<WatchedPage>(*wire, context, client);
        },
        &wire_));
    InProcessBrowserTest::SetUp();
  }

  void SetUpCommandLine(base::CommandLine* command_line) override {
    InProcessBrowserTest::SetUpCommandLine(command_line);
    RouteHosts(command_line);
    command_line->AppendSwitch(switches::kInProcessGPU);
    command_line->AppendSwitch(::switches::kHeadless);
    auto headless = headless::InitHeadlessMode();
    CHECK(headless.has_value());
    headless_ = std::move(headless.value());
    command_line->AppendSwitchASCII("autoplay-policy",
                                    "no-user-gesture-required");
  }

  void SetUpOnMainThread() override {
    InProcessBrowserTest::SetUpOnMainThread();
    server_.StartAcceptingConnections();
    Open(kPlayer);
  }

  void TearDownOnMainThread() override {
    EXPECT_TRUE(server_.ShutdownAndWaitUntilComplete());
    InProcessBrowserTest::TearDownOnMainThread();
  }

 protected:
  virtual void RouteHosts(base::CommandLine* command_line) {
    command_line->AppendSwitchASCII(
        network::switches::kHostResolverRules,
        base::StrCat({"MAP *:443 ", server_.host_port_pair().ToString(),
                      ",EXCLUDE 127.0.0.1"}));
  }

  content::WebContents* tab() {
    return browser()->GetTabStripModel()->GetActiveWebContents();
  }

  void Open(std::string_view url) {
    ASSERT_TRUE(ui_test_utils::NavigateToURL(browser(), GURL(url)));
  }

  content::EvalJsResult Run(std::string_view script) {
    return content::EvalJs(tab(),
                           base::StrCat({"(async () => {", script, "})()"}));
  }

  void Start(const std::string& playlist, std::string_view options = "{}") {
    ASSERT_TRUE(content::ExecJs(
        tab(), content::JsReplace(
                   base::StrCat({"window.element = start($1, ", options, ")"}),
                   playlist)));
  }

  double Time() { return Run("return element.currentTime").ExtractDouble(); }

  std::string Seen() {
    return Run("return element.seen.join()").ExtractString();
  }

  bool Wait(double seconds, base::FunctionRef<bool()> condition) {
    const base::ElapsedTimer timer;
    while (!condition()) {
      if (timer.Elapsed() >= base::Seconds(seconds)) {
        return false;
      }
      Pass(0.05);
    }
    return true;
  }

  void Pass(double seconds) {
    base::RunLoop loop;
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostDelayedTask(
        FROM_HERE, loop.QuitClosure(), base::Seconds(seconds));
    loop.Run();
  }

  bool WaitForTime(double time, double seconds = 15) {
    return Wait(seconds, [&] { return Time() >= time; });
  }

  bool WaitForError() {
    return Wait(20, [&] { return Seen().contains("error"); });
  }

  static WKWebView* View() {
    for (NSWindow* window in NSApp.windows) {
      for (NSView* view in window.contentView.subviews) {
        if ([view isKindOfClass:WKWebView.class]) {
          EXPECT_FALSE(window.visible);
          return static_cast<WKWebView*>(view);
        }
      }
    }
    return nil;
  }

  static std::vector<int> WebContentProcesses() {
    base::ScopedAllowBlockingForTesting allow;
    std::string text;
    CHECK(base::GetAppOutput(
        {"/bin/launchctl", "print",
         "pid/" + base::NumberToString(base::GetCurrentProcId())},
        &text));
    std::vector<int> found;
    for (const std::string& line : base::SplitString(
             text, "\n", base::TRIM_WHITESPACE, base::SPLIT_WANT_NONEMPTY)) {
      int pid = 0;
      const std::vector<std::string> words = base::SplitString(
          line, " \t", base::TRIM_WHITESPACE, base::SPLIT_WANT_NONEMPTY);
      if (words.size() == 3 &&
          words[2].starts_with("com.apple.WebKit.WebContent.") &&
          base::StringToInt(words[0], &pid) && pid > 0) {
        found.push_back(pid);
      }
    }
    return found;
  }

  static int PagePriority() {
    base::ScopedAllowBlockingForTesting allow;
    const std::vector<int> processes = WebContentProcesses();
    std::string text;
    int priority = 0;
    if (processes.size() == 1 &&
        base::GetAppOutput({"/bin/ps", "-o", "pri=", "-p",
                            base::NumberToString(processes[0])},
                           &text)) {
      base::StringToInt(base::TrimWhitespaceASCII(text, base::TRIM_ALL),
                        &priority);
    }
    return priority;
  }

  static double InPage(std::string_view script) {
    base::test::TestFuture<double> answer;
    [View() evaluateJavaScript:base::SysUTF8ToNSString(script)
             completionHandler:base::CallbackToBlock(base::BindOnce(
                                   [](base::OnceCallback<void(double)> done,
                                      id value, NSError* error) {
                                     std::move(done).Run([value doubleValue]);
                                   },
                                   answer.GetCallback()))];
    return answer.Get();
  }

  static std::string AskPage(std::string_view script) {
    base::test::TestFuture<std::string> answer;
    [View() callAsyncJavaScript:base::SysUTF8ToNSString(script)
                      arguments:nil
                        inFrame:nil
                 inContentWorld:WKContentWorld.pageWorld
              completionHandler:base::CallbackToBlock(base::BindOnce(
                                    [](base::OnceCallback<void(std::string)>
                                           done,
                                       id value, NSError* error) {
                                      std::move(done).Run(base::SysNSStringToUTF8(
                                          error ? error.description : value));
                                    },
                                    answer.GetCallback()))];
    return answer.Take();
  }

  static double PageTime() { return InPage("video.currentTime"); }

  bool PageRests() {
    return Wait(5, [] { return InPage("endWait || video ? 1 : 0") == 0; }) &&
           Wait(30, [] {
             const int priority = PagePriority();
             return priority > 0 && priority < kInUse;
           });
  }

  double Difference() {
    const double before = PageTime();
    const double element = Time();
    const double after = PageTime();
    return std::max({element - after, before - element, 0.0});
  }

  bool HasNothingPending() {
    return ProtectedMediaDocument::GetForCurrentDocument(
               tab()->GetPrimaryMainFrame())
        ->HasRoomFor(16 * 1024 * 1024);
  }

  std::vector<Asked> For(std::string_view url) {
    const GURL parsed(url);
    base::AutoLock lock(lock_);
    std::vector<Asked> found;
    std::ranges::copy_if(asked_, std::back_inserter(found),
                         [&](const Asked& asked) {
                           return asked.host == parsed.host() &&
                                  asked.path == parsed.path();
                         });
    return found;
  }

  size_t AskedOutsideThePlayer() {
    base::AutoLock lock(lock_);
    return std::ranges::count_if(asked_, [](const Asked& asked) {
      return asked.host != "open.spotify.com";
    });
  }

  net::EmbeddedTestServer server_{net::EmbeddedTestServer::TYPE_HTTPS};
  Wire wire_;

 private:
  void Record(const net::test_server::HttpRequest& request) {
    Asked asked;
    asked.path = std::string(request.GetURL().path());
    asked.headers.insert(request.headers.begin(), request.headers.end());
    asked.host = GURL("https://" + asked.header("Host")).GetHost();
    base::AutoLock lock(lock_);
    asked_.push_back(std::move(asked));
  }

  static std::unique_ptr<net::test_server::HttpResponse> Respond(
      const net::test_server::HttpRequest& request) {
    const std::string path(request.GetURL().path());
    if (path == "/never.mp4") {
      return std::make_unique<net::test_server::HungResponse>();
    }
    auto response =
        path == "/slow.mp4"
            ? std::make_unique<net::test_server::DelayedHttpResponse>(
                  base::Seconds(3))
            : std::make_unique<net::test_server::BasicHttpResponse>();
    if (path == "/refused") {
      response->set_code(net::HTTP_FORBIDDEN);
      return response;
    }
    if (path == "/to-player") {
      response->set_code(net::HTTP_FOUND);
      response->AddCustomHeader("Location", kPlayer);
      return response;
    }
    if (!path.ends_with(".mp4")) {
      response->set_content_type("text/html");
      response->AddCustomHeader("Set-Cookie",
                                "seen=1; SameSite=None; Secure; Path=/");
      response->set_content(kPage);
      return response;
    }
    response->set_content_type("audio/mp4");
    response->AddCustomHeader("Cache-Control", "public, max-age=3600");
    response->AddCustomHeader("ETag", "\"whole\"");
    if (path != "/no-cors.mp4") {
      response->AddCustomHeader("Access-Control-Allow-Origin",
                                "https://open.spotify.com");
    }
    if (path == "/redirect.mp4") {
      response->set_code(net::HTTP_FOUND);
      response->AddCustomHeader("Location",
                                "https://other.example/media.mp4");
      return response;
    }
    std::string content = path == "/init.mp4" ? Init()
                          : path == "/big.mp4"
                              ? Init() + Box("free", std::string(
                                             kMaxProtectedMediaSegment, ' '))
                              : Media();
    std::vector<net::HttpByteRange> ranges;
    auto range = request.headers.find("Range");
    if (path != "/ignores-range.mp4" && range != request.headers.end() &&
        net::HttpUtil::ParseRangeHeader(range->second, &ranges)) {
      const size_t first = ranges[0].first_byte_position();
      const size_t last =
          ranges[0].last_byte_position() - (path == "/short.mp4" ? 1 : 0);
      response->set_code(net::HTTP_PARTIAL_CONTENT);
      response->AddCustomHeader(
          "Content-Range",
          base::StrCat({"bytes ", base::NumberToString(first), "-",
                        base::NumberToString(last), "/",
                        base::NumberToString(content.size())}));
      content = content.substr(first, last - first + 1);
    }
    response->set_content(std::move(content));
    return response;
  }

  base::test::ScopedFeatureList features_;
  std::unique_ptr<headless::HeadlessModeHandle> headless_;
  base::Lock lock_;
  std::vector<Asked> asked_ GUARDED_BY(lock_);
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, PlaysPausesSeeksAndEnds) {
  Start(Playlist(3));
  ASSERT_TRUE(WaitForTime(1.5));
  EXPECT_LE(Difference(), 1);
  EXPECT_TRUE(tab()->IsCurrentlyAudible());
  const auto session =
      content::MediaSession::Get(tab())->GetMediaSessionInfoSync();
  EXPECT_TRUE(session->is_controllable);
  EXPECT_EQ(session->state,
            media_session::mojom::MediaSessionInfo::SessionState::kActive);
  EXPECT_EQ(session->playback_state,
            media_session::mojom::MediaPlaybackState::kPlaying);
  EXPECT_NEAR(Run("return element.duration").ExtractDouble(),
              3 * kSegmentSeconds, 0.1);

  EXPECT_TRUE(content::ExecJs(tab(), "element.pause()"));
  ASSERT_TRUE(Wait(5, [] { return InPage("video.paused") == 1; }));
  const double paused = PageTime();
  Pass(1);
  EXPECT_EQ(PageTime(), paused);
  EXPECT_NEAR(Time(), paused, 0.5);

  EXPECT_EQ(Run(R"(
    const done = new Promise((resolve) => element.onseeked = resolve);
    element.currentTime = 9;
    await done;
    return element.paused;
  )"), true);
  EXPECT_NEAR(PageTime(), 9, 0.5);
  EXPECT_NEAR(Time(), 9, 0.5);

  EXPECT_TRUE(content::ExecJs(tab(), "element.play()"));
  ASSERT_TRUE(Wait(10, [&] { return Seen().contains("ended"); }));
  EXPECT_NEAR(Time(), 3 * kSegmentSeconds, 0.5);

  Start(Playlist(2));
  ASSERT_TRUE(WaitForTime(1));
  EXPECT_LE(PageTime(), 5);
}

class ProtectedMediaBlobTest : public ProtectedMediaWebKitTest {
 protected:
  void StartBlob(const std::string& playlist, std::string_view attach) {
    ASSERT_TRUE(content::ExecJs(
        tab(),
        content::JsReplace(
            base::StrCat({R"(
              window.element = document.createElement('audio');
              element.seen = [];
              for (const type of ['ended', 'error', 'webkitneedkey']) {
                element.addEventListener(
                    type, () => element.seen.push(type), true);
              }
              const type = 'application/vnd.apple.mpegurl';
              const url = URL.createObjectURL(new Blob([$1], {type}));
            )", attach, R"(
              void element.play().catch(() => {});
            )"}),
            playlist)));
  }

  static constexpr char kSource[] = R"(
    const source = document.createElement('source');
    Object.assign(source, {type, src: url});
    element.append(source);
  )";
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaBlobTest, PlaysPausesAndEnds) {
  StartBlob(Playlist(3), kSource);
  ASSERT_TRUE(WaitForTime(1.5)) << Seen();
  EXPECT_LE(Difference(), 1);
  EXPECT_TRUE(tab()->IsCurrentlyAudible());
  EXPECT_TRUE(content::ExecJs(tab(), "element.pause()"));
  ASSERT_TRUE(Wait(5, [] { return InPage("video.paused") == 1; }));
  const double paused = PageTime();
  Pass(1);
  EXPECT_EQ(PageTime(), paused);
  EXPECT_TRUE(content::ExecJs(tab(), "element.currentTime = 9; element.play()"));
  ASSERT_TRUE(Wait(15, [&] { return Seen().contains("ended"); })) << Seen();
  EXPECT_NEAR(Time(), 3 * kSegmentSeconds, 0.5);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaBlobTest, AsksForTheKey) {
  StartBlob(Playlist(3, kMedia, kKey), kSource);
  EXPECT_TRUE(Wait(10, [&] { return Seen().contains("webkitneedkey"); }))
      << Seen();
  EXPECT_FALSE(Seen().contains("error"));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaBlobTest, PlaysAfterTheUrlIsRevoked) {
  StartBlob(Playlist(3), R"(
    element.onloadedmetadata = () => URL.revokeObjectURL(url);
    element.src = url;
  )");
  EXPECT_TRUE(WaitForTime(1)) << Seen();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaBlobTest, OnlyTheLastTrackPlays) {
  StartBlob(Playlist(20), "element.src = url;");
  StartBlob(Playlist(3), "element.src = url;");
  ASSERT_TRUE(WaitForTime(1)) << Seen();
  EXPECT_NEAR(InPage("video.duration"), 3 * kSegmentSeconds, 0.5);
  EXPECT_LE(Difference(), 1);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaBlobTest, RefusesWhatADataUrlMayNotHold) {
  const std::string elsewhere =
      Playlist(3, "https://other.example/media.mp4");
  const std::string long_list =
      Playlist(3, kMedia, "#" + std::string(1024 * 1024, 'x') + "\n");
  for (const std::string& playlist : {elsewhere, long_list}) {
    StartBlob(playlist, "element.src = url;");
    EXPECT_TRUE(WaitForError());
    EXPECT_FALSE(View());
  }
  EXPECT_EQ(AskedOutsideThePlayer(), 0u);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaBlobTest, LeavesOtherBlobsToChromium) {
  EXPECT_EQ(Run(R"(
    const bytes = await (await fetch('https://media.example/media.mp4'))
                            .arrayBuffer();
    const plays = (element) => new Promise((resolve) => {
      element.ontimeupdate = () => element.currentTime > 0.5 && resolve('plays');
      element.onerror = () => resolve('error');
      element.play();
    });
    const file = new Audio(URL.createObjectURL(
        new Blob([bytes], {type: 'audio/mp4'})));
    const source = new MediaSource();
    const streamed = new Audio(URL.createObjectURL(source));
    await new Promise((resolve) => source.onsourceopen = resolve);
    source.addSourceBuffer('audio/mp4; codecs="mp4a.40.2"').appendBuffer(bytes);
    return [await plays(file), await plays(streamed)].join();
  )"), "plays,plays");
  EXPECT_FALSE(View());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, ChromiumFetchesWhatIsListed) {
  Open("https://media.example/cookie");
  Open(kPlayer);
  EXPECT_TRUE(content::ExecJs(tab(), R"(
    fetch('https://media.example/control.mp4',
          {mode: 'no-cors', credentials: 'include'}).then(() => {}))"));
  EXPECT_EQ(For("https://media.example/control.mp4")[0].header("Cookie"),
            "seen=1");

  Start(Playlist(3, kMedia, "", "https://media.example/init.mp4"));
  ASSERT_TRUE(WaitForTime(1));
  ASSERT_TRUE(Wait(5, [&] { return For(kMedia).size() >= 3; }));
  std::vector<Asked> asked = For(kMedia);
  std::set<std::string> ranges;
  for (const Asked& request : asked) {
    ranges.insert(request.header("Range"));
  }
  EXPECT_EQ(ranges, (std::set<std::string>{RangeOf(0), RangeOf(1), RangeOf(2)}));
  std::vector<Asked> init = For("https://media.example/init.mp4");
  ASSERT_FALSE(init.empty());
  EXPECT_EQ(init[0].header("Range"), "");
  asked.push_back(init[0]);
  for (const Asked& request : asked) {
    EXPECT_EQ(request.header("Origin"), "https://open.spotify.com");
    EXPECT_EQ(request.header("User-Agent"), kSafariUserAgent);
    EXPECT_EQ(request.header("Sec-Fetch-Mode"), "cors");
    EXPECT_EQ(request.header("Sec-Fetch-Dest"), "audio");
    EXPECT_EQ(request.header("Cookie"), "");
    EXPECT_EQ(request.header("Authorization"), "");
  }
}

class Connections
    : public net::test_server::EmbeddedTestServerConnectionListener {
 public:
  std::unique_ptr<net::StreamSocket> AcceptedSocket(
      std::unique_ptr<net::StreamSocket> socket) override {
    ++count_;
    return socket;
  }
  void ReadFromSocket(const net::StreamSocket& socket, int rv) override {}

  int count() const { return count_; }

 private:
  std::atomic<int> count_ = 0;
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, WebKitOpensNoConnection) {
  Connections connections;
  net::EmbeddedTestServer direct{net::EmbeddedTestServer::TYPE_HTTP};
  direct.SetConnectionListener(&connections);
  direct.RegisterRequestHandler(base::BindLambdaForTesting(
      [](const net::test_server::HttpRequest&)
          -> std::unique_ptr<net::test_server::HttpResponse> {
        auto response =
            std::make_unique<net::test_server::BasicHttpResponse>();
        response->set_content(Media());
        return response;
      }));
  ASSERT_TRUE(direct.Start());
  wire_.load_instead = base::StrCat(
      {"data:application/vnd.apple.mpegurl;base64,",
       base::Base64Encode(Playlist(2, direct.GetURL("/media.mp4").spec()))});
  Start(Playlist(2));
  ASSERT_TRUE(Wait(10, [] { return View() && InPage("video ? 1 : 0") == 1; }));
  Pass(3);
  EXPECT_TRUE(content::ExecJs(tab(), "element.pause()"));
  EXPECT_EQ(InPage(content::JsReplace(R"(
    for (const rel of ['icon', 'preconnect', 'dns-prefetch', 'prefetch',
                       'stylesheet']) {
      const link = document.createElement('link');
      link.rel = rel;
      link.href = $1;
      document.head.append(link);
    }
    navigator.mediaSession.metadata =
        new MediaMetadata({title: 'x', artwork: [{src: $1}]});
    fetch($1).catch(() => {});
    navigator.sendBeacon($1);
    new Image().src = $1;
    new Audio($1).load();
    new WebSocket($1.replace('http', 'ws'));
    7)", direct.GetURL("/image"))), 7);
  Pass(2);
  EXPECT_EQ(connections.count(), 0);

  WKWebViewConfiguration* open = [[WKWebViewConfiguration alloc] init];
  open.websiteDataStore = WKWebsiteDataStore.nonPersistentDataStore;
  WKWebView* control = [[WKWebView alloc] initWithFrame:NSZeroRect
                                          configuration:open];
  [control evaluateJavaScript:base::SysUTF8ToNSString(content::JsReplace(
                                  "new Image().src = $1",
                                  direct.GetURL("/image")))
            completionHandler:nil];
  EXPECT_TRUE(Wait(10, [&] { return connections.count() > 0; }));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, ThePageHearsOnlyItself) {
  const auto heard = [&](std::string_view op) {
    return std::ranges::any_of(wire_.reported, [op](const auto& message) {
      return *message.FindString("op") == op;
    });
  };
  Start(Playlist(6));
  ASSERT_TRUE(WaitForTime(1));
  EXPECT_EQ(InPage(R"(
    const frame = document.createElement('iframe');
    document.documentElement.append(frame);
    for (const [from, op] of [[frame.contentWindow, 'framed'],
                              [window, 'own']]) {
      from.webkit.messageHandlers.ararat.postMessage(
          JSON.stringify({op, generation: 0}));
    }
    const link = document.createElement('a');
    link.href = 'data:text/plain,x';
    link.download = 'x';
    link.click();
    location.href = 'about:blank';
    window.open('about:blank') ? 1 : 0)"), 0);
  EXPECT_TRUE(Wait(5, [&] { return heard("own"); }));
  Pass(1);
  EXPECT_FALSE(heard("framed"));
  EXPECT_EQ(base::SysNSStringToUTF8(View().URL.absoluteString),
            "https://player.ararat.invalid/");
  EXPECT_TRUE(WaitForTime(Time() + 1));
  EXPECT_EQ(Seen(), "playing");
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, RefusesWhatItCannotVouchFor) {
  const struct {
    std::string_view name;
    std::string playlist;
    bool asks_the_server;
  } kCases[] = {
      {"a host that is not allowed",
       Playlist(2, "https://other.example/media.mp4"), false},
      {"an unknown tag", Playlist(2, kMedia, "#EXT-X-ARARAT-MARKER\n"), false},
      {"another playlist",
       "#EXTM3U\n#EXT-X-STREAM-INF:BANDWIDTH=1\nhttps://media.example/a\n",
       false},
      {"a key from the network",
       Playlist(2, kMedia,
                "#EXT-X-KEY:METHOD=AES-128,URI=\"https://media.example/k\"\n"),
       false},
      {"a range with no start",
       base::StrCat({"#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\n"
                     "#EXT-X-BYTERANGE:10\n", kMedia,
                     "\n#EXT-X-ENDLIST\n"}),
       false},
      {"a range over the limit",
       base::StrCat({"#EXTM3U\n#EXT-X-TARGETDURATION:4\n#EXTINF:4,\n"
                     "#EXT-X-BYTERANGE:4194305@0\n",
                     kMedia, "\n#EXT-X-ENDLIST\n"}),
       false},
      {"a redirect", Playlist(2, "https://media.example/redirect.mp4"), true},
      {"no permission", Playlist(2, "https://media.example/no-cors.mp4"), true},
      {"an ignored range",
       Playlist(2, "https://media.example/ignores-range.mp4"), true},
      {"a short answer", Playlist(2, "https://media.example/short.mp4"), true},
      {"a file over the limit",
       Playlist(2, kMedia, "", "https://media.example/big.mp4"), true},
  };
  for (const auto& refused : kCases) {
    SCOPED_TRACE(refused.name);
    const size_t before = AskedOutsideThePlayer();
    Start(refused.playlist);
    ASSERT_TRUE(WaitForError());
    EXPECT_EQ(Run("return element.outcome"), "NotSupportedError");
    EXPECT_FALSE(
        Run("return element.error.message").ExtractString().contains(kMarker));
    EXPECT_EQ(AskedOutsideThePlayer() > before, refused.asks_the_server);
  }
  EXPECT_TRUE(For("https://other.example/media.mp4").empty());
  Start(Playlist(2));
  EXPECT_TRUE(WaitForTime(1));
}

class ProtectedMediaLocalAddressTest : public ProtectedMediaWebKitTest {
 protected:
  void RouteHosts(base::CommandLine* command_line) override {
    ProtectedMediaWebKitTest::RouteHosts(command_line);
    command_line->AppendSwitch(network::switches::kIpAddressSpaceOverrides);
  }
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaLocalAddressTest,
                       AsksNothingOfALocalAddress) {
  Start(Playlist(2));
  ASSERT_TRUE(WaitForTime(1));
  const size_t before = AskedOutsideThePlayer();
  ASSERT_GT(before, 0u);
  GetProtectedMediaSources().public_addresses_only = true;
  Start(Playlist(2));
  EXPECT_TRUE(WaitForError());
  EXPECT_EQ(AskedOutsideThePlayer(), before);
}

class Tunnel {
 public:
  explicit Tunnel(int target)
      : media_(std::make_shared<std::atomic<int>>(0)),
        listener_(socket(AF_INET, SOCK_STREAM, 0)) {
    sockaddr_in address = Loopback(0);
    socklen_t length = sizeof(address);
    PCHECK(bind(listener_, reinterpret_cast<sockaddr*>(&address), length) == 0);
    PCHECK(listen(listener_, 64) == 0);
    PCHECK(getsockname(listener_, reinterpret_cast<sockaddr*>(&address),
                       &length) == 0);
    port_ = ntohs(address.sin_port);
    const int listener = listener_;
    const auto media = media_;
    dispatch_async(dispatch_get_global_queue(0, 0), ^{
      for (int client; (client = accept(listener, nullptr, nullptr)) >= 0;) {
        dispatch_async(dispatch_get_global_queue(0, 0), ^{
          Serve(client, target, *media);
        });
      }
    });
  }
  ~Tunnel() { close(listener_); }

  int port() const { return port_; }
  std::string address() const {
    return "127.0.0.1:" + base::NumberToString(port_);
  }
  int media() const { return *media_; }

 private:
  static sockaddr_in Loopback(int port) {
    sockaddr_in address = {};
    address.sin_family = AF_INET;
    address.sin_port = htons(port);
    address.sin_addr.s_addr = htonl(INADDR_LOOPBACK);
    return address;
  }

  static void Pump(int from, int to) {
    std::vector<char> bytes(16384);
    for (ssize_t n; (n = read(from, bytes.data(), bytes.size())) > 0;) {
      if (write(to, bytes.data(), n) != n) {
        break;
      }
    }
    shutdown(to, SHUT_WR);
  }

  static void Serve(int client, int target, std::atomic<int>& media) {
    std::string request;
    for (char c; !request.ends_with("\r\n\r\n") && read(client, &c, 1) == 1;) {
      request += c;
    }
    media += request.starts_with("CONNECT media.example:443 ");
    const int server = socket(AF_INET, SOCK_STREAM, 0);
    const sockaddr_in address = Loopback(target);
    constexpr int kOn = 1;
    constexpr std::string_view kOpen = "HTTP/1.1 200 OK\r\n\r\n";
    setsockopt(client, SOL_SOCKET, SO_NOSIGPIPE, &kOn, sizeof(kOn));
    setsockopt(server, SOL_SOCKET, SO_NOSIGPIPE, &kOn, sizeof(kOn));
    if (request.starts_with("CONNECT ") &&
        connect(server, reinterpret_cast<const sockaddr*>(&address),
                sizeof(address)) == 0 &&
        write(client, kOpen.data(), kOpen.size()) > 0) {
      dispatch_group_t both = dispatch_group_create();
      dispatch_group_async(both, dispatch_get_global_queue(0, 0), ^{
        Pump(server, client);
      });
      Pump(client, server);
      dispatch_group_wait(both, DISPATCH_TIME_FOREVER);
    }
    close(client);
    close(server);
  }

  const std::shared_ptr<std::atomic<int>> media_;
  const int listener_;
  int port_ = 0;
};

class ProtectedMediaProxyTest : public ProtectedMediaWebKitTest {
 protected:
  void RouteHosts(base::CommandLine* command_line) override {
    tunnel_ = std::make_unique<Tunnel>(server_.port());
    command_line->AppendSwitchASCII("proxy-server", tunnel_->address());
  }

  void ExpectNothingThroughTheProxy() {
    const size_t before = AskedOutsideThePlayer();
    const int connected = tunnel_->media();
    GetProtectedMediaSources().public_addresses_only = true;
    Start(Playlist(2));
    EXPECT_TRUE(WaitForError());
    EXPECT_GT(tunnel_->media(), connected);
    EXPECT_EQ(AskedOutsideThePlayer(), before);
  }

  std::unique_ptr<Tunnel> tunnel_;
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaProxyTest, AsksNothingThroughAProxy) {
  Start(Playlist(2));
  ASSERT_TRUE(WaitForTime(1));
  ASSERT_GT(AskedOutsideThePlayer(), 0u);
  ExpectNothingThroughTheProxy();
}

class ProtectedMediaProxyScriptTest : public ProtectedMediaProxyTest {
 protected:
  void RouteHosts(base::CommandLine* command_line) override {
    tunnel_ = std::make_unique<Tunnel>(server_.port());
    command_line->AppendSwitchASCII(
        "proxy-pac-url",
        base::StrCat({"data:application/x-ns-proxy-autoconfig;base64,",
                      base::Base64Encode(base::StrCat(
                          {"function FindProxyForURL(url, host) { return "
                           "'PROXY ",
                           tunnel_->address(), "'; }"}))}));
  }
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaProxyScriptTest, AsksNothingThroughAProxy) {
  ExpectNothingThroughTheProxy();
}

class ProtectedMediaLateProxyTest : public ProtectedMediaProxyTest {
 protected:
  void RouteHosts(base::CommandLine* command_line) override {
    ProtectedMediaWebKitTest::RouteHosts(command_line);
    tunnel_ = std::make_unique<Tunnel>(server_.port());
  }

  void UseTheProxy() {
    ProfileNetworkContextServiceFactory::GetForContext(
        tab()->GetBrowserContext())
        ->FlushProxyConfigMonitorForTesting();
    Open(kPlayer);
  }
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaLateProxyTest,
                       AsksNothingThroughTheProfilesProxy) {
  GetProfile()->GetPrefs()->SetDict(
      proxy_config::prefs::kProxy,
      ProxyConfigDictionary::CreateFixedServers(tunnel_->address(), ""));
  UseTheProxy();
  ExpectNothingThroughTheProxy();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaLateProxyTest,
                       AsksNothingThroughAnExtensionsProxy) {
  extensions::TestExtensionDir folder;
  folder.WriteManifest(R"({
    "name": "proxy", "version": "1", "manifest_version": 3,
    "permissions": ["proxy"], "background": {"service_worker": "set.js"}
  })");
  folder.WriteFile("set.js", content::JsReplace(R"(
    chrome.proxy.settings.set({value: {mode: 'fixed_servers', rules: {
      singleProxy: {host: '127.0.0.1', port: $1}}}});)", tunnel_->port()));
  ASSERT_TRUE(extensions::ChromeTestExtensionLoader(GetProfile())
                  .LoadExtension(folder.UnpackedPath()));
  ASSERT_TRUE(Wait(10, [&] {
    return GetProfile()
        ->GetPrefs()
        ->FindPreference(proxy_config::prefs::kProxy)
        ->IsExtensionControlled();
  }));
  UseTheProxy();
  ExpectNothingThroughTheProxy();
}

class ProtectedMediaUncheckedAddressTest : public ProtectedMediaProxyTest {
 public:
  ProtectedMediaUncheckedAddressTest() {
    unchecked_.InitAndDisableFeature(
        network::features::kLocalNetworkAccessChecks);
  }

 private:
  base::test::ScopedFeatureList unchecked_;
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaUncheckedAddressTest, AsksNothingAtAll) {
  Start(Playlist(2));
  ASSERT_TRUE(WaitForTime(1));
  const size_t before = AskedOutsideThePlayer();
  const int connected = tunnel_->media();
  ASSERT_GT(before, 0u);
  GetProtectedMediaSources().public_addresses_only = true;
  Start(Playlist(2));
  EXPECT_TRUE(WaitForError());
  EXPECT_EQ(AskedOutsideThePlayer(), before);
  EXPECT_EQ(tunnel_->media(), connected);
}

class ProtectedMediaExtensionTest : public ProtectedMediaWebKitTest {
 protected:
  void LoadRule(std::string_view action) {
    folder_.WriteManifest(R"({
      "name": "rule", "version": "1", "manifest_version": 3,
      "permissions": ["declarativeNetRequest"],
      "host_permissions": ["<all_urls>"],
      "declarative_net_request": {"rule_resources": [
        {"id": "rules", "enabled": true, "path": "rules.json"}]}
    })");
    folder_.WriteFile("rules.json", base::StrCat({R"([{"id": 1, "action": )",
                                                  action, R"(, "condition": {
      "urlFilter": "||media.example^", "resourceTypes": ["media"]}}])"}));
    ASSERT_TRUE(extensions::ChromeTestExtensionLoader(GetProfile())
                    .LoadExtension(folder_.UnpackedPath()));
    Open(kPlayer);
  }

 private:
  extensions::TestExtensionDir folder_;
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaExtensionTest, CanBlockTheAudio) {
  Start(Playlist(2));
  ASSERT_TRUE(WaitForTime(1));
  const size_t before = AskedOutsideThePlayer();
  LoadRule(R"({"type": "block"})");
  Start(Playlist(2));
  EXPECT_TRUE(WaitForError());
  EXPECT_EQ(AskedOutsideThePlayer(), before);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaExtensionTest, CannotSendTheAudioElsewhere) {
  LoadRule(R"({"type": "redirect",
               "redirect": {"url": "https://other.example/media.mp4"}})");
  Start(Playlist(2));
  EXPECT_TRUE(WaitForError());
  EXPECT_EQ(AskedOutsideThePlayer(), 0u);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, FollowsWebKitWhenItStopsItself) {
  Start(Playlist(6));
  ASSERT_TRUE(WaitForTime(1));
  InPage("video.pause(); 0");
  ASSERT_TRUE(Wait(5, [&] { return Run("return element.paused") == true; }));
  EXPECT_EQ(Seen(), "playing,pause");
  Pass(1);
  const double stopped = PageTime();
  EXPECT_NEAR(Time(), stopped, 0.5);
  InPage("video.play(); 0");
  EXPECT_TRUE(WaitForTime(stopped + 1));
  EXPECT_EQ(Run("return element.paused"), false);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, GoesOnWhileTheTabIsHidden) {
  Start(Playlist(6));
  ASSERT_TRUE(WaitForTime(1));
  tab()->WasHidden();
  ASSERT_EQ(Run("return document.visibilityState"), "hidden");
  Pass(12);
  EXPECT_GE(PageTime(), 12.5);
  EXPECT_LE(Difference(), 1);
  EXPECT_EQ(Seen(), "playing");
  EXPECT_TRUE(tab()->IsCurrentlyAudible());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, SeeksMinutesAhead) {
  Start(Playlist(60));
  ASSERT_TRUE(WaitForTime(1));
  const size_t before = For(kMedia).size();
  const base::ElapsedTimer timer;
  EXPECT_TRUE(content::ExecJs(tab(), R"(
    window.sought = new Promise((resolve) => element.onseeked = resolve);
    element.currentTime = 230;)"));
  EXPECT_TRUE(content::ExecJs(tab(), "sought"));
  EXPECT_NEAR(PageTime(), 230, 0.5);
  EXPECT_NEAR(Time(), 230, 0.5);
  GTEST_LOG_(INFO) << "Seek: " << For(kMedia).size() - before
                   << " segments, " << timer.Elapsed();
  EXPECT_TRUE(WaitForTime(232));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest,
                       AWaitThatEndsLeavesNoListener) {
  Start(Playlist(2));
  ASSERT_TRUE(WaitForTime(1));
  InPage(R"((() => {
    window.added = window.removed = 0;
    const {addEventListener: add, removeEventListener: remove} =
        EventTarget.prototype;
    EventTarget.prototype.addEventListener = function(type, ...rest) {
      window.added += type === 'emptied';
      return add.call(this, type, ...rest);
    };
    EventTarget.prototype.removeEventListener = function(type, ...rest) {
      window.removed += type === 'emptied';
      return remove.call(this, type, ...rest);
    };
    return 0;
  })())");
  Start(Playlist(2, "https://media.example/slow.mp4"));
  ASSERT_TRUE(Wait(5, [] { return InPage("endWait ? 1 : 0") == 1; }));
  EXPECT_EQ(InPage("removed"), 0);
  ASSERT_TRUE(Wait(15, [] { return InPage("endWait ? 1 : 0") == 0; }));
  EXPECT_EQ(InPage("added"), 1);
  EXPECT_EQ(InPage("removed"), 1);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, WaitsForSlowSegments) {
  Start(Playlist(5, "https://media.example/slow.mp4"));
  ASSERT_TRUE(WaitForTime(10, 40));
  EXPECT_LE(Difference(), 1);
  EXPECT_EQ(Seen(), "playing");
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest,
                       LoadsAtThePriorityOfAPageInUse) {
  Start(Playlist(2, "https://media.example/slow.mp4"), "{paused: true}");
  ASSERT_TRUE(Wait(10, [] { return View() && InPage("video ? 1 : 0") == 1; }));
  int lowest = kInUse;
  for (int i = 0; i < 5; ++i) {
    Pass(0.4);
    lowest = std::min(lowest, PagePriority());
  }
  EXPECT_LT(InPage("video.readyState"), 3);
  EXPECT_EQ(lowest, kInUse);
  ASSERT_TRUE(Wait(10, [] { return InPage("video.readyState") >= 3; }));
  Pass(2);
  EXPECT_LT(PagePriority(), kInUse);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, SurvivesCancelledSegments) {
  constexpr char kSlow[] = "https://media.example/slow.mp4";
  for (int i = 0; i < 20; ++i) {
    SCOPED_TRACE(i);
    Start(Playlist(40, i % 2 ? kSlow : kMedia));
    if (i % 2 == 0) {
      ASSERT_TRUE(Wait(10, [&] {
        return Run("return element.readyState").ExtractInt() >= 1;
      }));
      EXPECT_TRUE(content::ExecJs(
          tab(), content::JsReplace("element.currentTime = $1", 30 + i * 4)));
    }
    Pass(0.15);
  }
  EXPECT_TRUE(content::ExecJs(tab(), "window.before = element"));
  Start(Playlist(4));
  ASSERT_TRUE(WaitForTime(2));
  EXPECT_LE(Difference(), 1);
  EXPECT_TRUE(Wait(20, [&] { return HasNothingPending(); }));
  EXPECT_EQ(Seen(), "playing");
  EXPECT_TRUE(
      Run("return before.seen.includes('error')").ExtractBool());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, OnlyTheLastTrackPlays) {
  for (int segments : {5, 6, 7, 8, 9, 10, 11, 12, 13, 3}) {
    Start(Playlist(segments));
  }
  ASSERT_TRUE(WaitForTime(1));
  EXPECT_NEAR(Run("return element.duration").ExtractDouble(),
              3 * kSegmentSeconds, 0.1);
  EXPECT_NEAR(InPage("video.duration"), 3 * kSegmentSeconds, 0.1);
  Pass(1);
  EXPECT_LE(Difference(), 1);
  EXPECT_EQ(Seen(), "playing");
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, TimeStopsWithTheReports) {
  Start(Playlist(4));
  ASSERT_TRUE(WaitForTime(1));
  wire_.hold_states = true;
  const double held = Time();
  Pass(4);
  const double after = Time();
  EXPECT_GT(after, held);
  EXPECT_LE(after, held + 2.3);
  EXPECT_GT(PageTime(), held + 3);
  wire_.hold_states = false;
  EXPECT_TRUE(Wait(5, [&] { return Difference() <= 1; }));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, AMutedTabIsSilentAndGoesOn) {
  constexpr char kInaudible[] =
      "video && !video.muted && video.volume < 1e-8 ? 1 : 0";
  constexpr char kLoud[] = "!video.muted && video.volume === 1 ? 1 : 0";
  tab()->SetAudioMuted(true);
  Start(Playlist(6));
  ASSERT_TRUE(WaitForTime(1));
  EXPECT_EQ(InPage(kInaudible), 1);

  tab()->SetAudioMuted(false);
  EXPECT_TRUE(Wait(5, [&] { return InPage(kLoud) == 1; }));
  EXPECT_TRUE(content::ExecJs(tab(), "element.volume = 0"));
  EXPECT_TRUE(Wait(5, [&] { return InPage(kInaudible) == 1; }));
  EXPECT_TRUE(content::ExecJs(tab(), "element.volume = 1"));
  EXPECT_TRUE(Wait(5, [&] { return InPage(kLoud) == 1; }));

  tab()->SetAudioMuted(true);
  EXPECT_TRUE(Wait(5, [&] { return InPage(kInaudible) == 1; }));
  const double muted = Time();
  EXPECT_TRUE(WaitForTime(muted + 2));

  Start(Playlist(3));
  ASSERT_TRUE(WaitForTime(1));
  EXPECT_EQ(InPage(kInaudible), 1);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest,
                       ASegmentThatNeverComesIsAnError) {
  std::string playlist = Playlist(3);
  const std::string last = base::StrCat({"\n", kMedia});
  playlist.replace(playlist.rfind(last), last.size(),
                   "@0\nhttps://media.example/never.mp4");
  Start(playlist);
  ASSERT_TRUE(WaitForTime(1));
  EXPECT_TRUE(WaitForError());
  EXPECT_TRUE(PageRests());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest,
                       AnAbandonedTrackLeavesNothingWaiting) {
  Start(Playlist(2, "https://media.example/never.mp4"), "{paused: true}");
  ASSERT_TRUE(Wait(10, [] { return View() && InPage("video ? 1 : 0") == 1; }));
  Pass(1);
  EXPECT_EQ(InPage("endWait ? 1 : 0"), 1);
  EXPECT_GE(PagePriority(), kInUse);
  EXPECT_TRUE(content::ExecJs(
      tab(), "element.removeAttribute('src'); element.load()"));
  EXPECT_TRUE(PageRests());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, AKeyThatNeverComesIsAnError) {
  Start(Playlist(3, kMedia, kKey));
  ASSERT_TRUE(Wait(10, [&] { return Seen().contains("webkitneedkey"); }));
  const base::ElapsedTimer timer;
  EXPECT_EQ(Run(R"(
    const request = element.request;
    const uri = 'skd://ararat-key';
    const size = new DataView(request.buffer).getUint32(0, true);
    const wide = new Uint16Array(request.slice(4).buffer);
    const text = String.fromCharCode(...wide);
    const keys = new WebKitMediaKeys('com.apple.fps.1_0');
    element.webkitSetMediaKeys(keys);
    const certificate = new Uint8Array(1024).fill(7);
    const data = new Uint8Array(request.length + 8 + 2 * uri.length +
                                certificate.length);
    const view = new DataView(data.buffer);
    data.set(request);
    view.setUint32(request.length, 2 * uri.length, true);
    for (let i = 0; i < uri.length; ++i) {
      view.setUint16(request.length + 4 + 2 * i, uri.charCodeAt(i), true);
    }
    view.setUint32(request.length + 4 + 2 * uri.length, certificate.length,
                   true);
    data.set(certificate, request.length + 8 + 2 * uri.length);
    const session = keys.createSession('video/mp4', data);
    const seen = await new Promise((resolve) => {
      for (const type of ['webkitkeymessage', 'webkitkeyerror']) {
        session.addEventListener(type, () => resolve(type));
      }
    });
    return [size === 2 * uri.length, text === uri, seen].join();
  )"), "true,true,webkitkeyerror");
  EXPECT_FALSE(Seen().contains("error"));
  ASSERT_TRUE(WaitForError());
  EXPECT_GE(timer.Elapsed(), base::Seconds(14));
  EXPECT_LE(timer.Elapsed(), base::Seconds(17));
  EXPECT_EQ(Run("return element.outcome"), "NotSupportedError");
  EXPECT_EQ(Run("return element.play().then(() => 'played', (e) => e.name)"),
            "NotSupportedError");
  EXPECT_TRUE(PageRests());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, AsksForKeysAsWebKitDoes) {
  constexpr char kAsk[] = R"(
    const happens = (target, ...types) => new Promise((resolve) => {
      types.forEach((type) => target.addEventListener(type, resolve));
    });
    const element = document.createElement('audio');
    const source = document.createElement('source');
    source.type = 'application/vnd.apple.mpegurl';
    source.src = SOURCE;
    const asked = happens(element, 'webkitneedkey');
    element.append(source);
    const {initData, target} = await asked;
    const uri = initData.slice(4);
    const certificate = new Uint8Array(1024).fill(7);
    const sizeOf = ({length}) =>
        new Uint8Array(new Uint32Array([length]).buffer);
    const data = new Uint8Array(await new Blob([
        initData, sizeOf(uri), uri, sizeOf(certificate), certificate,
    ]).arrayBuffer());
    const keys = new WebKitMediaKeys('com.apple.fps.1_0');
    const before = element.webkitKeys;
    element.webkitSetMediaKeys(keys);
    const session = keys.createSession('audio/mp4', data);
    const {sessionId} = session;
    const {type, target: failing} =
        await happens(session, 'webkitkeymessage', 'webkitkeyerror');
    return JSON.stringify([
      target === element, initData.constructor.name, initData.byteOffset,
      initData.byteLength, initData.buffer.byteLength, initData[0],
      String.fromCharCode(...new Uint16Array(uri.buffer)),
      before, element.webkitKeys === keys, keys.keySystem, session.keySystem,
      sessionId, type, failing === session, session.sessionId,
      typeof session.error.code, typeof session.error.systemCode,
    ]);
  )";
  const std::string playlist = base::StrCat(
      {"data:application/vnd.apple.mpegurl;base64,",
       base::Base64Encode(Playlist(3, kMedia, kKey))});
  Start(Playlist(3, kMedia, kKey), "{paused: true}");
  ASSERT_TRUE(Wait(10, [&] { return Seen().contains("webkitneedkey"); }));
  const std::string webkit =
      AskPage(base::StrCat({"const SOURCE = video.src;", kAsk}));
  EXPECT_TRUE(webkit.contains("skd://ararat-key")) << webkit;
  EXPECT_EQ(Run(base::StrCat({content::JsReplace("const SOURCE = $1;", playlist),
                              kAsk})),
            webkit);
}

class ProtectedMediaCrashTest : public ProtectedMediaWebKitTest {
 protected:
  void KillWebKit() {
    ASSERT_TRUE(Wait(10, [] { return WebContentProcesses().size() == 1; }));
    ASSERT_EQ(kill(WebContentProcesses()[0], SIGKILL), 0);
  }
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaCrashTest, PlaysAgainAfterWebKitDies) {
  Start(Playlist(6, "https://media.example/slow.mp4"));
  KillWebKit();
  ASSERT_TRUE(WaitForError());

  Start(Playlist(6));
  ASSERT_TRUE(WaitForTime(1));
  KillWebKit();
  ASSERT_TRUE(WaitForError());

  Start(Playlist(6));
  ASSERT_TRUE(WaitForTime(1));
  EXPECT_TRUE(content::ExecJs(tab(), "element.pause()"));
  KillWebKit();
  ASSERT_TRUE(WaitForError());

  Start(Playlist(3));
  ASSERT_TRUE(WaitForTime(1));
  EXPECT_TRUE(Wait(10, [&] { return HasNothingPending(); }));
}

class ProtectedMediaDiskTest : public ProtectedMediaWebKitTest {
 protected:
  static int FilesWith(const base::FilePath& folder, std::string_view text) {
    base::ScopedAllowBlockingForTesting allow;
    int found = 0;
    base::FileEnumerator files(folder, true, base::FileEnumerator::FILES);
    for (base::FilePath file = files.Next(); !file.empty();
         file = files.Next()) {
      std::string bytes;
      base::ReadFileToString(file, &bytes);
      found += bytes.contains(text);
    }
    return found;
  }

  static base::FilePath Folder() {
    return base::PathService::CheckedGet(chrome::DIR_USER_DATA);
  }
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaDiskTest, PRE_LeavesNoAudioOnDisk) {
  for (int i = 0; i < 2; ++i) {
    const size_t before = For(kMedia).size();
    Start(Playlist(2));
    ASSERT_TRUE(WaitForTime(1));
    ASSERT_TRUE(Wait(5, [&] { return For(kMedia).size() >= before + 3; }));
  }
  EXPECT_TRUE(content::ExecJs(tab(), R"(
    fetch('https://media.example/cached.mp4').then((r) => r.arrayBuffer())
        .then(() => {}))"));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaDiskTest, LeavesNoAudioOnDisk) {
  EXPECT_GT(FilesWith(Folder(), "media.example/cached.mp4"), 0);
  EXPECT_EQ(FilesWith(Folder(), "media.example/media.mp4"), 0);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest,
                       DeletingAnAudibleTabReleasesItsPage) {
  ASSERT_TRUE(AddTabAtIndex(1, GURL(kPlayer), ui::PAGE_TRANSITION_TYPED));
  Start(Playlist(3));
  ASSERT_TRUE(WaitForTime(1));
  ASSERT_TRUE(tab()->IsCurrentlyAudible());

  auto* strip = browser()->GetTabStripModel();
  strip->DetachAndDeleteWebContentsAt(strip->active_index());
  AutoreleasePool()->Recycle();
  ASSERT_TRUE(Wait(5, [] { return !View(); }));
  Start(Playlist(3));
  EXPECT_TRUE(WaitForTime(1));
}

enum class Ending { kTab, kWindow, kProfile, kQuit };

class ProtectedMediaEndingTest
    : public ProtectedMediaWebKitTest,
      public testing::WithParamInterface<std::tuple<Ending, bool>> {};

IN_PROC_BROWSER_TEST_P(ProtectedMediaEndingTest, TakesTheWaitingPageWithIt) {
  const auto [ending, waits_for_key] = GetParam();
  constexpr char kNever[] = "https://media.example/never.mp4";
  Profile* profile = GetProfile();
  if (ending == Ending::kProfile) {
    ProfileManager* profiles = g_browser_process->profile_manager();
    profile = &profiles::testing::CreateProfileSync(
        profiles, profiles->GenerateNextProfileDirectoryPath());
  }
  BrowserWindowInterface* window =
      ending == Ending::kTab ? browser() : CreateBrowser(profile);
  if (ending == Ending::kTab) {
    ASSERT_TRUE(AddTabAtIndex(1, GURL("about:blank"),
                              ui::PAGE_TRANSITION_TYPED));
  }
  ASSERT_TRUE(ui_test_utils::NavigateToURL(window, GURL(kPlayer)));
  content::WebContents* player =
      window->GetTabStripModel()->GetActiveWebContents();
  ASSERT_TRUE(content::ExecJs(
      player,
      content::JsReplace("window.element = start($1)",
                         waits_for_key ? Playlist(3, kMedia, kKey)
                                       : Playlist(3, kNever))));
  ASSERT_TRUE(Wait(10, [&] {
    return waits_for_key
               ? content::EvalJs(player, "element.seen.join()")
                     .ExtractString()
                     .contains("webkitneedkey")
               : !For(kNever).empty();
  }));
  ASSERT_TRUE(View());
  switch (ending) {
    case Ending::kTab:
      player->Close();
      AutoreleasePool()->Recycle();
      break;
    case Ending::kWindow:
      CloseBrowserSynchronously(window);
      break;
    case Ending::kProfile: {
      ProfileDestructionWaiter destroyed(profile);
      CloseBrowserSynchronously(window);
      destroyed.Wait();
      break;
    }
    case Ending::kQuit:
      chrome::AttemptExit();
      RunUntilBrowserProcessQuits();
      EXPECT_FALSE(View());
      return;
  }
  EXPECT_TRUE(Wait(5, [] { return !View(); }));
  EXPECT_TRUE(Wait(10, [] { return WebContentProcesses().empty(); }));
}

std::string EndingName(
    const testing::TestParamInfo<std::tuple<Ending, bool>>& info) {
  constexpr const char* kNames[] = {"Tab", "Window", "Profile", "Quit"};
  return base::StrCat(
      {kNames[static_cast<int>(std::get<0>(info.param))],
       std::get<1>(info.param) ? "WaitingForAKey" : "WaitingForASegment"});
}

INSTANTIATE_TEST_SUITE_P(
    ,
    ProtectedMediaEndingTest,
    testing::Combine(testing::Values(Ending::kTab,
                                     Ending::kWindow,
                                     Ending::kProfile,
                                     Ending::kQuit),
                     testing::Bool()),
    EndingName);

struct Log {
  base::Lock lock;
  std::vector<std::string> lines GUARDED_BY(lock);
};

Log& GetLog() {
  static base::NoDestructor<Log> log;
  return *log;
}

class ProtectedMediaRecordedTest : public ProtectedMediaWebKitTest {
 public:
  void SetUpOnMainThread() override {
    base::ScopedAllowBlockingForTesting allow;
    ASSERT_TRUE(folder_.CreateUniqueTempDir());
    ProtectedMediaRecord::Start(File(), "engine");
    ProtectedMediaWebKitTest::SetUpOnMainThread();
  }
  void TearDownOnMainThread() override {
    ProtectedMediaRecord::Stop();
    ProtectedMediaWebKitTest::TearDownOnMainThread();
  }

 protected:
  std::string Recorded() {
    base::ScopedAllowBlockingForTesting allow;
    std::string text;
    base::ReadFileToString(File(), &text);
    return text;
  }

  bool WaitForRecord(std::string_view text) {
    return Wait(10, [&] { return Recorded().contains(text); });
  }

 private:
  base::FilePath File() { return folder_.GetPath().Append("record.txt"); }

  base::test::ScopedFeatureList record_{kProtectedMediaRecord};
  base::ScopedTempDir folder_;
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest, SaysHowThePagePlays) {
  EXPECT_TRUE(WaitForRecord(" document\n"));
  EXPECT_FALSE(Recorded().contains(" source "));
  EXPECT_TRUE(content::ExecJs(tab(), R"(
    for (const src of ['https://media.example/ARARAT-MARKER.mp4',
                       'ARARAT-MARKER.mp4', 'data:audio/mp4,ARARAT-MARKER',
                       URL.createObjectURL(new MediaSource())]) {
      (window.others ||= []).push(Object.assign(new Audio(), {src}));
    })"));
  EXPECT_TRUE(WaitForRecord(" source other-data while-playing=0\n"));
  EXPECT_TRUE(WaitForRecord(" source blob while-playing=0\n"));
  EXPECT_TRUE(WaitForRecord(" source http while-playing=0\n"));
  Start(Playlist(6));
  EXPECT_TRUE(WaitForRecord(" source hls-data while-playing=0\n"));
  EXPECT_TRUE(WaitForRecord(" playlist-host count=7 media.example\n"));
  EXPECT_TRUE(WaitForRecord(" segment whole=1 net=0 http=206 bytes="));
  EXPECT_TRUE(WaitForRecord(" state playing=1 second=0 played=0\n"));
  EXPECT_FALSE(Recorded().contains("stopped"));
  EXPECT_TRUE(content::ExecJs(tab(), "window.before = element"));
  content::ScopedAllowRendererCrashes allow;
  content::ExecuteScriptAsync(
      tab(), content::JsReplace(
                 "start($1)",
                 Playlist(6, "https://other.example/ARARAT-MARKER.mp4",
                          "#EXT-X-ARARAT-MARKER\n")));
  EXPECT_TRUE(WaitForRecord(" source hls-data while-playing=1\n"));
  EXPECT_TRUE(WaitForRecord(" playlist-line count=1 unknown-tag\n"));
  EXPECT_TRUE(WaitForRecord(" playlist-host count=7 other-host-1\n"));
  EXPECT_TRUE(WaitForRecord(" playlist accepted=0\n"));
  EXPECT_TRUE(WaitForRecord(" stopped playlist\n"));
  EXPECT_TRUE(Wait(10, [&] { return tab()->IsCrashed(); }));
  EXPECT_FALSE(Recorded().contains("MARKER"));
  EXPECT_FALSE(Recorded().contains("other.example"));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest, SaysWhatThePageAsksFor) {
  EXPECT_TRUE(WaitForRecord(" document\n"));
  EXPECT_TRUE(WaitForRecord(" layer ready\n"));
  EXPECT_EQ(Run(R"(
    const audio = [{contentType: 'audio/mp4; codecs="mp4a.40.2"'}];
    const video = [{contentType: 'video/mp4; codecs="avc1.4d401f"'}];
    const quiet = (promise) => promise.catch(() => {});
    const ask = (system, config) => quiet(
        navigator.requestMediaKeySystemAccess(system, [config]));
    await ask('com.widevine.alpha',
              {initDataTypes: ['cenc'], audioCapabilities: audio});
    await ask('ARARAT-MARKER', {audioCapabilities: audio});
    const access = await ask('com.apple.fps', {
      initDataTypes: ['sinf'], audioCapabilities: audio,
      videoCapabilities: video});
    await navigator.mediaCapabilities.decodingInfo({
      type: 'file', audio: {contentType: audio[0].contentType},
      keySystemConfiguration: {keySystem: 'com.apple.fps',
                               initDataType: 'skd', audio: {}}});
    const keys = await access.createMediaKeys();
    await quiet(keys.setServerCertificate(new Uint8Array([1])));
    await quiet(keys.createSession().generateRequest('sinf',
                                                     new Uint8Array([1])));
    WebKitMediaKeys.isTypeSupported('com.apple.fps.1_0', 'audio/mp4');
    new WebKitMediaKeys('com.apple.fps.1_0');
    try { new WebKitMediaKeys('com.widevine.alpha'); } catch (e) {}
    const element = document.createElement('video');
    element.canPlayType('application/vnd.apple.mpegurl');
    MediaSource.isTypeSupported('audio/mp4; codecs="flac"');
    MediaSource.isTypeSupported('audio/mp4; codecs="ARARAT-MARKER"');
    const source = new ManagedMediaSource();
    const open = new Promise((resolve) => source.onsourceopen = resolve);
    element.srcObject = source;
    await open;
    source.addSourceBuffer('audio/mp4; codecs="mp4a.40.2"');
    try { source.addSourceBuffer('ARARAT-MARKER'); } catch (e) {}
    const missing = new Audio('https://media.example/no-cors-page');
    await quiet(missing.play());
    element.canPlayType('audio/mp3');
    element.webkitSetMediaKeys(new WebKitMediaKeys('com.apple.fps.1_0'));
    try {
      element.webkitKeys.createSession('audio/mp4', new Uint8Array());
    } catch (e) {}
    return keys.constructor.name;
  )"), "MediaKeys");
  for (std::string_view line :
       {"can-play probably audio/mp3", "webkit-set-keys set",
        "webkit-session InvalidAccessError audio/mp4", "session made",
        "source-object set managed-media-source", "plays managed-media-source",
        "managed-media-source sourceopen", "element ready-0 network-2",
        "key-system NotSupportedError com.widevine.alpha cenc audio/mp4 "
        "mp4a.40.2",
        "key-system NotSupportedError other none audio/mp4 mp4a.40.2",
        "key-system granted com.apple.fps sinf audio/mp4 mp4a.40.2 video/mp4 "
        "avc1",
        "decoding-info yes com.apple.fps skd audio/mp4 mp4a.40.2",
        "create-keys made com.apple.fps", "certificate no",
        "generate-request NotSupportedError sinf",
        "webkit-keys-type yes com.apple.fps.1_0 audio/mp4",
        "webkit-keys made com.apple.fps.1_0",
        "webkit-keys NotSupportedError com.widevine.alpha",
        "can-play maybe application/vnd.apple.mpegurl",
        "type-supported yes audio/mp4 flac",
        "type-supported no audio/mp4 other", "source blob while-playing=0",
        "source-buffer added audio/mp4 mp4a.40.2",
        "source-buffer NotSupportedError other", "play called",
        "play NotSupportedError", "element-error 4"}) {
    EXPECT_TRUE(WaitForRecord(base::StrCat({" ", line, "\n"}))) << line;
  }

  EXPECT_TRUE(content::ExecJs(tab(), "document.body.click()",
                              content::EXECUTE_SCRIPT_NO_USER_GESTURE));
  EXPECT_FALSE(Recorded().contains(" click\n"));
  content::SimulateMouseClickAt(tab(), 0, blink::WebMouseEvent::Button::kLeft,
                                gfx::Point(5, 5));
  EXPECT_TRUE(WaitForRecord(" click\n"));
  content::SimulateKeyPress(tab(), ui::DomKey::FromCharacter('q'),
                            ui::DomCode::US_Q, ui::VKEY_Q, false, false, false,
                            false);
  EXPECT_TRUE(WaitForRecord(" key\n"));
  Start(Playlist(6));
  EXPECT_TRUE(WaitForRecord(" play started\n"));
  EXPECT_FALSE(Recorded().contains(kMarker)) << Recorded();
  EXPECT_FALSE(Recorded().contains("stopped")) << Recorded();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest, SaysWhatABlobIs) {
  const auto show = [&](std::string_view script) {
    const size_t before = Recorded().size();
    EXPECT_TRUE(content::ExecJs(
        tab(), content::JsReplace(base::StrCat({R"({
          const element = document.createElement('audio');
          const add = (type, src) => {
            const source = document.createElement('source');
            element.append(Object.assign(source, {type, src}));
          };
          const playlist = $1;
        )", script, "}"}), Playlist(6))));
    Pass(1.5);
    return Recorded().substr(before);
  };
  const std::string playlist = show(R"(
    const type = 'application/vnd.apple.mpegurl';
    add(type, URL.createObjectURL(new Blob([playlist], {type})));
  )");
  for (std::string_view line :
       {"plays blob application/vnd.apple.mpegurl", "blob-is-playlist yes",
        "playlist accepted=1", "element ready-0 network-2",
        "element ready-1 network-2"}) {
    EXPECT_TRUE(playlist.contains(base::StrCat({" ", line, "\n"}))) << line;
  }
  const std::string unreadable = show(R"(
    add('', URL.createObjectURL(new Blob(['ARARAT-MARKER'],
                                         {type: 'ARARAT-MARKER'})));
  )");
  for (std::string_view line : {"plays blob other", "blob-is-playlist no",
                                "source-error", "element ready-0 network-3"}) {
    EXPECT_TRUE(unreadable.contains(base::StrCat({" ", line, "\n"}))) << line;
  }
  const std::string streamed = show(R"(
    element.src = URL.createObjectURL(new MediaSource());
  )");
  for (std::string_view line :
       {"plays media-source", "media-source sourceopen"}) {
    EXPECT_TRUE(streamed.contains(base::StrCat({" ", line, "\n"}))) << line;
  }
  EXPECT_FALSE(streamed.contains("blob-is-playlist"));
  EXPECT_FALSE(Recorded().contains(kMarker)) << Recorded();
  EXPECT_FALSE(Recorded().contains("stopped")) << Recorded();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest, SaysThatTheKeyIsWanted) {
  Start(Playlist(6, kMedia, kKey));
  EXPECT_TRUE(WaitForRecord(" encrypted skd\n"));
  EXPECT_TRUE(WaitForRecord(" webkitneedkey\n"));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest, SaysWhoLoadedThePage) {
  const auto loads = [&](std::string_view line) {
    return WaitForRecord(base::StrCat({" ", line, "\n"}));
  };
  EXPECT_TRUE(loads("load reload=0 by-page=0"));
  EXPECT_TRUE(content::ExecJs(
      tab(), "location.href = 'https://media.example/to-player'"));
  EXPECT_TRUE(loads("load reload=0 by-page=1"));
  EXPECT_FALSE(Recorded().contains("reload=1")) << Recorded();
  tab()->GetController().Reload(content::ReloadType::NORMAL, false);
  EXPECT_TRUE(content::WaitForLoadStop(tab()));
  EXPECT_TRUE(loads("load reload=1 by-page=0"));
  EXPECT_TRUE(content::ExecJs(tab(), "location.reload()"));
  EXPECT_TRUE(loads("load reload=1 by-page=1"));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest, ThePageSeesTheSameFunctions) {
  constexpr char kLook[] = R"(
    const out = [];
    for (const [holder, name] of [
           [HTMLMediaElement.prototype, 'src'],
           [HTMLMediaElement.prototype, 'play'],
           [HTMLMediaElement.prototype, 'canPlayType'],
           [HTMLMediaElement.prototype, 'setMediaKeys'],
           [Document.prototype, 'createElement'],
           [URL, 'createObjectURL'],
           [MediaSource, 'isTypeSupported'],
           [MediaSource.prototype, 'addSourceBuffer'],
           [Navigator.prototype, 'requestMediaKeySystemAccess'],
           [MediaCapabilities.prototype, 'decodingInfo'],
           [MediaKeySystemAccess.prototype, 'createMediaKeys'],
           [MediaKeys.prototype, 'setServerCertificate'],
           [MediaKeys.prototype, 'createSession'],
           [MediaKeySession.prototype, 'generateRequest']]) {
      const property = Object.getOwnPropertyDescriptor(holder, name);
      const look = (f) => f && [String(f), f.name, f.length, 'prototype' in f,
                                Object.getOwnPropertyNames(f).sort()];
      let refusal = '';
      try {
        refusal = await (property.value || property.set).call({}, '');
      } catch (e) {
        refusal = e.name + e.message;
      }
      out.push([name, look(property.value), look(property.get),
                look(property.set), property.enumerable, property.configurable,
                property.writable, refusal]);
    }
    out.push(Object.getOwnPropertyNames(HTMLMediaElement.prototype)
                 .filter((name) => /^(src|play|canPlayType)$/.test(name)));
    return JSON.stringify(out);
  )";
  const std::string watched = Run(kLook).ExtractString();
  Open("https://media.example/page");
  EXPECT_EQ(watched, Run(kLook).ExtractString());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest, SaysThatAFrameHasAPlayer) {
  EXPECT_EQ(Run(R"(
    const frame = document.createElement('iframe');
    const loaded = new Promise((resolve) => frame.onload = resolve);
    frame.src = 'https://media.example/page';
    document.body.append(frame);
    await loaded;
    return 'loaded';
  )"), "loaded");
  content::RenderFrameHost* frame =
      content::ChildFrameAt(tab()->GetPrimaryMainFrame(), 0);
  EXPECT_TRUE(content::ExecJs(frame, R"(
    window.kept = new Audio(URL.createObjectURL(new MediaSource())))"));
  EXPECT_TRUE(WaitForRecord(" frame-source blob\n"));
  EXPECT_FALSE(Recorded().contains(" source ")) << Recorded();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest, SaysThatDevToolsAreOpen) {
  EXPECT_TRUE(WaitForRecord(" layer ready\n"));
  EXPECT_FALSE(Recorded().contains("devtools"));
  content::TestDevToolsProtocolClient devtools;
  devtools.AttachToWebContents(tab());
  EXPECT_TRUE(content::ExecJs(tab(), "void new Audio().play()"));
  EXPECT_TRUE(WaitForRecord(" devtools\n"));
  EXPECT_EQ(Run("return navigator.userAgent"), kSafariUserAgent);
  Open(kPlayer);
  EXPECT_TRUE(Wait(5, [&] {
    return Recorded().substr(Recorded().rfind(" document\n")).contains(
        " devtools\n");
  }));
  devtools.DetachProtocolClient();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest,
                       LeavingWhileASegmentIsAwaitedIsNotAFailure) {
  constexpr char kNever[] = "https://media.example/never.mp4";
  Start(Playlist(3, kNever));
  ASSERT_TRUE(Wait(5, [&] { return !For(kNever).empty(); }));
  Open("https://media.example/page");
  EXPECT_TRUE(WaitForRecord(" ended "));
  Open(kPlayer);

  ASSERT_TRUE(AddTabAtIndex(1, GURL(kPlayer), ui::PAGE_TRANSITION_TYPED));
  const size_t before = For(kNever).size();
  Start(Playlist(3, kNever));
  ASSERT_TRUE(Wait(5, [&] { return For(kNever).size() > before; }));
  tab()->Close();
  EXPECT_TRUE(WaitForRecord(" ended left\n"));
  Start(Playlist(2));
  EXPECT_TRUE(WaitForTime(1));
  EXPECT_FALSE(Recorded().contains("stopped")) << Recorded();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest,
                       TheFirstFailureClosesEveryPlayer) {
  Start(Playlist(60));
  ASSERT_TRUE(WaitForTime(1));
  content::WebContents* playing = tab();
  ASSERT_TRUE(AddTabAtIndex(1, GURL(kPlayer), ui::PAGE_TRANSITION_TYPED));
  content::WebContents* failing = tab();
  ASSERT_NE(playing, failing);
  content::ScopedAllowRendererCrashes allow;
  Start(Playlist(2, "https://media.example/no-cors.mp4"));
  EXPECT_TRUE(
      Wait(10, [&] { return playing->IsCrashed() && failing->IsCrashed(); }));
  EXPECT_FALSE(View());
  EXPECT_TRUE(WaitForRecord(" segment whole=0 net="));
  EXPECT_TRUE(WaitForRecord(" stopped segment\n"));
  Open(kPlayer);
  EXPECT_FALSE(ProtectedMediaDocument::GetForCurrentDocument(
      tab()->GetPrimaryMainFrame()));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest,
                       ACrashBeforeAnythingPlaysClosesEveryPlayer) {
  content::WebContents* other = tab();
  ASSERT_TRUE(AddTabAtIndex(1, GURL(kPlayer), ui::PAGE_TRANSITION_TYPED));
  content::RenderFrameHostWrapper left(tab()->GetPrimaryMainFrame());
  Open("https://media.example/page");
  ASSERT_TRUE(left->IsInLifecycleState(
      content::RenderFrameHost::LifecycleState::kInBackForwardCache));
  content::ScopedAllowRendererCrashes allow;
  content::CrashTab(tab());
  Pass(1);
  EXPECT_FALSE(Recorded().contains("stopped")) << Recorded();
  EXPECT_FALSE(other->IsCrashed());

  Open(kPlayer);
  content::CrashTab(tab());
  EXPECT_TRUE(WaitForRecord(" stopped renderer-ended\n"));
  EXPECT_TRUE(Wait(10, [&] { return other->IsCrashed(); }));
}

class ProtectedMediaOnePlayTest : public ProtectedMediaRecordedTest {
 public:
  ProtectedMediaOnePlayTest() {
    GetProtectedMediaSources() = {};
    wire_.holds_the_key = true;
  }

 protected:
  static std::string AsSpotifySends(int clear) {
    constexpr char kUrl[] = "https://audio-ak.spotifycdn.com/media.mp4";
    const size_t size = Segment(0).size();
    std::string text = base::StrCat(
        {"#EXTM3U\n#EXT-X-VERSION:7\n#EXT-X-TARGETDURATION:4\n"
         "#EXT-X-MEDIA-SEQUENCE:0\n#EXT-X-PLAYLIST-TYPE:VOD\n"
         "#EXT-X-MAP:URI=\"",
         kUrl, "\",BYTERANGE=\"", base::NumberToString(Init().size()),
         "@0\"\n"});
    for (int i = 0; i < 36; ++i) {
      if (i == clear) {
        text += "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://ARARAT-MARKER\","
                "KEYFORMATVERSIONS=\"1\","
                "KEYFORMAT=\"com.apple.streamingkeydelivery\"\n";
      }
      base::StrAppend(
          &text, {"#EXTINF:", base::NumberToString(kSegmentSeconds),
                  ",\n#EXT-X-BYTERANGE:", base::NumberToString(size), "@",
                  base::NumberToString(Init().size() + i * size), "\n", kUrl,
                  "\n"});
    }
    return text + "#EXT-X-ENDLIST\n";
  }

  void Press(int clear, std::string_view license = "/license") {
    constexpr char kPress[] = R"({
      const type = 'application/vnd.apple.mpegurl';
      const element = document.createElement('audio');
      window.element?.pause();
      window.element = element;
      element.seen = [];
      element.canPlayType('audio/mp4; codecs="mp4a.40.2"');
      const keys = new WebKitMediaKeys('com.apple.fps.1_0');
      const sessions = new Map();
      const certificate = fetch('/certificate').then((r) => r.arrayBuffer());
      const sizeOf = ({byteLength}) =>
          new Uint8Array(new Uint32Array([byteLength]).buffer);
      element.addEventListener('webkitneedkey', async ({initData}) => {
        const id = initData.slice(4 + 2 * 'skd://'.length);
        const data = await new Blob([
            initData, sizeOf(id), id, sizeOf(await certificate),
            await certificate]).arrayBuffer();
        element.webkitSetMediaKeys(keys);
        const session = keys.createSession('audio/mp4', new Uint8Array(data));
        sessions.set(session.sessionId, session);
        session.addEventListener('webkitkeymessage', async (event) => {
          const answer =
              await fetch($2, {method: 'POST', body: event.message});
          sessions.get(event.target.sessionId)
              .update(new Uint8Array(await answer.arrayBuffer()));
        });
      });
      element.addEventListener('canplay', () => element.play(), {once: true});
      const source = document.createElement('source');
      const blob = new Blob([$1], {type});
      element.append(
          Object.assign(source, {type, src: URL.createObjectURL(blob)}));
    })";
    ASSERT_TRUE(content::ExecJs(
        tab(), content::JsReplace(kPress, AsSpotifySends(clear), license)));
  }

  bool WaitForThirtySeconds() {
    return Wait(20, [&] {
      return re2::RE2::PartialMatch(
          Recorded(), " state playing=1 second=\\d+ played=3\\d\n");
    });
  }

  static testing::AssertionResult HasInOrder(
      std::string_view text,
      std::initializer_list<std::string_view> lines) {
    for (std::string_view line : lines) {
      const size_t at = text.find(base::StrCat({" ", line}));
      if (at == std::string_view::npos) {
        return testing::AssertionFailure() << "no \"" << line << "\" in turn";
      }
      text.remove_prefix(at + line.size());
    }
    return testing::AssertionSuccess();
  }
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaOnePlayTest, RecordsItFromPressToQuit) {
  Press(3);
  ASSERT_TRUE(WaitForRecord(" key key-request=1 usable=1 "));
  EXPECT_TRUE(content::ExecJs(tab(), "element.playbackRate = 4"));
  ASSERT_TRUE(WaitForThirtySeconds());
  EXPECT_TRUE(content::ExecJs(tab(), "element.pause()"));
  EXPECT_TRUE(WaitForRecord(" state playing=0 "));
  chrome::AttemptExit();
  RunUntilBrowserProcessQuits();
  EXPECT_FALSE(View());
  base::ThreadPoolInstance::Get()->FlushForTesting();
  const std::string text = Recorded();
  EXPECT_TRUE(HasInOrder(
      text,
      {"can-play probably audio/mp4 mp4a.40.2\n",
       "webkit-keys made com.apple.fps.1_0\n", "source blob while-playing=0\n",
       "plays blob application/vnd.apple.mpegurl\n", "blob-is-playlist yes\n"}))
      << text;
  EXPECT_TRUE(HasInOrder(
      text,
      {"playlist characters=",
       "playlist-line count=36 EXT-X-BYTERANGE length@offset\n",
       "playlist-line count=1 EXT-X-ENDLIST\n",
       "playlist-line count=1 EXT-X-KEY METHOD=SAMPLE-AES URI=skd "
       "KEYFORMATVERSIONS=1 KEYFORMAT=com.apple.streamingkeydelivery\n",
       "playlist-line count=1 EXT-X-MAP URI=https BYTERANGE=length@offset\n",
       "playlist-line count=1 EXT-X-MEDIA-SEQUENCE\n",
       "playlist-line count=1 EXT-X-PLAYLIST-TYPE VOD\n",
       "playlist-line count=1 EXT-X-TARGETDURATION\n",
       "playlist-line count=1 EXT-X-VERSION\n",
       "playlist-line count=36 EXTINF\n", "playlist-line count=1 EXTM3U\n",
       "playlist-line count=36 uri https\n",
       "playlist-host count=37 audio-ak.spotifycdn.com\n",
       "playlist accepted=1\n", "key-request number=1 bytes=",
       "session key-request=1 bytes=", "key-message bytes=",
       "key-response bytes=", "key key-request=1 usable=1 code=0 system=0\n",
       "state playing=1 second=3", "state playing=0 second=3", "ended left\n"}))
      << text;
  EXPECT_TRUE(HasInOrder(
      text, {"encrypted skd\n", "webkitneedkey\n", "webkit-set-keys set\n",
             "webkit-session made audio/mp4\n", "session made\n",
             "generate-request made skd\n"}))
      << text;
  EXPECT_TRUE(text.contains(" lines=116 ")) << text;
  EXPECT_TRUE(text.contains(" starts-with-request=1\n")) << text;
  EXPECT_TRUE(text.contains(" segment whole=1 net=0 http=206 bytes=")) << text;
  EXPECT_TRUE(text.contains(" play started\n")) << text;
  EXPECT_FALSE(text.contains("stopped")) << text;
  EXPECT_FALSE(text.contains(kMarker)) << text;
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaOnePlayTest, WrongPressesLeaveItJudged) {
  Press(0);
  ASSERT_TRUE(WaitForRecord(" key key-request=1 usable=1 "));
  ASSERT_TRUE(WaitForTime(1));
  EXPECT_TRUE(content::ExecJs(tab(), "element.pause()"));
  EXPECT_TRUE(WaitForRecord(" state playing=0 "));
  EXPECT_TRUE(content::ExecJs(tab(), R"(
    element.playbackRate = 4;
    element.play();
    element.currentTime = 60;
  )"));
  ASSERT_TRUE(WaitForThirtySeconds());
  Press(0);
  ASSERT_TRUE(WaitForRecord(" key key-request=2 usable=1 "));
  tab()->GetController().Reload(content::ReloadType::NORMAL, false);
  EXPECT_TRUE(content::WaitForLoadStop(tab()));
  content::ScopedAllowRendererCrashes allow;
  Press(0, "/refused");
  EXPECT_TRUE(WaitForRecord(" stopped refused\n"));
  EXPECT_TRUE(Wait(10, [&] { return tab()->IsCrashed(); }));
  const std::string text = Recorded();
  EXPECT_TRUE(HasInOrder(
      text, {"playlist accepted=1\n", "key key-request=1 usable=1 ",
             "state playing=0 ", "state playing=1 ", "played=3",
             "playlist accepted=1\n", "ended replaced\n",
             "key key-request=2 usable=1 ", "ended closed\n",
             "load reload=1 by-page=0\n", "playlist accepted=1\n",
             "refused net=0 http=403\n", "stopped refused\n"}))
      << text;
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRecordedTest, LogsNoContents) {
  logging::ScopedVmoduleSwitches verbose;
  verbose.InitWithSwitches("*ararat*=9");
  logging::SetLogMessageHandler([](int, const char*, int, size_t,
                                   const std::string& line) {
    base::AutoLock hold(GetLog().lock);
    GetLog().lines.push_back(line);
    return false;
  });
  base::ScopedClosureRunner stop(
      base::BindOnce([] { logging::SetLogMessageHandler(nullptr); }));
  VLOG(9) << "logged";
  constexpr char kNamed[] = "https://media.example/ARARAT-MARKER.mp4";
  constexpr char kNamedKey[] =
      "#EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://ARARAT-MARKER\"\n";
  Start(Playlist(2, kNamed));
  ASSERT_TRUE(WaitForTime(1));
  Start(Playlist(2, kNamed, kNamedKey));
  ASSERT_TRUE(Wait(10, [&] { return Seen().contains("webkitneedkey"); }));
  content::ScopedAllowRendererCrashes allow;
  content::ExecuteScriptAsync(tab(), R"(
    const keys = new WebKitMediaKeys('com.apple.fps.1_0');
    const session = keys.createSession(
        'video/mp4', new Uint8Array(element.request));
    session.update(new TextEncoder().encode('ARARAT-MARKER'));
  )");
  EXPECT_TRUE(WaitForRecord(" stopped "));
  EXPECT_TRUE(Wait(10, [&] { return tab()->IsCrashed(); }));
  stop.RunAndReset();
  std::vector<std::string> lines = {Recorded()};
  EXPECT_TRUE(lines[0].contains(" key key-request=1 usable=0 code="));
  {
    base::AutoLock hold(GetLog().lock);
    std::ranges::move(GetLog().lines, std::back_inserter(lines));
  }
  bool logged = false;
  for (const std::string& line : lines) {
    logged |= line.contains("logged");
    EXPECT_FALSE(line.contains(kMarker)) << line;
    EXPECT_FALSE(line.contains(base::Base64Encode(kMarker))) << line;
  }
  EXPECT_TRUE(logged);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaWebKitTest, MANUAL_PlaysForTenMinutes) {
  constexpr int kSegments = 152;
  Start(Playlist(kSegments));
  ASSERT_TRUE(WaitForTime(1));
  wire_.longest_silence = base::TimeDelta();
  const base::ElapsedTimer timer;
  const double began = PageTime();
  double worst = 0;
  while (timer.Elapsed() < base::Minutes(10)) {
    Pass(5);
    worst = std::max(worst, Difference());
  }
  LOG(ERROR) << "after " << timer.Elapsed() << " the page played "
             << PageTime() - began << " s; worst difference " << worst
             << " s; longest time without a report " << wire_.longest_silence;
  EXPECT_NEAR(PageTime() - began, timer.Elapsed().InSecondsF(), 1);
  EXPECT_LE(worst, 1);
  EXPECT_LE(wire_.longest_silence, base::Seconds(2));
  EXPECT_EQ(Seen(), "playing");
}

}  // namespace
}  // namespace ararat
