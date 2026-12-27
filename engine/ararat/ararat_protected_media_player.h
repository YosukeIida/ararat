// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player_impl.{h,cc}.
// Changes: only URL players; the document sends, times out and generation-checks the
// messages; an error is reported once, without the page's text.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_PLAYER_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_PLAYER_H_

#include <cstdint>
#include <string_view>
#include <vector>

#include "ararat/core/ararat_protected_media.mojom.h"
#include "base/functional/callback_helpers.h"
#include "base/memory/raw_ptr.h"
#include "base/memory/raw_ref.h"
#include "base/unguessable_token.h"
#include "base/values.h"
#include "mojo/public/cpp/bindings/receiver.h"
#include "mojo/public/cpp/bindings/remote.h"

namespace content { class WebContents; }

namespace ararat {

class ProtectedMediaDocument;

class ProtectedMediaPlayer : public mojom::ProtectedMediaPlayer {
 public:
  ProtectedMediaPlayer(
      ProtectedMediaDocument& document,
      content::WebContents* contents,
      mojo::PendingReceiver<mojom::ProtectedMediaPlayer> receiver,
      mojo::PendingRemote<mojom::ProtectedMediaPlayerClient> client);
  ~ProtectedMediaPlayer() override;

  void Fail();
  void OnKeyRequest(const std::vector<uint8_t>& init_data);
  void OnPageMessage(std::string_view op, const base::DictValue& message);

  void SetRate(double rate) override;
  void Seek(base::TimeDelta time, SeekCallback callback) override;
  void SetVolume(double volume) override;

 private:
  void UpdateAudible();

  const raw_ref<ProtectedMediaDocument> document_;
  const raw_ptr<content::WebContents> contents_;
  const base::UnguessableToken id_ = base::UnguessableToken::Create();
  mojo::Receiver<mojom::ProtectedMediaPlayer> receiver_;
  mojo::Remote<mojom::ProtectedMediaPlayerClient> client_;
  double page_rate_ = 0;
  double volume_ = 1;
  base::ScopedClosureRunner audible_;
};

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_PLAYER_H_
