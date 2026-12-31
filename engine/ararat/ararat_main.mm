// The browser process's entry (architecture 4.5). Helpers never reach this
// file: their executable runs the stock ChromeMain, and the extra-parts hook
// stays unset, so they behave stock.

#include "ararat/core/public/AraratEngine.h"

#include <atomic>
#include <cstdio>
#include <iostream>
#include <map>
#include <os/log.h>
#include <string>
#include <string_view>
#include <vector>

#include "ararat/core/ararat_enabled_features.h"
#include "ararat/core/ararat_hooks.h"
#include "ararat/core/ararat_video_overlay_window.h"
#include "ararat/core/ararat_update_hooks.h"
#include "ararat/core/ararat_password_prompt.h"
#include "ararat/core/ararat_passwords.h"
#include "ararat/core/ararat_permission_prompt.h"
#include "ararat/core/ararat_protected_media_host.h"
#include "ararat/core/ararat_protected_media_record.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "ararat/core/ararat_protected_media_store.h"
#include "ararat/core/ararat_protected_media_user_agent.h"
#include "ararat/core/ararat_tab_history.h"
#if defined(ARARAT_TOUCH_ID_CHECK)
#include "ararat/core/ararat_touch_id_check.h"
#endif
#include "ararat/core/ararat_window_check.h"
#include "ararat/core/ararat_window_host.h"
#include "base/callback_list.h"
#include "base/command_line.h"
#include "base/files/file_util.h"
#include "base/feature_list.h"
#include "base/functional/bind.h"
#include "base/strings/string_util.h"
#include "base/strings/sys_string_conversions.h"
#include "base/task/sequenced_task_runner.h"
#include "base/scoped_observation.h"
#include "base/path_service.h"
#include "chrome/app/chrome_command_ids.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/chrome_browser_main.h"
#include "chrome/browser/chrome_browser_main_extra_parts.h"
#include "chrome/browser/devtools/chrome_devtools_manager_delegate.h"
#include "chrome/browser/global_features.h"
#include "chrome/browser/global_keyboard_shortcuts_mac.h"
#include "chrome/browser/lifetime/application_lifetime.h"
#include "chrome/browser/lifetime/browser_shutdown.h"
#include "chrome/browser/lifetime/termination_notification.h"
#include "chrome/browser/prefs/incognito_mode_prefs.h"
#include "ararat/core/ararat_profile_deletion.h"
#include "ararat/core/ararat_profile_access.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/ui/startup/startup_tab_provider.h"
#include "chrome/browser/ui/browser_window/public/browser_collection.h"
#include "chrome/browser/ui/browser_window/public/browser_collection_observer.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/browser/ui/browser_window/public/global_browser_collection.h"
#include "chrome/common/chrome_paths.h"
#include "components/keep_alive_registry/keep_alive_registry.h"
#include "components/os_crypt/common/os_crypt_switches.h"
#include "content/public/browser/browser_thread.h"
#include "content/public/browser/navigation_handle.h"
#include "content/public/browser/navigation_throttle.h"
#include "content/public/browser/navigation_throttle_registry.h"
#include "content/public/browser/web_contents.h"
#include "ui/base/accelerators/platform_accelerator_cocoa.h"
#import "ui/base/cocoa/nsmenuitem_additions.h"
#include "ui/events/event_constants.h"
#include "ui/events/keycodes/keyboard_code_conversion_mac.h"
#include "url/gurl.h"
#include "url/origin.h"
#import "ararat/core/public/AraratHostAPI.h"

// 157 declares ChromeMain file-locally (chrome/app/chrome_main.cc:89-93) and
// exports no header for it, so the entry file declares what it calls.
extern "C" int ChromeMain(int argc, const char** argv);
extern "C" const char* AraratEngineVersion();

namespace {

AraratCallbacks g_ararat_callbacks = {};

class PasswordsNavigationThrottle final : public content::NavigationThrottle {
 public:
  using NavigationThrottle::NavigationThrottle;

  ThrottleCheckResult WillStartRequest() override { return Redirect(); }
  ThrottleCheckResult WillRedirectRequest() override { return Redirect(); }
  ThrottleCheckResult WillCommitWithoutUrlLoader() override { return Redirect(); }
  const char* GetNameForLogging() override { return "AraratPasswords"; }

 private:
  ThrottleCheckResult Redirect() {
    auto* handle = navigation_handle();
    if (!AraratIsPasswordsURL(handle->GetURL()))
      return PROCEED;
    if (handle->IsInPrimaryMainFrame() && g_ararat_callbacks.open_passwords) {
      auto* contents = handle->GetWebContents();
      auto* profile = Profile::FromBrowserContext(contents->GetBrowserContext())
                          ->GetOriginalProfile();
      const auto directory = profile->GetPath().BaseName().value();
      __weak NSWindow* window =
          contents->GetTopLevelNativeWindow().GetNativeNSWindow();
      base::SequencedTaskRunner::GetCurrentDefault()->PostTask(
          FROM_HERE, base::BindOnce(^{
            if (g_ararat_callbacks.open_passwords &&
                !AraratProfileBlocked(base::FilePath(directory)))
              g_ararat_callbacks.open_passwords(
                  g_ararat_callbacks.ctx, (__bridge void*)window,
                  directory.c_str());
          }));
    }
    return CANCEL_AND_IGNORE;
  }
};

void AddPasswordsNavigationThrottle(content::NavigationThrottleRegistry& registry) {
  if (registry.GetNavigationHandle().IsInMainFrame() ||
      AraratIsPasswordsURL(registry.GetNavigationHandle().GetURL())) {
    registry.AddThrottle(std::make_unique<PasswordsNavigationThrottle>(registry));
  }
  if (g_ararat_attach_web_contents_observers) {
    ararat::AddProtectedMediaNavigationThrottle(registry);
  }
}
// AraratQuit is callable from anywhere, including before the browser's task
// executor exists; the request is honoured at the started stage when it is.
constexpr int kQuitNotRequested = 0;
constexpr int kQuitUIReady = -1;
std::atomic<int> g_quit_state{kQuitNotRequested};
os_log_t LifecycleLog() {
  static os_log_t log = os_log_create("net.iodine2.ararat", "lifecycle");
  return log;
}
bool g_check_tabs = false;
bool g_check_split = false;
bool g_check_transfer = false;
bool g_check_slice = false;
bool g_slice_passed = false;
bool g_shared_compositor = false;
unsigned long g_stock_browsers = 0;
bool g_check_devtools_destroyed = false;
bool g_trace_teardown = false;

bool TraceTeardown() {
  return g_trace_teardown;
}

void TraceAttemptExit() {
  if (TraceTeardown()) std::fprintf(stderr, "ararat-teardown: AttemptExit entered\n");
  chrome::AttemptExit();
}

void DispatchCommandLineURLs(const base::CommandLine& command_line,
                             const base::FilePath& directory, Profile* profile) {
  if (!profile || !g_ararat_open_urls || AraratProfileBlocked(profile->GetOriginalProfile()->GetPath())) return;
  StartupTabProviderImpl provider;
  auto tabs = provider.GetCommandLineTabs(command_line, directory, profile);
  NSMutableArray* urls = [NSMutableArray array];
  for (const auto& tab : tabs) {
    NSURL* url = [NSURL URLWithString:[NSString stringWithUTF8String:tab.url.spec().c_str()]];
    if (url) [urls addObject:@{ @"url": url, @"untrusted": @(tab.is_untrusted_launch) }];
  }
  if (IncognitoModePrefs::ShouldLaunchIncognito(command_line, profile))
    profile = profile->GetPrimaryOTRProfile(true);
  if (urls.count) g_ararat_open_urls(urls, ProfileManager::MaybeForceOffTheRecordMode(profile));
}

class StockBrowserObserver : public BrowserCollectionObserver {
 public:
  void OnBrowserCreated(BrowserWindowInterface* browser) override {
    if (!g_ararat_is_window || !g_ararat_is_window(browser)) ++g_stock_browsers;
  }
  void OnBrowserClosed(BrowserWindowInterface* browser) override {
    if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "profiles" &&
        browser->GetType() == BrowserWindowInterface::TYPE_DEVTOOLS)
      g_check_devtools_destroyed = true;
  }
};

