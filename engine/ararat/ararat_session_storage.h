#ifndef ARARAT_ARARAT_SESSION_STORAGE_H_
#define ARARAT_ARARAT_SESSION_STORAGE_H_

#include <algorithm>
#include <utility>

#include "ararat/core/ararat_history_files.h"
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

  void Restore(Profile* profile, const StorageIds& ids) {
    if (!profile->IsRegularProfile()) return;
    owner_ = profile->GetWeakPtr();
    auto* context = profile->GetDefaultStoragePartition()->GetDOMStorageContext();
    if (profile->ShouldRestoreOldSessionCookies()) {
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
    if (ids.complete) context->StartScavengingUnusedSessionStorage();
  }

  Handle Acquire(Profile* profile, const std::string& item, const std::string& id) const {
    if (owner_.get() != profile) return nullptr;
    auto it = current_.find(item);
    if (it == current_.end()) return nullptr;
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
    current_[item] = {stamp, std::move(handle)};
  }

  void Purge(const std::string& item, uint64_t changed_at) {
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
  bool ready_ = false;
};

}
#endif
