// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/renderer/webkit_renderer.{h,cc}.
// Changes: see the header.

#include "ararat/core/ararat_protected_media_audio_renderer.h"

#include <algorithm>
#include <utility>

#include "base/functional/bind.h"
#include "media/base/pipeline_status.h"
#include "media/base/renderer_client.h"

namespace ararat {
namespace {

constexpr base::TimeDelta kMaxExtrapolation = base::Seconds(2);

}  // namespace

ProtectedMediaAudioRenderer::ProtectedMediaAudioRenderer(
    base::WeakPtr<ProtectedMediaDemuxer> demuxer)
    : demuxer_(std::move(demuxer)) {}

ProtectedMediaAudioRenderer::~ProtectedMediaAudioRenderer() {
  if (demuxer_) {
    demuxer_->set_observer(nullptr);
  }
  if (player()) {
    player()->SetRate(0);
  }
}

mojom::ProtectedMediaPlayer* ProtectedMediaAudioRenderer::player() {
  return demuxer_ ? demuxer_->player() : nullptr;
}

void ProtectedMediaAudioRenderer::Initialize(
    media::MediaResource* media_resource,
    media::RendererClient* client,
    media::PipelineStatusCallback init_cb) {
  client_ = client;
  if (!player()) {
    std::move(init_cb).Run(media::PIPELINE_ERROR_INITIALIZATION_FAILED);
    return;
  }
  demuxer_->set_observer(this);
  std::move(init_cb).Run(media::PIPELINE_OK);
}

void ProtectedMediaAudioRenderer::SetCdm(media::CdmContext* cdm_context,
                                         CdmAttachedCB cdm_attached_cb) {
  std::move(cdm_attached_cb).Run(false);
}

void ProtectedMediaAudioRenderer::Flush(base::OnceClosure flush_cb) {
  playing_ = false;
  ended_ = false;
  SetClock(GetMediaTime(), 0);
  SendRate();
  buffering_state_ = media::BUFFERING_HAVE_NOTHING;
  std::move(flush_cb).Run();
}

void ProtectedMediaAudioRenderer::StartPlayingFrom(base::TimeDelta time) {
  playing_ = true;
  seeking_ = true;
  SetClock(time, 0);
  if (player()) {
    player()->Seek(time,
                   base::BindOnce(&ProtectedMediaAudioRenderer::OnSeekDone,
                                  weak_factory_.GetWeakPtr(), ++last_seek_));
  }
}

void ProtectedMediaAudioRenderer::OnSeekDone(int seek, bool done) {
  if (seek != last_seek_) {
    return;
  }
  seeking_ = false;
  if (!done) {
    client_->OnError(media::PIPELINE_ERROR_DECODE);
    return;
  }
  if (playing_) {
    SetBufferingState(enough_ ? media::BUFFERING_HAVE_ENOUGH
                              : media::BUFFERING_HAVE_NOTHING);
    SendRate();
  }
}

void ProtectedMediaAudioRenderer::SetPlaybackRate(double playback_rate) {
  playback_rate_ = playback_rate;
  SendRate();
}

void ProtectedMediaAudioRenderer::SendRate() {
  if (player() && !seeking_) {
    player()->SetRate(playing_ ? playback_rate_ : 0);
  }
}

void ProtectedMediaAudioRenderer::SetVolume(float volume) {
  if (player()) {
    player()->SetVolume(volume);
  }
}

base::TimeDelta ProtectedMediaAudioRenderer::GetMediaTime() {
  base::AutoLock lock(clock_lock_);
  return clock_time_ +
         std::min(base::TimeTicks::Now() - clock_ticks_, kMaxExtrapolation) *
             clock_rate_;
}

void ProtectedMediaAudioRenderer::OnTracksChanged(
    media::DemuxerStream::Type track_type,
    media::DemuxerStream* enabled_track,
    base::OnceClosure change_completed_cb) {
  std::move(change_completed_cb).Run();
}

media::RendererType ProtectedMediaAudioRenderer::GetRendererType() {
  return media::RendererType::kContentEmbedderDefined;
}

void ProtectedMediaAudioRenderer::OnPlayerState(
    const mojom::ProtectedMediaState& state) {
  enough_ = state.have_enough;
  if (seeking_ || !playing_ || ended_) {
    return;
  }
  SetClock(state.media_time, state.rate);
  SetBufferingState(enough_ ? media::BUFFERING_HAVE_ENOUGH
                            : media::BUFFERING_HAVE_NOTHING);
}

void ProtectedMediaAudioRenderer::OnPlayerEnded() {
  if (!playing_ || ended_ || seeking_) {
    return;
  }
  ended_ = true;
  SetClock(GetMediaTime(), 0);
  client_->OnEnded();
}

void ProtectedMediaAudioRenderer::OnReportsStopped() {
  SetClock(GetMediaTime(), 0);
  SetBufferingState(media::BUFFERING_HAVE_NOTHING);
}

void ProtectedMediaAudioRenderer::SetClock(base::TimeDelta time, double rate) {
  {
    base::AutoLock lock(clock_lock_);
    clock_time_ = time;
    clock_ticks_ = base::TimeTicks::Now();
    clock_rate_ = rate;
  }
  if (rate == 0) {
    report_timer_.Stop();
  } else {
    report_timer_.Start(
        FROM_HERE, kMaxExtrapolation,
        base::BindOnce(&ProtectedMediaAudioRenderer::OnReportsStopped,
                       base::Unretained(this)));
  }
}

void ProtectedMediaAudioRenderer::SetBufferingState(
    media::BufferingState state) {
  if (buffering_state_ != state) {
    buffering_state_ = state;
    client_->OnBufferingStateChange(state,
                                    media::BUFFERING_CHANGE_REASON_UNKNOWN);
  }
}

}  // namespace ararat
