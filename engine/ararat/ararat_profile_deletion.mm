#import "ararat/core/ararat_profile_deletion.h"

#include <algorithm>
#include <atomic>
#include <cstdio>
#include <fcntl.h>
#include <memory>
#include <optional>
#include <signal.h>
#include <sys/attr.h>
#include <sys/stat.h>
#include <uuid/uuid.h>
#include <unistd.h>

#include "ararat/core/ararat_profile_access.h"
#include "ararat/core/ararat_protected_media_store.h"
#import "ararat/core/ararat_passwords.h"
#include "ararat/core/ararat_tab_history.h"
#include "base/auto_reset.h"
#include "base/command_line.h"
#include "base/files/scoped_file.h"
#include "base/files/file_util.h"
#include "base/json/json_reader.h"
#include "base/task/sequenced_task_runner.h"
#include "base/task/thread_pool.h"
#include "base/time/time.h"
#include "base/functional/bind.h"
#include "base/functional/callback_helpers.h"
#include "base/strings/sys_string_conversions.h"
#include "chrome/browser/after_startup_task_utils.h"
#include "chrome/browser/sessions/session_restore.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/profiles/delete_profile_helper.h"
#include "chrome/browser/profiles/keep_alive/profile_keep_alive_types.h"
#include "chrome/browser/profiles/keep_alive/scoped_profile_keep_alive.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/nuke_profile_directory_utils.h"
#include "chrome/browser/profiles/profile_attributes_entry.h"
#include "chrome/browser/profiles/profile_attributes_storage.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/browser/profiles/profiles_state.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface_iterator.h"
#include "ui/base/base_window.h"
#include "chrome/browser/ui/unload_controller.h"
#include "chrome/common/chrome_switches.h"
#include "chrome/common/chrome_constants.h"
#include "chrome/common/pref_names.h"
#include "components/prefs/pref_service.h"
#include "components/prefs/scoped_user_pref_update.h"
#include "content/public/browser/download_manager.h"

namespace {
NSMutableSet<NSString*>* forbidden;
bool resume_deletion;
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

Disk IdentifyDirectory(int fd, const base::FilePath& path, std::string* identity) {
  // F_GETPATH gives the spelling on disk even on case-insensitive APFS.
  char resolved[MAXPATHLEN];
  if (fcntl(fd, F_GETPATH, resolved) != 0) return Disk::kUnknown;
  if (base::FilePath(resolved).BaseName() != path.BaseName()) return Disk::kUnknown;
  if (identity) {
    struct stat info;
    struct attrlist attributes = {};
    attributes.bitmapcount = ATTR_BIT_MAP_COUNT;
    attributes.volattr = ATTR_VOL_INFO | ATTR_VOL_UUID;
    struct { uint32_t size; uuid_t uuid; } volume = {};
    if (fstat(fd, &info) != 0 ||
        fgetattrlist(fd, &attributes, &volume, sizeof(volume), 0) != 0 ||
        volume.size != sizeof(volume) || uuid_is_null(volume.uuid)) return Disk::kUnknown;
    uuid_string_t uuid;
    uuid_unparse_lower(volume.uuid, uuid);
    *identity = std::string(uuid) + ":" + std::to_string(info.st_ino) + ":" +
                std::to_string(info.st_birthtimespec.tv_sec) + ":" + std::to_string(info.st_birthtimespec.tv_nsec);
  }
  return Disk::kDirectory;
}

Disk Identify(const base::FilePath& path, std::string* identity = nullptr) {
  base::ScopedFD fd(open(path.value().c_str(), O_RDONLY | O_DIRECTORY | O_NOFOLLOW | O_CLOEXEC));
  if (!fd.is_valid()) return errno == ENOENT ? Disk::kAbsent : Disk::kUnknown;
  return IdentifyDirectory(fd.get(), path, identity);
}

bool MatchesIdentity(const base::DictValue* record, const std::string& identity) {
  const auto* saved = record ? record->FindString("identity") : nullptr;
  return saved && !identity.empty() && *saved == identity;
}

std::shared_ptr<std::atomic_bool> TrackRemoval(const base::FilePath& path, const std::string& expected,
                                               bool crash_after_removal = false) {
  auto verify = base::BindRepeating([](const base::FilePath& target,
                                      const std::string& saved, int fd) {
    std::string identity;
    return IdentifyDirectory(fd, target, &identity) == Disk::kDirectory && identity == saved;
  }, path, expected);
  auto active = std::make_shared<std::atomic_bool>(false);
  auto remove = base::BindRepeating(&base::DeleteVerifiedDirectory, path, verify);
  TrackAraratProfileRemoval(path, base::BindRepeating(^{
    active->store(true);
    bool removed = remove.Run();
    if (removed && crash_after_removal) {
      std::fprintf(stderr, "ararat-trace: profiledelete checkpoint=removed\n");
      kill(getpid(), SIGKILL);
    }
    active->store(false);
    return removed;
  }));
  return active;
}

}

