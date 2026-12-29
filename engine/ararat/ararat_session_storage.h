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
#include "content/public/browser/session_storage_namespace_handle.h"
#include "content/public/browser/storage_partition.h"
#include "content/public/browser/web_contents.h"

namespace ararat::tab_history {

class SessionAreas {
 public:
  using Handle = scoped_refptr<content::SessionStorageNamespaceHandle>;

  void Watch(Profile* profile, FileSequence& files, SessionRows rows) {
    auto directory = profile->GetPath().BaseName().value();
    files.SessionIds(directory, std::move(rows), base::BindOnce(
        [](base::WeakPtr<SessionAreas> areas, base::WeakPtr<Profile> profile,
           std::optional<StorageIds> ids) {
          if (!ids || !profile || AraratProfileBlocked(profile->GetPath().BaseName())) return;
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

  std::optional<tab_history::Restore> ForOpen(const std::string& item, ReadResult result) {
    if (result) return std::move(*result);
    if (result.error() == ReadError::Unreadable) protected_.insert(item);
    else protected_.erase(item);
    return std::nullopt;
  }

  bool CanSave(const std::string& item) const { return !protected_.contains(item); }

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

  void Track(const std::string& item, uint64_t stamp, content::WebContents* contents) {
    auto* profile = Profile::FromBrowserContext(contents->GetBrowserContext());
    if (!profile->IsRegularProfile()) return;
    owner_ = profile->GetWeakPtr();
    Handle handle = contents->GetController().GetDefaultSessionStorageNamespace();
    if (!handle) return;
    handle->MarkManagedByArarat();
    if (CanSave(item)) current_[item] = {stamp, std::move(handle)};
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

  void Shutdown() {
    for (auto& [item, area] : current_) area.handle->SetShouldPersist(true);
    current_.clear();
  }

 private:
  struct Area { uint64_t stamp; Handle handle; };
  base::WeakPtr<Profile> owner_;
  std::map<std::string, Area> current_;
  std::map<std::string, uint64_t> purged_;
  std::map<std::string, uint64_t> unreadable_;
  std::set<std::string> protected_;
  bool ready_ = false;
  base::WeakPtrFactory<SessionAreas> weak_factory_{this};
};

}
#endif