// The engine's own browser main extra parts: the two callbacks fire at the
// engine's own stages, and the check run prints its one JSON line and quits.
class AraratBrowserMainExtraParts : public ChromeBrowserMainExtraParts {
 public:
  void PreProfileInit() override {
    ChromeBrowserMainExtraParts::PreProfileInit();
    if (g_ararat_callbacks.prepare_profiles) {
      base::FilePath path;
      CHECK(base::PathService::Get(chrome::DIR_USER_DATA, &path));
      g_ararat_callbacks.prepare_profiles(g_ararat_callbacks.ctx,
          (__bridge void*)AraratProfileDeletionEngine(), path.value().c_str());
    }
  }
  void PreBrowserStart() override {

    ChromeBrowserMainExtraParts::PreBrowserStart();
    observation_.Observe(GlobalBrowserCollection::GetInstance());
  }
  void PostBrowserStart() override {
    ChromeBrowserMainExtraParts::PostBrowserStart();
    ararat::tab_history::StartHistoryWatcher();
    terminating_subscription_ = browser_shutdown::AddAppTerminatingCallback(
        base::BindOnce(&ChromeDevToolsManagerDelegate::AllowBrowserToClose));
    int queued_reason = g_quit_state.exchange(kQuitUIReady);
    // A quit requested before the loop exists is honoured here; the posted task
    // runs once the main loop runs.
    if (queued_reason != kQuitNotRequested) {
      os_log(LifecycleLog(), "ararat_quit_dispatch reason=%{public}d queued=1",
             queued_reason);
      content::GetUIThreadTaskRunner({})->PostTask(
          FROM_HERE, base::BindOnce(&chrome::AttemptExit));
    }
    ararat::AfterMediaRecovery(^{
      StartApplication();
    });
  }

  static void StartApplication() {
    if (g_ararat_callbacks.started) {
      g_ararat_callbacks.started(g_ararat_callbacks.ctx);
    }
    if (!base::CommandLine::ForCurrentProcess()->GetArgs().empty()) {
      if (Profile* profile = ProfileManager::GetLastUsedProfileIfLoaded()) {
        DispatchCommandLineURLs(*base::CommandLine::ForCurrentProcess(), base::FilePath(), profile);
      } else {
        g_browser_process->profile_manager()->LoadProfile(
            ProfileManager::GetLastUsedProfileBaseName(), false,
            base::BindOnce(&DispatchCommandLineURLs, *base::CommandLine::ForCurrentProcess(), base::FilePath()));
      }
    }
    RunCheck();
  }

  void PreMainMessageLoopRun() override {
    AraratScheduleStartupCompletionForPendingDeletion();
  }

  void PostMainMessageLoopRun() override {
    if (TraceTeardown()) std::fprintf(stderr, "ararat-teardown: main message loop returned\n");
    AraratClearDetachedTransfers();
    observation_.Reset();
    ChromeBrowserMainExtraParts::PostMainMessageLoopRun();
    if (g_ararat_callbacks.will_shut_down) {
      g_ararat_callbacks.will_shut_down(g_ararat_callbacks.ctx);
    }
  }

 private:
  StockBrowserObserver stock_observer_;
  base::ScopedObservation<GlobalBrowserCollection, BrowserCollectionObserver>
      observation_{&stock_observer_};
  base::CallbackListSubscription terminating_subscription_;
  // The guards ran in AraratMain before the engine started, so reaching here
  // means the run is a scratch one and the JSON line is the whole contract.
  static void RunCheck() {
    auto* command_line = base::CommandLine::ForCurrentProcess();
    const auto check = command_line->GetSwitchValueASCII("ararat-check");
    if (check == "safe-storage-seed" || check == "safe-storage-verify" ||
        check == "safe-storage-denied") {
      AraratRunSafeStorageCheck(check == "safe-storage-seed",
                                check == "safe-storage-denied");
      return;
    }
    if (command_line->GetSwitchValueASCII("ararat-check") == "window") {
      AraratCheckWindow();
      return;
    }
    if (command_line->GetSwitchValueASCII("ararat-check") == "tabs") {
      AraratCheckTabs();
      return;
    }
    if (command_line->GetSwitchValueASCII("ararat-check") == "split") {
      AraratCheckSplit();
      return;
    }
    if (command_line->GetSwitchValueASCII("ararat-check") == "transfer" ||
        command_line->GetSwitchValueASCII("ararat-check") == "transfer-ext") {
      AraratCheckTransfer(command_line->GetSwitchValueASCII("ararat-check") == "transfer-ext");
      return;
    }
    if (command_line->GetSwitchValueASCII("ararat-check") != "started") {
      return;
    }
    int browsers = 0;
    if (auto* features = g_browser_process ? g_browser_process->GetFeatures() : nullptr) {
      if (auto* collection = features->global_browser_collection()) {
        browsers = static_cast<int>(collection->GetSize());
      }
    }
    std::cout << "{\"check\":\"started\",\"ok\":true,\"browsers\":" << browsers
              << "}\n" << std::flush;
    AraratQuit(AraratQuitCheck);
  }
};

