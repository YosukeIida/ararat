#import "ararat/core/ararat_protected_media_store.h"

#import <WebKit/WebKit.h>

#include <algorithm>
#include <deque>
#include <map>
#include <set>
#include <utility>

#include "ararat/core/ararat_profile_access.h"
#import "ararat/core/ararat_profile_deletion.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "base/command_line.h"
#include "base/functional/bind.h"
#include "base/functional/callback_helpers.h"
#include "base/json/values_util.h"
#include "base/memory/raw_ptr.h"
#include "base/memory/weak_ptr.h"
#include "base/no_destructor.h"
#include "base/strings/string_number_conversions.h"
#include "base/strings/string_split.h"
#include "base/strings/sys_string_conversions.h"
#include "base/task/thread_pool.h"
#include "base/time/time.h"
#include "base/uuid.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/common/pref_names.h"
#include "components/prefs/pref_service.h"
#include "components/prefs/scoped_user_pref_update.h"
#include "url/gurl.h"

extern void (*g_ararat_clear_media_licenses)(Profile*,
                                             base::Time,
                                             base::Time,
                                             const base::RepeatingCallback<bool(const GURL&)>&,
                                             base::OnceCallback<void(bool)>);

namespace ararat {
namespace {

using Result = void (^)(bool);
using Records = base::DictValue;

PrefService* State() {
  return g_browser_process->local_state();
}

const Records& Stores() {
  return State()->GetDict(kMediaStores);
}

const base::FilePath& Root() {
  return g_browser_process->profile_manager()->user_data_dir();
}

std::string Bundle() {
  return base::SysNSStringToUTF8(NSBundle.mainBundle.bundleIdentifier ?: @"");
}

std::string Field(const Records& record, std::string_view name) {
  const auto* value = record.FindString(name);
  return value ? *value : std::string();
}

bool IsIdentity(const std::string& text) {
  auto parts = base::SplitStringPiece(text, ":", base::KEEP_WHITESPACE, base::SPLIT_WANT_ALL);
  uint64_t number;
  return parts.size() == 4 && base::Uuid::ParseLowercase(parts[0]).is_valid() &&
         base::StringToUint64(parts[1], &number) && base::StringToUint64(parts[2], &number) &&
         base::StringToUint64(parts[3], &number) && number < 1000000000;
}

bool Valid(const std::string& key, const base::Value& value) {
  const auto* record = value.GetIfDict();
  if (!record || !base::Uuid::ParseLowercase(key).is_valid() ||
      key[14] != (MediaStoreCheckEnabled() ? '8' : '4'))
    return false;
  const auto created = base::ValueToTime(record->Find("created"));
  const auto ended = base::ValueToTime(record->Find("ended"));
  const auto name = Field(*record, "profile");
  return !Field(*record, "owner").empty() && IsIdentity(Field(*record, "root")) && !name.empty() &&
         name != "." && name != ".." && name.find('/') == std::string::npos &&
         name.find('\0') == std::string::npos && IsIdentity(Field(*record, "identity")) &&
         record->FindBool("pending").has_value() && created && !created->is_null() &&
         (!record->contains("ended") || (ended && *ended >= *created));
}

bool Owned(const Records& record, const std::string& root) {
  return !root.empty() && Field(record, "root") == root && Field(record, "owner") == Bundle();
}

Class WebKit() {
  if (!LoadProtectedMediaWebKit()) return Nil;
  return MediaStoreCheckEnabled() ? MediaStoreCheckWebKit()
                                  : NSClassFromString(@"WKWebsiteDataStore");
}

auto& Operations() {
  static base::NoDestructor<std::deque<dispatch_block_t>> operations;
  return *operations;
}

void Enqueue(dispatch_block_t work) {
  auto& queue = Operations();
  dispatch_block_t copy = [work copy];
  queue.push_back(copy);
  if (queue.size() == 1) work();
}

void Next() {
  auto& queue = Operations();
  queue.pop_front();
  if (queue.empty()) return;
  dispatch_block_t next = queue.front();
  dispatch_async(dispatch_get_main_queue(), ^{
    if (g_browser_process && !g_browser_process->IsShuttingDown()) next();
  });
}

bool Saved(const base::FilePath& root, std::shared_ptr<const Records> expected) {
  auto state = AraratReadLocalState(root);
  if (!state) return false;
  auto* saved = state->FindByDottedPath(kMediaStores);
  return saved ? saved->is_dict() && saved->GetDict() == *expected : expected->empty();
}

void Save(Records records, Result done) {
  const auto path = Root();
  auto expected = std::make_shared<const Records>(std::move(records));
  if (expected->empty()) {
    State()->ClearPref(kMediaStores);
  } else {
    ScopedDictPrefUpdate saved(State(), kMediaStores);
    *saved = expected->Clone();
  }
  State()->CommitPendingWrite(base::BindOnce(^{
    if (!g_browser_process || g_browser_process->IsShuttingDown()) return;
    if (!base::ThreadPool::PostTaskAndReplyWithResult(
            FROM_HERE, {base::MayBlock(), base::TaskPriority::USER_VISIBLE},
            base::BindOnce(&Saved, path, expected), base::BindOnce(^(bool ok) {
              if (g_browser_process && !g_browser_process->IsShuttingDown())
                done(ok && Stores() == *expected);
            })))
      done(false);
  }));
}

auto WaitForWebKit(base::TimeTicks deadline, Result done) {
  __block Result pending = done;
  auto reply = ^Result(bool last) {
    if (!pending || !g_browser_process || g_browser_process->IsShuttingDown()) return nil;
    Result result = pending;
    if (last) pending = nil;
    return result;
  };
  auto delay = (deadline - base::TimeTicks::Now()).InNanoseconds();
  dispatch_after(dispatch_time(DISPATCH_TIME_NOW, delay), dispatch_get_main_queue(), ^{
    if (auto timeout = reply(true)) timeout(false);
  });
  return ^Result(bool last) {
    if (base::TimeTicks::Now() >= deadline) return nil;
    return reply(last);
  };
}

void CheckLost(base::TimeTicks deadline, Result done) {
  if (!Stores().FindBool("lost").value_or(false)) return done(true);
  if (@available(macOS 14.0, *)) {
    Class stores = WebKit();
    if (!stores) return done(false);
    auto reply = WaitForWebKit(deadline, done);
    if (!reply(false)) return;
    [stores fetchAllDataStoreIdentifiers:^(NSArray<NSUUID*>* identifiers) {
      auto complete = reply(true);
      if (!complete) return;
      if (!identifiers) return complete(false);
      for (NSUUID* uuid in identifiers) {
        const auto key = base::SysNSStringToUTF8(uuid.UUIDString.lowercaseString);
        const auto* entry = Stores().Find(key);
        if (!entry || !Valid(key, *entry)) return complete(false);
      }
      Records repaired;
      for (auto [key, value] : Stores()) {
        if (Valid(key, value)) repaired.Set(key, value.Clone());
      }
      Save(std::move(repaired), ^(bool saved) {
        if (!saved) {
          ScopedDictPrefUpdate state(State(), kMediaStores);
          state->Set("lost", true);
        }
        complete(saved);
      });
    }];
  } else {
    done(false);
  }
}

class StoredPage;

auto& Pages() {
  static base::NoDestructor<std::map<std::string, std::set<StoredPage*>>> pages;
  return *pages;
}

class StoredPage final : public ProtectedMediaPage {
 public:
  explicit StoredPage(Client* client) : client_(client) {}

