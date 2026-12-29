#include <algorithm>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "ararat/core/ararat_hooks.h"
#include "ararat/core/ararat_protected_media_fake_page.h"
#include "ararat/core/ararat_protected_media_host.h"
#include "ararat/core/ararat_protected_media_record.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "ararat/core/ararat_protected_media_user_agent.h"
#include "base/base64.h"
#include "base/files/file_util.h"
#include "base/files/scoped_temp_dir.h"
#include "base/json/json_reader.h"
#include "base/json/json_writer.h"
#include "base/path_service.h"
#include "base/run_loop.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "base/strings/string_split.h"
#include "base/strings/string_util.h"
#include "base/synchronization/lock.h"
#include "base/task/sequenced_task_runner.h"
#include "base/test/bind.h"
#include "base/test/run_until.h"
#include "base/test/scoped_feature_list.h"
#include "base/threading/thread_restrictions.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/headless/headless_mode_init.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/browser/profiles/profile_test_util.h"
#include "chrome/browser/ui/browser_tabrestore.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/browser/ui/tabs/tab_strip_model.h"
#include "chrome/common/chrome_paths.h"
#include "chrome/test/base/in_process_browser_test.h"
#include "chrome/test/base/ui_test_utils.h"
#include "components/sessions/content/content_serialized_navigation_builder.h"
#include "components/sessions/core/serialized_navigation_entry.h"
#include "components/sessions/core/serialized_user_agent_override.h"
#include "components/ukm/test_ukm_recorder.h"
#include "content/public/browser/cdm_registry.h"
#include "content/public/browser/navigation_controller.h"
#include "content/public/browser/prerender_handle.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/web_contents.h"
#include "content/public/browser/web_contents_observer.h"
#include "content/public/common/cdm_info.h"
#include "content/public/common/content_features.h"
#include "content/public/common/content_switches.h"
#include "content/public/test/browser_test.h"
#include "content/public/test/browser_test_utils.h"
#include "content/public/test/no_renderer_crashes_assertion.h"
#include "content/public/test/prerender_test_util.h"
#include "content/public/test/test_launcher.h"
#include "content/public/test/test_navigation_observer.h"
#include "media/base/cdm_capability.h"
#include "net/test/embedded_test_server/embedded_test_server.h"
#include "net/test/embedded_test_server/http_request.h"
#include "net/test/embedded_test_server/http_response.h"
#include "services/metrics/public/cpp/ukm_builders.h"
#include "services/network/public/cpp/network_switches.h"
#include "third_party/widevine/cdm/widevine_cdm_common.h"
#include "ui/base/page_transition_types.h"
#include "ui/gfx/switches.h"
#include "url/gurl.h"

namespace ararat {
namespace {

constexpr char kPlayer[] = "https://open.spotify.com/player";
constexpr char kLogin[] = "https://accounts.spotify.com/login";
constexpr char kElsewhere[] = "https://elsewhere.example/page";
constexpr char kKept[] = "https://open.spotify.com/kept";

constexpr char kPage[] = R"HTML(<!doctype html><title>page</title><body><script>
const PLAYLIST = 'data:application/vnd.apple.mpegurl;base64,' + btoa(
    '#EXTM3U\n#EXT-X-VERSION:5\n#EXT-X-TARGETDURATION:10\n' +
    '#EXT-X-KEY:METHOD=SAMPLE-AES,URI="skd://x",' +
    'KEYFORMAT="com.apple.streamingkeydelivery",KEYFORMATVERSIONS="1"\n' +
    '#EXTINF:10,\nhttps://open.spotify.com/1.mp4\n#EXT-X-ENDLIST\n');
const next = (target, type) => new Promise(
    (resolve) => target.addEventListener(type, resolve, {once: true}));
const text = (bytes) => String.fromCharCode(...new Uint8Array(bytes));
const bytes = (text) => Uint8Array.from(text, (c) => c.charCodeAt(0));
const video = (inDocument) => {
  const element = document.createElement('video');
  if (inDocument) document.body.append(element);
  return element;
};
const load = async (element) => {
  const key = next(element, 'webkitneedkey');
  element.src = PLAYLIST;
  return text((await key).initData);
};
const start = (keys, request) => {
  const session = keys.createSession('video/mp4', bytes(request));
  session.seen = [];
  for (const type of ['message', 'added', 'error']) {
    session.addEventListener('webkitkey' + type, (e) => session.seen.push(
        e.message ? type + ':' + text(e.message) : type));
  }
  return session;
};
</script>)HTML";

constexpr char kAsk[] = R"JS((async () => {
  const source = self.document ? document.currentScript.src : location.href;
  const wait = Number(new URL(source).search.slice(1));
  while (!(await fetch('/to?403&', {method: 'POST', body: 'spc'})).ok) {
    if (wait) await new Promise((resolve) => setTimeout(resolve, wait));
  }
})())JS";

constexpr char kFingerprint[] = R"JS((async () => {
  const out = {
    userAgent: navigator.userAgent, appVersion: navigator.appVersion,
    vendor: navigator.vendor,
    brands: JSON.stringify(navigator.userAgentData),
    details: JSON.stringify(await navigator.userAgentData?.getHighEntropyValues(
        ['fullVersionList', 'platformVersion', 'architecture'])),
    window: Object.getOwnPropertyNames(window).sort(),
    navigator: Object.getOwnPropertyNames(Navigator.prototype).sort(),
    media: Object.getOwnPropertyNames(HTMLMediaElement.prototype).sort(),
    addEventListener: String(HTMLMediaElement.prototype.addEventListener),
    chrome: Object.getOwnPropertyNames(window.chrome || {}).sort(),
  };
  for (const system of ['com.widevine.alpha', 'org.w3.clearkey',
                        'com.apple.fps', 'com.apple.fps.1_0']) {
    for (const type of ['cenc', 'keyids', 'webm', 'sinf', 'skd']) {
      out[system + ' ' + type] = await navigator
          .requestMediaKeySystemAccess(system, [{
            initDataTypes: [type],
            audioCapabilities: [{contentType: 'audio/mp4; codecs="mp4a.40.2"'}],
          }])
          .then((access) => JSON.stringify(access.getConfiguration()),
                (error) => error.name + ': ' + error.message);
    }
  }
  const access = await navigator.requestMediaKeySystemAccess(
      'org.w3.clearkey',
      [{audioCapabilities: [{contentType: 'audio/mp4; codecs="mp4a.40.2"'}]}]);
  const keys = await access.createMediaKeys();
  for (const type of ['skd', 'unheard-of']) {
    const order = [];
    const request = keys.createSession()
        .generateRequest(type, new Uint8Array(16))
        .then(() => 'accepted', (error) => {
          order.push('refused');
          return error.name + ': ' + error.message;
        });
    const next = Promise.resolve().then(() => order.push('next'));
    out[type + ' request'] = await request;
    await next;
    out[type + ' order'] = order.join();
  }
  await keys.createSession().generateRequest('keyids', new TextEncoder().encode(
      '{"kids":["LwVHf8JLtPrv2GUXFW2v_A"]}'));
  return JSON.stringify(out);
})())JS";

