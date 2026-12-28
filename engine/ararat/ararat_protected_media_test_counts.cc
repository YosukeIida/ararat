#include "ararat/core/ararat_protected_media_test_counts.h"

#include "ararat/core/ararat_protected_media_cdm.h"
#include "ararat/core/ararat_protected_media_host.h"
#include "ararat/core/ararat_protected_media_player.h"

namespace ararat::protected_media_test {

Counts ReadCounts(content::RenderFrameHost* frame) {
  Counts counts;
  if (auto* document = ProtectedMediaDocument::GetForCurrentDocument(frame)) {
    counts.pages = document->page_ != nullptr;
    counts.hosts = document->receivers_.size();
    counts.cdms = document->cdms_.size();
    for (const auto& [id, cdm] : document->cdms_) {
      counts.sessions += cdm->sessions_.size();
    }
    counts.pending = document->requests_.size();
    counts.key_requests = document->key_requests_.size();
    if (auto* player = document->player_.get()) {
      counts.players = 1;
      counts.key_timers = player->key_timers_.size();
      counts.fetches = player->fetches_.size();
    }
  }
  return counts;
}

}