  ~StoredPage() override {
    page_.reset();
    if (key_.empty()) return;
    auto& pages = Pages().at(key_);
    pages.erase(this);
    if (!pages.empty()) return;
    Pages().erase(key_);
    if (!g_browser_process || g_browser_process->IsShuttingDown()) return;
    const auto key = key_;
    const auto ended = base::Time::Now();
    Enqueue(^{
      auto records = Stores().Clone();
      auto* record = records.FindDict(key);
      if (!record || record->FindBool("pending").value_or(true) || Pages().contains(key) ||
          !Owned(*record, AraratDirectoryIdentity(Root())))
        return Next();
      record->Set("ended",
                  base::TimeToValue(std::max(ended, *base::ValueToTime(record->Find("created")))));
      Save(std::move(records), ^(bool) { Next(); });
    });
  }

  void Open(base::FilePath path) {
    auto weak = weak_.GetWeakPtr();
    const auto root = AraratDirectoryIdentity(Root());
    const auto identity = AraratDirectoryIdentity(path);
    Enqueue(^{
      if (!weak) return Next();
      const auto name = path.BaseName().value();
      if (root.empty() || identity.empty() || Bundle().empty() || path.DirName() != Root() ||
          root != AraratDirectoryIdentity(Root()) || identity != AraratDirectoryIdentity(path) ||
          AraratProfileDeletionCommitted(path)) {
        dispatch_async(dispatch_get_main_queue(), ^{
          if (weak) weak->client_->OnPageGone();
        });
        return Next();
      }
      auto records = Stores().Clone();
      std::string selected;
      for (auto [key, value] : records) {
        if (!Valid(key, value)) continue;
        const auto& record = value.GetDict();
        if (Owned(record, root) && Field(record, "profile") == name &&
            Field(record, "identity") == identity && !*record.FindBool("pending")) {
          selected = key;
          break;
        }
      }
      if (selected.empty()) {
        selected = base::Uuid::GenerateRandomV4().AsLowercaseString();
        if (MediaStoreCheckEnabled()) selected[14] = '8';
        records.Set(selected, Records()
                                  .Set("owner", Bundle())
                                  .Set("root", root)
                                  .Set("profile", name)
                                  .Set("identity", identity)
                                  .Set("created", base::TimeToValue(base::Time::Now()))
                                  .Set("pending", false));
      } else {
        records.FindDict(selected)->Remove("ended");
      }
      Save(std::move(records), ^(bool saved) {
        if (weak) {
          if (saved && root == AraratDirectoryIdentity(Root()) &&
              identity == AraratDirectoryIdentity(path) && !AraratProfileDeletionCommitted(path)) {
            weak->key_ = selected;
            Pages()[selected].insert(weak.get());
            weak->page_ = CreateProtectedMediaPage(weak->client_, selected);
          }
          if (!weak->page_) weak->client_->OnPageGone();
        }
        Next();
      });
    });
  }