constexpr char kKeyRequests[] = R"JS(
  const keysOf = async (view) => {
    for (const system of ['com.apple.fps', 'org.w3.clearkey']) {
      try {
        const access = await view.navigator.requestMediaKeySystemAccess(
            system, [{audioCapabilities: [
                {contentType: 'audio/mp4; codecs="mp4a.40.2"'}]}]);
        return await access.createMediaKeys();
      } catch (e) {}
    }
  };
  const answers = async (call) => {
    const seen = [];
    for (const type of ['skd', 'unheard-of']) {
      const order = [];
      const request = call(type).then(() => 'accepted', (error) => {
        order.push('refused');
        return error.name + ': ' + error.message;
      });
      const next = Promise.resolve().then(() => order.push('next'));
      const answer = await request;
      await next;
      seen.push(answer.replace(type, 'TYPE') + ' ' + order.join());
    }
    return seen;
  };
  const data = new Uint8Array(16);
)JS";

struct Request {
  std::string host;
  std::string path;
  std::string method;
  std::string user_agent;
  std::string brands;
  std::string mode;
};

class ProtectedMediaBrowserTestBase : public InProcessBrowserTest {
 public:
  explicit ProtectedMediaBrowserTestBase(
      std::vector<base::test::FeatureRef> disabled = {})
      : enabled_(!content::IsPreTest()) {
    std::vector<base::test::FeatureRef> enabled;
    (enabled_ ? enabled : disabled).push_back(kProtectedMedia);
    features_.InitWithFeatures(enabled, disabled);
    server_.SetCertHostnames({"open.spotify.com", "accounts.spotify.com",
                              "elsewhere.example"});
    server_.RegisterRequestMonitor(base::BindRepeating(
        &ProtectedMediaBrowserTestBase::Record, base::Unretained(this)));
    server_.RegisterRequestHandler(base::BindRepeating(&Respond));
  }

  void SetUp() override {
    ASSERT_TRUE(server_.InitializeAndListen());
    if (enabled_) {
      g_ararat_attach_web_contents_observers = &AttachProtectedMediaUserAgent;
      g_ararat_populate_frame_binders = &PopulateProtectedMediaBinders;
      g_ararat_add_passwords_navigation_throttle =
          &AddProtectedMediaNavigationThrottle;
      GetProtectedMediaSources().hosts = {"open.spotify.com"};
      pages_.Install();
    }
    InProcessBrowserTest::SetUp();
  }

  void SetUpCommandLine(base::CommandLine* command_line) override {
    InProcessBrowserTest::SetUpCommandLine(command_line);
    command_line->AppendSwitchASCII(
        network::switches::kHostResolverRules,
        base::StrCat({"MAP *:443 ", server_.host_port_pair().ToString(),
                      ",EXCLUDE 127.0.0.1"}));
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
    content::CdmRegistry::GetInstance()->RegisterCdm(content::CdmInfo(
        kWidevineKeySystem, content::CdmInfo::Robustness::kSoftwareSecure,
        media::CdmCapability(
            {media::AudioCodec::kAAC},
            {{media::VideoCodec::kH264, media::VideoCodecInfo()}},
            {media::EncryptionScheme::kCenc},
            {media::CdmSessionType::kTemporary}, base::Version("1.0")),
        kWidevineCdmType));
    server_.StartAcceptingConnections();
  }

  void TearDownOnMainThread() override {
    EXPECT_TRUE(server_.ShutdownAndWaitUntilComplete());
    InProcessBrowserTest::TearDownOnMainThread();
  }

 protected:
  content::WebContents* tab(BrowserWindowInterface* in = nullptr) {
    return (in ? in : browser())->GetTabStripModel()->GetActiveWebContents();
  }

  void Open(std::string_view url, BrowserWindowInterface* in = nullptr) {
    ui_test_utils::NavigateToURLWithDisposition(
        in ? in : browser(), GURL(url), WindowOpenDisposition::kCurrentTab,
        ui_test_utils::BROWSER_TEST_WAIT_FOR_LOAD_STOP);
  }

  content::EvalJsResult Run(std::string_view script) {
    return content::EvalJs(tab(), base::StrCat({"(async () => {", script,
                                                "})()"}));
  }

  bool IsProtected() {
    return ProtectedMediaDocument::GetForCurrentDocument(
        tab()->GetPrimaryMainFrame());
  }

  bool WaitForUrl(std::string_view url) {
    return base::test::RunUntil([&] {
      return tab()->GetLastCommittedURL() == GURL(url) && !tab()->IsLoading();
    });
  }

  std::vector<Request> To(std::string_view url) {
    const GURL parsed(url);
    base::AutoLock lock(lock_);
    std::vector<Request> found;
    std::ranges::copy_if(requests_, std::back_inserter(found),
                         [&](const Request& request) {
                           return request.host == parsed.host() &&
                                  request.path == parsed.path();
                         });
    return found;
  }

  void ExpectNoNavigationOutsideSaysSafari() {
    base::AutoLock lock(lock_);
    for (const Request& request : requests_) {
      if (request.host != "open.spotify.com" &&
          (request.mode == "navigate" || request.mode.empty())) {
        EXPECT_NE(request.user_agent, kSafariUserAgent)
            << request.host << request.path;
      }
    }
  }

  static std::string Redirect(std::string_view from,
                              int code,
                              std::string_view to) {
    return base::StrCat({GURL(from).GetWithEmptyPath().spec(), "to?",
                         base::NumberToString(code), "&", to});
  }

  void AskForKey(std::string_view request) {
    ASSERT_TRUE(content::ExecJs(
        tab(), "void (window.asked = next(element, 'webkitneedkey'))"));
    pages_.Send(base::DictValue().Set("op", "needkey").Set(
        "data", base::Base64Encode(request)));
    EXPECT_EQ(Run("return text((await asked).initData)"), std::string(request));
  }

