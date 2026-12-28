#import "ararat/core/ararat_protected_media_store.h"

#import <WebKit/WebKit.h>
#include <signal.h>
#include <sys/sysctl.h>
#include <unistd.h>

#include <cstdio>
#include <set>
#include <utility>

#import "ararat/core/ararat_profile_deletion.h"
#include "base/base64.h"
#include "base/command_line.h"
#include "base/files/file_util.h"
#include "base/functional/bind.h"
#include "base/json/json_reader.h"
#include "base/json/values_util.h"
#include "base/no_destructor.h"
#include "base/run_loop.h"
#include "base/strings/string_util.h"
#include "base/strings/sys_string_conversions.h"
#include "base/threading/thread_restrictions.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "components/prefs/pref_service.h"
#include "content/public/browser/browsing_data_filter_builder.h"
#include "content/public/browser/browsing_data_remover.h"

namespace ararat {
namespace {

bool enabled;

bool ClearExceptSpotify(Profile* profile) {
  using Remover = content::BrowsingDataRemover;
  using Filter = content::BrowsingDataFilterBuilder;
  struct Result final : Remover::Observer {
    void OnBrowsingDataRemoverDone(uint64_t failed) override {
      success = failed == 0;
      loop.Quit();
    }
    base::RunLoop loop{base::RunLoop::Type::kNestableTasksAllowed};
    bool success = false;
  } result;
  auto filter = Filter::Create(Filter::Mode::kPreserve);
  filter->AddRegisterableDomain("spotify.com");
  auto* remover = profile->GetBrowsingDataRemover();
  remover->AddObserver(&result);
  remover->RemoveWithFilterAndReply({}, base::Time::Max(), Remover::DATA_TYPE_MEDIA_LICENSES,
                                    Remover::ORIGIN_TYPE_UNPROTECTED_WEB, std::move(filter),
                                    &result);
  result.loop.Run();
  remover->RemoveObserver(&result);
  return result.success;
}

class PlayingPage : public ProtectedMediaPage::Client {
 public:
  bool Start(Profile* profile) {
    moving_ = false;
    base::RunLoop loop(base::RunLoop::Type::kNestableTasksAllowed);
    ready_ = loop.QuitClosure();
    page_ = OpenMediaPage(profile, this);
    if (page_) loop.Run();
    ready_.Reset();
    return page_ && moving_;
  }

  void OnPageReady() override {
    const std::string header("RIFF\xa4\xa9\x03\0WAVEfmt \x10\0\0\0\1\0\1\0"
                             "\x40\x1f\0\0\x40\x1f\0\0\1\0\10\0data\x80\xa9\3\0",
                             44);
    page_->Post(R"({"op":"load","generation":1,"muted":true,"url":"data:audio/wav;base64,)" +
                base::Base64Encode(header + std::string(240000, '\x80')) + R"("})");
    page_->Post(R"({"op":"rate","generation":1,"rate":1})");
  }

  void OnPageMessage(std::string_view json) override {
    auto state = base::JSONReader::ReadDict(json, 0);
    if (!state) return;
    moving_ =
        state->FindDouble("rate").value_or(0) > 0 && state->FindDouble("time").value_or(0) > 0;
    const auto* op = state->FindString("op");
    if (ready_ && (moving_ || (op && *op == "error"))) ready_.Run();
  }

  void OnPageGone() override {
    page_.reset();
    if (ready_) ready_.Run();
  }

  void OnSegmentRequested(int, int, size_t) override { OnPageGone(); }
  void OnSegmentCancelled(int) override {}
  bool closed() const { return !page_; }

 private:
  std::unique_ptr<ProtectedMediaPage> page_;
  base::RepeatingClosure ready_;
  bool moving_ = false;
};

