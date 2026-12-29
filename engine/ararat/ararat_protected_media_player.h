// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player_impl.{h,cc}.
// Changes: only URL players; the document sends, times out and generation-checks the
// messages; an error is reported once, without the page's text; Chromium fetches the
// media segments, follows no redirect, and asks for nothing while the check of the
// address it connects to is off; a key request whose key does not become usable in time
// is an error, each on its own clock.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_PLAYER_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_PLAYER_H_

#include <cstddef>
#include <cstdint>
#include <map>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "ararat/core/ararat_protected_media.mojom.h"
#include "ararat/core/ararat_protected_media_playlist.h"
#include "base/functional/callback_helpers.h"
#include "base/memory/raw_ptr.h"
#include "base/memory/raw_ref.h"
#include "base/timer/timer.h"
#include "base/unguessable_token.h"
#include "base/values.h"
#include "mojo/public/cpp/bindings/receiver.h"
#include "mojo/public/cpp/bindings/remote.h"
#include "services/network/public/mojom/url_loader_factory.mojom.h"

namespace content { class WebContents; }
namespace network { class SimpleURLLoader; }

namespace ararat {

class ProtectedMediaDocument;

class ProtectedMediaPlayer : public mojom::ProtectedMediaPlayer {
 public:
  ProtectedMediaPlayer(
      ProtectedMediaDocument& document,
      content::WebContents* contents,
      mojo::PendingReceiver<mojom::ProtectedMediaPlayer> receiver,
      mojo::PendingRemote<mojom::ProtectedMediaPlayerClient> client,
      std::vector<ProtectedMediaSegment> segments);
  ~ProtectedMediaPlayer() override;

  bool playing() const { return page_rate_ != 0; }
  bool waits_for_key() const { return !key_timers_.empty(); }

  void End(std::string_view why);
  void OnKeyRequest(uint32_t number, const std::vector<uint8_t>& init_data);
  void OnKeyUsable(uint32_t number);
  void LoadSegment(int task, size_t index);
  void CancelSegment(int task);
  void OnPageMessage(std::string_view op, const base::DictValue& message);

  void SetRate(double rate) override;
  void Seek(base::TimeDelta time, SeekCallback callback) override;
  void SetVolume(double volume) override;

 private:
  struct Fetch {
    size_t segment;
    int request;
    std::unique_ptr<network::SimpleURLLoader> loader;
    std::optional<std::string> bytes;
  };

  void UpdateAudible();
  void RecordProgress(double time);
  void StartFetch(int task, Fetch& fetch);
  void OnFetched(int task, std::optional<std::string> bytes);
  void FinishSegment(int task, bool done);

  const raw_ref<ProtectedMediaDocument> document_;
  const raw_ptr<content::WebContents> contents_;
  const base::UnguessableToken id_ = base::UnguessableToken::Create();
  mojo::Receiver<mojom::ProtectedMediaPlayer> receiver_;
  mojo::Remote<mojom::ProtectedMediaPlayerClient> client_;
  double page_rate_ = 0;
  double volume_ = 1;
  base::ScopedClosureRunner audible_;
  int recorded_ = 0;
  double played_ = 0;
  double last_time_ = 0;
  std::map<uint32_t, base::OneShotTimer> key_timers_;
  const std::vector<ProtectedMediaSegment> segments_;
  mojo::Remote<network::mojom::URLLoaderFactory> network_;
  std::map<int, Fetch> fetches_;
};

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_PLAYER_H_
