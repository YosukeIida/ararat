// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/renderer/webkit_renderer.{h,cc}.
// Changes: audio only; no CDM is ever attached; the clock stops two seconds after the
// page's last report; only the newest seek counts, and a failed one is an error.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_AUDIO_RENDERER_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_AUDIO_RENDERER_H_

#include <optional>

#include "ararat/core/ararat_protected_media_demuxer.h"
#include "ararat/core/ararat_protected_media_instances.h"
#include "base/memory/raw_ptr.h"
#include "base/memory/weak_ptr.h"
#include "base/synchronization/lock.h"
#include "base/thread_annotations.h"
#include "base/time/time.h"
#include "base/timer/timer.h"
#include "media/base/renderer.h"

namespace ararat {

class ProtectedMediaAudioRenderer : public media::Renderer,
                                    public ProtectedMediaDemuxer::Observer {
 public:
  explicit ProtectedMediaAudioRenderer(
      base::WeakPtr<ProtectedMediaDemuxer> demuxer);
  ~ProtectedMediaAudioRenderer() override;

  void Initialize(media::MediaResource* media_resource,
                  media::RendererClient* client,
                  media::PipelineStatusCallback init_cb) override;
  void SetCdm(media::CdmContext* cdm_context,
              CdmAttachedCB cdm_attached_cb) override;
  void SetLatencyHint(std::optional<base::TimeDelta> latency_hint) override {}
  void Flush(base::OnceClosure flush_cb) override;
  void StartPlayingFrom(base::TimeDelta time) override;
  void SetPlaybackRate(double playback_rate) override;
  void SetVolume(float volume) override;
  base::TimeDelta GetMediaTime() override;
  void OnTracksChanged(media::DemuxerStream::Type track_type,
                       media::DemuxerStream* enabled_track,
                       base::OnceClosure change_completed_cb) override;
  media::RendererType GetRendererType() override;

  void OnPlayerState(const mojom::ProtectedMediaState& state) override;
  void OnPlayerEnded() override;

 private:
  mojom::ProtectedMediaPlayer* player();
  void OnSeekDone(int seek, bool done);
  void OnReportsStopped();
  void SendRate();
  void SetClock(base::TimeDelta time, double rate);
  void SetBufferingState(media::BufferingState state);

  [[no_unique_address]] CountMediaInstance<&ProtectedMediaInstances::renderers>
      count_;
  base::WeakPtr<ProtectedMediaDemuxer> demuxer_;
  raw_ptr<media::RendererClient> client_ = nullptr;
  double playback_rate_ = 0;
  bool playing_ = false;
  bool ended_ = false;
  bool enough_ = false;
  bool seeking_ = false;
  int last_seek_ = 0;
  media::BufferingState buffering_state_ = media::BUFFERING_HAVE_NOTHING;
  base::OneShotTimer report_timer_;

  base::Lock clock_lock_;
  base::TimeDelta clock_time_ GUARDED_BY(clock_lock_);
  base::TimeTicks clock_ticks_ GUARDED_BY(clock_lock_);
  double clock_rate_ GUARDED_BY(clock_lock_) = 0;

  base::WeakPtrFactory<ProtectedMediaAudioRenderer> weak_factory_{this};
};

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_AUDIO_RENDERER_H_