void CheckWebStoreArguments(int argc, const char** argv,
                            const std::string& temp_dir) {
  bool requested = false;
  for (int i = 1; i < argc; ++i) {
    std::string_view arg(argv[i] ? argv[i] : "");
    if (arg.starts_with("-") && !arg.starts_with("--"))
      arg.remove_prefix(1);
    else if (arg.starts_with("--"))
      arg.remove_prefix(2);
    requested |= arg.starts_with("ararat-check=webstore-") ||
                 arg.starts_with("apps-gallery-") ||
                 arg.starts_with("ararat-webstore-");
  }
  if (!requested) return;

  auto refuse = [] {
    std::cerr << "engine: Web Store checks require the runner's scratch profile and workspace\n";
    exit(2);
  };
  std::map<std::string, std::string> args;
  for (int i = 1; i < argc; ++i) {
    std::string_view arg(argv[i] ? argv[i] : "");
    if (!arg.starts_with("--") || arg == "--") refuse();
    arg.remove_prefix(2);
    auto equals = arg.find('=');
    std::string key(arg.substr(0, equals));
    std::string value(equals == std::string_view::npos ? "" : arg.substr(equals + 1));
    if (key != "ararat-check" && key != "user-data-dir" &&
        key != "ararat-db" && key != "use-mock-keychain" &&
        key != "ararat-webstore-case" && key != "apps-gallery-url" &&
        key != "apps-gallery-download-url" && key != "apps-gallery-update-url" &&
        key != "disable-background-networking")
      refuse();
    if (!args.emplace(key, value).second) refuse();
  }

  const base::FilePath profile(args["user-data-dir"]);
  const base::FilePath workspace(args["ararat-db"]);
  const auto scratch = profile.DirName();
  const auto canonical_temp = base::MakeAbsoluteFilePath(base::FilePath(temp_dir));
  if (canonical_temp.empty() || !scratch.BaseName().value().starts_with("ararat-webstore.") ||
      profile != scratch.Append("profile") || workspace != scratch.Append("workspace.sqlite") ||
      base::MakeAbsoluteFilePath(scratch) != scratch || scratch.DirName() != canonical_temp ||
      base::IsLink(profile) || base::IsLink(workspace) || !base::DirectoryExists(profile) ||
      base::IsLink(profile.Append("Default")) || base::IsLink(profile.Append("Local State")) ||
      !args.contains("use-mock-keychain") || !args.at("use-mock-keychain").empty())
    refuse();

  const bool fixture = args["ararat-check"] == "webstore-fixture";
  if (fixture) {
    const auto& scenario = args["ararat-webstore-case"];
    if (scenario != "cancel" && scenario != "close" && scenario != "policy" &&
        scenario != "private" && scenario != "interrupted" && scenario != "invalid" &&
        scenario != "install" && scenario != "reopen" && scenario != "corrupt")
      refuse();
    const GURL gallery(args["apps-gallery-url"]);
    const GURL download(args["apps-gallery-download-url"]);
    if (!gallery.SchemeIs("http") || gallery.host() != "127.0.0.1" ||
        !gallery.has_port() || gallery != url::Origin::Create(gallery).GetURL() ||
        download != gallery.Resolve("extension.crx") ||
        download != GURL(args["apps-gallery-update-url"]) ||
        !args.contains("disable-background-networking") ||
        !args.at("disable-background-networking").empty())
      refuse();
  } else if (args["ararat-check"] != "webstore-live" || args.size() != 4) {
    refuse();
  }
}

