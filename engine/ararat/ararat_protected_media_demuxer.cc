// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/renderer/webkit_url_demuxer.{h,cc} and
// webkit_mse_relay.{h,cc}.
// Changes: see the header.

#include "ararat/core/ararat_protected_media_demuxer.h"

#include <utility>

#include "base/functional/bind.h"
#include "base/notreached.h"
#include "media/base/audio_decoder_config.h"
#include "media/base/channel_layout.h"
#include "media/base/decoder_buffer.h"
#include "media/base/demuxer_stream.h"
#include "media/base/media_util.h"
#include "media/base/video_decoder_config.h"

namespace ararat {

class ProtectedMediaDemuxer::Stream : public media::DemuxerStream {
 public:
  void Read(uint32_t count, ReadCB read_cb) override {
    std::move(read_cb).Run(kAborted, {});
  }
  media::AudioDecoderConfig audio_decoder_config() override {
    return media::AudioDecoderConfig(
        media::AudioCodec::kAAC, media::kSampleFormatF32,
        media::ChannelLayoutConfig::Stereo(), 48000, media::EmptyExtraData(),
        media::EncryptionScheme::kUnencrypted);
  }
  media::VideoDecoderConfig video_decoder_config() override { NOTREACHED(); }
  Type type() const override { return AUDIO; }
  bool SupportsConfigChanges() override { return false; }
};

ProtectedMediaDemuxer::ProtectedMediaDemuxer(
    mojo::PendingRemote<mojom::ProtectedMediaPlayer> player,
    mojo::PendingReceiver<mojom::ProtectedMediaPlayerClient> client,
    EncryptedMediaInitDataCB encrypted_media_init_data_cb,
    base::OnceClosure on_replaced)
    : pending_player_(std::move(player)),
      pending_client_(std::move(client)),
      encrypted_media_init_data_cb_(std::move(encrypted_media_init_data_cb)),
      on_replaced_(std::move(on_replaced)) {}

ProtectedMediaDemuxer::~ProtectedMediaDemuxer() = default;

base::WeakPtr<ProtectedMediaDemuxer> ProtectedMediaDemuxer::GetWeakPtr() {
  return weak_factory_.GetWeakPtr();
}

mojom::ProtectedMediaPlayer* ProtectedMediaDemuxer::player() {
  return player_.get();
}

std::vector<raw_ptr<media::DemuxerStream>>
ProtectedMediaDemuxer::GetAllStreams() {
  std::vector<raw_ptr<media::DemuxerStream>> streams;
  if (stream_) {
    streams.push_back(stream_.get());
  }
  return streams;
}

std::string ProtectedMediaDemuxer::GetDisplayName() const {
  return "ProtectedMediaDemuxer";
}

media::DemuxerType ProtectedMediaDemuxer::GetDemuxerType() const {
  return media::DemuxerType::kManifestDemuxer;
}

void ProtectedMediaDemuxer::Initialize(
    media::DemuxerHost* host,
    media::PipelineStatusCallback status_cb) {
  host_ = host;
  init_cb_ = std::move(status_cb);
  player_.Bind(std::move(pending_player_));
  client_.Bind(std::move(pending_client_));
  client_.set_disconnect_handler(base::BindOnce(&ProtectedMediaDemuxer::OnError,
                                                base::Unretained(this)));
}

void ProtectedMediaDemuxer::Seek(base::TimeDelta time,
                                 media::PipelineStatusCallback status_cb) {
  std::move(status_cb).Run(media::PIPELINE_OK);
}

bool ProtectedMediaDemuxer::IsSeekable() const {
  return true;
}

void ProtectedMediaDemuxer::Stop() {
  weak_factory_.InvalidateWeakPtrs();
  player_.reset();
  client_.reset();
  host_ = nullptr;
  if (init_cb_) {
    std::move(init_cb_).Run(media::PIPELINE_ERROR_ABORT);
  }
}

base::TimeDelta ProtectedMediaDemuxer::GetStartTime() const {
  return base::TimeDelta();
}

base::Time ProtectedMediaDemuxer::GetTimelineOffset() const {
  return base::Time();
}

int64_t ProtectedMediaDemuxer::GetMemoryUsage() const {
  return 0;
}

std::optional<media::container_names::MediaContainerName>
ProtectedMediaDemuxer::GetContainerForMetrics() const {
  return std::nullopt;
}

void ProtectedMediaDemuxer::OnTracksChanged(
    media::DemuxerStream::Type track_type,
    std::optional<media::MediaTrack::Id> track_id,
    base::TimeDelta curr_time,
    TrackChangeCB change_completed_cb) {
  std::move(change_completed_cb)
      .Run(track_id && track_type == media::DemuxerStream::AUDIO ? stream_.get()
                                                                 : nullptr);
}

void ProtectedMediaDemuxer::OnState(mojom::ProtectedMediaStatePtr state) {
  if (state->duration && state->duration != duration_) {
    duration_ = state->duration;
    host_->SetDuration(*duration_);
  }
  if (init_cb_ && duration_) {
    stream_ = std::make_unique<Stream>();
    std::move(init_cb_).Run(media::PIPELINE_OK);
  }
  playable_ |= state->have_enough;
  if (observer_) {
    observer_->OnPlayerState(*state);
  }
}

void ProtectedMediaDemuxer::OnEnded() {
  if (observer_) {
    observer_->OnPlayerEnded();
  }
}

void ProtectedMediaDemuxer::OnReplaced() {
  client_.reset();
  std::move(on_replaced_).Run();
}

void ProtectedMediaDemuxer::OnError() {
  client_.reset();
  if (init_cb_) {
    std::move(init_cb_).Run(media::DEMUXER_ERROR_COULD_NOT_OPEN);
  } else {
    host_->OnDemuxerError(playable_ ? media::PIPELINE_ERROR_DECODE
                                    : media::DEMUXER_ERROR_COULD_NOT_OPEN);
  }
}

void ProtectedMediaDemuxer::OnKeyRequest(const std::vector<uint8_t>& init_data) {
  encrypted_media_init_data_cb_.Run(media::EmeInitDataType::SKD, init_data);
}

}  // namespace ararat