  void SubmitPost(std::string_view url) {
    EXPECT_TRUE(content::ExecJs(tab(), content::JsReplace(R"(
      const form = document.createElement('form');
      form.method = 'post';
      form.action = $1;
      document.body.append(form);
      form.submit();
    )", url)));
  }

  const bool enabled_;
  FakeProtectedMediaPages pages_;

 private:
  void Record(const net::test_server::HttpRequest& request) {
    auto header = [&request](const char* name) {
      auto it = request.headers.find(name);
      return it == request.headers.end() ? std::string() : it->second;
    };
    base::AutoLock lock(lock_);
    const GURL url = request.GetURL();
    requests_.push_back(
        {GURL("https://" + header("Host")).GetHost(), std::string(url.path()),
         request.method_string, header("User-Agent"), header("sec-ch-ua"),
         header("Sec-Fetch-Mode")});
  }

  static std::unique_ptr<net::test_server::HttpResponse> Respond(
      const net::test_server::HttpRequest& request) {
    const bool posted = request.method == net::test_server::METHOD_POST;
    auto response = std::make_unique<net::test_server::DelayedHttpResponse>(
        base::Milliseconds(posted ? 20 : 0));
    const GURL url = request.GetURL();
    if (url.path() == "/to") {
      const std::string query(url.query());
      const size_t split = query.find('&');
      int code = 0;
      base::StringToInt(query.substr(0, split), &code);
      response->set_code(static_cast<net::HttpStatusCode>(code));
      response->AddCustomHeader("Location", query.substr(split + 1));
      return response;
    }
    if (url.path() == "/ask.js") {
      response->set_content_type("text/javascript");
      response->set_content(kAsk);
      return response;
    }
    response->set_content_type("text/html");
    if (url.path() != GURL(kKept).path()) {
      response->AddCustomHeader("Cache-Control", "no-store");
    }
    response->AddCustomHeader("Access-Control-Allow-Origin", "*");
    response->set_content(kPage);
    return response;
  }

  base::test::ScopedFeatureList features_;
  std::unique_ptr<headless::HeadlessModeHandle> headless_;
  net::EmbeddedTestServer server_{net::EmbeddedTestServer::TYPE_HTTPS};
  base::Lock lock_;
  std::vector<Request> requests_ GUARDED_BY(lock_);
};

using ProtectedMediaPlaybackTest = ProtectedMediaBrowserTestBase;

IN_PROC_BROWSER_TEST_F(ProtectedMediaPlaybackTest, SaysSafariAndMakesACdm) {
  Open(kPlayer);
  ASSERT_TRUE(IsProtected());
  EXPECT_EQ(SpotifyPlaybackStatus(tab()), "player");
  EXPECT_EQ(Run("return navigator.userAgent"), kSafariUserAgent);
  ASSERT_EQ(To(kPlayer).size(), 1u);
  EXPECT_EQ(To(kPlayer)[0].user_agent, kSafariUserAgent);
  EXPECT_EQ(To(kPlayer)[0].brands, "");

  constexpr char kMakeKeys[] = R"(
    const access = await navigator.requestMediaKeySystemAccess('com.apple.fps', [{
      initDataTypes: ['skd'],
      audioCapabilities: [{contentType: 'audio/mp4; codecs="mp4a.40.2"'}],
    }]);
    return access.createMediaKeys().then((keys) => keys.constructor.name,
                                         (error) => error.name);
  )";
  EXPECT_EQ(Run(kMakeKeys), "MediaKeys");
  EXPECT_EQ(Run(R"(
    return navigator.requestMediaKeySystemAccess('com.widevine.alpha', [{
      audioCapabilities: [{contentType: 'audio/mp4; codecs="mp4a.40.2"'}],
    }]).then(() => 'yes', (error) => error.name);
  )"), "NotSupportedError");

  pages_.Uninstall();
  EXPECT_NE(Run(kMakeKeys), "MediaKeys");
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaPlaybackTest, PrivatePlaybackExplainsWhyOnlyOnThePlayerPage) {
  auto* window = CreateIncognitoBrowser();
  Open(kPlayer, window);
  EXPECT_EQ(SpotifyPlaybackStatus(tab(window)), "private");
  EXPECT_NE(content::EvalJs(tab(window), "navigator.userAgent"), kSafariUserAgent);
  EXPECT_EQ(content::EvalJs(tab(window), "typeof window.WebKitMediaKeys"), "undefined");
  Open(kLogin, window);
  EXPECT_TRUE(SpotifyPlaybackStatus(tab(window)).empty());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaPlaybackTest, OffersFairPlayAsSafariDoes) {
  Open(kPlayer);
  EXPECT_EQ(Run(R"(
    const audio = [{contentType: 'audio/mp4; codecs="mp4a.40.2"'}];
    const video = [{contentType: 'video/mp4; codecs="avc1.4d401f"'}];
    const seen = [];
    for (const config of [
           {initDataTypes: ['skd'], audioCapabilities: audio},
           {initDataTypes: ['sinf'], audioCapabilities: audio},
           {initDataTypes: ['cenc'], audioCapabilities: audio},
           {initDataTypes: ['cenc', 'sinf', 'skd'], audioCapabilities: audio},
           {initDataTypes: ['cenc'], audioCapabilities: audio,
            videoCapabilities: video},
           {initDataTypes: ['keyids'], audioCapabilities: audio}]) {
      seen.push(await navigator
          .requestMediaKeySystemAccess('com.apple.fps', [config])
          .then((access) => access.getConfiguration().initDataTypes.join('+'),
                (error) => error.name));
    }
    return seen.join();
  )"), "skd,sinf,cenc,cenc+sinf+skd,cenc,NotSupportedError");
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaPlaybackTest, KeyRequestsArriveOnce) {
  Open(kPlayer);
  EXPECT_EQ(Run(R"(
    const seen = [];
    for (const inDocument of [true, false]) {
      const element = video(inDocument);
      const requests = [];
      element.addEventListener('webkitneedkey',
                               (e) => requests.push(text(e.initData)));
      element.onwebkitneedkey = (e) => requests.push('on ' + text(e.initData));
      element.addEventListener('encrypted', (e) => {
        if (e.isTrusted) requests.push('raw ' + text(e.initData));
      });
      element.addEventListener('encrypted', (e) => {
        if (e.isTrusted) {
          element.dispatchEvent(new MediaEncryptedEvent('encrypted', {
            initDataType: 'skd', initData: new Uint8Array([1]).buffer}));
        }
      });
      await load(element);
      await new Promise((resolve) => setTimeout(resolve, 200));
      seen.push(requests.join());
    }
    return seen.join(' | ');
  )"), "skd://key-1,on skd://key-1,raw skd://key-1 | "
       "skd://key-2,on skd://key-2,raw skd://key-2");
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaPlaybackTest, KeysGoThereAndBack) {
  Open(kPlayer);
  EXPECT_EQ(Run(R"(
    window.element = video(false);
    const request = await load(element);
    window.keys = new WebKitMediaKeys('com.apple.fps.1_0');
    element.webkitSetMediaKeys(keys);
    window.first = start(keys, request + '\x00\x01\xfe\xff certificate');
    await next(first, 'webkitkeymessage');
    first.update(bytes('ckc \x00\x01\xfe\xff'));
    await next(first, 'webkitkeyadded');
    await element.play();
    return [...first.seen, first.keySystem, element.webkitKeys === keys,
            element.mediaKeys].join();
  )"), "message:spc-1,added,com.apple.fps.1_0,true,");
  EXPECT_EQ(pages_.Count("create"), 1);
  EXPECT_EQ(pages_.Count("update"), 1);
  constexpr std::string_view kBytes("\x00\x01\xfe\xff", 4);
  const std::string first = *pages_.Last("create").FindString("session");
  EXPECT_EQ(*pages_.Last("create").FindString("keySystem"),
            "com.apple.fps.1_0");
  EXPECT_EQ(*pages_.Last("create").FindString("data"),
            base::Base64Encode(
                base::StrCat({"skd://key-1", kBytes, " certificate"})));
  EXPECT_EQ(*pages_.Last("update").FindString("session"), first);
  EXPECT_EQ(*pages_.Last("update").FindString("data"),
            base::Base64Encode(base::StrCat({"ckc ", kBytes})));

  AskForKey("skd://second");
  EXPECT_EQ(Run(R"(
    window.second = start(keys, 'skd://second');
    await next(second, 'webkitkeymessage');
    second.update(bytes('second ckc'));
    await next(second, 'webkitkeyadded');
    return [...first.seen, ...second.seen].join();
  )"), "message:spc-1,added,message:spc-2,added");
  const std::string second = *pages_.Last("create").FindString("session");
  EXPECT_NE(first, second);
  EXPECT_EQ(*pages_.Last("update").FindString("session"), second);
  EXPECT_EQ(*pages_.Last("update").FindString("data"),
            base::Base64Encode("second ckc"));
  EXPECT_EQ(Run(R"(
    first.update(bytes('renewed'));
    await next(first, 'webkitkeyadded');
    return [...first.seen, ...second.seen].join();
  )"), "message:spc-1,added,added,message:spc-2,added");
  EXPECT_EQ(*pages_.Last("update").FindString("session"), first);
  EXPECT_EQ(pages_.Last("rate").FindDouble("rate"), 1);
  EXPECT_TRUE(base::test::RunUntil([&] { return tab()->IsCurrentlyAudible(); }));
}

class ProtectedMediaEventsTest : public ProtectedMediaBrowserTestBase {
 public:
  void SetUpOnMainThread() override {
    ProtectedMediaBrowserTestBase::SetUpOnMainThread();
    Open(kPlayer);
    ASSERT_EQ(Run(R"(
      window.element = video(false);
      window.keys = new WebKitMediaKeys('com.apple.fps.1_0');
      element.webkitSetMediaKeys(keys);
      window.first = start(keys, await load(element));
      await next(first, 'webkitkeymessage');
      return first.seen.join();
    )"), "message:spc-1");
  }
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest, TheNextTrackInTheSameElement) {
  EXPECT_EQ(Run(R"(
    const request = await load(element);
    first.update(bytes('late'));
    await next(first, 'webkitkeyerror');
    const second = start(keys, request);
    await next(second, 'webkitkeymessage');
    second.update(bytes('ckc'));
    await next(second, 'webkitkeyadded');
    return [request, ...first.seen, ...second.seen, element.error].join();
  )"), "skd://key-2,message:spc-1,error,message:spc-2,added,");
  EXPECT_EQ(pages_.Count("update"), 1);
  EXPECT_EQ(pages_.created(), 1);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest, AnotherElementTakesOver) {
  EXPECT_EQ(Run(R"(
    const other = video(true);
    await element.play();
    const seen = [];
    for (const target of [element, other]) {
      for (const type of ['pause', 'ended', 'error'])
        target.addEventListener(type, () => seen.push(type));
    }
    const paused = Promise.race([next(element, 'pause'), next(element, 'error')]);
    await load(other);
    await other.play();
    if ((await paused).type !== 'pause') return 'error';
    const firstPaused = element.paused && !element.ended && !element.error &&
        element.readyState === element.HAVE_NOTHING &&
        element.networkState === element.NETWORK_IDLE && !other.paused &&
        !other.error;
    const secondPaused = next(other, 'pause');
    await element.play();
    await secondPaused;
    return [firstPaused, other.paused && !other.ended && !other.error,
            !element.paused && !element.error, ...seen].join();
  )"), "true,true,true,pause,pause");
  EXPECT_EQ(pages_.Count("load"), 3);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest,
                       ASessionMadeWhileTheTrackChangesIsRefused) {
  const int before = pages_.Count("create");
  EXPECT_EQ(Run(R"(
    let release;
    const gate = new Promise((resolve) => release = resolve);
    const create = MediaKeySystemAccess.prototype.createMediaKeys;
    MediaKeySystemAccess.prototype.createMediaKeys = async function() {
      await gate;
      return create.call(this);
    };
    const slow = new WebKitMediaKeys('com.apple.fps.1_0');
    const old = await load(element);
    const late = start(slow, old);
    const request = await load(element);
    release();
    await next(late, 'webkitkeyerror');
    const current = start(slow, request);
    await next(current, 'webkitkeymessage');
    return [request, ...late.seen, ...current.seen].join();
  )"), "skd://key-3,error,message:spc-2");
  EXPECT_EQ(pages_.Count("create"), before + 1);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest,
                       ASessionMadeWhileTheSameTrackRestartsIsRefused) {
  pages_.key = "skd://same";
  const int before = pages_.Count("create");
  EXPECT_EQ(Run(R"(
    let release;
    const gate = new Promise((resolve) => release = resolve);
    const create = MediaKeySystemAccess.prototype.createMediaKeys;
    MediaKeySystemAccess.prototype.createMediaKeys = async function() {
      await gate;
      return create.call(this);
    };
    const slow = new WebKitMediaKeys('com.apple.fps.1_0');
    const old = await load(element);
    const late = start(slow, old + ' old');
    const request = await load(element);
    release();
    await Promise.race([next(late, 'webkitkeyerror'),
                        next(late, 'webkitkeymessage')]);
    const current = start(slow, request + ' new');
    await Promise.race([next(current, 'webkitkeyerror'),
                        next(current, 'webkitkeymessage')]);
    return [old === request, ...late.seen, ...current.seen].join();
  )"), "true,error,message:spc-2");
  EXPECT_EQ(pages_.Count("create"), before + 1);
  EXPECT_EQ(*pages_.Last("create").FindString("data"),
            base::Base64Encode("skd://same new"));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest,
                       ASessionTakesTheKeyRequestItsDataNames) {
  AskForKey("skd://a");
  AskForKey("skd://a/longer");
  EXPECT_EQ(Run(R"(
    const seen = [];
    for (const data of ['skd://a/longer', 'skd://a and more', 'skd://a',
                        'skd://unknown']) {
      const session = start(keys, data);
      await Promise.race([next(session, 'webkitkeyerror'),
                          next(session, 'webkitkeymessage')]);
      seen.push(...session.seen);
    }
    return seen.join();
  )"), "message:spc-2,message:spc-3,error,error");
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest, KeysAreExchangedInOneLoad) {
  const base::DictValue first = pages_.Last("create").Clone();
  AskForKey("skd://second");
  EXPECT_EQ(Run(R"(
    window.otherKeys = new WebKitMediaKeys('com.apple.fps.1_0');
    element.webkitSetMediaKeys(otherKeys);
    const exchanged = element.webkitKeys === otherKeys;
    const second = start(otherKeys, 'skd://second');
    await next(second, 'webkitkeymessage');
    first.update(bytes('ckc'));
    await next(first, 'webkitkeyadded');
    second.update(bytes('ckc'));
    await next(second, 'webkitkeyadded');
    return [exchanged, ...first.seen, ...second.seen, element.error].join();
  )"), "true,message:spc-1,added,message:spc-2,added,");
  EXPECT_NE(*pages_.Last("create").FindString("cdm"), *first.FindString("cdm"));
  EXPECT_EQ(pages_.Last("create").FindInt("generation"),
            first.FindInt("generation"));
  EXPECT_EQ(pages_.Count("load"), 1);
  EXPECT_EQ(pages_.Count("close"), 0);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest, KeysAreRemovedAndExchanged) {
  const std::string first_keys = *pages_.Last("create").FindString("cdm");
  EXPECT_EQ(Run(R"(
    element.webkitSetMediaKeys(null);
    const removed = element.webkitKeys;
    window.otherKeys = new WebKitMediaKeys('com.apple.fps.1_0');
    element.webkitSetMediaKeys(otherKeys);
    const exchanged = element.webkitKeys === otherKeys;
    first.update(bytes('ckc'));
    await next(first, 'webkitkeyadded');
    const second = start(otherKeys, await load(element));
    await next(second, 'webkitkeymessage');
    return [removed, exchanged, ...second.seen, element.error].join();
  )"), ",true,message:spc-2,");
  EXPECT_NE(*pages_.Last("create").FindString("cdm"), first_keys);
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest, WebKitEndsAndTheTrackReloads) {
  pages_.Crash();
  ASSERT_TRUE(base::test::RunUntil([&] { return SpotifyPlaybackStatus(tab()) == "stopped"; }));
  EXPECT_EQ(Run(R"(
    if (!element.error) await next(element, 'error');
    first.update(bytes('late'));
    await next(first, 'webkitkeyerror');
    const again = start(keys, await load(element));
    await next(again, 'webkitkeymessage');
    return [...first.seen, ...again.seen, element.error].join();
  )"), "message:spc-1,error,message:spc-2,");
  EXPECT_EQ(pages_.created(), 2);
  EXPECT_EQ(SpotifyPlaybackStatus(tab()), "stopped");
  pages_.Send(base::DictValue().Set("op", "state").Set("time", 0.25)
                  .Set("rate", 1.0).Set("enough", true));
  EXPECT_TRUE(base::test::RunUntil([&] { return SpotifyPlaybackStatus(tab()) == "player"; }));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest, ACrashedTabHasNoPage) {
  content::ScopedAllowRendererCrashes allow(
      tab()->GetPrimaryMainFrame()->GetProcess());
  content::CrashTab(tab());
  EXPECT_FALSE(pages_.alive());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest, OnePageForTheDocument) {
  EXPECT_EQ(Run(R"(
    for (let i = 0; i < 5; ++i) await load(i % 2 ? element : video(false));
    return 'done';
  )"), "done");
  EXPECT_EQ(pages_.created(), 1);
  Open(kElsewhere);
  EXPECT_TRUE(base::test::RunUntil([&] { return !pages_.alive(); }));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaEventsTest, TwoProfilesPlayApart) {
  ProfileManager* manager = g_browser_process->profile_manager();
  Profile& profile = profiles::testing::CreateProfileSync(
      manager, manager->GenerateNextProfileDirectoryPath());
  FakeProtectedMediaPages others;
  SetProtectedMediaPageFactory(base::BindLambdaForTesting(
      [&](content::BrowserContext* context, ProtectedMediaPage::Client* client) {
        return (context == &profile ? others : pages_).Create(client);
      }));
  BrowserWindowInterface* window = CreateBrowser(&profile);
  Open(kPlayer, window);
  EXPECT_EQ(content::EvalJs(tab(window), R"((async () => {
    window.element = video(false);
    window.keys = new WebKitMediaKeys('com.apple.fps.1_0');
    window.first = start(keys, await load(element));
    await next(first, 'webkitkeymessage');
    await element.play();
    return [navigator.userAgent, ...first.seen].join('|');
  })())"), base::StrCat({kSafariUserAgent, "|message:spc-1"}));
  EXPECT_EQ(pages_.created(), 1);
  EXPECT_EQ(others.created(), 1);
  EXPECT_EQ(pages_.Count("create"), 1);
  EXPECT_EQ(others.Count("create"), 1);

  others.Crash();
  EXPECT_TRUE(base::test::RunUntil([&] { return !others.alive(); }));
  EXPECT_TRUE(pages_.alive());
  EXPECT_EQ(Run(R"(
    first.update(bytes('ckc'));
    await next(first, 'webkitkeyadded');
    await element.play();
    return [...first.seen, element.error].join();
  )"), "message:spc-1,added,");
  EXPECT_EQ(others.Count("update"), 0);
  CloseBrowserSynchronously(window);
}

struct Retry {
  const char* name;
  int wait;
  bool in_worker;
};

class ProtectedMediaTrialTest : public ProtectedMediaBrowserTestBase,
                                public testing::WithParamInterface<Retry> {
 public:
  void SetUpOnMainThread() override {
    {
      base::ScopedAllowBlockingForTesting allow;
      ASSERT_TRUE(folder_.CreateUniqueTempDir());
    }
    ProtectedMediaRecord::Start(folder_.GetPath().Append("record.txt"),
                                "engine");
    ProtectedMediaBrowserTestBase::SetUpOnMainThread();
  }
  void TearDownOnMainThread() override {
    ProtectedMediaRecord::Stop();
    ProtectedMediaBrowserTestBase::TearDownOnMainThread();
  }

 protected:
  size_t Licenses() { return To("https://open.spotify.com/to").size(); }

  void Rest(base::TimeDelta time) {
    base::RunLoop loop;
    base::SequencedTaskRunner::GetCurrentDefault()->PostDelayedTask(
        FROM_HERE, loop.QuitClosure(), time);
    loop.Run();
  }

  void AskUntilAnswered() {
    content::ExecuteScriptAsync(
        tab(), content::JsReplace(R"((async () => {
      const element = video(true);
      const session = start(new WebKitMediaKeys('com.apple.fps.1_0'),
                            await load(element));
      await next(session, 'webkitkeymessage');
      const src = '/ask.js?' + $1;
      if ($2) {
        window.worker = new Worker(src);
      } else {
        document.body.append(
            Object.assign(document.createElement('script'), {src}));
      }
    })())",
                                  GetParam().wait, GetParam().in_worker));
  }

 private:
  base::ScopedTempDir folder_;
};

IN_PROC_BROWSER_TEST_P(ProtectedMediaTrialTest,
                       ASiteThatAsksAgainIsClosedAtTheFirstRefusal) {
  content::ScopedAllowRendererCrashes allow;
  Open(kPlayer);
  AskUntilAnswered();
  EXPECT_TRUE(base::test::RunUntil([&] { return tab()->IsCrashed(); }));
  const size_t asked = Licenses();
  Rest(base::Seconds(2));
  EXPECT_EQ(Licenses(), asked);
  GTEST_LOG_(INFO) << "The server saw " << asked << " license requests";
  EXPECT_GE(asked, 1u);
  EXPECT_LE(asked, GetParam().wait > 0 ? 1u : 2u);
  EXPECT_FALSE(pages_.alive());
}

INSTANTIATE_TEST_SUITE_P(
    ,
    ProtectedMediaTrialTest,
    testing::Values(Retry("AtOnce", 0, false),
                    Retry("After50Milliseconds", 50, false),
                    Retry("AtOnceInAWorker", 0, true),
                    Retry("After50MillisecondsInAWorker", 50, true)),
    [](const testing::TestParamInfo<Retry>& info) { return info.param.name; });

using ProtectedMediaRedirectTest = ProtectedMediaBrowserTestBase;

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest, IntoThePlayerLoadsItAgain) {
  const int entries = tab()->GetController().GetEntryCount();
  Open(Redirect(kElsewhere, 302, kPlayer));
  ASSERT_TRUE(base::test::RunUntil([&] { return IsProtected(); }));
  EXPECT_EQ(Run("return navigator.userAgent"), kSafariUserAgent);
  ASSERT_EQ(To(kPlayer).size(), 2u);
  EXPECT_NE(To(kPlayer)[0].user_agent, kSafariUserAgent);
  EXPECT_EQ(To(kPlayer)[1].user_agent, kSafariUserAgent);
  EXPECT_EQ(tab()->GetController().GetEntryCount(), entries + 1);
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest, OutOfThePlayerByGet) {
  Open(kPlayer);
  ASSERT_TRUE(content::ExecJs(
      tab(), content::JsReplace("location.href = $1",
                                Redirect(kPlayer, 302, kLogin))));
  ASSERT_TRUE(WaitForUrl(kLogin));
  EXPECT_FALSE(IsProtected());
  EXPECT_NE(Run("return navigator.userAgent"), kSafariUserAgent);
  EXPECT_EQ(To(kLogin).size(), 1u);
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest, OutOfThePlayerByPost302) {
  Open(kPlayer);
  SubmitPost(Redirect(kPlayer, 302, kLogin));
  ASSERT_TRUE(WaitForUrl(kLogin));
  ASSERT_EQ(To(kLogin).size(), 1u);
  EXPECT_EQ(To(kLogin)[0].method, "GET");
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest, OutOfThePlayerByPost307) {
  Open(kPlayer);
  SubmitPost(Redirect(kPlayer, 307, kLogin));
  ASSERT_TRUE(base::test::RunUntil([&] {
    return !To("https://open.spotify.com/to").empty() && !tab()->IsLoading();
  }));
  EXPECT_EQ(Run("return location.href"), kPlayer);
  EXPECT_TRUE(IsProtected());
  EXPECT_TRUE(To(kLogin).empty());
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest, IntoThePlayerByPost) {
  Open(kLogin);
  SubmitPost(Redirect(kLogin, 302, kPlayer));
  ASSERT_TRUE(base::test::RunUntil([&] { return IsProtected(); }));
  EXPECT_EQ(To(kPlayer).size(), 2u);

  Open(kLogin);
  SubmitPost(Redirect(kLogin, 307, kPlayer));
  ASSERT_TRUE(WaitForUrl(kPlayer));
  EXPECT_FALSE(IsProtected());
  ASSERT_EQ(To(kPlayer).size(), 3u);
  EXPECT_EQ(To(kPlayer)[2].method, "POST");
  EXPECT_NE(To(kPlayer)[2].user_agent, kSafariUserAgent);
  EXPECT_NE(Run("return navigator.userAgent"), kSafariUserAgent);
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest, ToTheLoginPageAndBack) {
  Open(Redirect(kPlayer, 302, Redirect(kLogin, 302, kPlayer)));
  ASSERT_TRUE(base::test::RunUntil([&] { return IsProtected(); }));
  EXPECT_EQ(tab()->GetLastCommittedURL(), GURL(kPlayer));
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest, FramesOfThePlayer) {
  Open(kPlayer);
  EXPECT_EQ(Run(content::JsReplace(R"(
    for (const url of [$1, $2, $3]) {
      const frame = document.createElement('iframe');
      frame.src = url;
      document.body.append(frame);
      await next(frame, 'load');
    }
    return 'done';
  )", Redirect(kPlayer, 302, "https://elsewhere.example/redirected"),
      "https://elsewhere.example/direct", "https://open.spotify.com/frame")),
      "done");
  ASSERT_TRUE(base::test::RunUntil([&] {
    return !To("https://elsewhere.example/redirected").empty();
  }));
  EXPECT_EQ(To("https://elsewhere.example/direct").size(), 1u);
  ASSERT_EQ(To("https://open.spotify.com/frame").size(), 1u);
  EXPECT_EQ(To("https://open.spotify.com/frame")[0].user_agent,
            kSafariUserAgent);
  EXPECT_TRUE(IsProtected());
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest, BackForwardAndReload) {
  Open(kElsewhere);
  Open(kPlayer);
  Open(kLogin);
  content::TestNavigationObserver back(tab());
  tab()->GetController().GoBack();
  back.Wait();
  EXPECT_TRUE(IsProtected());
  EXPECT_EQ(Run("return navigator.userAgent"), kSafariUserAgent);
  content::TestNavigationObserver reload(tab());
  tab()->GetController().Reload(content::ReloadType::NORMAL, false);
  reload.Wait();
  EXPECT_TRUE(IsProtected());
  content::TestNavigationObserver again(tab());
  tab()->GetController().GoBack();
  again.Wait();
  EXPECT_FALSE(IsProtected());
  EXPECT_NE(Run("return navigator.userAgent"), kSafariUserAgent);
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest,
                       WhatThePlayerFetchesSaysSafariAndItsFramesDoNot) {
  Open(kPlayer);
  EXPECT_EQ(Run(R"(
    await fetch('https://elsewhere.example/fetch');
    const image = new Image();
    image.src = 'https://elsewhere.example/image';
    await next(image, 'error');
    const worker = new Worker(URL.createObjectURL(new Blob([
        `fetch('https://elsewhere.example/worker').then(() => postMessage(1));`])));
    await next(worker, 'message');
    for (const url of ['https://elsewhere.example/frame',
                       'https://accounts.spotify.com/frame']) {
      const frame = document.createElement('iframe');
      frame.src = url;
      document.body.append(frame);
      await next(frame, 'load');
    }
    return 'done';
  )"), "done");
  ASSERT_TRUE(content::ExecJs(content::ChildFrameAt(tab(), 0),
                              "fetch('https://elsewhere.example/from-frame')"));
  for (const char* url :
       {"https://elsewhere.example/fetch", "https://elsewhere.example/image",
        "https://elsewhere.example/worker"}) {
    ASSERT_EQ(To(url).size(), 1u) << url;
    EXPECT_NE(To(url)[0].mode, "navigate") << url;
    EXPECT_EQ(To(url)[0].user_agent, kSafariUserAgent) << url;
  }
  for (const char* url : {"https://elsewhere.example/frame",
                          "https://accounts.spotify.com/frame"}) {
    ASSERT_EQ(To(url).size(), 1u) << url;
    EXPECT_EQ(To(url)[0].mode, "navigate") << url;
    EXPECT_NE(To(url)[0].user_agent, kSafariUserAgent) << url;
  }
  ASSERT_EQ(To("https://elsewhere.example/from-frame").size(), 1u);
  EXPECT_NE(To("https://elsewhere.example/from-frame")[0].user_agent,
            kSafariUserAgent);
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest,
                       TheBackForwardCacheKeepsThePlayer) {
  Open(kKept);
  ASSERT_TRUE(IsProtected());
  ASSERT_TRUE(content::ExecJs(tab(), "window.mark = 'the same document'"));
  Open(kElsewhere);
  content::TestNavigationObserver back(tab());
  tab()->GetController().GoBack();
  back.Wait();
  ASSERT_TRUE(content::WaitForLoadStop(tab()));
  EXPECT_EQ(Run("return window.mark ?? 'another document'"),
            "the same document");
  EXPECT_EQ(Run("return navigator.userAgent"), kSafariUserAgent);
  EXPECT_TRUE(IsProtected());
  EXPECT_EQ(To(kKept).size(), 1u);
  ExpectNoNavigationOutsideSaysSafari();
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest,
                       ABlobOfThePlayerIsNotLoadedAgain) {
  Open(kPlayer);
  content::TestNavigationObserver opened(tab());
  ASSERT_TRUE(content::ExecJs(tab(), R"(
    location.href = URL.createObjectURL(
        new Blob(['<title>a blob</title>'], {type: 'text/html'}));
  )"));
  opened.Wait();
  EXPECT_TRUE(content::WaitForLoadStop(tab()));
  EXPECT_TRUE(tab()->GetLastCommittedURL().SchemeIsBlob());
  EXPECT_EQ(tab()->GetTitle(), u"a blob");
  EXPECT_FALSE(IsProtected());
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest,
                       ARestoredTabForgetsThatItSaidSafari) {
  Open(kPlayer);
  std::vector<sessions::SerializedNavigationEntry> history = {
      sessions::ContentSerializedNavigationBuilder::FromNavigationEntry(
          0, tab()->GetController().GetLastCommittedEntry())};
  ASSERT_TRUE(history[0].is_overriding_user_agent());
  pages_.Uninstall();
  DropUserAgentOverrides(history, tab()->GetBrowserContext());
  content::WebContents* restored = chrome::AddRestoredTab(
      browser(), history, 1, 0, std::string(), std::nullopt, true, false,
      base::TimeTicks::Now(), base::Time::Now(), nullptr,
      sessions::SerializedUserAgentOverride(), {}, true, std::nullopt);
  ASSERT_TRUE(content::WaitForLoadStop(restored));
  EXPECT_EQ(restored->GetLastCommittedURL(), GURL(kPlayer));
  ASSERT_EQ(To(kPlayer).size(), 2u);
  EXPECT_NE(To(kPlayer)[1].user_agent, kSafariUserAgent);
  EXPECT_NE(To(kPlayer)[1].brands, "");
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest,
                       ForgettingKeepsWhatHistoryEntriesShare) {
  Open(kPlayer);
  const int first = tab()->GetController().GetLastCommittedEntryIndex();
  ASSERT_TRUE(content::ExecJs(tab(), R"((async () => {
    const frame = document.createElement('iframe');
    document.body.append(frame);
    for (const path of ['one', 'two', 'three']) {
      frame.src = 'https://open.spotify.com/' + path;
      await next(frame, 'load');
      await new Promise(done => setTimeout(done));
    }
  })())"));
  const int last = tab()->GetController().GetEntryCount() - 1;
  ASSERT_EQ(last, first + 2);
  std::vector<sessions::SerializedNavigationEntry> history;
  for (int i = first; i <= last; ++i) {
    history.push_back(
        sessions::ContentSerializedNavigationBuilder::FromNavigationEntry(
            i - first, tab()->GetController().GetEntryAtIndex(i)));
    ASSERT_TRUE(history.back().is_overriding_user_agent());
  }
  const std::vector<sessions::SerializedNavigationEntry> before = history;
  DropUserAgentOverrides(history, tab()->GetBrowserContext());
  for (size_t i = 0; i < history.size(); ++i) {
    SCOPED_TRACE(i);
    EXPECT_FALSE(history[i].is_overriding_user_agent());
    EXPECT_EQ(history[i].virtual_url(), before[i].virtual_url());
    EXPECT_EQ(history[i].encoded_page_state(), before[i].encoded_page_state());
  }
}

class ProtectedMediaPrerenderTest : public ProtectedMediaBrowserTestBase {
 protected:
  content::test::PrerenderTestHelper prerender_{base::BindLambdaForTesting(
      [this] { return tab(); })};
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaPrerenderTest,
                       APlayerDrawnAheadIsLoadedAgainAsSafari) {
  Open(kElsewhere);
  const ui::PageTransition typed = ui::PageTransitionFromInt(
      ui::PAGE_TRANSITION_TYPED | ui::PAGE_TRANSITION_FROM_ADDRESS_BAR);
  const auto ahead = prerender_.AddEmbedderTriggeredPrerenderAsync(
      GURL(kPlayer), content::PreloadingTriggerType::kEmbedder,
      "DirectURLInput", typed);
  ASSERT_TRUE(ahead);
  prerender_.WaitForPrerenderLoadCompletion(GURL(kPlayer));
  ASSERT_EQ(To(kPlayer).size(), 1u);
  EXPECT_NE(To(kPlayer)[0].user_agent, kSafariUserAgent);

  content::TestActivationManager activation(tab(), GURL(kPlayer));
  prerender_.NavigatePrimaryPageAsync(GURL(kPlayer), typed);
  activation.WaitForNavigationFinished();
  EXPECT_TRUE(activation.was_activated());
  ASSERT_TRUE(
      base::test::RunUntil([&] { return To(kPlayer).size() == 2u; }));
  ASSERT_TRUE(WaitForUrl(kPlayer));
  EXPECT_EQ(To(kPlayer)[1].user_agent, kSafariUserAgent);
  EXPECT_TRUE(IsProtected());
  EXPECT_EQ(Run("return navigator.userAgent + typeof WebKitMediaKeys"),
            base::StrCat({kSafariUserAgent, "function"}));
}

class GoesOnAtCommit : public content::WebContentsObserver {
 public:
  GoesOnAtCommit(content::WebContents* contents, GURL to)
      : content::WebContentsObserver(contents), to_(std::move(to)) {}

  void RenderFrameHostChanged(content::RenderFrameHost* old_frame,
                              content::RenderFrameHost* new_frame) override {
    if (!gone_ && !new_frame->GetParent()) {
      gone_ = true;
      base::SequencedTaskRunner::GetCurrentDefault()->PostTask(
          FROM_HERE, base::BindLambdaForTesting([this] {
            web_contents()->GetController().LoadURL(
                to_, content::Referrer(), ui::PAGE_TRANSITION_TYPED, "");
          }));
    }
  }

  bool gone() const { return gone_; }

 private:
  const GURL to_;
  bool gone_ = false;
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaRedirectTest,
                       TheUsersNextNavigationIsNotReplacedByTheReload) {
  Open(kElsewhere);
  GoesOnAtCommit user(tab(), GURL(kLogin));
  ASSERT_TRUE(content::ExecJs(
      tab(), content::JsReplace("location.href = $1",
                                Redirect(kElsewhere, 302, kPlayer))));
  ASSERT_TRUE(base::test::RunUntil([&] { return user.gone(); }));
  EXPECT_TRUE(WaitForUrl(kLogin));
  EXPECT_EQ(To(kPlayer).size(), 1u);
  EXPECT_EQ(To(kLogin).size(), 1u);
}

class ProtectedMediaElsewhereTest : public ProtectedMediaBrowserTestBase {
 public:
  ProtectedMediaElsewhereTest()
      : ProtectedMediaBrowserTestBase(
            {features::kRenderDocument, features::kBackForwardCache,
             features::kOriginKeyedProcessesByDefault}) {}

  void SetUpOnMainThread() override {
    ProtectedMediaBrowserTestBase::SetUpOnMainThread();
    recorder_ = std::make_unique<ukm::TestAutoSetUkmRecorder>();
  }

  void TearDownOnMainThread() override {
    recorder_.reset();
    ProtectedMediaBrowserTestBase::TearDownOnMainThread();
  }

  int RecordedKeyRequests() {
    using Usage = ukm::builders::Media_EME_Usage;
    constexpr int kGenerateRequest = 4;
    return std::ranges::count_if(
        recorder_->GetEntriesByName(Usage::kEntryName), [](const auto& entry) {
          const int64_t* api =
              ukm::TestUkmRecorder::GetEntryMetric(entry, Usage::kApiName);
          return api && *api == kGenerateRequest;
        });
  }

  base::DictValue Look(const content::ToRenderFrameHost& frame,
                       std::string_view url) {
    const int recorded = RecordedKeyRequests();
    const content::EvalJsResult result = content::EvalJs(frame, kFingerprint);
    EXPECT_TRUE(base::test::RunUntil(
        [&] { return RecordedKeyRequests() > recorded; }));
    EXPECT_EQ(RecordedKeyRequests(), recorded + 1) << url;
    EXPECT_TRUE(result.is_ok()) << result;
    std::optional<base::DictValue> found = base::JSONReader::ReadDict(
        result.ExtractString(), base::JSON_PARSE_RFC);
    const std::vector<Request> requests = To(url);
    EXPECT_FALSE(requests.empty()) << url;
    if (!found || requests.empty()) {
      return {};
    }
    for (const char* answer : {" request", " order"}) {
      std::string unknown =
          *found->FindString(base::StrCat({"unheard-of", answer}));
      base::ReplaceSubstringsAfterOffset(&unknown, 0, "unheard-of", "skd");
      EXPECT_EQ(*found->FindString(base::StrCat({"skd", answer})), unknown)
          << url;
    }
    EXPECT_EQ(*found->FindString("skd order"), "refused,next") << url;
    found->Set("User-Agent header", requests.back().user_agent);
    found->Set("sec-ch-ua header", requests.back().brands);
    return std::move(*found);
  }

  base::DictValue LookEverywhere() {
    base::DictValue places;
    Open(kElsewhere);
    places.Set("another site", Look(tab(), kElsewhere));

    Open(kPlayer);
    EXPECT_EQ(IsProtected(), enabled_);
    if (!enabled_) {
      EXPECT_TRUE(SpotifyPlaybackStatus(tab()).empty());
      EXPECT_EQ(Look(tab(), kPlayer), places.FindDict("another site")->Clone());
      EXPECT_EQ(Run("return typeof window.WebKitMediaKeys"), "undefined");
      EXPECT_EQ(pages_.created(), 0);
    }
    EXPECT_TRUE(content::ExecJs(tab(), content::JsReplace(R"((async () => {
      const frame = document.createElement('iframe');
      frame.allow = 'encrypted-media';
      frame.src = $1;
      document.body.append(frame);
      await next(frame, 'load');
    })())", "https://elsewhere.example/frame")));
    places.Set("another site's frame in the player",
               Look(content::ChildFrameAt(tab(), 0),
                    "https://elsewhere.example/frame"));

    EXPECT_EQ(Run(R"(
      if (!window.WebKitMediaKeys) return 'nothing to use';
      const element = video(false);
      const session = start(new WebKitMediaKeys('com.apple.fps.1_0'),
                            await load(element));
      await next(session, 'webkitkeymessage');
      return session.seen.join();
    )"), enabled_ ? "message:spc-1" : "nothing to use");
    const content::GlobalRenderFrameHostId player =
        tab()->GetPrimaryMainFrame()->GetGlobalId();
    EXPECT_TRUE(
        content::ExecJs(tab(), content::JsReplace("location.href = $1", kLogin)));
    EXPECT_TRUE(WaitForUrl(kLogin));
    EXPECT_EQ(tab()->GetPrimaryMainFrame()->GetGlobalId(), player);
    places.Set("the player's frame after it", Look(tab(), kLogin));

    BrowserWindowInterface* private_window = CreateIncognitoBrowser();
    Open(kPlayer, private_window);
    EXPECT_EQ(SpotifyPlaybackStatus(tab(private_window)), enabled_ ? "private" : "");
    places.Set("the player in a private window",
               Look(tab(private_window), kPlayer));
    return places;
  }

  static base::FilePath File() {
    return base::PathService::CheckedGet(chrome::DIR_USER_DATA)
        .AppendASCII("elsewhere.json");
  }

 private:
  std::unique_ptr<ukm::TestAutoSetUkmRecorder> recorder_;
};

class ProtectedMediaCallersTest : public ProtectedMediaBrowserTestBase {
 public:
  void OpenWithChild() {
    Open(kPlayer);
    ASSERT_TRUE(content::ExecJs(tab(), R"((async () => {
      const frame = document.createElement('iframe');
      frame.allow = 'encrypted-media';
      frame.src = 'https://open.spotify.com/frame';
      document.body.append(frame);
      await next(frame, 'load');
    })())"));
  }

  std::string Ask(const content::ToRenderFrameHost& frame,
                  std::string_view owner,
                  int32_t world = content::ISOLATED_WORLD_ID_GLOBAL) {
    return content::EvalJs(
               frame,
               base::StrCat({"(async () => {", kKeyRequests,
                             "const keys = await keysOf(", owner, R"();
      const seen = [];
      for (const call of [
          (type) => keys.createSession().generateRequest(type, data),
          (type) => Promise.resolve().then(
              () => keys.createSession().generateRequest(type, data)),
          (type) => MediaKeySession.prototype.generateRequest.call(
              keys.createSession(), type, data)]) {
        seen.push((await answers(call)).join(' | '));
      }
      return seen.join('\n');
    })())"}),
               content::EXECUTE_SCRIPT_DEFAULT_OPTIONS, world)
        .ExtractString();
  }

  std::string AskAsOthers() {
    content::RenderFrameHost* child = content::ChildFrameAt(tab(), 0);
    return base::JoinString(
        {Ask(child, "window"), Ask(child, "parent"),
         Ask(tab(), "frames[0]"),
         Ask(tab(), "window", content::ISOLATED_WORLD_ID_CONTENT_END)},
        "\n");
  }

  static base::FilePath File() {
    return base::PathService::CheckedGet(chrome::DIR_USER_DATA)
        .AppendASCII("callers.txt");
  }
};

IN_PROC_BROWSER_TEST_F(ProtectedMediaCallersTest,
                       PRE_OnlyThePlayersOwnScriptNamesSkd) {
  OpenWithChild();
  base::ScopedAllowBlockingForTesting allow;
  ASSERT_TRUE(base::WriteFile(
      File(), base::StrCat({Ask(tab(), "window"), "\n", AskAsOthers()})));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaCallersTest,
                       OnlyThePlayersOwnScriptNamesSkd) {
  OpenWithChild();
  const std::string player = Ask(tab(), "window");
  const std::string others = AskAsOthers();
  base::ScopedAllowBlockingForTesting allow;
  std::string without;
  ASSERT_TRUE(base::ReadFileToString(File(), &without));
  const std::vector<std::string> lines = base::SplitString(
      without, "\n", base::KEEP_WHITESPACE, base::SPLIT_WANT_ALL);
  ASSERT_EQ(lines.size(), 15u);
  for (const std::string& line : lines) {
    const std::vector<std::string> answers = base::SplitStringUsingSubstr(
        line, " | ", base::KEEP_WHITESPACE, base::SPLIT_WANT_ALL);
    ASSERT_EQ(answers.size(), 2u);
    EXPECT_EQ(answers[0], answers[1]);
  }
  EXPECT_EQ(others, base::JoinString(base::span(lines).subspan(3u), "\n"));
  for (const std::string& line : base::SplitString(
           player, "\n", base::KEEP_WHITESPACE, base::SPLIT_WANT_ALL)) {
    EXPECT_FALSE(line.starts_with(lines[0].substr(0, lines[0].find(" | "))))
        << line;
  }
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaElsewhereTest, PRE_IsTheSameAsWithoutIt) {
  base::ScopedAllowBlockingForTesting allow;
  ASSERT_TRUE(base::WriteFile(File(), base::WriteJson(LookEverywhere()).value()));
}

IN_PROC_BROWSER_TEST_F(ProtectedMediaElsewhereTest, IsTheSameAsWithoutIt) {
  const base::DictValue with = LookEverywhere();
  base::ScopedAllowBlockingForTesting allow;
  std::string json;
  ASSERT_TRUE(base::ReadFileToString(File(), &json));
  const std::optional<base::DictValue> without =
      base::JSONReader::ReadDict(json, base::JSON_PARSE_RFC);
  ASSERT_TRUE(without);
  ASSERT_EQ(without->size(), 4u);
  for (const auto [place, value] : *without) {
    SCOPED_TRACE(place);
    const base::DictValue* seen = with.FindDict(place);
    ASSERT_TRUE(seen);
    ASSERT_EQ(seen->size(), value.GetDict().size());
    EXPECT_NE(value.GetDict()
                  .FindString("com.widevine.alpha cenc")
                  ->find("mp4a.40.2"),
              std::string::npos);
    for (const auto [name, expected] : value.GetDict()) {
      EXPECT_EQ(*seen->Find(name), expected) << name;
    }
  }
}

}  // namespace
}  // namespace ararat