std::string AraratDirectoryIdentity(const base::FilePath& path) {
  std::string identity;
  Identify(path, &identity);
  return identity;
}

std::optional<base::DictValue> AraratReadLocalState(const base::FilePath& user_data) {
  std::string data;
  if (!base::ReadFileToString(user_data.Append(chrome::kLocalStateFilename), &data)) return std::nullopt;
  return base::JSONReader::ReadDict(data, base::JSON_PARSE_CHROMIUM_EXTENSIONS);
}

namespace {
bool SavedCancellation(const base::FilePath& target) {
  const auto name = target.BaseName().value();
  const auto state = AraratReadLocalState(target.DirName());
  const auto* records = state ? state->FindDictByDottedPath(prefs::kAraratProfileDeletions) : nullptr;
  const auto* record = records ? records->FindDict(name) : nullptr;
  const auto* deleted = state ? state->FindListByDottedPath(prefs::kProfilesDeleted) : nullptr;
  return record && record->FindBool("cancelled").value_or(false) && (!deleted || !deleted->contains(name));
}

bool SavedDeletionRecord(const base::FilePath& target, const std::string& identity, bool marked) {
  auto state = AraratReadLocalState(target.DirName());
  const auto* records = state ? state->FindDictByDottedPath(prefs::kAraratProfileDeletions) : nullptr;
  const auto* record = records ? records->FindDict(target.BaseName().value()) : nullptr;
  return MatchesIdentity(record, identity) && record->FindBool("marked") == marked;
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

void ScheduleStartupCompletionForDeletion() {
  base::SequencedTaskRunner::GetCurrentDefault()->PostNonNestableDelayedTask(
      FROM_HERE, base::BindOnce([] {
        if (AfterStartupTaskUtils::IsBrowserStartupComplete()) return;
        if (SessionRestore::IsAnySessionCurrentlyRestoring())
          return ScheduleStartupCompletionForDeletion();
        AfterStartupTaskUtils::SetBrowserStartupIsCompleteForTesting();
      }), base::Seconds(1));
}
}  // namespace

void AraratScheduleStartupCompletionForPendingDeletion() {
  if (resume_deletion) ScheduleStartupCompletionForDeletion();
}

bool AraratProfileDeletionCommitted(const base::FilePath& directory) {
  return [forbidden containsObject:Key(base::SysUTF8ToNSString(directory.BaseName().value()))];
}

@interface ARProfileDeletion : NSObject <ARProfileDeletionAPI, ARMediaStoreCheckAPI>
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
  void (^completion_)(ARProfileDeletionResult, NSString*);
  NSString* blocked_directory_;
  BOOL cancelling_;
  BOOL committed_;
  std::shared_ptr<std::atomic_bool> removing_;
  BOOL closing_;
  BOOL helper_started_;
  BOOL history_drained_;
  BOOL registration_saved_;
  NSString* checkpoint_for_check_;
  NSUInteger generation_;
  ARProfileDeletionPhase phase_;
  __weak NSWindow* original_key_window_;
  __weak NSResponder* original_responder_;
  BOOL presented_;
  base::TimeTicks deadline_;
}

