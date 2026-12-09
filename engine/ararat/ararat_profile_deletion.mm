#import "ararat/core/ararat_profile_deletion.h"

#include <algorithm>
#include <cstdio>
#include <fcntl.h>
#include <signal.h>
#include <sys/stat.h>
#include <unistd.h>

#include "ararat/core/ararat_profile_access.h"
#import "ararat/core/ararat_passwords.h"
#include "ararat/core/ararat_tab_history.h"
#include "base/auto_reset.h"
#include "base/command_line.h"
#include "base/files/scoped_file.h"
#include "base/time/time.h"
#include "base/functional/bind.h"
#include "base/functional/callback_helpers.h"
#include "base/strings/sys_string_conversions.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/profiles/delete_profile_helper.h"
#include "chrome/browser/profiles/keep_alive/profile_keep_alive_types.h"
#include "chrome/browser/profiles/keep_alive/scoped_profile_keep_alive.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/profile_attributes_entry.h"
#include "chrome/browser/profiles/profile_attributes_storage.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/browser/profiles/profiles_state.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface_iterator.h"
#include "ui/base/base_window.h"
#include "chrome/browser/ui/unload_controller.h"
#include "chrome/common/chrome_switches.h"
#include "chrome/common/pref_names.h"
#include "components/prefs/pref_service.h"
#include "content/public/browser/download_manager.h"

namespace {
NSMutableSet<NSString*>* forbidden;
NSString* checking;
base::FilePath* helper_path;

NSString* Key(NSString* name) {
  return [[name stringByFoldingWithOptions:NSCaseInsensitiveSearch
                                    locale:[NSLocale localeWithLocaleIdentifier:@"en_US_POSIX"]]
      precomposedStringWithCanonicalMapping];
}

bool Blocked(const base::FilePath& path) {
  NSString* key = Key(base::SysUTF8ToNSString(path.BaseName().value()));
  return [forbidden containsObject:key] || (checking && [checking isEqualToString:key]);
}

bool BadName(NSString* name) {
  auto bytes = base::SysNSStringToUTF8(name);
  base::FilePath path(bytes);
  NSString* key = Key(name);
  return bytes.empty() || bytes.find('\0') != std::string::npos ||
         bytes.find('\\') != std::string::npos || path.BaseName() != path ||
         path.IsAbsolute() || bytes == "." || bytes == ".." ||
         [key isEqual:@"guest profile"] || [key isEqual:@"system profile"] || [key isEqual:@"ararat"];
}

enum class Disk { kAbsent, kDirectory, kUnknown };

Disk Identify(const base::FilePath& path) {
  // F_GETPATH gives the spelling on disk even on case-insensitive APFS.
  base::ScopedFD fd(open(path.value().c_str(), O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC));
  if (!fd.is_valid()) return errno == ENOENT ? Disk::kAbsent : Disk::kUnknown;
  char resolved[MAXPATHLEN];
  if (fcntl(fd.get(), F_GETPATH, resolved) != 0) return Disk::kUnknown;
  return base::FilePath(resolved).BaseName() == path.BaseName() ? Disk::kDirectory : Disk::kUnknown;
}

bool RegularEntry(ProfileAttributesEntry* entry) {
  return entry && !entry->IsEphemeral() && !entry->IsOmitted();
}

bool HasDirectoryAlias(ProfileManager* manager, const base::FilePath& path) {
  NSString* name = Key(base::SysUTF8ToNSString(path.BaseName().value()));
  struct stat target;
  bool exists = stat(path.value().c_str(), &target) == 0;
  for (auto* entry : manager->GetProfileAttributesStorage().GetAllProfilesAttributes()) {
    const auto& other = entry->GetPath();
    if (other == path || other.DirName() != manager->user_data_dir()) continue;
    if ([name isEqual:Key(base::SysUTF8ToNSString(other.BaseName().value()))]) return true;
    struct stat alias;
    if (exists && stat(other.value().c_str(), &alias) == 0 &&
        target.st_dev == alias.st_dev && target.st_ino == alias.st_ino) return true;
  }
  return false;
}

bool ValidDirectory(ProfileManager* manager, const base::FilePath& path) {
  auto* entry = manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(path);
  auto disk = Identify(path);
  return disk != Disk::kUnknown && (entry ? RegularEntry(entry) : disk == Disk::kAbsent) &&
         !HasDirectoryAlias(manager, path);
}

auto TargetBrowsers(const base::FilePath& path) {
  std::vector<base::WeakPtr<BrowserWindowInterface>> browsers;
  for (auto* browser : GetAllBrowserWindowInterfaces()) {
    if (browser->GetProfile()->GetOriginalProfile()->GetPath() == path)
      browsers.push_back(browser->GetWeakPtr());
  }
  return browsers;
}

bool DownloadsPending(Profile* profile) {
  if (!profile) return false;
  auto contexts = profile->GetAllOffTheRecordProfiles();
  contexts.push_back(profile);
  for (Profile* context : contexts) {
    auto* manager = context->GetDownloadManager();
    if (!manager || !manager->IsManagerInitialized() || manager->InProgressCount()) return true;
  }
  return false;
}
}  // namespace

