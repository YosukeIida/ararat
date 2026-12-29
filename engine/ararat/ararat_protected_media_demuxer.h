// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/renderer/webkit_url_demuxer.{h,cc} and
// webkit_mse_relay.{h,cc}.
// Changes: it owns the player's pipe, without a relay; audio only; errors go to the
// pipeline from here, whether or not a renderer exists.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_DEMUXER_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_DEMUXER_H_

#include <memory>
#include <optional>
#include <string>
#include <vector>

#include "ararat/core/ararat_protected_media.mojom.h"
#include "ararat/core/ararat_protected_media_instances.h"
#include "base/functional/callback.h"
#include "base/memory/raw_ptr.h"
#include "base/memory/weak_ptr.h"
#include "media/base/demuxer.h"
#include "mojo/public/cpp/bindings/pending_receiver.h"
#include "mojo/public/cpp/bindings/pending_remote.h"
#include "mojo/public/cpp/bindings/receiver.h"
#include "mojo/public/cpp/bindings/remote.h"

namespace ararat {

class ProtectedMediaDemuxer : public media::Demuxer,
                              public mojom::ProtectedMediaPlayerClient {
 public:
  class Observer {
   public:
    virtual void OnPlayerState(const mojom::ProtectedMediaState& state) = 0;
    virtual void OnPlayerEnded() = 0;

   protected:
    virtual ~Observer() = default;
  };

  ProtectedMediaDemuxer(
      mojo::PendingRemote<mojom::ProtectedMediaPlayer> player,
      mojo::PendingReceiver<mojom::ProtectedMediaPlayerClient> client,
      EncryptedMediaInitDataCB encrypted_media_init_data_cb,
      base::OnceClosure on_replaced);
  ~ProtectedMediaDemuxer() override;

  base::WeakPtr<ProtectedMediaDemuxer> GetWeakPtr();
  mojom::ProtectedMediaPlayer* player();
  void set_observer(Observer* observer) { observer_ = observer; }

  std::vector<raw_ptr<media::DemuxerStream>> GetAllStreams() override;
  std::string GetDisplayName() const override;
  media::DemuxerType GetDemuxerType() const override;
  void Initialize(media::DemuxerHost* host,
                  media::PipelineStatusCallback status_cb) override;
  void AbortPendingReads() override {}
  void StartWaitingForSeek(base::TimeDelta seek_time) override {}
  void CancelPendingSeek(base::TimeDelta seek_time) override {}
  void Seek(base::TimeDelta time,
            media::PipelineStatusCallback status_cb) override;
  bool IsSeekable() const override;
  void Stop() override;
  base::TimeDelta GetStartTime() const override;
  base::Time GetTimelineOffset() const override;
  int64_t GetMemoryUsage() const override;
  std::optional<media::container_names::MediaContainerName>
  GetContainerForMetrics() const override;
  void OnTracksChanged(media::DemuxerStream::Type track_type,
                       std::optional<media::MediaTrack::Id> track_id,
                       base::TimeDelta curr_time,
                       TrackChangeCB change_completed_cb) override;
  void SetPlaybackRate(double rate) override {}

  void OnState(mojom::ProtectedMediaStatePtr state) override;
  void OnEnded() override;
  void OnReplaced() override;
  void OnError() override;
  void OnKeyRequest(const std::vector<uint8_t>& init_data) override;

 private:
  class Stream;

  [[no_unique_address]] CountMediaInstance<&ProtectedMediaInstances::demuxers>
      count_;
  mojo::PendingRemote<mojom::ProtectedMediaPlayer> pending_player_;
  mojo::PendingReceiver<mojom::ProtectedMediaPlayerClient> pending_client_;
  mojo::Remote<mojom::ProtectedMediaPlayer> player_;
  mojo::Receiver<mojom::ProtectedMediaPlayerClient> client_{this};
  const EncryptedMediaInitDataCB encrypted_media_init_data_cb_;
  base::OnceClosure on_replaced_;
  raw_ptr<Observer> observer_ = nullptr;
  raw_ptr<media::DemuxerHost> host_ = nullptr;
  media::PipelineStatusCallback init_cb_;
  std::unique_ptr<Stream> stream_;
  std::optional<base::TimeDelta> duration_;
  bool playable_ = false;
  base::WeakPtrFactory<ProtectedMediaDemuxer> weak_factory_{this};
};

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_DEMUXER_H_