// Why not base::CommandLine: ChromeMain initialises it later, and the guards
// must run before the engine starts at all. Why not base::GetTempDir: on macOS
// it reads NSTemporaryDirectory(), not the $TMPDIR the rules name.
void CheckGuards(int argc, const char** argv) {
  const char* temp = getenv("TMPDIR");
  std::string temp_dir = temp ? temp : "";
  while (!temp_dir.empty() && temp_dir.back() == '/') { temp_dir.pop_back(); }
  CheckWebStoreArguments(argc, argv, temp_dir);
  ararat::CheckMediaStoreArguments(argc, argv, temp_dir);
  bool has_check = false;
  bool bare_check = false;
  bool check_started = false;
  bool under_temp = false;
  bool mock_keychain = false;
  bool check_slice = false;
  bool check_permissions = false;
  bool check_dialogs = false;
  bool check_protocol = false;
  bool check_autofill = false;
  bool check_devtools = false;
  bool disable_system_notifications = false;
  bool enable_features = false;
  unsigned disable_features_count = 0;
  bool option_terminator = false;
  bool db_under_temp = false;
  bool has_measure = false;
  bool valid_measure = false;
  bool has_screen = false;
  bool valid_screen = false;
  bool screen_prompts = false;
  bool check_downloads = false;
  bool screen_downloads = false;
  bool check_toasts = false;
  bool screen_toasts = false;
  bool screen_private = false;
  bool screen_passwords_touch_id = false;
#if defined(ARARAT_TOUCH_ID_CHECK)
  unsigned check_options = 0;
  unsigned user_data_dirs = 0;
  unsigned databases = 0;
  std::string profile_arg;
  std::string workspace_arg;
#endif
  for (int i = 1; i < argc; ++i) {
    std::string option(base::TrimWhitespaceASCII(argv[i] ? argv[i] : "",
                                                 base::TRIM_ALL));
    if (option == "--") {
      option_terminator = true;
      continue;
    }
    if (option.starts_with("-") && !option.starts_with("--"))
      option.insert(0, "-");
    if (option_terminator) {
      // Swift's check dispatch also inspects the original argv.
      if (option == "--ararat-check" || option.starts_with("--ararat-check=") ||
          option == "--ararat-screen" || option.starts_with("--ararat-screen=") ||
          option == "--ararat-measure" || option.starts_with("--ararat-measure=")) {
        std::cerr << "engine: check switches must precede --" << std::endl;
        exit(2);
      }
      continue;
    }
    const char* arg = option.c_str();
#if defined(ARARAT_TOUCH_ID_CHECK)
    if (option.starts_with("--ararat-check") ||
        option.starts_with("--ararat-screen") ||
        option.starts_with("--ararat-measure"))
      ++check_options;
    if (option == "--user-data-dir" || option.starts_with("--user-data-dir="))
      ++user_data_dirs;
    if (option == "--ararat-db" || option.starts_with("--ararat-db="))
      ++databases;
#endif
    if (strncmp(arg, "--disable-features", 18) == 0) ++disable_features_count;
    if (strncmp(arg, "--ararat-compositor=", 20) == 0) {
      std::string_view compositor(arg + 20);
      if (compositor != "c1" && compositor != "c2") {
        std::cerr << "engine: --ararat-compositor must be c1 or c2" << std::endl;
        exit(2);
      }
      g_shared_compositor = compositor == "c2";
    } else if (strcmp(arg, "--ararat-compositor") == 0) {
      std::cerr << "engine: --ararat-compositor must be c1 or c2" << std::endl;
      exit(2);
    }
    if (strncmp(arg, "--ararat-measure=", 17) == 0) {
      has_measure = true;
      std::string_view name(arg + 17);
      valid_measure = name == "switch" || name == "background" ||
                      name == "occlusion" || name == "resize" || name == "display" || name == "split";
    } else if (strcmp(arg, "--ararat-measure") == 0) {
      has_measure = true;
      valid_measure = false;
    }
    if (strncmp(arg, "--ararat-screen=", 16) == 0) {
      has_screen = true;
      screen_prompts = std::string_view(arg + 16) == "prompts";
      screen_downloads = std::string_view(arg + 16) == "downloads";
      screen_toasts = std::string_view(arg + 16) == "toasts";
      screen_private = std::string_view(arg + 16) == "private-window";
      valid_screen = std::string_view(arg + 16) == "quit" || std::string_view(arg + 16) == "links" || std::string_view(arg + 16) == "profiles" || std::string_view(arg + 16) == "prompts" || std::string_view(arg + 16) == "devtools" || std::string_view(arg + 16) == "extensions" || std::string_view(arg + 16) == "fullscreen" || std::string_view(arg + 16) == "keyboard" || std::string_view(arg + 16) == "organize" || std::string_view(arg + 16) == "look" || std::string_view(arg + 16) == "dock" || std::string_view(arg + 16) == "commandbar" || std::string_view(arg + 16) == "sidebar-rows" || std::string_view(arg + 16) == "folder-empty" || std::string_view(arg + 16) == "today" || std::string_view(arg + 16) == "space-name" || std::string_view(arg + 16) == "translation" || std::string_view(arg + 16) == "site-controls" || std::string_view(arg + 16) == "ext-actions" || std::string_view(arg + 16) == "private-window" || std::string_view(arg + 16) == "little-window" || std::string_view(arg + 16) == "peek" || std::string_view(arg + 16) == "window-drag" || std::string_view(arg + 16) == "create-space" || std::string_view(arg + 16) == "mediaplayer" || std::string_view(arg + 16) == "pip";
      if (std::string_view(arg + 16) == "links" || std::string_view(arg + 16) == "profiles" || std::string_view(arg + 16) == "prompts" || std::string_view(arg + 16) == "devtools" || std::string_view(arg + 16) == "extensions" || std::string_view(arg + 16) == "fullscreen" || std::string_view(arg + 16) == "keyboard" || std::string_view(arg + 16) == "organize" || std::string_view(arg + 16) == "look" || std::string_view(arg + 16) == "dock" || std::string_view(arg + 16) == "commandbar" || std::string_view(arg + 16) == "sidebar-rows" || std::string_view(arg + 16) == "folder-empty" || std::string_view(arg + 16) == "today" || std::string_view(arg + 16) == "space-name" || std::string_view(arg + 16) == "translation" || std::string_view(arg + 16) == "site-controls" || std::string_view(arg + 16) == "ext-actions" || std::string_view(arg + 16) == "private-window" || std::string_view(arg + 16) == "little-window" || std::string_view(arg + 16) == "peek" || std::string_view(arg + 16) == "window-drag" || std::string_view(arg + 16) == "create-space" || std::string_view(arg + 16) == "mediaplayer" || std::string_view(arg + 16) == "pip") g_check_slice = true;
      if (std::string_view(arg + 16) == "errorpages") { valid_screen = true; g_check_slice = true; }
      if (std::string_view(arg + 16) == "dialogs") { valid_screen = true; g_check_slice = true; }
      if (std::string_view(arg + 16) == "password-prompt") { valid_screen = true; g_check_slice = true; }
      if (std::string_view(arg + 16) == "passwords-touch-id") {
        screen_passwords_touch_id = true;
        valid_screen = true;
        g_check_slice = true;
      }
      if (screen_downloads) { valid_screen = true; g_check_slice = true; }
      if (screen_toasts) { valid_screen = true; g_check_slice = true; }
      if (screen_private) { valid_screen = true; g_check_slice = true; }
      if (std::string_view(arg + 16) == "split-focus") { valid_screen = true; g_check_slice = true; }
      if (std::string_view(arg + 16) == "split-commands") { valid_screen = true; g_check_slice = true; }
      if (std::string_view(arg + 16) == "tab-switcher") { valid_screen = true; g_check_slice = true; }
      if (std::string_view(arg + 16) == "header") { valid_screen = true; g_check_slice = true; }
      if (std::string_view(arg + 16) == "urlfield") { valid_screen = true; g_check_slice = true; }
      if (std::string_view(arg + 16) == "space-wheel-motion") { valid_screen = true; g_check_slice = true; }
      // U27a's settings checks: one launch per pane, plus the frame and the search.
      if (std::string_view(arg + 16) == "settings-frame" ||
          std::string_view(arg + 16) == "settings-search" ||
          std::string_view(arg + 16) == "settings-tabs" ||
          std::string_view(arg + 16) == "settings-shortcuts" ||
          std::string_view(arg + 16) == "settings-air-traffic" ||
          std::string_view(arg + 16) == "settings-appearance" ||
          std::string_view(arg + 16) == "settings-spaces" ||
          std::string_view(arg + 16) == "settings-little-window" ||
          std::string_view(arg + 16) == "settings-websites" ||
          std::string_view(arg + 16) == "settings-general" ||
          std::string_view(arg + 16) == "settings-privacy" ||
          std::string_view(arg + 16) == "settings-passwords" ||
          std::string_view(arg + 16) == "passwords-real-auth" ||
          std::string_view(arg + 16) == "settings-extensions" ||
          std::string_view(arg + 16) == "settings-about" ||
          std::string_view(arg + 16) == "settings-toolbar") {
        valid_screen = true;
        g_check_slice = true;
      }
      // U27j's onboarding checks: the flow and its captures, with the scratch database.
      if (std::string_view(arg + 16) == "onboarding") {
        valid_screen = true;
        g_check_slice = true;
      }
      // p4checks (design): the folder-upload row — the page's directory picker.
      if (std::string_view(arg + 16) == "folder-upload") {
        valid_screen = true;
        g_check_slice = true;
      }
    } else if (strcmp(arg, "--ararat-screen") == 0) {
      has_screen = true;
    }
    if (strcmp(arg, "--ararat-check") == 0) {
      // Chrome would read the switch as empty and open "started" as a URL in
      // the given profile, so the bare form is refused outright.
      bare_check = true;
    } else if (strncmp(arg, "--ararat-check=", 15) == 0) {
      has_check = true;
      std::string_view name(arg + 15);
      check_permissions = name == "permissions";
      check_dialogs = name == "dialogs";
      check_protocol = name == "protocol";
      check_autofill = name == "autofill";
      check_devtools = name == "devtools";
      check_downloads = name == "downloads";
      check_toasts = name == "toasts";
      bool browser_check = name == "newtab" || name == "popup" ||
                           name == "menu" || name == "empty" || name == "deferred" || name == "profiles" ||
                           name == "ext-windows" || name == "ext-popup" || name == "ext-windows-popup" || name == "incognito" || name == "permissions" || name == "dialogs" || name == "protocol" || name == "autofill" || name == "devtools" || name == "fullscreen" || name == "keyboard" || name == "organize" || name == "look" || name == "download-close" || name == "sidebar-rows" || name == "folder-empty" || name == "today" || name == "space-name" || name == "dock" || name == "commandbar" || name == "sadtab" || name == "relaunch-seed" || name == "relaunch-verify" || name == "history-clear" || name == "history-purge" || name == "site-controls" || name == "passwords" || name == "arc-password-import" || name == "ext-actions" || name == "private-window" || name == "private-isolation" || name == "private-downloads" || name == "private-durability-seed" || name == "private-durability-verify" || name == "little-window" || name == "peek" || name == "window-drag" || name == "create-space" || name == "folder-upload" || name == "atc-routing";
      browser_check = browser_check || name == "errorpages";
      // U27j's onboarding flow; the scratch database is required below, as for the slice checks.
      browser_check = browser_check || name == "onboarding";
      browser_check = browser_check || check_downloads;
      browser_check = browser_check || check_toasts;
      browser_check = browser_check || name == "split-focus";
      browser_check = browser_check || name == "split-commands";
      browser_check = browser_check || name == "header";
      browser_check = browser_check || name == "urlfield";
      browser_check = browser_check || name == "auto-archive" || name == "delete-space-live";
      browser_check = browser_check || name == "close-successor" || name == "search-suggestions";
      browser_check = browser_check || name == "safe-storage-seed" ||
                      name == "safe-storage-denied" || name == "safe-storage-verify";
      browser_check = browser_check || name == "webstore-fixture" || name == "webstore-live";
      browser_check = browser_check || name == "profiledelete" || name == "copy-menu";
      browser_check = browser_check || (name == "media-store" && ararat::MediaStoreCheckEnabled());
      g_check_tabs = name == "tabs";
      g_check_split = name == "split";
      g_check_transfer = name == "transfer" || name == "transfer-ext";
      check_slice = name == "slice";
      g_check_slice = check_slice;
      check_started = name == "started" || name == "window" || name == "tabs" || name == "split" || g_check_transfer || name == "relaunch-pins" || name == "relaunch-windows" || name == "relaunch-windows-new" ||
                      name == "slice" || name == "quit" || name == "quit-cancel" ||
                      name == "close" || browser_check;
      check_slice = check_slice || name == "quit" || name == "quit-cancel" || name == "relaunch-pins" || name == "relaunch-windows" || name == "relaunch-windows-new" ||
                    name == "close" || browser_check;
      // Why not require g_slice_passed: DevTools validates after ChromeMain returns.
      g_check_slice = g_check_slice || (browser_check && !check_devtools);
    } else if (strncmp(arg, "--user-data-dir=", 16) == 0) {
#if defined(ARARAT_TOUCH_ID_CHECK)
      profile_arg = arg + 16;
#endif
      base::FilePath dir(std::string(arg + 16));
      under_temp = !temp_dir.empty() && !dir.empty() && !dir.ReferencesParent()
          && base::FilePath(temp_dir).IsParent(dir);
    } else if (option == "--user-data-dir") {
      under_temp = false;
    } else if (std::string_view(arg) == "--use-mock-keychain") {
      mock_keychain = true;
    } else if (std::string_view(arg) == "--disable-features=SystemNotifications") {
      disable_system_notifications = true;
    } else if (strncmp(arg, "--enable-features", 17) == 0) {
      enable_features = true;
    } else if (strncmp(arg, "--ararat-db=", 12) == 0) {
#if defined(ARARAT_TOUCH_ID_CHECK)
      workspace_arg = arg + 12;
#endif
      base::FilePath db(std::string(arg + 12));
      db_under_temp = !temp_dir.empty() && !db.empty() &&
                      !db.ReferencesParent() && base::FilePath(temp_dir).IsParent(db);
    } else if (option == "--ararat-db") {
      db_under_temp = false;
    }
  }
  auto refuse = [check_permissions, check_dialogs, check_protocol, check_autofill, check_devtools](const char* reason) {
    std::cerr << "engine: --ararat-check refused (" << reason << ")"
              << std::endl;
    if (check_permissions) {
      std::cout << "{\"check\":\"permissions\",\"ok\":false,\"error\":\"invalid arguments\",\"exit\":2}" << std::endl;
    }
    if (check_dialogs) {
      std::cout << "{\"check\":\"dialogs\",\"ok\":false,\"error\":\"invalid arguments\",\"exit\":2}" << std::endl;
    }
    if (check_protocol) {
      std::cout << "{\"check\":\"protocol\",\"ok\":false,\"error\":\"invalid arguments\",\"exit\":2}" << std::endl;
    }
    if (check_autofill) {
      std::cout << "{\"check\":\"autofill\",\"ok\":false,\"error\":\"invalid arguments\",\"exit\":2}" << std::endl;
    }
    if (check_devtools) {
      std::cout << "{\"check\":\"devtools\",\"ok\":false,\"error\":\"invalid arguments\",\"exit\":2}" << std::endl;
    }
    exit(2);
  };
  if (bare_check) {
    refuse("the switch needs a =name");
  }
  if (screen_passwords_touch_id) {
#if defined(ARARAT_TOUCH_ID_CHECK)
    if (check_options != 1 || user_data_dirs != 1 || databases != 1 ||
        option_terminator || !mock_keychain ||
        !AraratConfigureTouchIDCheck(base::SysUTF8ToNSString(profile_arg),
                                     base::SysUTF8ToNSString(workspace_arg))) {
      refuse("passwords-touch-id requires one scratch profile and database, and mock Keychain");
    }
#else
    refuse("passwords-touch-id requires the dev check build");
#endif
  }
  if ((check_downloads || screen_downloads || check_toasts || screen_toasts) && (!disable_system_notifications || disable_features_count != 1 || enable_features || option_terminator)) {
    refuse("downloads and toasts checks require --disable-features=SystemNotifications and no --enable-features");
  }
  if (has_measure && (!valid_measure || has_check || temp_dir.empty() || !under_temp || !mock_keychain)) {
    std::cerr << "engine: --ararat-measure requires a scenario, scratch profile and mock keychain" << std::endl;
    exit(2);
  }
  if (has_screen && !screen_passwords_touch_id &&
      (!valid_screen || has_check || has_measure || temp_dir.empty() ||
       !under_temp || !mock_keychain || !db_under_temp)) {
    std::cerr << "engine: --ararat-screen requires a scenario, scratch profile and database, and mock keychain" << std::endl;
    if (screen_prompts)
      std::cout << "{\"screen\":\"prompts\",\"check\":\"prompts\",\"ok\":false,\"error\":\"invalid arguments\",\"exit\":2}" << std::endl;
    exit(2);
  }
  if (!has_check) {
    return;
  }
  if (temp_dir.empty()) {
    refuse("TMPDIR is not set");
  }
  if (!under_temp) {
    refuse("the user data dir is not under $TMPDIR");
  }
  if (!mock_keychain) {
    refuse("the mock keychain is missing");
  }
  if ((check_permissions || check_dialogs || check_protocol || check_autofill) && (!disable_system_notifications || disable_features_count != 1 || enable_features || option_terminator)) {
    refuse("prompts checks require --disable-features=SystemNotifications and no --enable-features");
  }
  if (check_slice && !db_under_temp) {
    refuse("the slice database is not under $TMPDIR");
  }
  if (!check_started) {
    refuse("the check name must be started, window, tabs, slice, quit, quit-cancel, close or a browser check");
  }
}

}  // namespace