bool AraratProfileDeletionCommitted(const base::FilePath& directory) {
  return [forbidden containsObject:Key(base::SysUTF8ToNSString(directory.BaseName().value()))];
}

@interface ARProfileDeletion : NSObject <ARProfileDeletionAPI>
@end

@implementation ARProfileDeletion {
  base::FilePath target_;
  base::FilePath fallback_;
  std::unique_ptr<ScopedProfileKeepAlive> fallback_keep_alive_;
  std::unique_ptr<ScopedProfileKeepAlive> target_keep_alive_;
  base::WeakPtr<BrowserWindowInterface> waiting_;
  std::vector<base::WeakPtr<BrowserWindowInterface>> checked_;
  BOOL (^begin_)(void);
  void (^progress_)(ARProfileDeletionPhase);
  void (^completion_)(BOOL, NSString*);
  BOOL committed_;
  BOOL closing_;
  BOOL helper_started_;
  BOOL history_drained_;
  BOOL crash_after_drain_for_check_;
  NSUInteger generation_;
  ARProfileDeletionPhase phase_;
  __weak NSWindow* original_key_window_;
  __weak NSResponder* original_responder_;
  BOOL presented_;
  base::TimeTicks deadline_;
}

- (void)configureBlocked:(NSArray<NSString*>*)directories fallback:(NSString*)fallback
  crashAfterDrainForCheck:(BOOL)crashAfterDrainForCheck {
  crash_after_drain_for_check_ = crashAfterDrainForCheck;
  forbidden = [NSMutableSet set];
  for (NSString* directory in directories) [forbidden addObject:Key(directory)];
  g_ararat_forbid_profile_window = &Blocked;
  g_ararat_forbid_profile_creation = [](const base::FilePath& path) {
    if (helper_path && path == *helper_path) { helper_path = nullptr; return false; }
    if (Blocked(path)) return true;
    struct stat info;
    return (checking || forbidden.count) && lstat(path.value().c_str(), &info) == 0 &&
           S_ISLNK(info.st_mode);
  };
  auto* cmd = base::CommandLine::ForCurrentProcess();
  auto requested = cmd->GetSwitchValuePath(switches::kProfileDirectory);
  if (fallback && (Blocked(ProfileManager::GetLastUsedProfileBaseName()) || Blocked(requested))) {
    base::FilePath name(base::SysNSStringToUTF8(fallback));
    CHECK(!BadName(fallback) && !Blocked(name));
    profiles::SetLastUsedProfile(name);
    if (!requested.empty()) cmd->AppendSwitchPath(switches::kProfileDirectory, name);
  }
}

- (NSArray<NSString*>*)regularDirectories {
  auto* manager = g_browser_process->profile_manager();
  NSMutableArray* names = [NSMutableArray array];
  for (auto* entry : manager->GetProfileAttributesStorage().GetAllProfilesAttributes()) {
    const auto& path = entry->GetPath();
    NSString* name = base::SysUTF8ToNSString(path.BaseName().value());
    if (RegularEntry(entry) && !BadName(name) && !Blocked(path) &&
        path.DirName() == manager->user_data_dir() && Identify(path) == Disk::kDirectory)
      [names addObject:name];
  }
  return names;
}

- (void)finish:(NSString*)error cancelled:(BOOL)cancelled {
  auto completion = completion_;
  ++generation_;
  completion_ = nil;
  checking = nil;
  if (!closing_) {
    for (auto& browser : checked_) if (browser && !browser->IsDeleteScheduled())
      UnloadController::From(browser.get())->ResetBeforeUnloadForShutdown();
  }
  AraratRestoreProfilePresentation();
  if (!closing_ && presented_ && original_key_window_.visible) {
    [original_key_window_ makeKeyAndOrderFront:nil];
    if (original_responder_) [original_key_window_ makeFirstResponder:original_responder_];
  }
  presented_ = NO;
  original_key_window_ = nil;
  original_responder_ = nil;
  checked_.clear();
  waiting_.reset();
  target_keep_alive_.reset();
  fallback_keep_alive_.reset();
  progress_ = nil;
  begin_ = nil;
  if (completion) completion(cancelled, error);
}