Profile* Load(ProfileManager* manager, const std::string& name) {
  base::RunLoop loop(base::RunLoop::Type::kNestableTasksAllowed);
  __block Profile* profile = nullptr;
  auto quit = loop.QuitClosure();
  manager->CreateProfileAsync(manager->user_data_dir().Append(name),
                              base::BindOnce(^(Profile* result) {
                                profile = result;
                                quit.Run();
                              }));
  loop.Run();
  return profile;
}

NSUUID* Identifier(const base::DictValue& records,
                   const std::string& name,
                   const std::string& root,
                   const std::string& identity = {}) {
  for (auto [key, value] : records) {
    auto* record = value.GetIfDict();
    if (record && key.size() == 36 && key[14] == '8' && record->FindString("profile") &&
        *record->FindString("profile") == name && record->FindString("root") &&
        (root.empty() || *record->FindString("root") == root) &&
        (identity.empty() ||
         (record->FindString("identity") && *record->FindString("identity") == identity))) {
      return [[NSUUID alloc] initWithUUIDString:base::SysUTF8ToNSString(key)];
    }
  }
  return nil;
}

NSArray<NSUUID*>* Existing() {
  base::RunLoop loop(base::RunLoop::Type::kNestableTasksAllowed);
  __block NSArray<NSUUID*>* result = nil;
  auto quit = loop.QuitClosure();
  if (@available(macOS 14.0, *)) {
    if (!NSClassFromString(@"WKWebsiteDataStore")) return nil;
    [NSClassFromString(@"WKWebsiteDataStore")
        fetchAllDataStoreIdentifiers:^(NSArray<NSUUID*>* ids) {
          result = ids;
          quit.Run();
        }];
    loop.Run();
  }
  return result;
}

}

bool MediaStoreCheckEnabled() {
  return enabled;
}

void CheckMediaStoreArguments(int argc, const char** argv, const std::string& temp_dir) {
  bool request = false;
  bool check = false;
  bool media = false;
  for (int i = 1; i < argc; ++i) {
    std::string_view arg = base::TrimWhitespaceASCII(argv[i] ? argv[i] : "", base::TRIM_ALL);
    if (arg == "--") break;
    if (!arg.starts_with("-")) continue;
    arg.remove_prefix(arg.starts_with("--") ? 2 : 1);
    check |= arg.starts_with("ararat-check=") || arg.starts_with("ararat-screen=");
    media |= arg.starts_with("enable-features=") &&
             arg.find("AraratProtectedMedia") != std::string_view::npos;
    request |= arg == "ararat-check=media-store" || arg.starts_with("ararat-media-case=");
  }
  if (!request && !(check && media)) return;
  auto refuse = [] {
    std::fprintf(
        stderr,
        "engine: media-store requires an isolated scratch directory in the disposable VM\n");
    exit(2);
  };
  int guest = 0;
  size_t size = sizeof(guest);
  if (sysctlbyname("kern.hv_vmm_present", &guest, &size, nullptr, 0) || guest != 1 ||
      ![NSUserName() isEqual:@"lume"] || argc != 9)
    refuse();
  std::set<std::string> args;
  base::FilePath profile;
  std::string scenario;
  for (int i = 1; i < argc; ++i) {
    const std::string arg(argv[i]);
    if (arg.starts_with("--user-data-dir=")) profile = base::FilePath(arg.substr(16));
    if (arg.starts_with("--ararat-media-case=")) scenario = arg.substr(20);
    args.insert(arg);
  }
  const auto root = profile.DirName();
  const auto db = root.Append("workspace.sqlite");
  if (args != std::set<std::string>{"--ararat-check=media-store", "--use-mock-keychain",
                                    "--disable-features=SystemNotifications,AsyncDns",
                                    "--enable-features=AraratProtectedMedia",
                                    "--disable-background-networking",
                                    "--ararat-media-case=" + scenario,
                                    "--user-data-dir=" + profile.value(),
                                    "--ararat-db=" + db.value()} ||
      !std::set<std::string>{"seed", "copy", "clear", "intent", "pending", "marked", "removed",
                             "lost", "failure", "verify", "unused", "reuse", "live"}
           .contains(scenario) ||
      !root.BaseName().value().starts_with("ararat-media-store.") ||
      root.DirName() != base::MakeAbsoluteFilePath(base::FilePath(temp_dir)) ||
      profile != root.Append(scenario == "copy" ? "copy" : "profile") ||
      base::MakeAbsoluteFilePath(profile) != profile || !base::DirectoryExists(profile) ||
      base::IsLink(db) || base::IsLink(root.Append("Local State")) ||
      base::IsLink(profile.Append("Local State")) || base::IsLink(profile.Append("Default")) ||
      base::IsLink(profile.Append("Profile 1")))
    refuse();
  enabled = true;
}