bool AraratUsesSharedCompositor() { return g_shared_compositor; }
unsigned long AraratStockBrowserCount() { return g_stock_browsers; }
bool AraratCheckDevToolsDestroyed() { return g_check_devtools_destroyed; }
bool ararat::tab_history::IsInToday(const std::string& item) {
  return g_ararat_callbacks.is_in_today && g_ararat_callbacks.is_in_today(item.c_str());
}
ararat::tab_history::SessionRows ararat::tab_history::RestorableRows(const std::string& profile) {
  SessionRows rows;
  if (auto read = g_ararat_callbacks.session_storage_rows) {
    NSDictionary<NSString*, NSString*>* values = (__bridge_transfer NSDictionary*)read(profile.c_str());
    for (NSString* item in values)
      rows.emplace(base::SysNSStringToUTF8(item), base::SysNSStringToUTF8(values[item]));
  }
  return rows;
}

bool AraratHasHostCallback() { return g_ararat_callbacks.create_host != nullptr; }
void* AraratRequestHost(AraratHostKind kind, bool off_the_record, void* profile,
                        const std::string& profile_name, const gfx::Rect& bounds) {
  return g_ararat_callbacks.create_host
      ? g_ararat_callbacks.create_host(g_ararat_callbacks.ctx, kind, off_the_record, profile,
                                       profile_name.c_str(), bounds.x(), bounds.y(),
                                       bounds.width(), bounds.height())
      : nullptr;
}