- (void)cancel {
  if (completion_ && !committed_) [self finish:nil cancelled:YES];
}

- (void)setPhase:(ARProfileDeletionPhase)phase {
  if (phase_ == phase) return;
  phase_ = phase;
  progress_(phase);
}

- (void)poll {
  auto generation = generation_;
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 200 * NSEC_PER_MSEC), dispatch_get_main_queue(), ^{
    if (generation == self->generation_) [self advance];
  });
}

- (void)advance {
  auto* manager = g_browser_process->profile_manager();
  if (!manager || g_browser_process->IsShuttingDown()) {
    [self finish:@"Chromium is shutting down." cancelled:NO];
    return;
  }
  auto* entry = manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(target_);
  const bool chromium_marked = g_browser_process->local_state()->GetList(prefs::kProfilesDeleted)
      .contains(target_.BaseName().value());
  if (!helper_started_ && committed_ && chromium_marked && entry && entry->IsEphemeral()) {
    // Chromium owns cleanup after marking. Rescheduling a marked path can trip its deletion checks.
    helper_started_ = YES;
    deadline_ = base::TimeTicks::Now() + base::Seconds(30);
  }
  if (helper_started_) {
    if (!entry) { [self finish:nil cancelled:NO]; return; }
    if (base::TimeTicks::Now() >= deadline_) {
      [self finish:@"Chromium has not unregistered this profile. Retry to check again." cancelled:NO];
      return;
    }
    [self poll];
    return;
  }
  if (manager->IsProfileTransitioning(target_) || waiting_) { [self poll]; return; }
  auto browsers = TargetBrowsers(target_);
  Profile* target_profile = manager->GetProfileByPath(target_);
  if (DownloadsPending(target_profile)) {
    [self setPhase:ARProfileDeletionPhaseDownloads];
    if (completion_) [self poll];
    return;
  }
  if (!closing_) {
    for (auto& weak : browsers) {
      if (!weak || weak->IsDeleteScheduled()) { [self poll]; return; }
      auto* controller = UnloadController::From(weak.get());
      if (controller->is_attempting_to_close_browser() &&
          !std::ranges::any_of(checked_, [&](const auto& old) { return old.get() == weak.get(); })) {
        [self finish:@"A window is already closing." cancelled:NO]; return;
      }
      if (controller->GetBrowserClosingStatus() == BrowserWindowInterface::ClosingStatus::kDeniedByPolicy) {
        [self finish:@"A browser window cannot close." cancelled:NO]; return;
      }
      if (!controller->TabsNeedBeforeUnloadFired()) continue;
      [self setPhase:ARProfileDeletionPhaseBeforeUnload];
      if (!completion_) return;
      if (!presented_) {
        original_key_window_ = NSApp.keyWindow;
        original_responder_ = original_key_window_.firstResponder;
        presented_ = YES;
      }
      AraratShowProfileForUnload(weak.get());
      checked_.push_back(weak);
      waiting_ = weak;
      auto generation = generation_;
      bool pending = controller->RunBeforeUnloadForShutdown(false, base::BindRepeating(^(bool accepted) {
        if (generation != self->generation_) return;
        self->waiting_.reset();
        if (!accepted) {
          [self finish:self->committed_ ? @"A window kept the profile open. Retry to continue." : nil
             cancelled:!self->committed_];
        }
      }));
      if (pending) { if (completion_) [self poll]; return; }
      waiting_.reset();
    }
    if (!ValidDirectory(manager, fallback_) || !fallback_keep_alive_ ||
        (entry && !RegularEntry(entry)) || Identify(target_) == Disk::kUnknown ||
        HasDirectoryAlias(manager, target_)) {
      [self finish:@"The profile directory could not be verified." cancelled:NO]; return;
    }
    if (!entry && Identify(target_) != Disk::kAbsent &&
        !(committed_ && chromium_marked)) {
      [self finish:@"Files remain in a directory Chromium does not recognize." cancelled:NO]; return;
    }
    // Closing the last browser can otherwise unload the profile before the helper clears its keyed data.
    if (target_profile && !(target_keep_alive_ = ScopedProfileKeepAlive::TryAcquire(
            target_profile, ProfileKeepAliveOrigin::kProfileDeletionProcess))) {
      [self finish:@"Chromium is unloading the profile. Retry to continue." cancelled:NO]; return;
    }
    if (!begin_()) { [self finish:@"The profile deletion could not begin." cancelled:NO]; return; }
    committed_ = YES;
    closing_ = YES;
    [forbidden addObject:checking];
    AraratInvalidateProfilePasswords(target_);
    profiles::SetLastUsedProfile(fallback_.BaseName());
    [self setPhase:ARProfileDeletionPhaseDeleting];
    AraratReleaseProfileHosts(base::SysUTF8ToNSString(target_.BaseName().value()),
                              base::SysUTF8ToNSString(fallback_.BaseName().value()));
    for (auto& weak : browsers) if (weak && !weak->IsDeleteScheduled()) weak->GetWindow()->Close();
    auto generation = generation_;
    ararat::tab_history::TabHistory::Get().sequence().Barrier(base::BindOnce(^{
      if (generation == self->generation_) self->history_drained_ = YES;
    }));
    deadline_ = base::TimeTicks::Now() + base::Seconds(30);
    [self poll]; return;
  }
  if (!browsers.empty() || !history_drained_) {
    if (base::TimeTicks::Now() >= deadline_) {
      [self finish:@"Chromium is still closing the profile. Retry to continue." cancelled:NO]; return;
    }
    [self poll]; return;
  }
  if (!entry) {
    [self finish:Identify(target_) == Disk::kAbsent || chromium_marked ? nil :
        @"Files remain in a directory Chromium does not recognize." cancelled:NO];
    return;
  }
  if (!ValidDirectory(manager, target_)) { [self finish:@"The profile directory changed." cancelled:NO]; return; }
  if (crash_after_drain_for_check_ && target_.BaseName().value() == "Default") {
    std::fprintf(stderr, "ararat-trace: profiledelete checkpoint=drained\n");
    kill(getpid(), SIGKILL);
  }
  helper_started_ = YES;
  profiles::SetLastUsedProfile(fallback_.BaseName());
  // The helper loads the target once to clear profile-keyed data outside its directory.
  base::AutoReset<base::FilePath*> permit(&helper_path, &target_);
  manager->GetDeleteProfileHelper().MaybeScheduleProfileForDeletion(
      target_, base::DoNothing(), ProfileMetrics::DELETE_PROFILE_SETTINGS);
  deadline_ = base::TimeTicks::Now() + base::Seconds(30);
  [self poll];
}