- (void)checkMediaStore:(NSString*)step reply:(void (^)(BOOL))reply {
  base::SequencedTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
    reply(ararat::CheckMediaStore(step));
  }));
}

- (void)configureBlocked:(NSArray<NSString*>*)directories pending:(NSString*)pending fallback:(NSString*)fallback
  checkpointForCheck:(NSString*)checkpoint {
  checkpoint_for_check_ = [checkpoint copy];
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
  auto* local_state = g_browser_process->local_state();
  {
    ScopedDictPrefUpdate records(local_state, prefs::kAraratProfileDeletions);
    std::vector<std::string> finished;
    for (const auto [name, value] : *records) {
      const auto* record = value.GetIfDict();
      if (record && record->FindBool("cancelled").value_or(false) &&
          name != base::SysNSStringToUTF8(pending ?: @"")) finished.push_back(name);
    }
    for (const auto& name : finished) records->Remove(name);
  }
  const auto& records = local_state->GetDict(prefs::kAraratProfileDeletions);
  for (NSString* directory in directories) {
    if (BadName(directory)) continue;
    auto name = base::SysNSStringToUTF8(directory);
    auto* record = records.FindDict(name);
    auto* manager = g_browser_process->profile_manager();
    const auto path = manager->user_data_dir().Append(name);
    if ((!record && ![directory isEqual:pending]) ||
        (record && record->FindBool("cancelled").value_or(false))) {
      CancelAraratProfileRemoval(path, true);
      continue;
    }
    if (!record) {
      TrackRemoval(path, {});
      continue;
    }
    auto* saved = record->FindString("identity");
    auto active = TrackRemoval(path, saved ? *saved : std::string());
    if ([directory isEqual:pending]) removing_ = active;
    if (!record->FindBool("marked").value_or(false)) continue;
    std::string identity;
    if (Identify(path, &identity) != Disk::kDirectory ||
        !MatchesIdentity(record, identity) ||
        HasDirectoryAlias(manager, path) ||
        manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(path) ||
        local_state->GetList(prefs::kProfilesDeleted).contains(name)) continue;
    ScopedListPrefUpdate deleted(local_state, prefs::kProfilesDeleted);
    deleted->Append(name);
  }
  resume_deletion = pending || !local_state->GetList(prefs::kProfilesDeleted).empty();
  ararat::PrepareMediaStores(pending);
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

- (void)reconcileReusedDirectories:(NSArray<NSString*>*)confirmed
                             commit:(BOOL (^)(NSArray<NSString*>*))commit {
  auto* manager = g_browser_process->profile_manager();
  auto* local_state = g_browser_process->local_state();
  const auto& records = local_state->GetDict(prefs::kAraratProfileDeletions);
  const auto& removing = local_state->GetList(prefs::kProfilesDeleted);
  NSMutableArray<NSString*>* reused = [NSMutableArray array];
  for (NSString* directory in confirmed) {
    if (BadName(directory)) continue;
    auto name = base::SysNSStringToUTF8(directory);
    auto path = manager->user_data_dir().Append(name);
    if (!Blocked(path) || removing.contains(name) || HasDirectoryAlias(manager, path) ||
        !RegularEntry(manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(path))) continue;
    std::string identity;
    if (Identify(path, &identity) != Disk::kDirectory) continue;
    if (auto* record = records.FindDict(name)) {
      auto* retired_identity = record->FindString("identity");
      if (!record->FindBool("marked").value_or(false) || !retired_identity ||
          *retired_identity == identity) continue;
    }
    [reused addObject:directory];
  }
  if (!reused.count || !commit(reused)) return;
  ScopedDictPrefUpdate saved(local_state, prefs::kAraratProfileDeletions);
  for (NSString* directory in reused) {
    auto name = base::SysNSStringToUTF8(directory);
    CancelAraratProfileRemoval(manager->user_data_dir().Append(name), false);
    [forbidden removeObject:Key(directory)];
    saved->Remove(name);
  }
}

- (void)finish:(NSString*)error result:(ARProfileDeletionResult)result {
  if (result == ARProfileDeletionResultBlocked)
    blocked_directory_ = base::SysUTF8ToNSString(target_.BaseName().value());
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
  if (completion) completion(result, error);
}

- (void)cancel {
  if (completion_ && !committed_) [self finish:nil result:ARProfileDeletionResultCancelled];
}

- (void)cancelBlockedDirectory:(NSString*)directory keepState:(BOOL (^)(BOOL))keepState
                    completion:(void (^)(NSString*))completion {
  if (completion_ || cancelling_ || ![blocked_directory_ isEqual:directory] ||
      target_.BaseName().value() != base::SysNSStringToUTF8(directory)) {
    completion(@"The blocked profile deletion has changed.");
    return;
  }
  cancelling_ = YES;
  const auto path = target_;
  const auto name = path.BaseName().value();
  CancelAraratProfileRemoval(path, true);
  auto* local_state = g_browser_process->local_state();
  {
    ScopedListPrefUpdate deleted(local_state, prefs::kProfilesDeleted);
    deleted->EraseValue(base::Value(name));
    ScopedDictPrefUpdate records(local_state, prefs::kAraratProfileDeletions);
    records->Set(name, base::DictValue().Set("cancelled", true));
  }
  auto finish = ^(bool saved) {
    self->cancelling_ = NO;
    if (!saved) {
      completion(@"The cancellation could not be saved.");
      return;
    }
    auto* manager = g_browser_process->profile_manager();
    if (!manager || g_browser_process->IsShuttingDown()) {
      completion(@"Chromium is shutting down.");
      return;
    }
    bool registered = RegularEntry(manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(path));
    if (!keepState(registered)) {
      completion(@"The profile deletion could not be canceled.");
      return;
    }
    if (registered) {
      CancelAraratProfileRemoval(path, false);
      [forbidden removeObject:Key(directory)];
    }
    ScopedDictPrefUpdate records(local_state, prefs::kAraratProfileDeletions);
    records->Remove(name);
    self->blocked_directory_ = nil;
    completion(nil);
  };
  local_state->CommitPendingWrite(base::BindOnce(^{
    if (!base::ThreadPool::PostTaskAndReplyWithResult(
            FROM_HERE, {base::MayBlock()}, base::BindOnce(&SavedCancellation, path),
            base::BindOnce(finish))) finish(false);
  }));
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

- (void)persistRecordForIdentity:(std::string)identity marked:(bool)marked completion:(void (^)(void))done {
  auto generation = generation_;
  const auto target = target_;
  g_browser_process->local_state()->CommitPendingWrite(base::BindOnce(^{
    if (generation != self->generation_) return;
    if (!base::ThreadPool::PostTaskAndReplyWithResult(
            FROM_HERE, {base::MayBlock(), base::TaskPriority::USER_VISIBLE},
            base::BindOnce(&SavedDeletionRecord, target, identity, marked), base::BindOnce(^(bool saved) {
              if (generation != self->generation_) return;
              if (saved) done();
              else [self finish:@"The profile deletion record could not be saved." result:ARProfileDeletionResultFailed];
            }))) {
      [self finish:@"The profile deletion record could not be checked." result:ARProfileDeletionResultFailed];
    }
  }));
}

- (void)finishUnverifiedDirectory {
  [self finish:@"Ararat cannot verify this profile directory."
        result:ARProfileDeletionResultBlocked];
}

- (void)completeDeletion {
  ararat::DeleteProfileMedia(target_, true, ^(bool removed) {
    if (removed) [self finish:nil result:ARProfileDeletionResultCompleted];
    else [self finish:@"Some Spotify playback data couldn’t be cleared. If Retry fails, you can "
                       "clear playback data for all profiles in Settings › Websites."
                result:ARProfileDeletionResultFailed];
  });
}

- (void)finishUnregistered {
  const auto name = target_.BaseName().value();
  auto* local_state = g_browser_process->local_state();
  const auto& saved_records = local_state->GetDict(prefs::kAraratProfileDeletions);
  const auto* record = saved_records.FindDict(name);
  std::string identity;
  auto disk = Identify(target_, &identity);
  if (!record && disk == Disk::kAbsent) { [self completeDeletion]; return; }
  if (disk == Disk::kDirectory && !MatchesIdentity(record, identity)) {
    [self finishUnverifiedDirectory];
    return;
  }
  if (disk == Disk::kDirectory) {
    if ([checkpoint_for_check_ isEqual:@"unregistered"] && name == "Default") {
      local_state->CommitPendingWrite(base::BindOnce([] {
        std::fprintf(stderr, "ararat-trace: profiledelete checkpoint=unregistered\n");
        kill(getpid(), SIGKILL);
      }));
      return;
    }
    [self setPhase:ARProfileDeletionPhaseDeleting];
    target_keep_alive_.reset();
    const auto now = base::TimeTicks::Now();
    if ((removing_ && removing_->load()) || (now >= deadline_ && !AfterStartupTaskUtils::IsBrowserStartupComplete()))
      deadline_ = now + base::Seconds(30);
    if (now >= deadline_)
      [self finish:@"Chromium has not removed this profile directory. Quit and reopen Ararat to try again." result:ARProfileDeletionResultFailed];
    else
      [self poll];
    return;
  }
  const auto* saved = record ? record->FindString("identity") : nullptr;
  if (!saved || disk != Disk::kAbsent) {
    [self finish:@"The unregistered profile directory changed." result:ARProfileDeletionResultFailed]; return;
  }
  const auto expected = *saved;
  if (!record->FindBool("marked").value_or(false)) {
    ScopedDictPrefUpdate records(local_state, prefs::kAraratProfileDeletions);
    records->FindDict(name)->Set("marked", true);
  }
  [self persistRecordForIdentity:expected marked:true completion:^{ [self completeDeletion]; }];
}

- (void)advance {
  auto* manager = g_browser_process->profile_manager();
  if (!manager || g_browser_process->IsShuttingDown()) {
    [self finish:@"Chromium is shutting down." result:ARProfileDeletionResultFailed];
    return;
  }
  auto* entry = manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(target_);
  auto* local_state = g_browser_process->local_state();
  const auto name = target_.BaseName().value();
  auto* record = local_state->GetDict(prefs::kAraratProfileDeletions).FindDict(name);
  std::string identity;
  const auto disk = Identify(target_, &identity);
  const bool same_directory = disk == Disk::kDirectory && MatchesIdentity(record, identity);
  if (committed_ && disk == Disk::kDirectory && !same_directory) {
    [self finishUnverifiedDirectory];
    return;
  }
  if ((committed_ || registration_saved_) && record && disk != Disk::kAbsent && !same_directory) {
    [self finish:@"The profile directory changed." result:ARProfileDeletionResultFailed]; return;
  }
  const bool chromium_marked = local_state->GetList(prefs::kProfilesDeleted).contains(name);
  if (!helper_started_ && committed_ && chromium_marked && entry && entry->IsEphemeral()) {
    // Chromium owns cleanup after marking. Rescheduling a marked path can trip its deletion checks.
    helper_started_ = YES;
    deadline_ = base::TimeTicks::Now() + base::Seconds(30);
  }
  if (helper_started_) {
    if (!entry) { [self finishUnregistered]; return; }
    if (base::TimeTicks::Now() >= deadline_) {
      [self finish:@"Chromium has not unregistered this profile. Retry to check again." result:ARProfileDeletionResultFailed];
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
        [self finish:@"A window is already closing." result:ARProfileDeletionResultFailed]; return;
      }
      if (controller->GetBrowserClosingStatus() == BrowserWindowInterface::ClosingStatus::kDeniedByPolicy) {
        [self finish:@"A browser window cannot close." result:ARProfileDeletionResultFailed]; return;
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
             result:self->committed_ ? ARProfileDeletionResultFailed : ARProfileDeletionResultCancelled];
        }
      }));
      if (pending) { if (completion_) [self poll]; return; }
      waiting_.reset();
    }
    if (!ValidDirectory(manager, fallback_) || !fallback_keep_alive_ ||
        (entry && !RegularEntry(entry)) || disk == Disk::kUnknown ||
        (!committed_ && entry && disk == Disk::kAbsent) ||
        HasDirectoryAlias(manager, target_)) {
      [self finish:@"The profile directory could not be verified." result:ARProfileDeletionResultFailed]; return;
    }
    if (!entry && committed_ && same_directory && !chromium_marked &&
        !IsProfileDirectoryMarkedForDeletion(target_) && !target_profile) {
      auto generation = generation_;
      base::AutoReset<base::FilePath*> permit(&helper_path, &target_);
      manager->CreateProfileAsync(target_, base::BindOnce(^(Profile* loaded) {
        if (generation != self->generation_) return;
        if (!loaded || !RegularEntry(manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(self->target_))) {
          [self finish:@"The registered profile could not be reopened for deletion." result:ARProfileDeletionResultFailed]; return;
        }
        [self advance];
      }));
      return;
    }
    if (!entry && disk != Disk::kAbsent &&
        !(committed_ && chromium_marked)) {
      [self finish:@"Files remain in a directory Chromium does not recognize." result:ARProfileDeletionResultFailed]; return;
    }
    if (entry && disk == Disk::kDirectory && !registration_saved_ && (!committed_ || !record)) {
      {
        ScopedDictPrefUpdate records(local_state, prefs::kAraratProfileDeletions);
        records->Set(name, base::DictValue().Set("identity", identity).Set("marked", false));
      }
      [self persistRecordForIdentity:identity marked:false completion:^{
        self->registration_saved_ = YES;
        [self advance];
      }];
      return;
    }
    // Closing the last browser can otherwise unload the profile before the helper clears its keyed data.
    if (target_profile && !(target_keep_alive_ = ScopedProfileKeepAlive::TryAcquire(
            target_profile, ProfileKeepAliveOrigin::kProfileDeletionProcess))) {
      [self finish:@"Chromium is unloading the profile. Retry to continue." result:ARProfileDeletionResultFailed]; return;
    }
    if (!begin_()) { [self finish:@"The profile deletion could not begin." result:ARProfileDeletionResultFailed]; return; }
    if (!committed_) ararat::MediaStoreCheckpoint("intent");
    if (!committed_) ScheduleStartupCompletionForDeletion();
    committed_ = YES;
    if (same_directory && !IsAraratProfileRemoval(target_))
      removing_ = TrackRemoval(target_, identity, [checkpoint_for_check_ isEqual:@"removed"] && name == "Default");
    closing_ = YES;
    [forbidden addObject:checking];
    auto generation = generation_;
    ararat::DeleteProfileMedia(target_, false, ^(bool saved) {
      if (generation != self->generation_) return;
      if (!saved) {
        [self finish:@"The profile deletion record could not be saved." result:ARProfileDeletionResultFailed];
        return;
      }
      AraratInvalidateProfilePasswords(self->target_);
      profiles::SetLastUsedProfile(self->fallback_.BaseName());
      [self setPhase:ARProfileDeletionPhaseDeleting];
      AraratReleaseProfileHosts(base::SysUTF8ToNSString(self->target_.BaseName().value()),
                                base::SysUTF8ToNSString(self->fallback_.BaseName().value()));
      for (const auto& weak : browsers) if (weak && !weak->IsDeleteScheduled()) weak->GetWindow()->Close();
      ararat::tab_history::TabHistory::Get().sequence().Barrier(base::BindOnce(^{
        if (generation == self->generation_) self->history_drained_ = YES;
      }));
      self->deadline_ = base::TimeTicks::Now() + base::Seconds(30);
      [self poll];
    });
    return;
  }
  if (!browsers.empty() || !history_drained_) {
    if (base::TimeTicks::Now() >= deadline_) {
      [self finish:@"Chromium is still closing the profile. Retry to continue." result:ARProfileDeletionResultFailed]; return;
    }
    [self poll]; return;
  }
  if (!entry) {
    if (disk == Disk::kAbsent || chromium_marked) [self finishUnregistered];
    else [self finish:@"Files remain in a directory Chromium does not recognize." result:ARProfileDeletionResultFailed];
    return;
  }
  if (!ValidDirectory(manager, target_)) { [self finish:@"The profile directory changed." result:ARProfileDeletionResultFailed]; return; }
  if ([checkpoint_for_check_ isEqual:@"drained"] && target_.BaseName().value() == "Default") {
    std::fprintf(stderr, "ararat-trace: profiledelete checkpoint=drained\n");
    kill(getpid(), SIGKILL);
  }
  helper_started_ = YES;
  profiles::SetLastUsedProfile(fallback_.BaseName());
  // The helper loads the target once to clear profile-keyed data outside its directory.
  base::AutoReset<base::FilePath*> permit(&helper_path, same_directory ? &target_ : nullptr);
  manager->GetDeleteProfileHelper().MaybeScheduleProfileForDeletion(
      target_, base::DoNothing(), ProfileMetrics::DELETE_PROFILE_SETTINGS);
  deadline_ = base::TimeTicks::Now() + base::Seconds(30);
  [self poll];
}

