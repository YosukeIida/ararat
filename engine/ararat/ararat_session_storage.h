#ifndef ARARAT_ARARAT_SESSION_STORAGE_H_
#define ARARAT_ARARAT_SESSION_STORAGE_H_

#include <algorithm>
#include <utility>

#include "ararat/core/ararat_history_sequence.h"
#include "ararat/core/ararat_profile_access.h"
#include "base/functional/bind.h"
#include "base/memory/weak_ptr.h"
#include "chrome/browser/profiles/profile.h"
#include "content/public/browser/dom_storage_context.h"
#include "content/public/browser/navigation_controller.h"
#include "content/public/browser/navigation_entry.h"
#include "content/public/browser/session_storage_namespace_handle.h"
#include "content/public/browser/storage_partition.h"
#include "content/public/browser/web_contents.h"

namespace ararat::tab_history {

bool IsInToday(const std::string& item);

class SessionAreas {
 public:
  using Handle = scoped_refptr<content::SessionStorageNamespaceHandle>;

  void Watch(Profile* profile, FileSequence& files, SessionRows rows) {
    auto directory = profile->GetPath().BaseName().value();
    files.SessionIds(directory, std::move(rows), base::BindOnce(
        [](base::WeakPtr<SessionAreas> areas, base::WeakPtr<Profile> profile,
           std::optional<StorageIds> ids) {
          if (!ids || !profile || profile->ShutdownStarted() || AraratProfileBlocked(profile->GetPath().BaseName())) return;
          if (areas) areas->Restore(profile.get(), *ids);
          else if (ids->unreadable.empty())
            profile->GetDefaultStoragePartition()->GetDOMStorageContext()->StartScavengingUnusedSessionStorage();
        }, weak_factory_.GetWeakPtr(), profile->GetWeakPtr()));
  }

  void Restore(Profile* profile, const StorageIds& ids) {
    if (!profile->IsRegularProfile()) return;
    owner_ = profile->GetWeakPtr();
    auto* context = profile->GetDefaultStoragePartition()->GetDOMStorageContext();
    if (profile->ShouldRestoreOldSessionCookies()) {
      for (const auto& item : ids.unreadable) unreadable_[item] = purged_[item];
      std::map<std::string, size_t> counts;
      for (const auto& [item, entry] : ids.by_item) ++counts[entry.first];
      for (const auto& [item, entry] : ids.by_item) {
        const auto& [id, stamp] = entry;
        if (counts[id] != 1 || current_.contains(item) || purged_[item] > stamp) continue;
        auto handle = context->RecreateSessionStorage(id);
        if (handle && handle->HasOneRef()) current_[item] = {stamp, std::move(handle)};
      }
    }
    ready_ = true;
    purged_.clear();
    if (ids.unreadable.empty()) context->StartScavengingUnusedSessionStorage();
  }

  std::optional<tab_history::Restore> ForOpen(const std::string& item, const std::string& row_url, ReadResult result) {
    if (!result && result.error() == ReadError::Unreadable) protected_[item] = row_url;
    else protected_.erase(item);
    return result ? std::make_optional(std::move(*result)) : std::nullopt;
  }

  Handle Acquire(Profile* profile, const std::string& item, const tab_history::Restore& history) {
    if (owner_.get() != profile) return nullptr;
    const auto& id = history.storage_id;
    auto it = current_.find(item);
    if (it == current_.end()) {
      auto pending = unreadable_.find(item);
      if (pending == unreadable_.end() || pending->second > history.admitted_at ||
          id.empty() || !profile->ShouldRestoreOldSessionCookies()) return nullptr;
      auto handle = profile->GetDefaultStoragePartition()->GetDOMStorageContext()->RecreateSessionStorage(id);
      if (!handle || !handle->HasOneRef()) return nullptr;
      unreadable_.erase(pending);
      it = current_.emplace(item, Area{history.admitted_at, std::move(handle)}).first;
    }
    const auto& handle = it->second.handle;
    return handle->id() == id && handle->HasOneRef() ? handle : nullptr;
  }

  bool Track(const std::string& item, uint64_t stamp, content::WebContents* contents, bool navigated = true) {
    auto* profile = Profile::FromBrowserContext(contents->GetBrowserContext());
    if (!profile->IsRegularProfile()) return false;
    owner_ = profile->GetWeakPtr();
    auto& controller = contents->GetController();
    auto pending = protected_.find(item);
    auto* entry = controller.GetLastCommittedEntry();
    const bool temporary = pending != protected_.end() &&
        (!navigated || !entry || entry->IsInitialEntry() || RowAcceptsHistory(contents->GetLastCommittedURL().spec(), pending->second) ||
         !IsInToday(item));
    if (!temporary && pending != protected_.end()) protected_.erase(pending);
    Handle handle = controller.GetDefaultSessionStorageNamespace();
    if (handle) {
      handle->MarkManagedByArarat();
      handle->SetShouldPersist(!temporary);
      if (!temporary) current_[item] = {stamp, std::move(handle)};
    }
    return !temporary;
  }

  void KeepDuplicate(Profile* profile, const std::string& item, uint64_t stamp, Handle handle) {
    owner_ = profile->GetWeakPtr();
    handle->MarkManagedByArarat();
    current_[item] = {stamp, std::move(handle)};
  }

  void Purge(const std::string& item, uint64_t changed_at) {
    if (auto pending = unreadable_.find(item); pending != unreadable_.end())
      pending->second = std::max(pending->second, changed_at);
    if (!ready_) purged_[item] = std::max(purged_[item], changed_at);
    auto it = current_.find(item);
    if (it != current_.end() && it->second.stamp < changed_at) {
      it->second.handle->SetShouldPersist(false);
      current_.erase(it);
    }
  }

  void Shutdown(bool persist = true) {
    for (auto& [item, area] : current_) area.handle->SetShouldPersist(persist);
    current_.clear();
  }

 private:
  struct Area { uint64_t stamp; Handle handle; };
  base::WeakPtr<Profile> owner_;
  std::map<std::string, Area> current_;
  std::map<std::string, uint64_t> purged_;
  std::map<std::string, uint64_t> unreadable_;
  std::map<std::string, std::string> protected_;
  bool ready_ = false;
  base::WeakPtrFactory<SessionAreas> weak_factory_{this};
};

}
#endif