void MediaStoreCheckpoint(std::string_view step) {
  if (enabled &&
      base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-media-case") == step) {
    std::fprintf(stderr, "ararat-trace: media-store checkpoint=%s\n", std::string(step).c_str());
    kill(getpid(), SIGKILL);
  }
}

bool CheckMediaStore(NSString* step) {
  if (!enabled || !HasMediaStores() || !LoadProtectedMediaWebKit()) return false;
  const auto scenario =
      base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-media-case");
  auto* manager = g_browser_process->profile_manager();
  const auto& root = manager->user_data_dir();
  const auto identity = AraratDirectoryIdentity(root);
  auto* state = g_browser_process->local_state();
  auto records = [&]() -> const base::DictValue& { return state->GetDict(kMediaStores); };
  auto target = [&] {
    return Identifier(records(), "Profile 1", identity,
                      scenario == "reuse" ? AraratDirectoryIdentity(root.Append("Profile 1")) : "");
  };
  auto survivor = [&] { return Identifier(records(), "Default", identity); };
  static base::NoDestructor<PlayingPage> active;
  static base::NoDestructor<PlayingPage> other;
  static WKWebView* busy;
  static NSSet<NSUUID*>* before;
  auto saved = [&] {
    base::ScopedAllowBlockingForTesting allow;
    return AraratReadLocalState(root.DirName());
  }();
  const auto* seed = saved ? saved->FindDictByDottedPath(kMediaStores) : nullptr;
  NSUUID* original = seed ? Identifier(*seed, "Profile 1", {}) : nil;
  NSUUID* kept = seed ? Identifier(*seed, "Default", {}) : nil;
  auto holdOpen = [](NSUUID* uuid) {
    if (@available(macOS 14.0, *)) {
      WKWebViewConfiguration* config = [[NSClassFromString(@"WKWebViewConfiguration") alloc] init];
      config.websiteDataStore =
          [NSClassFromString(@"WKWebsiteDataStore") dataStoreForIdentifier:uuid];
      busy = [[NSClassFromString(@"WKWebView") alloc] initWithFrame:NSZeroRect
                                                      configuration:config];
    }
    return busy != nil;
  };
  if ([step isEqual:@"removed"]) {
    auto* existing = Existing();
    return existing && active->closed() && !target() && ![existing containsObject:original] &&
           [existing containsObject:kept] && [survivor() isEqual:kept];
  }
  if ([step isEqual:@"retained"]) {
    auto* record = records().FindDict(base::SysNSStringToUTF8(original.UUIDString.lowercaseString));
    busy = nil;
    if (!active->closed() || !record || !record->FindBool("pending").value_or(false) ||
        ![Existing() containsObject:original])
      return false;
    auto* profile = manager->GetProfileByPath(root.Append("Profile 1"));
    if (!profile || !active->Start(profile)) return false;
    for (auto [key, value] : records()) {
      auto* row = value.GetIfDict();
      if (!row || !row->FindString("profile") || *row->FindString("profile") != "Profile 1" ||
          row->FindBool("pending").value_or(true))
        continue;
      NSUUID* fresh = [[NSUUID alloc] initWithUUIDString:base::SysUTF8ToNSString(key)];
      return ![fresh isEqual:original] && [Existing() containsObject:fresh];
    }
    return false;
  }
  if ([step isEqual:@"unchanged"]) {
    auto* existing = Existing();
    return [existing containsObject:original] && [existing containsObject:kept];
  }
  if ([step isEqual:@"playing"]) {
    auto* first = manager->GetProfileByPath(root.Append("Default"));
    auto* second = manager->GetProfileByPath(root.Append("Profile 1"));
    return first && second && other->Start(first) && active->Start(second) && holdOpen(kept);
  }
  if ([step isEqual:@"retry"]) {
    busy = nil;
    return active->closed() && other->closed() && [Existing() containsObject:kept] &&
           [survivor() isEqual:kept] && CheckMediaStore(@"lost");
  }
  if ([step isEqual:@"lost"]) return records().FindBool("lost").value_or(false);
  if ([step isEqual:@"reset"]) {
    auto disk = [&] {
      base::ScopedAllowBlockingForTesting allow;
      return AraratReadLocalState(root);
    }();
    auto* existing = Existing();
    for (NSUUID* uuid in existing) {
      if ([uuid.UUIDString characterAtIndex:14] == '8') return false;
    }
    return existing && records().empty() && disk && !disk->FindByDottedPath(kMediaStores) &&
           active->closed() && other->closed();
  }
  if ([step isEqual:@"empty"]) {
    if (target() || survivor() || !active->closed()) return false;
    auto* existing = Existing();
    if (scenario == "unused")
      return existing && records().empty() && [before isEqualToSet:[NSSet setWithArray:existing]];
    return existing && ![existing containsObject:original] && ![existing containsObject:kept];
  }
  if ([step isEqual:@"isolated"])
    return !target() && active->closed() && CheckMediaStore(@"unchanged");
  if (![step isEqual:@"open"]) return false;
  Profile* first = Load(manager, "Default");
  if (!first || identity.empty()) return false;
  if (scenario == "verify") return original && kept && CheckMediaStore(@"removed");
  Profile* second = Load(manager, "Profile 1");
  if (!second) return false;
  if (scenario == "unused") {
    auto* existing = Existing();
    if (!existing) return false;
    before = [NSSet setWithArray:existing];
    return records().empty();
  }
  if (scenario == "lost") return original && kept && CheckMediaStore(@"lost");
  if (scenario == "clear") {
    if (!original || !kept) return false;
    auto changed = records().Clone();
    for (NSUUID* uuid in @[ original, kept ]) {
      auto* row = changed.FindDict(base::SysNSStringToUTF8(uuid.UUIDString.lowercaseString));
      if (!row) return false;
      row->Set("created", base::TimeToValue(base::Time::Now() - base::Hours(2)));
      row->Set("ended", base::TimeToValue(base::Time::Now() - base::Minutes(90)));
    }
    state->SetDict(kMediaStores, std::move(changed));
  }
  if (!active->Start(second) || !target()) return false;
  if (scenario == "seed") {
    if (!other->Start(first) || !survivor() || [target() isEqual:survivor()]) return false;
    active->OnPageGone();
    other->OnPageGone();
    base::RunLoop loop(base::RunLoop::Type::kNestableTasksAllowed);
    auto quit = loop.QuitClosure();
    AfterMediaRecovery(^{ quit.Run(); });
    loop.Run();
    auto* existing = Existing();
    for (NSUUID* uuid in @[ target(), survivor() ]) {
      auto* row = records().FindDict(base::SysNSStringToUTF8(uuid.UUIDString.lowercaseString));
      if (!row || !row->Find("ended") || ![existing containsObject:uuid]) return false;
    }
    return true;
  }
  if (!original || !kept) return false;
  if (scenario == "copy" || scenario == "reuse")
    return ![target() isEqual:original] && [Existing() containsObject:target()];
  if (![target() isEqual:original] || ![survivor() isEqual:kept]) return false;
  if (scenario == "clear") return ClearExceptSpotify(second) && !active->closed();
  if (scenario == "failure") return holdOpen(original);
  return true;
}

}