__attribute__((visibility("default"))) int AraratMain(int argc, const char** argv, const AraratCallbacks* callbacks) {
  AraratInstallVideoOverlayWindow();
  g_ararat_callbacks = callbacks ? *callbacks : AraratCallbacks{};
  g_ararat_restore_session_data = g_ararat_callbacks.restore_session_data;
  CheckGuards(argc, argv);
  g_ararat_safe_storage_startup = [] {
    const auto* command = base::CommandLine::ForCurrentProcess();
    const auto check = command->GetSwitchValueASCII("ararat-check");
    if (!command->HasSwitch(os_crypt::switches::kUseMockKeychain) ||
        check == "safe-storage-seed" || check == "safe-storage-verify")
      return AraratSafeStorageStartup::kRequire;
    return check == "safe-storage-denied"
               ? AraratSafeStorageStartup::kSimulateDenial
               : AraratSafeStorageStartup::kSkip;
  };
  g_ararat_add_passwords_navigation_throttle = &AddPasswordsNavigationThrottle;
  g_ararat_add_check_navigation_throttle = &AraratCheckAddNavigationThrottle;
  content::g_ararat_reject_javascript_dialog = &AraratCheckRejectJavaScriptDialog;
  content::g_ararat_begin_beforeunload = &AraratCheckBeginBeforeUnload;
  content::g_ararat_finish_beforeunload = &AraratCheckFinishBeforeUnload;
  content::g_ararat_enter_beforeunload_manager = &AraratCheckEnterBeforeUnloadManager;
  content::g_ararat_leave_beforeunload_manager = &AraratCheckLeaveBeforeUnloadManager;
  bool profiles = false;
  bool reverse = false;
  bool webstore_fixture = false;
  bool webstore_live = false;
  bool spotify_playback = g_ararat_callbacks.spotify_playback;
  for (int i = 1; i < argc; ++i) {
    if (!argv[i]) continue;
    if (strcmp(argv[i], "--") == 0) break;
    if (strcmp(argv[i], "--ararat-check=profiles") == 0) profiles = true;
    if (ararat::MediaStoreCheckEnabled() &&
        strcmp(argv[i], "--enable-features=AraratProtectedMedia") == 0)
      spotify_playback = true;
    if (strcmp(argv[i], "--ararat-check=webstore-fixture") == 0) webstore_fixture = true;
    if (strcmp(argv[i], "--ararat-check=webstore-live") == 0) webstore_live = true;
    if (strncmp(argv[i], "--ararat-cross-window-reverse-check=", 36) == 0) reverse = true;
  }
  AraratInstallExtensionUpdateHooks(webstore_fixture, webstore_live);
  g_trace_teardown = (profiles && reverse) || ararat::MediaStoreCheckEnabled();
  AraratInstallWindowFactory();
  AraratInstallPermissionPrompt();
  AraratInstallPasswordPrompt();
  g_ararat_quit_confirmation = [](bool powering_off, bool shortcut, bool is_repeat,
                                  void (^continue_quit)(void)) {
    return g_ararat_callbacks.confirm_quit &&
           g_ararat_callbacks.confirm_quit(g_ararat_callbacks.ctx, powering_off,
                                           shortcut, is_repeat, continue_quit);
  };
  g_ararat_reopen = [](bool has_visible_windows) {
    return g_ararat_callbacks.reopen &&
           g_ararat_callbacks.reopen(g_ararat_callbacks.ctx, has_visible_windows);
  };
  g_ararat_dock_menu = []() -> NSMenu* { return nil; };
  g_ararat_open_urls = [](NSArray* urls, Profile* profile) {
    if (!profile || AraratProfileBlocked(profile->GetOriginalProfile()->GetPath())) return;
    if (base::CommandLine::ForCurrentProcess()->HasSwitch("ararat-check"))
      std::fprintf(stderr, "ararat-trace: engine-external-open count=%lu otr=%d\n",
                   static_cast<unsigned long>(urls.count), profile && profile->IsOffTheRecord());
    if (profile && profile->IsOffTheRecord()) {
      AraratOpenOffTheRecordURLs(profile, urls);
      return;
    }
    if (g_ararat_callbacks.open_urls)
      g_ararat_callbacks.open_urls(g_ararat_callbacks.ctx, (__bridge void*)urls);
  };
  g_ararat_command_line_urls = [](const base::CommandLine& command_line,
                                  const base::FilePath& directory, Profile* profile) {
    if (!profile || command_line.GetArgs().empty()) return false;
    DispatchCommandLineURLs(command_line, directory, profile);
    return true;
  };
  // The hook is what the browser process adds; from here Chrome runs its own
  // path and our extra parts ride the stock client.
  g_ararat_add_browser_main_extra_parts = [](ChromeBrowserMainParts* parts) {
    if (base::FeatureList::IsEnabled(ararat::kProtectedMedia)) {
      g_ararat_attach_web_contents_observers = &ararat::AttachProtectedMediaUserAgent;
      g_ararat_populate_frame_binders = &ararat::PopulateProtectedMediaBinders;
      ararat::SetProtectedMediaPageFactory(
          base::BindRepeating(&ararat::OpenMediaPage));
      base::FilePath folder;
      if (base::FeatureList::IsEnabled(ararat::kProtectedMediaRecord) &&
          base::PathService::Get(chrome::DIR_USER_DATA, &folder)) {
        ararat::ProtectedMediaRecord::Start(
            folder.Append("protected-media-record.txt"), AraratEngineVersion());
      }
    }
    parts->AddParts(std::make_unique<AraratBrowserMainExtraParts>());
  };
  std::vector<const char*> browser_args(argv, argv + argc);
  // The site-controls check serves a throwaway self-signed loopback certificate and allows
  // exactly that key, so Chromium reports a secure connection without touching trust stores.
  // U27w's Websites check also asks for the camera: a VM usually has none, and getUserMedia is
  // denied with NO_HARDWARE before any prompt then, so it gets a fake capture device. Why not
  // --use-fake-ui-for-media-stream: that auto-accepts and would hide the prompt the check reads.
  for (int i = 1; i < argc; ++i) {
    if (argv[i] && strcmp(argv[i], "--ararat-screen=dialogs") == 0) {
      browser_args.push_back("--host-resolver-rules=MAP ararat-http.example.com 127.0.0.1");
      browser_args.push_back("--no-proxy-server");
      break;
    }
    if (argv[i] && (strcmp(argv[i], "--ararat-check=peek") == 0 ||
                    strcmp(argv[i], "--ararat-screen=peek") == 0)) {
      browser_args.push_back("--use-fake-device-for-media-stream");
      break;
    }
    if (argv[i] && (strcmp(argv[i], "--ararat-check=site-controls") == 0 ||
                    strcmp(argv[i], "--ararat-screen=site-controls") == 0 ||
                    strcmp(argv[i], "--ararat-screen=settings-websites") == 0 ||
                    strcmp(argv[i], "--ararat-screen=settings-privacy") == 0)) {
      browser_args.push_back(
          "--ignore-certificate-errors-spki-list=41bhvYwNSFKJywXg6t2xbgeAoiBIlI83FdLJO/ILKZg=");
      // Why not 127.0.0.1 for the plain page: loopback is potentially trustworthy, so Chromium
      // reports a neutral connection, never "not_secure". A named host mapped to loopback is
      // not trustworthy, which is what the check must exercise.
      browser_args.push_back("--host-resolver-rules=MAP ararat.test 127.0.0.1");
      if (strcmp(argv[i], "--ararat-screen=settings-websites") == 0)
        browser_args.push_back("--use-fake-device-for-media-stream");
      break;
    }
  }
  // U27p P2: the Privacy pane's "Ask sites not to sell or share my data". Chromium 157 ships the
  // Sec-GPC header and navigator.globalPrivacyControl behind these three existing features and
  // one existing profile pref (universal_optout.enabled); no Chromium code is patched for it.
  // Enabling them here, before ChromeMain reads the feature list, is the whole switch: the pref
  // the pane writes decides the signal on every page.
  //
  // Document PiP uses Chromium's standalone widget so opening it does not create a stock Browser.
  // The feature list is inserted before any `--` terminator so Chrome reads it as a switch.
  const std::string enabled_features = ararat::MergeEnabledFeatures(
      "UniversalOptOut,UniversalOptOutSettings,GlobalPrivacyControlApi,DocumentPipStandaloneWindow,BrowserInitiatedAutomaticPictureInPicture",
      browser_args, spotify_playback);
  browser_args.insert(browser_args.begin() + 1, enabled_features.c_str());
  bool has_no_startup_window = false;
  for (const char* arg : browser_args) {
    if (arg && strcmp(arg, "--") == 0) break;
    if (arg && (strcmp(arg, "--no-startup-window") == 0 ||
                strncmp(arg, "--no-startup-window=", 20) == 0)) {
      has_no_startup_window = true;
      break;
    }
  }
  if (!has_no_startup_window)
    browser_args.insert(browser_args.begin() + 1, "--no-startup-window");
  int browser_argc = static_cast<int>(browser_args.size());
  browser_args.push_back(nullptr);
  int result = ChromeMain(browser_argc, browser_args.data());
#if defined(ARARAT_TOUCH_ID_CHECK)
  AraratFinishTouchIDCheck();
#endif
  if (TraceTeardown()) std::fprintf(stderr, "ararat-teardown: ChromeMain returned=%d\n", result);
  return result == 0 && (!AraratCheckDialogIntegrity() || !AraratWindowCheckPassed() || (g_check_tabs && !AraratTabsCheckPassed()) || (g_check_split && !AraratSplitCheckPassed()) || (g_check_transfer && !AraratTransferCheckPassed()) ||
                         (g_check_slice && !g_slice_passed)) ? 1 : result;
}

