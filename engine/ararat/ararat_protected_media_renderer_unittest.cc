// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/renderer/webkit_url_demuxer_unittest.cc.
// Changes: the player answers through its pipe; the renderer's clock, seeks and errors,
// and the round trip of the "skd" type, are covered too.

#include <memory>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#include "ararat/core/ararat_protected_media.mojom.h"
#include "ararat/core/ararat_protected_media_audio_renderer.h"
#include "ararat/core/ararat_protected_media_demuxer.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "base/functional/callback_helpers.h"
#include "base/test/bind.h"
#include "base/test/task_environment.h"
#include "media/base/eme_constants.h"
#include "media/base/mock_demuxer_host.h"
#include "media/base/mock_filters.h"
#include "media/base/test_helpers.h"
#include "mojo/public/cpp/bindings/receiver.h"
#include "mojo/public/cpp/bindings/remote.h"
#include "testing/gmock/include/gmock/gmock.h"
#include "testing/gtest/include/gtest/gtest.h"
#include "url/gurl.h"

namespace ararat {
namespace {

using ::media::HasStatusCode;
using ::testing::_;
using ::testing::Mock;
using ::testing::NiceMock;

class Browser : public mojom::ProtectedMediaPlayer {
 public:
  void SetRate(double rate) override { rates.push_back(rate); }
  void Seek(base::TimeDelta time, SeekCallback callback) override {
    seeks.emplace_back(time, std::move(callback));
  }
  void SetVolume(double new_volume) override { volume = new_volume; }

  void Report(double time,
              double rate,
              bool enough,
              std::optional<double> duration = std::nullopt) {
    client->OnState(mojom::ProtectedMediaState::New(
        base::Seconds(time), rate, enough,
        duration ? std::optional(base::Seconds(*duration)) : std::nullopt));
    client.FlushForTesting();
  }

  mojo::Receiver<mojom::ProtectedMediaPlayer> player{this};
  mojo::Remote<mojom::ProtectedMediaPlayerClient> client;
  std::vector<double> rates;
  std::vector<std::pair<base::TimeDelta, SeekCallback>> seeks;
  double volume = -1;
};

class ProtectedMediaRendererTest : public testing::Test {
 public:
  void SetUp() override {
    demuxer_ = std::make_unique<ProtectedMediaDemuxer>(
        browser_.player.BindNewPipeAndPassRemote(),
        browser_.client.BindNewPipeAndPassReceiver(),
        base::BindLambdaForTesting(
            [this](media::EmeInitDataType type,
                   const std::vector<uint8_t>& data) {
              key_requests_.emplace_back(
                  std::string(media::EmeInitDataTypeToString(type)) + ":" +
                  std::string(data.begin(), data.end()));
            }),
        base::BindLambdaForTesting([this] { ++replacements_; }));
    demuxer_->Initialize(
        &host_, base::BindLambdaForTesting([this](media::PipelineStatus status) {
          demuxer_status_ = status;
        }));
  }

  void Play() {
    browser_.Report(0, 0, true, 30);
    renderer_ = std::make_unique<ProtectedMediaAudioRenderer>(
        demuxer_->GetWeakPtr());
    renderer_->Initialize(demuxer_.get(), &client_, base::DoNothing());
    renderer_->SetPlaybackRate(1);
    renderer_->StartPlayingFrom(base::TimeDelta());
    Settle();
    std::move(browser_.seeks.back().second).Run(true);
    Settle();
  }

  void Settle() { environment_.RunUntilIdle(); }

