// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player_impl.{h,cc}.
// Changes: see the header.

#include "ararat/core/ararat_protected_media_player.h"

#include <algorithm>
#include <cmath>
#include <optional>
#include <utility>

#include "ararat/core/ararat_protected_media_host.h"
#include "base/functional/bind.h"
#include "content/public/browser/web_contents.h"

namespace ararat {
namespace {

constexpr double kMaxRate = 16;

}  // namespace

ProtectedMediaPlayer::ProtectedMediaPlayer(
    ProtectedMediaDocument& document,
    content::WebContents* contents,
    mojo::PendingReceiver<mojom::ProtectedMediaPlayer> receiver,
    mojo::PendingRemote<mojom::ProtectedMediaPlayerClient> client)
    : document_(document),
      contents_(contents),
      receiver_(this, std::move(receiver)),
      client_(std::move(client)) {
  receiver_.set_disconnect_handler(
      base::BindOnce(&ProtectedMediaDocument::PlayerGone,
                     base::Unretained(&document), id_));
}

ProtectedMediaPlayer::~ProtectedMediaPlayer() = default;

void ProtectedMediaPlayer::Fail() {
  if (client_) {
    client_->OnError();
    client_.reset();
  }
  audible_.RunAndReset();
}

void ProtectedMediaPlayer::OnKeyRequest(const std::vector<uint8_t>& init_data) {
  if (client_) {
    client_->OnKeyRequest(init_data);
  }
}

void ProtectedMediaPlayer::OnPageMessage(std::string_view op,
                                         const base::DictValue& message) {
  if (!client_) {
    return;
  }
  if (op == "state") {
    page_rate_ = message.FindDouble("rate").value_or(0);
    UpdateAudible();
    std::optional<base::TimeDelta> duration;
    if (std::optional<double> seconds = message.FindDouble("duration")) {
      duration = base::Seconds(*seconds);
    }
    client_->OnState(mojom::ProtectedMediaState::New(
        base::Seconds(message.FindDouble("time").value_or(0)), page_rate_,
        message.FindBool("enough").value_or(false), duration));
  } else if (op == "ended") {
    client_->OnEnded();
  } else if (op == "error") {
    Fail();
  }
}

void ProtectedMediaPlayer::SetRate(double rate) {
  if (client_ && std::isfinite(rate)) {
    document_->Post(base::DictValue().Set("op", "rate").Set(
        "rate", std::clamp(rate, 0.0, kMaxRate)));
  }
}

void ProtectedMediaPlayer::Seek(base::TimeDelta time, SeekCallback callback) {
  if (!client_ || time.is_negative() || time.is_max()) {
    std::move(callback).Run(false);
    return;
  }
  document_->Request(
      base::DictValue().Set("op", "seek").Set("time", time.InSecondsF()), 0, id_,
      std::move(callback));
}

void ProtectedMediaPlayer::SetVolume(double volume) {
  if (client_ && std::isfinite(volume)) {
    volume_ = std::clamp(volume, 0.0, 1.0);
    UpdateAudible();
    document_->Post(
        base::DictValue().Set("op", "volume").Set("volume", volume_));
  }
}

void ProtectedMediaPlayer::UpdateAudible() {
  if (page_rate_ == 0 || volume_ == 0) {
    audible_.RunAndReset();
  } else if (!audible_) {
    audible_ = contents_->MarkAudible();
  }
}

}  // namespace ararat