__attribute__((visibility("default"))) void AraratQuit(AraratQuitReason reason) {
  // Before the started stage there is no task executor to post to; the extra
  // parts post the request once the loop is near. After it, any thread can
  // post, and AttemptExit is the engine's own quit path.
  int state = kQuitNotRequested;
  g_quit_state.compare_exchange_strong(state, reason);
  bool ready = state == kQuitUIReady;
  os_log(LifecycleLog(), "ararat_quit_request reason=%{public}d ui_ready=%{public}d",
         static_cast<int>(reason), ready);
  if (TraceTeardown()) std::fprintf(stderr, "ararat-teardown: quit entered ui_ready=%d\n", ready);
  if (!ready) {
    return;
  }
  if (TraceTeardown()) {
    bool posted = content::GetUIThreadTaskRunner({})->PostTask(
        FROM_HERE, base::BindOnce(&TraceAttemptExit));
    std::fprintf(stderr, "ararat-teardown: AttemptExit posted=%d\n", posted);
  } else {
    content::GetUIThreadTaskRunner({})->PostTask(
        FROM_HERE, base::BindOnce(&chrome::AttemptExit));
  }
}

__attribute__((visibility("default"))) NSString* AraratUserDataDirectory(void) {
  base::FilePath path;
  if (!base::PathService::Get(chrome::DIR_USER_DATA, &path))
    return nil;
  return [NSString stringWithUTF8String:path.value().c_str()];
}