- (void)deleteDirectory:(NSString*)directory fallback:(NSString*)fallback resume:(BOOL)resume
                  begin:(BOOL (^)(void))begin progress:(void (^)(ARProfileDeletionPhase))progress
             completion:(void (^)(BOOL, NSString*))completion {
  auto* manager = g_browser_process->profile_manager();
  if (completion_ || !manager || BadName(directory) || BadName(fallback) ||
      [Key(directory) isEqual:Key(fallback)] || [forbidden containsObject:Key(fallback)] ||
      (!resume && [forbidden containsObject:Key(directory)])) {
    completion(NO, @"The profile is unavailable."); return;
  }
  target_ = manager->user_data_dir().Append(base::SysNSStringToUTF8(directory));
  fallback_ = manager->user_data_dir().Append(base::SysNSStringToUTF8(fallback));
  if (!ValidDirectory(manager, fallback_)) { completion(NO, @"The fallback profile directory could not be verified."); return; }
  committed_ = resume;
  history_drained_ = closing_ = helper_started_ = NO;
  checking = Key(directory);
  begin_ = [begin copy];
  progress_ = [progress copy];
  completion_ = [completion copy];
  phase_ = ARProfileDeletionPhasePreparing;
  auto generation = ++generation_;
  progress(phase_);
  if (!completion_) return;
  manager->CreateProfileAsync(fallback_, base::BindOnce(^(Profile* loaded) {
    if (generation != self->generation_) return;
    if (!loaded || !loaded->IsRegularProfile() || loaded->GetPath() != self->fallback_ ||
        !(self->fallback_keep_alive_ = ScopedProfileKeepAlive::TryAcquire(loaded, ProfileKeepAliveOrigin::kBrowserWindow))) {
      [self finish:@"The fallback profile could not be loaded." cancelled:NO]; return;
    }
    [self advance];
  }));
}
@end

id<ARProfileDeletionAPI> AraratProfileDeletionEngine() {
  static ARProfileDeletion* engine = [[ARProfileDeletion alloc] init];
  return engine;
}