- (void)deleteDirectory:(NSString*)directory fallback:(NSString*)fallback resume:(BOOL)resume
                  begin:(BOOL (^)(void))begin progress:(void (^)(ARProfileDeletionPhase))progress
             completion:(void (^)(ARProfileDeletionResult, NSString*))completion {
  auto* manager = g_browser_process->profile_manager();
  if (cancelling_ || completion_ || !manager || BadName(directory) || BadName(fallback) ||
      [Key(directory) isEqual:Key(fallback)] || [forbidden containsObject:Key(fallback)] ||
      (!resume && [forbidden containsObject:Key(directory)])) {
    completion(ARProfileDeletionResultFailed, @"The profile is unavailable."); return;
  }
  target_ = manager->user_data_dir().Append(base::SysNSStringToUTF8(directory));
  fallback_ = manager->user_data_dir().Append(base::SysNSStringToUTF8(fallback));
  if (!ValidDirectory(manager, fallback_)) { completion(ARProfileDeletionResultFailed, @"The fallback profile directory could not be verified."); return; }
  blocked_directory_ = nil;
  auto* record = g_browser_process->local_state()->GetDict(prefs::kAraratProfileDeletions)
                     .FindDict(target_.BaseName().value());
  if (resume && record && record->FindBool("cancelled").value_or(false)) {
    blocked_directory_ = directory;
    completion(ARProfileDeletionResultBlocked, @"Cancellation was interrupted.");
    return;
  }
  committed_ = resume;
  if (!resume) removing_.reset();
  registration_saved_ = history_drained_ = closing_ = helper_started_ = NO;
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
      [self finish:@"The fallback profile could not be loaded." result:ARProfileDeletionResultFailed]; return;
    }
    [self advance];
  }));
}
@end

id<ARProfileDeletionAPI> AraratProfileDeletionEngine() {
  static ARProfileDeletion* engine = [[ARProfileDeletion alloc] init];
  return engine;
}