__attribute__((visibility("default"))) NSString* AraratNonMenuShortcutHolder(NSEvent* event) {
  for (const auto& shortcut : GetShortcutsNotPresentInMainMenu()) {
    const int modifiers = (shortcut.command_key ? ui::EF_COMMAND_DOWN : 0) |
                          (shortcut.shift_key ? ui::EF_SHIFT_DOWN : 0) |
                          (shortcut.cntrl_key ? ui::EF_CONTROL_DOWN : 0) |
                          (shortcut.opt_key ? ui::EF_ALT_DOWN : 0);
    const ui::Accelerator accelerator(
        ui::KeyboardCodeFromKeyCode(shortcut.vkey_code), modifiers);
    auto* equivalent = ui::GetKeyEquivalentAndModifierMaskFromAccelerator(accelerator);
    NSMenuItem* item = [[NSMenuItem alloc] initWithTitle:@"" action:nil
                                        keyEquivalent:equivalent.keyEquivalent];
    item.keyEquivalentModifierMask = equivalent.modifierMask;
    if (![item cr_firesForKeyEquivalentEvent:event])
      continue;

    const int command = shortcut.chrome_command;
    if (command >= IDC_SELECT_TAB_0 && command <= IDC_SELECT_TAB_7)
      return [NSString stringWithFormat:@"Select Tab %d", command - IDC_SELECT_TAB_0 + 1];

    switch (command) {
      case IDC_SELECT_NEXT_TAB: return @"Select Next Tab";
      case IDC_SELECT_PREVIOUS_TAB: return @"Select Previous Tab";
      case IDC_MOVE_TAB_NEXT: return @"Move Tab Right";
      case IDC_MOVE_TAB_PREVIOUS: return @"Move Tab Left";
      case IDC_SELECT_LAST_TAB: return @"Select Last Tab";
      case IDC_SHOW_AVATAR_MENU: return @"Show Profile Menu";
      case IDC_SHOW_DOWNLOADS: return @"Downloads";
      case IDC_DEV_TOOLS_INSPECT: return @"Inspect Element";
      case IDC_FOCUS_NEXT_PANE: return @"Focus Next Browser Pane";
      case IDC_FOCUS_PREVIOUS_PANE: return @"Focus Previous Browser Pane";
      case IDC_FOCUS_INACTIVE_POPUP_FOR_ACCESSIBILITY: return @"Focus Inactive Popup";
      case IDC_SHOW_READING_MODE_KEYBOARD: return @"Open Reading Mode";
      case IDC_ADD_NEW_TAB_TO_GROUP: return @"Add New Tab to Group";
      case IDC_CREATE_NEW_TAB_GROUP: return @"Create New Tab Group";
      case IDC_CLOSE_TAB_GROUP: return @"Close Tab Group";
      case IDC_FOCUS_NEXT_TAB_GROUP: return @"Focus Next Tab Group";
      case IDC_FOCUS_PREV_TAB_GROUP: return @"Focus Previous Tab Group";
      case IDC_DEBUG_TOGGLE_TABLET_MODE: return @"Toggle Tablet Mode";
      case IDC_DEBUG_PRINT_VIEW_TREE: return @"Print View Tree";
      case IDC_DEBUG_PRINT_VIEW_TREE_DETAILS: return @"Print View Tree Details";
      default: return @"Chromium Browser Command";
    }
  }
  return nil;
}

__attribute__((visibility("default"))) NSUInteger AraratBrowserCount(void) {
  return GlobalBrowserCollection::GetInstance()->GetSize();
}

__attribute__((visibility("default"))) void AraratFinishSliceCheck(BOOL passed) {
  if (TraceTeardown()) std::fprintf(stderr, "ararat-teardown: finish entered passed=%d\n", passed);
  if (ararat::MediaStoreCheckEnabled()) {
    dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 5 * NSEC_PER_SEC), dispatch_get_main_queue(), ^{
      if (!g_browser_process) return;
      std::cerr << "ararat-teardown: trying=" << browser_shutdown::IsTryingToQuit()
                << " shutdown=" << g_browser_process->IsShuttingDown()
                << " " << *KeepAliveRegistry::GetInstance() << std::endl;
    });
  }
  g_slice_passed = passed;
  AraratQuit(AraratQuitCheck);
}