  base::test::TaskEnvironment environment_{
      base::test::TaskEnvironment::TimeSource::MOCK_TIME};
  Browser browser_;
  NiceMock<media::MockDemuxerHost> host_;
  NiceMock<media::MockRendererClient> client_;
  int replacements_ = 0;
  std::vector<std::string> key_requests_;
  std::optional<media::PipelineStatus> demuxer_status_;
  std::unique_ptr<ProtectedMediaDemuxer> demuxer_;
  std::unique_ptr<ProtectedMediaAudioRenderer> renderer_;
};

TEST_F(ProtectedMediaRendererTest, KeyRequestsComeBeforeTheDuration) {
  browser_.client->OnKeyRequest({'a', 'b'});
  browser_.Report(0, 0, false);
  EXPECT_EQ(key_requests_, std::vector<std::string>{"skd:ab"});
  EXPECT_FALSE(demuxer_status_);
  EXPECT_CALL(host_, SetDuration(base::Seconds(30)));
  browser_.Report(0, 0, false, 30);
  ASSERT_TRUE(demuxer_status_);
  EXPECT_TRUE(demuxer_status_->is_ok());
  ASSERT_EQ(demuxer_->GetAllStreams().size(), 1u);
  EXPECT_EQ(demuxer_->GetAllStreams()[0]->type(), media::DemuxerStream::AUDIO);
}

TEST_F(ProtectedMediaRendererTest, ARefusedPlayerFailsToOpen) {
  browser_.client.reset();
  Settle();
  ASSERT_TRUE(demuxer_status_);
  EXPECT_EQ(*demuxer_status_, media::DEMUXER_ERROR_COULD_NOT_OPEN);
}

TEST_F(ProtectedMediaRendererTest, ReplacementWhileWaitingForMetadata) {
  browser_.client->OnReplaced();
  browser_.client.reset();
  Settle();
  EXPECT_EQ(replacements_, 1);
  EXPECT_FALSE(demuxer_status_);
  demuxer_->Stop();
  ASSERT_TRUE(demuxer_status_);
  EXPECT_EQ(*demuxer_status_, media::PIPELINE_ERROR_ABORT);
}

TEST_F(ProtectedMediaRendererTest, ReplacementWhilePlayingIsNotAnError) {
  Play();
  EXPECT_CALL(host_, OnDemuxerError(_)).Times(0);
  EXPECT_CALL(client_, OnEnded()).Times(0);
  browser_.client->OnReplaced();
  browser_.client.reset();
  Settle();
  EXPECT_EQ(replacements_, 1);
}

TEST_F(ProtectedMediaRendererTest, AnErrorIsReportedOnce) {
  Play();
  browser_.Report(0, 1, true);
  EXPECT_CALL(host_, OnDemuxerError(HasStatusCode(media::PIPELINE_ERROR_DECODE)))
      .Times(1);
  browser_.client->OnError();
  browser_.client.reset();
  Settle();
}

TEST_F(ProtectedMediaRendererTest, AnErrorBeforeAnythingPlaysFailsToOpen) {
  browser_.Report(0, 0, false, 30);
  ASSERT_TRUE(demuxer_status_);
  EXPECT_CALL(host_, OnDemuxerError(
                         HasStatusCode(media::DEMUXER_ERROR_COULD_NOT_OPEN)));
  browser_.client->OnError();
  Settle();
}

TEST_F(ProtectedMediaRendererTest, TheClockFollowsThePageForTwoSeconds) {
  Play();
  EXPECT_EQ(browser_.rates.back(), 1);
  browser_.Report(10, 1, true);
  environment_.FastForwardBy(base::Milliseconds(1500));
  EXPECT_EQ(renderer_->GetMediaTime(), base::Milliseconds(11500));

  EXPECT_CALL(client_, OnBufferingStateChange(media::BUFFERING_HAVE_NOTHING, _));
  environment_.FastForwardBy(base::Minutes(1));
  EXPECT_EQ(renderer_->GetMediaTime(), base::Seconds(12));
  Mock::VerifyAndClearExpectations(&client_);

  EXPECT_CALL(client_, OnBufferingStateChange(media::BUFFERING_HAVE_ENOUGH, _));
  browser_.Report(20, 1, true);
  environment_.FastForwardBy(base::Seconds(1));
  EXPECT_EQ(renderer_->GetMediaTime(), base::Seconds(21));
}

TEST_F(ProtectedMediaRendererTest, APausedClockStandsStill) {
  Play();
  EXPECT_CALL(client_, OnBufferingStateChange(media::BUFFERING_HAVE_ENOUGH, _));
  browser_.Report(10, 0, true);
  environment_.FastForwardBy(base::Minutes(1));
  EXPECT_EQ(renderer_->GetMediaTime(), base::Seconds(10));
}

TEST_F(ProtectedMediaRendererTest, OnlyTheNewestSeekCounts) {
  Play();
  browser_.Report(10, 1, true);
  auto seek = [this](int seconds) {
    renderer_->Flush(base::DoNothing());
    renderer_->StartPlayingFrom(base::Seconds(seconds));
    Settle();
  };
  seek(15);
  seek(20);
  std::move(browser_.seeks[1].second).Run(false);
  browser_.Report(10, 1, true);
  Settle();
  EXPECT_EQ(renderer_->GetMediaTime(), base::Seconds(20));
  EXPECT_EQ(browser_.rates.back(), 0);

  EXPECT_CALL(client_, OnBufferingStateChange(media::BUFFERING_HAVE_ENOUGH, _));
  std::move(browser_.seeks[2].second).Run(true);
  Settle();
  EXPECT_EQ(browser_.rates.back(), 1);
}

TEST_F(ProtectedMediaRendererTest, AFailedSeekIsAnError) {
  Play();
  renderer_->Flush(base::DoNothing());
  renderer_->StartPlayingFrom(base::Seconds(5));
  Settle();
  EXPECT_CALL(client_, OnError(_));
  std::move(browser_.seeks.back().second).Run(false);
  Settle();
}

TEST_F(ProtectedMediaRendererTest, TheEndIsReportedOnceAndAReplayWorks) {
  Play();
  EXPECT_CALL(client_, OnEnded()).Times(1);
  browser_.client->OnEnded();
  browser_.client->OnEnded();
  Settle();
  Mock::VerifyAndClearExpectations(&client_);
  EXPECT_CALL(client_, OnEnded()).Times(1);
  renderer_->Flush(base::DoNothing());
  renderer_->StartPlayingFrom(base::TimeDelta());
  Settle();
  std::move(browser_.seeks.back().second).Run(true);
  browser_.client->OnEnded();
  Settle();
}

TEST_F(ProtectedMediaRendererTest, ASuspendedElementPausesThePage) {
  Play();
  renderer_.reset();
  Settle();
  EXPECT_EQ(browser_.rates.back(), 0);
  EXPECT_TRUE(browser_.client.is_connected());
}

TEST_F(ProtectedMediaRendererTest, NoCdmIsEverAttached) {
  Play();
  std::optional<bool> attached;
  renderer_->SetCdm(nullptr, base::BindLambdaForTesting(
                                 [&](bool result) { attached = result; }));
  EXPECT_EQ(attached, false);
}

TEST(ProtectedMediaTypesTest, SkdGoesThroughTheTypeString) {
  EXPECT_EQ(media::EmeInitDataTypeToString(media::EmeInitDataType::SKD), "skd");
  EXPECT_EQ(media::StringToEmeInitDataType("skd"), media::EmeInitDataType::SKD);
}

TEST(ProtectedMediaTypesTest, OnlyHlsDataUrls) {
  for (const char* url : {"data:application/vnd.apple.mpegurl,x",
                          "data:APPLICATION/X-MPEGURL;base64,eA==",
                          "data:audio/mpegurl;charset=utf-8,x"}) {
    EXPECT_TRUE(IsHlsDataUrl(GURL(url))) << url;
  }
  for (const char* url : {"data:audio/mpegurlx,x", "data:text/html,x",
                          "https://open.spotify.com/a.m3u8", "blob:x", ""}) {
    EXPECT_FALSE(IsHlsDataUrl(GURL(url))) << url;
  }
}

}  // namespace
}  // namespace ararat