  void Stop() { client_->OnPlaybackDataClearing(); }

  void Post(const std::string& json) override { page_->Post(json); }
  void AnswerSegment(int task, std::optional<std::string> bytes) override {
    if (page_) page_->AnswerSegment(task, std::move(bytes));
  }

 private:
  raw_ptr<Client> client_;
  std::string key_;
  std::unique_ptr<ProtectedMediaPage> page_;
  base::WeakPtrFactory<StoredPage> weak_{this};
};

API_AVAILABLE(macos(14.0))
void RemoveWhenIdle(Class stores, NSUUID* uuid, bool (^active)(), Result done) {
  if (!active()) return done(false);
  [stores removeDataStoreForIdentifier:uuid completionHandler:^(NSError* error) {
    if (!error) return done(true);
    if (!active()) return done(false);
    [stores fetchAllDataStoreIdentifiers:^(NSArray<NSUUID*>* existing) {
      if (!existing || !active()) return done(false);
      if (![existing containsObject:uuid]) return done(true);
      dispatch_after(dispatch_time(DISPATCH_TIME_NOW, 100 * NSEC_PER_MSEC),
                     dispatch_get_main_queue(), ^{
        RemoveWhenIdle(stores, uuid, active, done);
      });
    }];
  }];
}

void Remove(NSArray<NSUUID*>* identifiers, base::TimeTicks deadline, Result done) {
  if (!identifiers.count) return done(true);
  if (@available(macOS 14.0, *)) {
    Class stores = WebKit();
    if (!stores) return done(false);
    auto reply = WaitForWebKit(deadline, done);
    auto removed = [NSMutableSet<NSUUID*> set];
    __block NSUInteger remaining = identifiers.count;
    auto finish = ^(NSUUID* uuid, bool success) {
      auto complete = reply(--remaining == 0);
      if (!complete) return;
      if (success) [removed addObject:uuid];
      if (remaining) return;
      if (!removed.count) return complete(false);
      MediaStoreCheckpoint("removed");
      auto records = Stores().Clone();
      for (NSUUID* item in removed)
        records.Remove(base::SysNSStringToUTF8(item.UUIDString.lowercaseString));
      auto before = std::make_shared<Records>(Stores().Clone());
      Save(std::move(records), ^(bool saved) {
        if (!saved) State()->SetDict(kMediaStores, std::move(*before));
        complete(saved && removed.count == identifiers.count);
      });
    };
    auto active = ^{ return reply(false) != nil; };
    for (NSUUID* uuid in identifiers)
      RemoveWhenIdle(stores, uuid, active, ^(bool ok) { finish(uuid, ok); });
  } else {
    done(false);
  }
}

enum class Removal { kStartup, kCommit, kFinish, kClear };

constexpr int kMaxPendingErases = 2;
constexpr auto kEraseTimeout = base::Seconds(30);

void EnqueueErase(Removal action, Result done, void (^start)(base::TimeTicks, Result)) {
  static int pending = 0;
  const bool limited = action == Removal::kClear;
  if (limited) {
    if (pending >= kMaxPendingErases) return done(false);
    ++pending;
  }
  Enqueue(^{
    const auto limit = action == Removal::kStartup ? base::Seconds(5) : kEraseTimeout;
    start(base::TimeTicks::Now() + limit, ^(bool ok) {
      if (limited) --pending;
      done(ok);
      Next();
    });
  });
}

std::string DeletingIdentity(const std::string& name, bool require_marked = false) {
  const auto* record = State()->GetDict(prefs::kAraratProfileDeletions).FindDict(name);
  if (!record || record->FindBool("cancelled").value_or(false) ||
      (require_marked && !record->FindBool("marked").value_or(false)))
    return {};
  return Field(*record, "identity");
}

void Erase(Removal action,
           std::string name,
           std::string identity,
           base::Time begin,
           base::Time end,
           Result done) {
  EnqueueErase(action, done, ^(base::TimeTicks deadline, Result complete) {
    if (Stores().empty()) return complete(true);
    const auto root = AraratDirectoryIdentity(Root());
    if (root.empty() || Bundle().empty()) return complete(false);
    auto records = Stores().Clone();
    auto selected = [NSMutableArray<NSUUID*> array];
    for (auto [key, value] : records) {
      if (!Valid(key, value)) continue;
      auto& record = value.GetDict();
      if (!Owned(record, root)) continue;
      const bool pending = *record.FindBool("pending");
      const auto profile = Field(record, "profile");
      if (action == Removal::kStartup) {
        if (!pending && Field(record, "identity") != DeletingIdentity(profile, profile != name))
          continue;
      } else {
        if (profile != name) continue;
        if (identity.empty()) return complete(false);
        if (Field(record, "identity") != identity) continue;
      }
      if (action == Removal::kClear && !pending &&
          (*base::ValueToTime(record.Find("created")) >= end ||
           base::ValueToTime(record.Find("ended")).value_or(base::Time::Now()) < begin))
        continue;
      record.Set("pending", true);
      [selected addObject:[[NSUUID alloc] initWithUUIDString:base::SysUTF8ToNSString(key)]];
    }
    auto verified = ^(bool saved) {
      if (!saved || root != AraratDirectoryIdentity(Root())) return complete(false);
      for (NSUUID* uuid in selected) {
        const auto key = base::SysNSStringToUTF8(uuid.UUIDString.lowercaseString);
        while (Pages().contains(key))
          (*Pages().at(key).begin())->Stop();
      }
      if (action == Removal::kCommit) {
        if (selected.count) MediaStoreCheckpoint("pending");
        return complete(true);
      }
      if (!selected.count) return CheckLost(deadline, complete);
      if (action == Removal::kFinish) MediaStoreCheckpoint("marked");
      dispatch_async(dispatch_get_main_queue(), ^{
        if (!g_browser_process || g_browser_process->IsShuttingDown()) return;
        if (root != AraratDirectoryIdentity(Root())) return complete(false);
        Remove(selected, deadline, ^(bool removed) {
          if (!removed) return complete(false);
          CheckLost(deadline, complete);
        });
      });
    };
    if (selected.count || records.FindBool("lost").value_or(false))
      Save(std::move(records), verified);
    else
      verified(true);
  });
}

void Clear(Profile* profile,
           base::Time begin,
           base::Time end,
           const base::RepeatingCallback<bool(const GURL&)>& filter,
           base::OnceCallback<void(bool)> done) {
  if (!profile->IsRegularProfile() || AraratProfileDeletionCommitted(profile->GetPath()) ||
      !filter.Run(GURL("https://open.spotify.com/"))) {
    std::move(done).Run(true);
    return;
  }
  const auto path = profile->GetPath();
  Erase(Removal::kClear, path.BaseName().value(), AraratDirectoryIdentity(path), begin, end,
        base::CallbackToBlock(std::move(done)));
}

}

bool HasMediaStores() {
  return g_ararat_clear_media_licenses != nullptr;
}

void PrepareMediaStores(NSString* pending) {
  const auto* command = base::CommandLine::ForCurrentProcess();
  if ((command->HasSwitch("ararat-check") || command->HasSwitch("ararat-screen")) &&
      !MediaStoreCheckEnabled())
    return;
  const bool recorded = State()->FindPreference(kMediaStores)->HasUserSetting();
  bool lost = State()->GetInitializationStatus() == PrefService::INITIALIZATION_STATUS_ERROR;
  if (!base::FeatureList::IsEnabled(kProtectedMedia) && !recorded && !lost) return;
  g_ararat_clear_media_licenses = &Clear;
  auto records = Stores().Clone();
  lost |= recorded && records.empty();
  for (auto [key, value] : records) {
    if (!Valid(key, value)) lost = true;
  }
  if (lost) State()->SetDict(kMediaStores, std::move(records).Set("lost", true));
  if (Stores().empty()) return;
  const auto name = base::SysNSStringToUTF8(pending ?: @"");
  Erase(Removal::kStartup, name, {}, {}, {}, ^(bool){});
}

void AfterMediaRecovery(dispatch_block_t ready) {
  if (!HasMediaStores() || Operations().empty()) return ready();
  Enqueue(^{
    ready();
    Next();
  });
}

void ClearPlaybackData(Result done) {
  const auto* command = base::CommandLine::ForCurrentProcess();
  if ((command->HasSwitch("ararat-check") || command->HasSwitch("ararat-screen")) &&
      !MediaStoreCheckEnabled())
    return done(false);
  const auto display_deadline =
      base::TimeTicks::Now() + kMaxPendingErases * kEraseTimeout + base::Seconds(5);
  auto response = WaitForWebKit(display_deadline, done);
  auto report = ^(bool ok) {
    if (auto result = response(true)) result(ok);
  };
  EnqueueErase(Removal::kClear, report, ^(base::TimeTicks deadline, Result complete) {
    if (!response(false)) return complete(false);
    if (@available(macOS 14.0, *)) {
      Class stores = WebKit();
      if (!stores || Bundle().empty()) return complete(false);
      auto pending = Stores().Clone();
      auto kept = std::make_shared<Records>();
      for (auto [key, value] : pending) {
        if (!Valid(key, value)) continue;
        if (Field(value.GetDict(), "owner") == Bundle())
          value.GetDict().Set("pending", true);
        else
          kept->Set(key, value.Clone());
      }
      pending.Set("lost", true);
      auto original = std::make_shared<Records>(Stores().Clone());
      Save(std::move(pending), ^(bool saved) {
        if (!saved) {
          State()->SetDict(kMediaStores, std::move(*original));
          return complete(false);
        }
        g_ararat_clear_media_licenses = &Clear;
        while (!Pages().empty()) (*Pages().begin()->second.begin())->Stop();
        auto reply = WaitForWebKit(std::min(deadline, display_deadline), complete);
        if (!reply(false)) return;
        auto active = ^{ return reply(false) != nil; };
        auto finish = ^(bool empty) {
          auto result = reply(true);
          if (!result) return;
          if (!empty) return result(false);
          auto before = std::make_shared<Records>(Stores().Clone());
          Save(std::move(*kept), ^(bool ok) {
            if (!ok) State()->SetDict(kMediaStores, std::move(*before));
            result(ok);
          });
        };
        auto matches = ^(NSUUID* uuid) {
          return [uuid.UUIDString characterAtIndex:14] == (MediaStoreCheckEnabled() ? '8' : '4');
        };
        [stores fetchAllDataStoreIdentifiers:^(NSArray<NSUUID*>* identifiers) {
          if (!active()) return;
          if (!identifiers) return finish(false);
          dispatch_group_t removals = dispatch_group_create();
          for (NSUUID* uuid in identifiers) {
            if (!matches(uuid)) continue;
            dispatch_group_enter(removals);
            RemoveWhenIdle(stores, uuid, active, ^(bool) { dispatch_group_leave(removals); });
          }
          dispatch_group_notify(removals, dispatch_get_main_queue(), ^{
            if (!active()) return;
            [stores fetchAllDataStoreIdentifiers:^(NSArray<NSUUID*>* remaining) {
              for (NSUUID* uuid in remaining) {
                if (matches(uuid)) return finish(false);
              }
              finish(remaining != nil);
            }];
          });
        }];
      });
    } else {
      complete(false);
    }
  });
}

void DeleteProfileMedia(const base::FilePath& path, bool finish, Result done) {
  if (!HasMediaStores()) return done(true);
  const auto name = path.BaseName().value();
  Erase(finish ? Removal::kFinish : Removal::kCommit, name, DeletingIdentity(name), {}, {}, done);
}

std::unique_ptr<ProtectedMediaPage> OpenMediaPage(content::BrowserContext* context,
                                                  ProtectedMediaPage::Client* client) {
  auto* profile = Profile::FromBrowserContext(context);
  if (!profile || !profile->IsRegularProfile() ||
      AraratProfileDeletionCommitted(profile->GetPath()))
    return nullptr;
  if (!HasMediaStores()) return CreateProtectedMediaPage(client, {});
  auto page = std::make_unique<StoredPage>(client);
  page->Open(profile->GetPath());
  return page;
}

}
