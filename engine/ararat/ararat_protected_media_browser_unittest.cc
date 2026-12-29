#include <algorithm>
#include <cstdint>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <utility>
#include <vector>

#include "ararat/core/ararat_protected_media.mojom.h"
#include "ararat/core/ararat_protected_media_fake_page.h"
#include "ararat/core/ararat_protected_media_host.h"
#include "ararat/core/ararat_protected_media_record.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "base/base64.h"
#include "base/containers/extend.h"
#include "base/containers/to_vector.h"
#include "base/files/file_util.h"
#include "base/files/scoped_temp_dir.h"
#include "base/numerics/byte_conversions.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "base/task/sequenced_task_runner.h"
#include "base/test/bind.h"
#include "base/test/scoped_feature_list.h"
#include "base/test/test_future.h"
#include "content/public/browser/global_request_id.h"
#include "content/public/browser/web_contents.h"
#include "content/public/test/back_forward_cache_util.h"
#include "content/public/test/mock_render_process_host.h"
#include "content/public/test/mock_web_contents_observer.h"
#include "content/public/test/navigation_simulator.h"
#include "content/public/test/test_renderer_host.h"
#include "content/public/test/url_loader_interceptor.h"
#include "media/base/cdm_promise.h"
#include "media/base/content_decryption_module.h"
#include "media/mojo/mojom/content_decryption_module.mojom.h"
#include "mojo/public/cpp/bindings/associated_receiver.h"
#include "mojo/public/cpp/bindings/receiver.h"
#include "mojo/public/cpp/bindings/remote.h"
#include "net/base/net_errors.h"
#include "testing/gmock/include/gmock/gmock.h"
#include "testing/gtest/include/gtest/gtest.h"
#include "third_party/blink/public/mojom/loader/resource_load_info.mojom.h"
#include "third_party/re2/src/re2/re2.h"
#include "url/gurl.h"

namespace ararat {
namespace {

using Exception = media::CdmPromise::Exception;
using media::mojom::CdmPromiseResultPtr;

constexpr size_t kMegabyte = 1024 * 1024;

std::string Playlist(size_t size = 0) {
  const std::string start =
      "data:application/vnd.apple.mpegurl,%23EXTM3U%0A"
      "%23EXT-X-KEY:METHOD=SAMPLE-AES,URI=\"skd://key";
  const std::string end =
      "\"%0A%23EXTINF:4,%0Ahttps://media.example/1%0A%23EXT-X-ENDLIST";
  const size_t length = start.size() + end.size();
  return start + std::string(size > length ? size - length : 0, 'a') + end;
}

std::vector<uint8_t> Bytes(std::string_view text) {
  return base::ToVector(base::as_byte_span(text));
}

std::vector<uint8_t> SessionData(std::string_view request,
                                 uint32_t number = 1,
                                 std::string_view key_system = "com.apple.fps.1_0") {
  std::vector<uint8_t> out = Bytes("cpsk");
  base::Extend(out, base::U32ToBigEndian(number));
  for (std::string_view text : {key_system, std::string_view("video/mp4")}) {
    base::Extend(out, base::U32ToBigEndian(text.size()));
    base::Extend(out, Bytes(text));
  }
  base::Extend(out, Bytes(request));
  return out;
}

class Player : public mojom::ProtectedMediaPlayerClient {
 public:
  void OnState(mojom::ProtectedMediaStatePtr state) override {
    states.push_back(std::move(state));
  }
  void OnEnded() override { ++ended; }
  void OnReplaced() override { ++replaced; }
  void OnError() override { ++errors; }
  void OnKeyRequest(const std::vector<uint8_t>& init_data) override {
    const auto [number, request] = base::span(init_data).split_at<4>();
    numbers.push_back(base::U32FromBigEndian(number));
    key_requests.emplace_back(request.begin(), request.end());
  }

  mojo::Remote<mojom::ProtectedMediaPlayer> remote;
  mojo::Receiver<mojom::ProtectedMediaPlayerClient> client{this};
  std::vector<mojom::ProtectedMediaStatePtr> states;
  std::vector<uint32_t> numbers;
  std::vector<std::string> key_requests;
  int ended = 0;
  int replaced = 0;
  int errors = 0;
};

class Cdm : public media::mojom::ContentDecryptionModuleClient {
 public:
  explicit Cdm(mojo::PendingRemote<media::mojom::ContentDecryptionModule> cdm)
      : remote(std::move(cdm)) {
    remote->SetClient(client.BindNewEndpointAndPassRemote());
  }

  void OnSessionMessage(const std::string& session,
                        media::CdmMessageType type,
                        const std::vector<uint8_t>& message) override {
    messages.emplace_back(session,
                          std::string(message.begin(), message.end()));
  }
  void OnSessionClosed(const std::string& session,
                       media::CdmSessionClosedReason reason) override {
    closed.push_back(session);
  }
  void OnSessionKeysChange(
      const std::string& session,
      bool has_additional_usable_key,
      std::vector<std::unique_ptr<media::CdmKeyInformation>> keys) override {
    usable += has_additional_usable_key;
  }
  void OnSessionExpirationUpdate(const std::string& session,
                                 double time) override {}

  std::pair<CdmPromiseResultPtr, std::string> Create(
      const std::vector<uint8_t>& data,
      media::EmeInitDataType type = media::EmeInitDataType::SKD) {
    base::test::TestFuture<CdmPromiseResultPtr, const std::string&> future;
    remote->CreateSessionAndGenerateRequest(media::CdmSessionType::kTemporary,
                                            type, data, future.GetCallback());
    auto [result, session] = future.Take();
    return {std::move(result), session};
  }
  CdmPromiseResultPtr Update(const std::string& session,
                             const std::vector<uint8_t>& response) {
    base::test::TestFuture<CdmPromiseResultPtr> future;
    remote->UpdateSession(session, response, future.GetCallback());
    return future.Take();
  }
  CdmPromiseResultPtr Close(const std::string& session) {
    base::test::TestFuture<CdmPromiseResultPtr> future;
    remote->CloseSession(session, future.GetCallback());
    return future.Take();
  }
  CdmPromiseResultPtr Remove(const std::string& session) {
    base::test::TestFuture<CdmPromiseResultPtr> future;
    remote->RemoveSession(session, future.GetCallback());
    return future.Take();
  }

  mojo::Remote<media::mojom::ContentDecryptionModule> remote;
  mojo::AssociatedReceiver<media::mojom::ContentDecryptionModuleClient> client{
      this};
  std::vector<std::pair<std::string, std::string>> messages;
  std::vector<std::string> closed;
  int usable = 0;
};

class ProtectedMediaBrowserTest : public content::RenderViewHostTestHarness {
 public:
  ProtectedMediaBrowserTest()
      : RenderViewHostTestHarness(
            base::test::TaskEnvironment::TimeSource::MOCK_TIME) {}

  void SetUp() override {
    RenderViewHostTestHarness::SetUp();
    GetProtectedMediaSources().hosts = {"media.example"};
    pages_.Install();
    OpenDocument();
  }

  void OpenDocument() {
    NavigateAndCommit(GURL("https://open.spotify.com/"));
    ProtectedMediaDocument::CreateForCurrentDocument(main_rfh());
    host_.reset();
    document()->Bind(host_.BindNewPipeAndPassReceiver());
  }

  ProtectedMediaDocument* document() {
    return ProtectedMediaDocument::GetForCurrentDocument(main_rfh());
  }

  std::unique_ptr<Player> Load(const std::string& url = Playlist()) {
    auto player = std::make_unique<Player>();
    host_->CreatePlayer(player->remote.BindNewPipeAndPassReceiver(),
                        player->client.BindNewPipeAndPassRemote(), GURL(url));
    Settle();
    return player;
  }

  std::unique_ptr<Cdm> CreateCdm() {
    base::test::TestFuture<
        mojo::PendingRemote<media::mojom::ContentDecryptionModule>,
        media::mojom::CdmContextPtr>
        future;
    host_->CreateCdm(future.GetCallback());
    auto [cdm, context] = future.Take();
    return cdm ? std::make_unique<Cdm>(std::move(cdm)) : nullptr;
  }

  void Settle() { task_environment()->RunUntilIdle(); }

  void AskForKey(std::string_view request) {
    pages_.Send(base::DictValue().Set("op", "needkey").Set(
        "data", base::Base64Encode(request)));
    Settle();
  }

  base::test::ScopedFeatureList features_{kProtectedMedia};
  FakeProtectedMediaPages pages_;
  mojo::Remote<mojom::ProtectedMediaHost> host_;
};

TEST_F(ProtectedMediaBrowserTest, ASessionGoesFromKeyRequestToUsableKey) {
  auto cdm = CreateCdm();
  auto player = Load();
  EXPECT_EQ(player->key_requests, std::vector<std::string>{"skd://key-1"});

  auto [created, session] = cdm->Create(SessionData("skd://key-1 and more"));
  EXPECT_TRUE(created->success);
  Settle();
  EXPECT_EQ(cdm->messages, (std::vector<std::pair<std::string, std::string>>{
                               {session, "spc-1"}}));
  EXPECT_EQ(*pages_.Last("create").FindString("keySystem"), "com.apple.fps.1_0");
  EXPECT_EQ(*pages_.Last("create").FindString("type"), "video/mp4");
  EXPECT_EQ(*pages_.Last("create").FindString("data"),
            base::Base64Encode("skd://key-1 and more"));

  EXPECT_TRUE(cdm->Update(session, Bytes("ckc"))->success);
  Settle();
  EXPECT_EQ(*pages_.Last("update").FindString("data"),
            base::Base64Encode("ckc"));
  EXPECT_EQ(cdm->usable, 1);

  EXPECT_TRUE(cdm->Close(session)->success);
  Settle();
  EXPECT_EQ(cdm->closed, std::vector<std::string>{session});
  EXPECT_EQ(pages_.Count("close"), 1);
}

TEST_F(ProtectedMediaBrowserTest, ANewLoadEndsThePreviousOnesSessions) {
  auto cdm = CreateCdm();
  auto first = Load();
  const std::string session = cdm->Create(SessionData("skd://key-1")).second;
  auto second = Load();

  EXPECT_EQ(first->replaced, 1);
  EXPECT_EQ(first->errors, 0);
  EXPECT_EQ(cdm->closed, std::vector<std::string>{session});
  EXPECT_EQ(second->key_requests, std::vector<std::string>{"skd://key-2"});

  EXPECT_FALSE(cdm->Update(session, Bytes("late key"))->success);
  EXPECT_FALSE(cdm->Remove(session)->success);
  EXPECT_TRUE(cdm->Close(session)->success);
  EXPECT_EQ(pages_.Count("update"), 0);
  EXPECT_EQ(pages_.Count("close"), 0);

  const int stops = pages_.Count("stop");
  first.reset();
  Settle();
  EXPECT_EQ(pages_.Count("stop"), stops);
  EXPECT_TRUE(cdm->Create(SessionData("skd://key-2", 2)).first->success);
}

TEST_F(ProtectedMediaBrowserTest, ALateSessionOfThePreviousLoadIsNotSent) {
  auto old_keys = CreateCdm();
  auto new_keys = CreateCdm();
  auto first = Load();
  auto second = Load();

  auto [late, session] = old_keys->Create(SessionData("skd://key-1"));
  EXPECT_FALSE(late->success);
  EXPECT_EQ(late->exception, Exception::INVALID_STATE_ERROR);
  EXPECT_EQ(pages_.Count("create"), 0);

  EXPECT_TRUE(new_keys->Create(SessionData("skd://key-2", 2)).first->success);
  EXPECT_EQ(pages_.Count("create"), 1);
}

TEST_F(ProtectedMediaBrowserTest, TheSameTrackAgainIsAnotherKeyRequest) {
  pages_.key = "skd://same";
  auto cdm = CreateCdm();
  auto first = Load();
  auto second = Load();
  EXPECT_EQ(first->key_requests, second->key_requests);
  ASSERT_EQ(first->numbers, std::vector<uint32_t>{1});
  ASSERT_EQ(second->numbers, std::vector<uint32_t>{2});

  EXPECT_EQ(cdm->Create(SessionData("skd://same", 1)).first->exception,
            Exception::INVALID_STATE_ERROR);
  EXPECT_EQ(pages_.Count("create"), 0);
  EXPECT_TRUE(cdm->Create(SessionData("skd://same", 2)).first->success);
}

TEST_F(ProtectedMediaBrowserTest, AKeyRequestStartsOneSession) {
  auto cdm = CreateCdm();
  auto player = Load();
  EXPECT_TRUE(cdm->Create(SessionData("skd://key-1")).first->success);
  EXPECT_FALSE(cdm->Create(SessionData("skd://key-1")).first->success);
  EXPECT_EQ(pages_.Count("create"), 1);
}

TEST_F(ProtectedMediaBrowserTest, ASessionStartsWithTheKeyRequestItNames) {
  auto cdm = CreateCdm();
  auto player = Load();
  AskForKey("skd://key-1/longer");
  for (const auto& [request, number] :
       std::vector<std::pair<std::string, uint32_t>>{
           {"skd://key-1/longer", 0},
           {"skd://key-1/longer", 3},
           {"skd://key-1", 2},
           {"skd://another/longer", 2}}) {
    EXPECT_FALSE(cdm->Create(SessionData(request, number)).first->success)
        << request << " " << number;
  }
  EXPECT_EQ(pages_.Count("create"), 0);
  EXPECT_TRUE(cdm->Create(SessionData("skd://key-1/longer", 2)).first->success);
  EXPECT_TRUE(cdm->Create(SessionData("skd://key-1", 1)).first->success);
}

TEST_F(ProtectedMediaBrowserTest, SessionsKeepTheKeysTheyWereMadeWith) {
  auto a = CreateCdm();
  auto b = CreateCdm();
  auto player = Load();
  AskForKey("skd://second");
  EXPECT_TRUE(a->Create(SessionData("skd://key-1")).first->success);
  const std::string first = *pages_.Last("create").FindString("cdm");
  EXPECT_TRUE(b->Create(SessionData("skd://second", 2)).first->success);
  EXPECT_NE(*pages_.Last("create").FindString("cdm"), first);
}

TEST_F(ProtectedMediaBrowserTest, LateReportsOfThePreviousLoadAreDropped) {
  auto first = Load();
  const int old_generation = pages_.generation();
  auto second = Load();
  const size_t states = second->states.size();
  for (const char* op : {"state", "ended", "error"}) {
    pages_.Send(base::DictValue().Set("op", op).Set("generation",
                                                    old_generation));
  }
  Settle();
  EXPECT_EQ(second->states.size(), states);
  EXPECT_EQ(second->ended, 0);
  EXPECT_EQ(second->errors, 0);
}

TEST_F(ProtectedMediaBrowserTest, ALostCdmClosesItsSessionsAndFailsItsRequests) {
  auto cdm = CreateCdm();
  auto other = CreateCdm();
  auto player = Load();
  AskForKey("skd://second");
  const std::string lost = cdm->Create(SessionData("skd://key-1")).second;
  const std::string session =
      other->Create(SessionData("skd://second", 2)).second;
  for (const char* request : {"skd://a", "skd://b", "skd://c"}) {
    AskForKey(request);
  }

  pages_.silent = {"create", "update"};
  int answers = 0;
  other->remote->UpdateSession(
      session, Bytes("ckc"),
      base::BindLambdaForTesting(
          [&](CdmPromiseResultPtr result) { ++answers; }));
  for (const auto& data :
       {SessionData("skd://a", 3), SessionData("skd://b", 4)}) {
    cdm->remote->CreateSessionAndGenerateRequest(
        media::CdmSessionType::kTemporary, media::EmeInitDataType::SKD, data,
        base::DoNothing());
  }
  for (int i = 0; i < 61; ++i) {
    cdm->remote->UpdateSession(lost, Bytes("ckc"), base::DoNothing());
  }
  Settle();
  EXPECT_EQ(other->Create(SessionData("skd://c", 5)).first->exception,
            Exception::QUOTA_EXCEEDED_ERROR);

  cdm.reset();
  Settle();
  EXPECT_EQ(pages_.Count("drop"), 1);
  EXPECT_EQ(pages_.Count("close"), 2);
  EXPECT_TRUE(other->closed.empty());
  EXPECT_EQ(answers, 0);

  pages_.silent = {"update"};
  EXPECT_TRUE(other->Create(SessionData("skd://c", 5)).first->success);
  task_environment()->FastForwardBy(base::Seconds(20));
  EXPECT_EQ(pages_.Count("close"), 2);
  EXPECT_EQ(answers, 1);
}

TEST_F(ProtectedMediaBrowserTest, ALostPlayerGivesItsWaitingRequestsBack) {
  pages_.silent = {"seek"};
  auto cdm = CreateCdm();
  auto player = Load();
  for (int i = 0; i < 64; ++i) {
    player->remote->Seek(base::Seconds(i), base::DoNothing());
  }
  Settle();
  EXPECT_EQ(cdm->Create(SessionData("skd://key-1")).first->exception,
            Exception::QUOTA_EXCEEDED_ERROR);
  player.reset();
  Settle();
  EXPECT_TRUE(cdm->Create(SessionData("skd://key-1")).first->success);
}

TEST_F(ProtectedMediaBrowserTest, ReplacementCancelsThePendingSeek) {
  pages_.silent = {"seek"};
  auto first = Load();
  std::vector<bool> answers;
  first->remote->Seek(base::Seconds(5),
                      base::BindLambdaForTesting(
                          [&](bool done) { answers.push_back(done); }));
  Settle();
  auto second = Load();
  EXPECT_TRUE(answers.empty());
  EXPECT_FALSE(first->remote.is_connected());
  EXPECT_EQ(first->replaced, 1);
  EXPECT_EQ(first->errors, 0);
}

TEST_F(ProtectedMediaBrowserTest, ACdmListensToItsFirstClientOnly) {
  base::test::TestFuture<
      mojo::PendingRemote<media::mojom::ContentDecryptionModule>,
      media::mojom::CdmContextPtr>
      future;
  host_->CreateCdm(future.GetCallback());
  mojo::Remote<media::mojom::ContentDecryptionModule> silent(
      std::move(std::get<0>(future.Take())));
  auto player = Load();
  base::test::TestFuture<CdmPromiseResultPtr, const std::string&> created;
  silent->CreateSessionAndGenerateRequest(
      media::CdmSessionType::kTemporary, media::EmeInitDataType::SKD,
      SessionData("skd://key-1"), created.GetCallback());
  EXPECT_EQ(created.Get<0>()->exception, Exception::INVALID_STATE_ERROR);
  EXPECT_FALSE(created.Get<0>()->success);
  EXPECT_EQ(pages_.Count("create"), 0);

  auto cdm = CreateCdm();
  auto late = CreateCdm();
  late->client.reset();
  cdm->remote->SetClient(late->client.BindNewEndpointAndPassRemote());
  EXPECT_TRUE(cdm->Create(SessionData("skd://key-1")).first->success);
  Settle();
  EXPECT_EQ(cdm->messages.size(), 1u);
  EXPECT_TRUE(late->messages.empty());
}

TEST_F(ProtectedMediaBrowserTest, ASessionIsUsableOnceItsRequestIsAnswered) {
  pages_.silent = {"create"};
  auto cdm = CreateCdm();
  auto player = Load();
  base::test::TestFuture<CdmPromiseResultPtr, const std::string&> created;
  cdm->remote->CreateSessionAndGenerateRequest(
      media::CdmSessionType::kTemporary, media::EmeInitDataType::SKD,
      SessionData("skd://key-1"), created.GetCallback());
  Settle();
  const base::DictValue request = pages_.Last("create").Clone();
  const std::string session = *request.FindString("session");
  EXPECT_FALSE(cdm->Update(session, Bytes("early"))->success);
  EXPECT_TRUE(cdm->Close(session)->success);
  pages_.Send(base::DictValue().Set("op", "message").Set("session", session).Set(
      "data", base::Base64Encode("early")));
  pages_.Send(base::DictValue().Set("op", "closed").Set("session", session));
  Settle();
  EXPECT_EQ(pages_.Count("update"), 0);
  EXPECT_EQ(pages_.Count("close"), 0);
  EXPECT_TRUE(cdm->messages.empty());
  EXPECT_TRUE(cdm->closed.empty());

  pages_.Send(base::DictValue()
                  .Set("op", "reply")
                  .Set("seq", request.FindInt("seq").value())
                  .Set("ok", true));
  EXPECT_TRUE(created.Get<0>()->success);
  EXPECT_EQ(created.Get<1>(), session);
  EXPECT_TRUE(cdm->Update(session, Bytes("ckc"))->success);
}

class ProtectedMediaHiddenDocumentTest : public ProtectedMediaBrowserTest {
 public:
  ProtectedMediaHiddenDocumentTest() {
    cache_.InitWithFeaturesAndParameters(
        content::GetDefaultEnabledBackForwardCacheFeaturesForTesting(),
        content::GetDefaultDisabledBackForwardCacheFeaturesForTesting());
  }

 private:
  base::test::ScopedFeatureList cache_;
};

TEST_F(ProtectedMediaHiddenDocumentTest, GetsNoPlayerAndNoKeys) {
  content::RenderFrameHost* hidden = main_rfh();
  NavigateAndCommit(GURL("https://elsewhere.example/"));
  ASSERT_NE(main_rfh(), hidden);
  ASSERT_TRUE(host_.is_connected());
  base::test::TestFuture<bool> is_protected;
  host_->IsProtectedDocument(is_protected.GetCallback());
  EXPECT_FALSE(is_protected.Get());
  EXPECT_FALSE(CreateCdm());
  EXPECT_FALSE(Load()->remote.is_connected());
  EXPECT_EQ(pages_.created(), 0);
}

TEST_F(ProtectedMediaBrowserTest, TheEndOfWebKitFailsEverythingOnceAndReloads) {
  auto cdm = CreateCdm();
  auto player = Load();
  const std::string session = cdm->Create(SessionData("skd://key-1")).second;
  pages_.silent = {"update", "seek"};
  int updates = 0;
  int seeks = 0;
  cdm->remote->UpdateSession(
      session, Bytes("ckc"),
      base::BindLambdaForTesting([&](CdmPromiseResultPtr result) {
        EXPECT_FALSE(result->success);
        ++updates;
      }));
  player->remote->Seek(base::Seconds(5),
                       base::BindLambdaForTesting([&](bool done) {
                         EXPECT_FALSE(done);
                         ++seeks;
                       }));
  Settle();
  EXPECT_EQ(updates + seeks, 0);

  pages_.Crash();
  Settle();
  EXPECT_FALSE(pages_.alive());
  EXPECT_EQ(updates, 1);
  EXPECT_EQ(seeks, 1);
  EXPECT_EQ(player->errors, 1);
  EXPECT_EQ(cdm->closed, std::vector<std::string>{session});
  task_environment()->FastForwardBy(base::Seconds(20));
  EXPECT_EQ(updates + seeks, 2);

  auto again = Load();
  EXPECT_EQ(pages_.created(), 2);
  ASSERT_EQ(again->key_requests.size(), 1u);
  EXPECT_TRUE(cdm->Create(SessionData(again->key_requests[0], again->numbers[0]))
                  .first->success);
}

TEST_F(ProtectedMediaBrowserTest, ClosingAnAudibleTabEndsPlaybackOnce) {
  auto cdm = CreateCdm();
  auto player = Load();
  ASSERT_EQ(player->key_requests.size(), 1u);
  const auto session = cdm->Create(SessionData(player->key_requests[0])).second;
  ASSERT_FALSE(session.empty());
  pages_.silent = {"update"};
  base::test::TestFuture<CdmPromiseResultPtr> update;
  cdm->remote->UpdateSession(session, Bytes("ckc"), update.GetCallback());
  player->remote->SetRate(1);
  Settle();
  ASSERT_TRUE(web_contents()->IsCurrentlyAudible());
  ASSERT_EQ(pages_.Count("update"), 1);
  ASSERT_FALSE(update.IsReady());

  testing::NiceMock<content::MockWebContentsObserver> observer(web_contents());
  EXPECT_CALL(observer, WebContentsDestroyed())
      .WillOnce([&] { EXPECT_FALSE(pages_.alive()); });
  DeleteContents();
  Settle();
  ASSERT_TRUE(update.IsReady());
  EXPECT_FALSE(update.Get()->success);
  EXPECT_FALSE(cdm->remote.is_connected());
  EXPECT_FALSE(player->remote.is_connected());
  task_environment()->FastForwardBy(base::Seconds(20));
  EXPECT_EQ(cdm->closed, std::vector<std::string>{session});
  EXPECT_EQ(player->errors, 1);
}

TEST_F(ProtectedMediaBrowserTest, ClosingATabCancelsThePendingSegment) {
  auto player = Load();
  content::URLLoaderInterceptor::RequestParams segment;
  content::URLLoaderInterceptor interceptor(base::BindLambdaForTesting(
      [&](content::URLLoaderInterceptor::RequestParams* params) {
        segment = std::move(*params);
        return true;
      }));
  document()->OnSegmentRequested(1, pages_.generation(), 0);
  Settle();
  ASSERT_TRUE(segment.client.is_bound());
  ASSERT_TRUE(segment.client.is_connected());

  DeleteContents();
  Settle();
  EXPECT_FALSE(segment.client.is_connected());
  EXPECT_FALSE(pages_.alive());
  EXPECT_EQ(player->errors, 1);
}

TEST_F(ProtectedMediaBrowserTest, ACrashedRendererTakesThePageAtOnce) {
  auto player = Load();
  player->remote->SetRate(1);
  Settle();
  ASSERT_TRUE(web_contents()->IsCurrentlyAudible());
  process()->SimulateCrash();
  EXPECT_FALSE(pages_.alive());
  EXPECT_FALSE(web_contents()->IsCurrentlyAudible());
  DeleteContents();
  Settle();
  EXPECT_EQ(player->errors, 1);
}

TEST_F(ProtectedMediaBrowserTest, LeavingTheDocumentTakesThePage) {
  auto player = Load();
  NavigateAndCommit(GURL("https://elsewhere.example/"));
  Settle();
  EXPECT_FALSE(pages_.alive());
}

TEST_F(ProtectedMediaBrowserTest, TheTabsMuteReachesTheCurrentAndTheNextLoad) {
  auto first = Load();
  EXPECT_EQ(pages_.Last("load").FindBool("muted"), false);
  web_contents()->SetAudioMuted(true);
  EXPECT_EQ(pages_.Last("muted").FindBool("muted"), true);
  auto second = Load();
  EXPECT_EQ(pages_.Last("load").FindBool("muted"), true);
  web_contents()->SetAudioMuted(false);
  EXPECT_EQ(pages_.Last("muted").FindBool("muted"), false);
}

TEST_F(ProtectedMediaBrowserTest, TurningItOffTakesThePageAndRefusesANewOne) {
  auto cdm = CreateCdm();
  auto player = Load();
  pages_.Uninstall();
  Settle();
  EXPECT_FALSE(pages_.alive());
  EXPECT_EQ(player->errors, 1);
  auto refused = Load();
  EXPECT_FALSE(refused->remote.is_connected());
  EXPECT_FALSE(CreateCdm());
  EXPECT_EQ(pages_.created(), 1);
}

TEST_F(ProtectedMediaBrowserTest, AClosedPlayerStopsTheSound) {
  auto player = Load();
  player->remote->SetRate(1);
  Settle();
  EXPECT_TRUE(web_contents()->IsCurrentlyAudible());
  player.reset();
  Settle();
  EXPECT_EQ(pages_.Count("stop"), 1);
  EXPECT_FALSE(web_contents()->IsCurrentlyAudible());
}

TEST_F(ProtectedMediaBrowserTest, AFailedPlayerStopsTheSound) {
  auto player = Load();
  player->remote->SetRate(1);
  Settle();
  pages_.Send(base::DictValue().Set("op", "error"));
  Settle();
  EXPECT_EQ(player->errors, 1);
  EXPECT_EQ(pages_.Count("stop"), 1);
  EXPECT_FALSE(web_contents()->IsCurrentlyAudible());
  player.reset();
  Settle();
  EXPECT_EQ(pages_.Count("stop"), 1);
}

TEST_F(ProtectedMediaBrowserTest, OneUsableKeyDoesNotAnswerForAnother) {
  auto cdm = CreateCdm();
  auto player = Load();
  task_environment()->FastForwardBy(base::Seconds(5));
  AskForKey("skd://second");
  const std::string session =
      cdm->Create(SessionData("skd://second", 2)).second;
  EXPECT_TRUE(cdm->Update(session, Bytes("ckc"))->success);
  Settle();
  EXPECT_EQ(cdm->usable, 1);
  task_environment()->FastForwardBy(base::Seconds(9));
  EXPECT_EQ(player->errors, 0);
  task_environment()->FastForwardBy(base::Seconds(2));
  EXPECT_EQ(player->errors, 1);
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "network");
  EXPECT_EQ(pages_.Count("stop"), 1);
}

TEST_F(ProtectedMediaBrowserTest, KeysMayBecomeUsableInAnyOrder) {
  pages_.silent = {"update"};
  auto cdm = CreateCdm();
  auto player = Load();
  AskForKey("skd://second");
  const std::string first = cdm->Create(SessionData("skd://key-1")).second;
  const std::string second =
      cdm->Create(SessionData("skd://second", 2)).second;
  for (const std::string& session : {second, first}) {
    task_environment()->FastForwardBy(base::Seconds(6));
    pages_.Send(base::DictValue().Set("op", "keys").Set("session", session).Set(
        "usable", true));
    Settle();
  }
  task_environment()->FastForwardBy(base::Minutes(1));
  EXPECT_EQ(cdm->usable, 2);
  EXPECT_EQ(player->errors, 0);
}

TEST_F(ProtectedMediaBrowserTest, ASessionWithoutAKeyIsAnErrorEvenIfClosed) {
  auto cdm = CreateCdm();
  auto player = Load();
  const std::string session = cdm->Create(SessionData("skd://key-1")).second;
  pages_.Send(base::DictValue().Set("op", "keys").Set("session", session).Set(
      "usable", false));
  Settle();
  EXPECT_TRUE(cdm->Close(session)->success);
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "refused");
  task_environment()->FastForwardBy(base::Seconds(14));
  EXPECT_EQ(player->errors, 0);
  task_environment()->FastForwardBy(base::Seconds(2));
  EXPECT_EQ(player->errors, 1);
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "refused");
}

TEST_F(ProtectedMediaBrowserTest, ClearingDuringSetupSuggestsReloading) {
  pages_.ready_at_once = false;
  auto player = Load();
  document()->OnPlaybackDataClearing();
  Settle();
  EXPECT_EQ(player->errors, 1);
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "retry");
}

TEST_F(ProtectedMediaBrowserTest, AnUnavailablePlayerDoesNotSuggestReloading) {
  SetProtectedMediaPageFactory(base::BindLambdaForTesting(
      [](content::BrowserContext*, ProtectedMediaPage::Client*)
          -> std::unique_ptr<ProtectedMediaPage> { return nullptr; }));
  EXPECT_FALSE(Load()->remote.is_connected());
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "unavailable");
  task_environment()->FastForwardBy(base::Seconds(16));
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "unavailable");
}

TEST_F(ProtectedMediaBrowserTest, ClearingLeavesAReasonUntilPlaybackAdvances) {
  auto player = Load();
  std::vector<std::string> changes;
  auto subscription = SpotifyPlaybackChanges().Add(base::BindLambdaForTesting(
      [&](content::WebContents* contents, std::string_view status) {
        EXPECT_EQ(contents, web_contents());
        changes.emplace_back(status);
      }));
  document()->OnPlaybackDataClearing();
  Settle();
  EXPECT_EQ(player->errors, 1);
  task_environment()->FastForwardBy(base::Seconds(6));
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "cleared");
  auto next = Load();
  EXPECT_TRUE(next->remote.is_connected());
  next->remote->SetRate(1);
  Settle();
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "cleared");
  pages_.Send(base::DictValue().Set("op", "state").Set("time", 0.25)
                  .Set("rate", 1.0).Set("enough", true));
  Settle();
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "player");
  EXPECT_EQ(changes, (std::vector<std::string>{"cleared", "player"}));
}

TEST_F(ProtectedMediaBrowserTest, EachReasonAppearsOncePerDocumentUntilPlaybackAdvances) {
  std::vector<std::string> changes;
  auto subscription = SpotifyPlaybackChanges().Add(base::BindLambdaForTesting(
      [&](content::WebContents*, std::string_view notice) {
        changes.emplace_back(notice);
      }));
  auto fail = [&] {
    auto player = Load();
    pages_.Send(base::DictValue().Set("op", "error"));
    Settle();
    EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "stopped");
  };
  fail();
  fail();
  Load("data:text/plain,invalid");
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "format");
  fail();
  EXPECT_THAT(changes, testing::ElementsAre("stopped", "format", ""));
  changes.clear();

  auto player = Load();
  pages_.Send(base::DictValue().Set("op", "state").Set("time", 0.5)
                  .Set("rate", 0.0).Set("enough", true));
  Settle();
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "stopped");
  EXPECT_TRUE(changes.empty());
  pages_.Send(base::DictValue().Set("op", "state").Set("time", 0.75)
                  .Set("rate", 1.0).Set("enough", true));
  Settle();
  fail();
  EXPECT_THAT(changes, testing::ElementsAre("player", "stopped"));
  changes.clear();
  OpenDocument();
  fail();
  EXPECT_THAT(changes, testing::ElementsAre("stopped"));
}

TEST_F(ProtectedMediaBrowserTest, ANewLoadHasDeadlinesOfItsOwn) {
  auto first = Load();
  task_environment()->FastForwardBy(base::Seconds(10));
  auto second = Load();
  task_environment()->FastForwardBy(base::Seconds(10));
  EXPECT_EQ(second->errors, 0);
  task_environment()->FastForwardBy(base::Seconds(6));
  EXPECT_EQ(second->errors, 1);
  EXPECT_EQ(first->replaced, 1);
  EXPECT_EQ(first->errors, 0);
}

TEST_F(ProtectedMediaBrowserTest, APageThatIsNeverReadyIsAnError) {
  pages_.ready_at_once = false;
  auto player = Load();
  task_environment()->FastForwardBy(base::Seconds(14));
  EXPECT_EQ(player->errors, 0);
  EXPECT_TRUE(pages_.alive());
  task_environment()->FastForwardBy(base::Seconds(2));
  EXPECT_EQ(player->errors, 1);
  EXPECT_FALSE(pages_.alive());
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "retry");

  auto again = Load();
  pages_.MakeReady();
  Settle();
  task_environment()->FastForwardBy(base::Minutes(1));
  EXPECT_TRUE(pages_.alive());
}

TEST_F(ProtectedMediaBrowserTest, PlaylistsThatAreNotHlsDataOrTooLongAreRefused) {
  for (const std::string& url :
       {std::string("https://open.spotify.com/a.m3u8"),
        std::string("data:text/html,%23EXTM3U"),
        std::string("data:application/vnd.apple.mpegurlx,%23EXTM3U"),
        std::string("data:application/vnd.apple.mpegurl,%23EXTM3U"),
        Playlist(kMegabyte + 1)}) {
    auto player = Load(url);
    EXPECT_FALSE(player->remote.is_connected());
    EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "format");
  }
  EXPECT_EQ(pages_.created(), 0);
  EXPECT_TRUE(Load(Playlist(kMegabyte))->remote.is_connected());
}

TEST_F(ProtectedMediaBrowserTest, ABadRequestDoesNotReplaceThePlayer) {
  auto player = Load();
  Load("https://open.spotify.com/a.m3u8");
  EXPECT_EQ(player->replaced, 0);
  EXPECT_EQ(player->errors, 0);
  EXPECT_EQ(pages_.Count("load"), 1);
}

TEST_F(ProtectedMediaBrowserTest, SessionDataOutsideTheRulesIsRefused) {
  auto cdm = CreateCdm();
  auto player = Load();
  const std::string request = "skd://key-1";
  auto exception = [&](const std::vector<uint8_t>& data,
                       media::EmeInitDataType type) {
    return cdm->Create(data, type).first->exception;
  };
  const auto kSkd = media::EmeInitDataType::SKD;
  EXPECT_EQ(exception(SessionData(request), media::EmeInitDataType::CENC),
            Exception::NOT_SUPPORTED_ERROR);
  EXPECT_EQ(exception(SessionData(request, 1, "com.widevine.alpha"), kSkd),
            Exception::TYPE_ERROR);
  EXPECT_EQ(exception(SessionData(request, 1, "com.apple.fps.\xff"), kSkd),
            Exception::TYPE_ERROR);
  EXPECT_EQ(exception(Bytes(request), kSkd), Exception::TYPE_ERROR);
  EXPECT_EQ(exception(Bytes("cpsk\xff\xff\xff"), kSkd),
            Exception::TYPE_ERROR);
  EXPECT_EQ(exception(Bytes("cpsk\xff\xff\xff\xff\xff\xff\xff\xff"), kSkd),
            Exception::TYPE_ERROR);
  EXPECT_EQ(exception(SessionData(request + std::string(64 * 1024, 'a')), kSkd),
            Exception::TYPE_ERROR);
  EXPECT_EQ(pages_.Count("create"), 0);

  const size_t header = SessionData("").size();
  EXPECT_TRUE(cdm->Create(SessionData(request + std::string(
                              64 * 1024 - header - request.size(), 'a')))
                  .first->success);
}

TEST_F(ProtectedMediaBrowserTest, KeyResponsesOver64KiBAreRefused) {
  auto cdm = CreateCdm();
  auto player = Load();
  const std::string session = cdm->Create(SessionData("skd://key-1")).second;
  EXPECT_FALSE(
      cdm->Update(session, std::vector<uint8_t>(64 * 1024 + 1))->success);
  EXPECT_FALSE(cdm->Update(std::string(513, 'a'), Bytes("ckc"))->success);
  EXPECT_EQ(pages_.Count("update"), 0);
  EXPECT_TRUE(cdm->Update(session, std::vector<uint8_t>(64 * 1024))->success);
}

TEST_F(ProtectedMediaBrowserTest, WhatFairPlayHlsDoesNotNeedIsNotSupported) {
  auto cdm = CreateCdm();
  base::test::TestFuture<CdmPromiseResultPtr> certificate;
  cdm->remote->SetServerCertificate(Bytes("certificate"),
                                    certificate.GetCallback());
  EXPECT_EQ(certificate.Get()->exception, Exception::NOT_SUPPORTED_ERROR);
  EXPECT_FALSE(certificate.Get()->success);
  base::test::TestFuture<CdmPromiseResultPtr, const std::string&> loaded;
  cdm->remote->LoadSession(media::CdmSessionType::kPersistentLicense, "id",
                           loaded.GetCallback());
  EXPECT_EQ(loaded.Get<0>()->exception, Exception::NOT_SUPPORTED_ERROR);
}

TEST_F(ProtectedMediaBrowserTest, ADocumentHas32Cdms) {
  std::vector<std::unique_ptr<Cdm>> cdms;
  for (int i = 0; i < 32; ++i) {
    cdms.push_back(CreateCdm());
    ASSERT_TRUE(cdms.back());
  }
  EXPECT_FALSE(CreateCdm());
  cdms.pop_back();
  Settle();
  EXPECT_TRUE(CreateCdm());
}

TEST_F(ProtectedMediaBrowserTest, ACdmHas64OpenSessions) {
  auto cdm = CreateCdm();
  auto other = CreateCdm();
  auto player = Load();
  std::string session;
  for (int i = 0; i < 64; ++i) {
    AskForKey("skd://more");
    session = cdm->Create(SessionData("skd://more", i + 2)).second;
    ASSERT_FALSE(session.empty());
  }
  AskForKey("skd://more");
  EXPECT_EQ(cdm->Create(SessionData("skd://more", 66)).first->exception,
            Exception::QUOTA_EXCEEDED_ERROR);
  EXPECT_EQ(pages_.Count("create"), 64);
  EXPECT_TRUE(other->Create(SessionData("skd://more", 66)).first->success);
  cdm->Close(session);
  EXPECT_TRUE(cdm->Create(SessionData("skd://key-1")).first->success);
}

TEST_F(ProtectedMediaBrowserTest, ADocumentWaitsFor64Requests) {
  pages_.silent = {"seek"};
  auto player = Load();
  int done = 0;
  int failed = 0;
  auto count = base::BindLambdaForTesting(
      [&](bool ok) { ok ? ++done : ++failed; });
  for (int i = 0; i < 64; ++i) {
    player->remote->Seek(base::Seconds(i), count);
  }
  Settle();
  EXPECT_EQ(failed, 0);
  player->remote->Seek(base::Seconds(1), count);
  Settle();
  EXPECT_EQ(failed, 1);
  EXPECT_EQ(pages_.Count("seek"), 64);
  EXPECT_EQ(player->errors, 0);

  task_environment()->FastForwardBy(base::Seconds(14));
  EXPECT_EQ(failed, 1);
  task_environment()->FastForwardBy(base::Seconds(2));
  EXPECT_EQ(failed, 65);
  EXPECT_EQ(done, 0);
}

TEST_F(ProtectedMediaBrowserTest, ADocumentWaitsForEightMegabytes) {
  pages_.silent = {"fetch"};
  auto player = Load();
  std::vector<bool> answers;
  auto request = [&](size_t payload) {
    document()->Request(base::DictValue().Set("op", "fetch"), payload,
                        base::UnguessableToken::Create(),
                        base::BindLambdaForTesting(
                            [&](bool done) { answers.push_back(done); }));
  };
  request(16 * kMegabyte - 1);
  request(2);
  EXPECT_EQ(answers, std::vector<bool>{false});
  EXPECT_EQ(pages_.Count("fetch"), 1);
  const int first = pages_.Last("fetch").FindInt("seq").value();
  request(1);
  EXPECT_EQ(pages_.Count("fetch"), 2);
  request(1);
  EXPECT_EQ(answers, (std::vector<bool>{false, false}));

  pages_.Send(
      base::DictValue().Set("op", "reply").Set("seq", first).Set("ok", true));
  Settle();
  EXPECT_EQ(answers, (std::vector<bool>{false, false, true}));
  request(16 * kMegabyte - 1);
  EXPECT_EQ(pages_.Count("fetch"), 3);
  EXPECT_EQ(answers.size(), 3u);
  pages_.Crash();
  Settle();
  EXPECT_EQ(answers, (std::vector<bool>{false, false, true, false, false}));
}

TEST_F(ProtectedMediaBrowserTest, ATimedOutSessionIsClosedInThePage) {
  pages_.silent = {"create"};
  auto cdm = CreateCdm();
  auto player = Load();
  auto [result, session] = cdm->Create(SessionData("skd://key-1"));
  EXPECT_FALSE(result->success);
  EXPECT_EQ(*pages_.Last("close").FindString("session"),
            *pages_.Last("create").FindString("session"));
}

TEST_F(ProtectedMediaBrowserTest, APageThatIsNotReadyQueues64Messages) {
  pages_.ready_at_once = false;
  auto player = Load();
  for (int i = 0; i < 63; ++i) {
    player->remote->SetRate(1);
  }
  Settle();
  EXPECT_TRUE(pages_.alive());
  EXPECT_EQ(pages_.Count("load"), 0);
  pages_.MakeReady();
  Settle();
  EXPECT_EQ(pages_.Count("load"), 1);
  EXPECT_EQ(pages_.Count("rate"), 63);

  pages_.Crash();
  auto again = Load();
  Settle();
  again = Load();
  for (int i = 0; i < 64; ++i) {
    again->remote->SetRate(1);
  }
  Settle();
  EXPECT_FALSE(pages_.alive());
  EXPECT_EQ(again->errors, 1);
}

TEST_F(ProtectedMediaBrowserTest, APageThatIsNotReadyQueuesTwoMegabytes) {
  pages_.ready_at_once = false;
  auto cdm = CreateCdm();
  auto player = Load(Playlist(kMegabyte));
  const std::string request = "skd://more";
  const std::string padding(64 * 1024 - SessionData(request).size(), 'a');
  auto create = [&](uint32_t number) {
    pages_.Send(base::DictValue()
                    .Set("op", "needkey")
                    .Set("generation", 1)
                    .Set("data", base::Base64Encode(request)));
    Settle();
    cdm->remote->CreateSessionAndGenerateRequest(
        media::CdmSessionType::kTemporary, media::EmeInitDataType::SKD,
        SessionData(request + padding, number), base::DoNothing());
    Settle();
  };
  for (uint32_t number = 1; number <= 16; ++number) {
    create(number);
  }
  EXPECT_TRUE(pages_.alive());
  create(17);
  EXPECT_FALSE(pages_.alive());
  EXPECT_EQ(player->errors, 1);
}

TEST_F(ProtectedMediaBrowserTest, OnlyTheLastLoadReachesAPageThatWasNotReady) {
  pages_.ready_at_once = false;
  std::unique_ptr<Player> player;
  for (int i = 0; i < 65; ++i) {
    player = Load(Playlist(kMegabyte));
    player->remote->SetRate(1);
    player->remote->Seek(base::Seconds(1), base::DoNothing());
    Settle();
  }
  auto last = Load();
  ASSERT_TRUE(pages_.alive());
  EXPECT_EQ(pages_.created(), 1);
  EXPECT_EQ(last->errors, 0);

  pages_.MakeReady();
  Settle();
  EXPECT_EQ(pages_.Count("load"), 1);
  EXPECT_EQ(pages_.Last("load").FindInt("generation"), 66);
  EXPECT_EQ(pages_.Count("rate"), 0);
  EXPECT_EQ(pages_.Count("seek"), 0);
  EXPECT_EQ(last->key_requests.size(), 1u);
}

TEST_F(ProtectedMediaBrowserTest, AnUnansweredSessionEndsWithItsOwnLoad) {
  pages_.silent = {"create"};
  auto cdm = CreateCdm();
  auto first = Load();
  int refused = 0;
  cdm->remote->CreateSessionAndGenerateRequest(
      media::CdmSessionType::kTemporary, media::EmeInitDataType::SKD,
      SessionData("skd://key-1"),
      base::BindLambdaForTesting(
          [&](CdmPromiseResultPtr result, const std::string& session) {
            EXPECT_FALSE(result->success);
            ++refused;
          }));
  Settle();
  auto second = Load();
  EXPECT_EQ(refused, 1);
  EXPECT_EQ(pages_.Count("close"), 1);
  EXPECT_EQ(*pages_.Last("close").FindString("session"),
            *pages_.Last("create").FindString("session"));
  EXPECT_EQ(pages_.Last("close").FindInt("generation"),
            pages_.Last("create").FindInt("generation"));
}

TEST_F(ProtectedMediaBrowserTest, AMessageOver256KiBTakesThePage) {
  auto player = Load();
  pages_.SendRaw(std::string(256 * 1024, ' '));
  Settle();
  EXPECT_TRUE(pages_.alive());
  pages_.SendRaw(std::string(256 * 1024 + 1, ' '));
  Settle();
  EXPECT_FALSE(pages_.alive());
  EXPECT_EQ(player->errors, 1);
}

TEST_F(ProtectedMediaBrowserTest, BrokenMessagesAreIgnored) {
  auto player = Load();
  for (const char* json : {"", "[]", "{", "{\"op\":1}", "{\"op\":\"ended\"}",
                           "{\"op\":\"ended\",\"generation\":\"1\"}"}) {
    pages_.SendRaw(json);
  }
  pages_.Send(base::DictValue().Set("op", "needkey").Set("data", "%%%"));
  pages_.Send(base::DictValue().Set("op", "reply").Set("seq", 99).Set("ok",
                                                                      true));
  pages_.Send(base::DictValue().Set("op", "closed").Set("session", "unknown"));
  Settle();
  const size_t states = player->states.size();
  const auto state = base::DictValue().Set("op", "state").Set("time", 1.0).Set(
      "rate", 1.0).Set("enough", true);
  for (const char* required : {"time", "rate", "enough"}) {
    base::DictValue without = state.Clone();
    without.Remove(required);
    pages_.Send(std::move(without));
    pages_.Send(state.Clone().Set(required, "text"));
  }
  Settle();
  EXPECT_EQ(player->states.size(), states);
  EXPECT_TRUE(pages_.alive());
  EXPECT_EQ(player->ended, 0);
  EXPECT_EQ(player->errors, 0);
  EXPECT_EQ(player->key_requests.size(), 1u);
}

TEST_F(ProtectedMediaBrowserTest, AnAnswerWithoutAResultIsIgnored) {
  pages_.silent = {"seek"};
  auto player = Load();
  std::vector<bool> answers;
  player->remote->Seek(base::Seconds(5),
                       base::BindLambdaForTesting(
                           [&](bool done) { answers.push_back(done); }));
  Settle();
  const int seq = pages_.Last("seek").FindInt("seq").value();
  pages_.Send(base::DictValue().Set("op", "reply").Set("seq", seq));
  Settle();
  EXPECT_TRUE(answers.empty());
  pages_.Send(
      base::DictValue().Set("op", "reply").Set("seq", seq).Set("ok", true));
  Settle();
  EXPECT_EQ(answers, std::vector<bool>{true});
}

class ProtectedMediaRecordedTest : public ProtectedMediaBrowserTest {
 public:
  void SetUp() override {
    ASSERT_TRUE(folder_.CreateUniqueTempDir());
    ProtectedMediaRecord::Start(File(), "engine");
    ProtectedMediaBrowserTest::SetUp();
  }
  void TearDown() override {
    ProtectedMediaRecord::Stop();
    ProtectedMediaBrowserTest::TearDown();
  }

  void Pass(base::TimeDelta time) { task_environment()->FastForwardBy(time); }

  base::FilePath File() { return folder_.GetPath().Append("record.txt"); }

  void Restart() {
    ProtectedMediaRecord::Stop();
    ASSERT_TRUE(base::DeleteFile(File()));
    ProtectedMediaRecord::Start(File(), "engine");
    pages_.silent = {};
    pages_.Install();
    NavigateAndCommit(GURL("https://elsewhere.example/"));
    static_cast<content::MockRenderProcessHost*>(process())
        ->SimulateRenderProcessExit(base::TERMINATION_STATUS_NORMAL_TERMINATION,
                                    0);
    OpenDocument();
  }

  void Tell(double time, double rate = 1) {
    pages_.Send(base::DictValue()
                    .Set("op", "state")
                    .Set("time", time)
                    .Set("rate", rate)
                    .Set("enough", true));
    now_ = time;
  }

  void PlayTo(double time) {
    while (now_ < time) {
      Tell(std::min(now_ + 0.25, time));
    }
    Settle();
  }

  std::string MakeUsable(Cdm& cdm, Player& player) {
    const std::string session =
        cdm.Create(
               SessionData(player.key_requests.back(), player.numbers.back()))
            .second;
    EXPECT_TRUE(cdm.Update(session, Bytes("ckc"))->success);
    Settle();
    return session;
  }

  void AnswerWithFailure(std::string op) {
    pages_.silent = {op};
    base::SequencedTaskRunner::GetCurrentDefault()->PostDelayedTask(
        FROM_HERE, base::BindLambdaForTesting([this, op] {
          pages_.Send(base::DictValue()
                          .Set("op", "reply")
                          .Set("seq", pages_.Last(op).FindInt("seq").value())
                          .Set("ok", false));
        }),
        base::Seconds(1));
  }

  int Stops() {
    const std::string text = Recorded();
    int found = 0;
    for (size_t at = 0; (at = text.find("stopped ", at)) != std::string::npos;
         ++at) {
      ++found;
    }
    return found;
  }

  std::string Recorded() {
    Settle();
    std::string text;
    base::ReadFileToString(File(), &text);
    re2::RE2::GlobalReplace(&text, "(?m)^\\d+ ", "");
    return text;
  }

 private:
  base::ScopedTempDir folder_;
  double now_ = 0;
};

TEST_F(ProtectedMediaRecordedTest, FollowsATrackFromItsPlaylistToItsSound) {
  base::test::TestFuture<bool> is_protected;
  host_->IsProtectedDocument(is_protected.GetCallback());
  EXPECT_TRUE(is_protected.Get());
  host_->RecordSource(mojom::ProtectedMediaSource::kBlob);
  host_->RecordSource(mojom::ProtectedMediaSource::kHlsData);
  auto cdm = CreateCdm();
  auto player = Load();
  const std::string session =
      cdm->Create(SessionData("skd://key-1 and more")).second;
  EXPECT_TRUE(cdm->Update(session, Bytes("ckc"))->success);
  player->remote->SetRate(1);
  Settle();
  PlayTo(12.5);
  host_->RecordSource(mojom::ProtectedMediaSource::kHlsData);
  Settle();
  player.reset();
  EXPECT_EQ(Recorded(),
            "started engine=engine\n"
            "document\n"
            "source blob while-playing=0\n"
            "source hls-data while-playing=0\n"
            "playlist characters=" +
                base::NumberToString(GURL(Playlist()).spec().size()) +
                " lines=5 largest-range=0\n"
                "playlist-line count=1 EXT-X-ENDLIST\n"
                "playlist-line count=1 EXT-X-KEY METHOD=SAMPLE-AES URI=skd\n"
                "playlist-line count=1 EXTINF\n"
                "playlist-line count=1 EXTM3U\n"
                "playlist-line count=1 uri https\n"
                "playlist-host count=1 media.example\n"
                "playlist accepted=1\n"
                "key-request number=1 bytes=11\n"
                "session key-request=1 bytes=20 starts-with-request=1\n"
                "key-message bytes=5\n"
                "key-response bytes=3\n"
                "key key-request=1 usable=1 code=0 system=0\n"
                "state playing=1 second=0 played=0\n"
                "state playing=1 second=10 played=10\n"
                "source hls-data while-playing=1\n"
                "ended closed\n");
}

TEST_F(ProtectedMediaRecordedTest, APageSpeaksOnlyInKnownWords) {
  const auto words = [](std::initializer_list<std::string_view> texts) {
    return base::ToVector(texts, &ProtectedMediaWordOf);
  };
  host_->RecordPage(words({"key-system", "granted", "com.apple.fps", "skd",
                           "audio/mp4", "mp4a.40.99", "avc1.4d401f",
                           "https://open.spotify.com/track", ""}));
  host_->RecordPage({255});
  host_->RecordPage({});
  host_->RecordPage(std::vector<uint8_t>(1000, 0));
  EXPECT_EQ(Recorded(),
            "started engine=engine\n"
            "key-system granted com.apple.fps skd audio/mp4 mp4a avc1 other "
            "other\n"
            "other" + std::string(base::StrCat(std::vector<std::string>(
                          23, " other"))) + "\n");
}

TEST_F(ProtectedMediaRecordedTest, APageCannotFillTheRecord) {
  const std::vector<uint8_t> click = {ProtectedMediaWordOf("click")};
  host_->RecordPage(click);
  host_->RecordPage(click);
  Settle();
  EXPECT_EQ(Recorded(), "started engine=engine\nclick\n");
  for (int i = 0; i < 1000; ++i) {
    Pass(base::Seconds(1));
    host_->RecordPage(click);
  }
  const std::string text = Recorded();
  EXPECT_EQ(std::ranges::count(text, '\n'), 301);
  EXPECT_TRUE(text.ends_with("click\npage-full\n"));
  EXPECT_EQ(Stops(), 0);
}

TEST_F(ProtectedMediaRecordedTest, TheFirstFailureEndsEveryDocument) {
  std::unique_ptr<content::WebContents> other_tab = CreateTestWebContents();
  content::NavigationSimulator::NavigateAndCommitFromBrowser(
      other_tab.get(), GURL("https://open.spotify.com/"));
  content::RenderFrameHost* other = other_tab->GetPrimaryMainFrame();
  ProtectedMediaDocument::CreateForCurrentDocument(other);
  mojo::Remote<mojom::ProtectedMediaHost> mine = std::move(host_);
  ProtectedMediaDocument::GetForCurrentDocument(other)->Bind(
      host_.BindNewPipeAndPassReceiver());
  auto other_cdm = CreateCdm();
  auto other_player = Load();
  const std::string other_session = MakeUsable(*other_cdm, *other_player);
  std::swap(mine, host_);

  auto cdm = CreateCdm();
  auto player = Load();
  const std::string session = cdm->Create(SessionData("skd://key-1")).second;
  AskForKey("skd://second");
  pages_.silent = {"create", "update"};
  std::vector<bool> answers;
  const auto answer = [&](CdmPromiseResultPtr result) {
    answers.push_back(result->success);
  };
  cdm->remote->UpdateSession(session, Bytes("ckc"),
                             base::BindLambdaForTesting(answer));
  cdm->remote->CreateSessionAndGenerateRequest(
      media::CdmSessionType::kTemporary, media::EmeInitDataType::SKD,
      SessionData("skd://second", 2),
      base::BindLambdaForTesting(
          [&](CdmPromiseResultPtr result, const std::string&) {
            answers.push_back(result->success);
          }));
  Settle();
  EXPECT_TRUE(answers.empty());
  EXPECT_FALSE(process()->ShutdownRequested());

  const int creates = pages_.Count("create");
  const int updates = pages_.Count("update");
  const size_t messages = cdm->messages.size();
  pages_.Send(base::DictValue()
                  .Set("op", "keys")
                  .Set("session", session)
                  .Set("usable", false)
                  .Set("code", 6)
                  .Set("system", -42656));
  pages_.Send(base::DictValue()
                  .Set("op", "message")
                  .Set("session", session)
                  .Set("data", base::Base64Encode("late")));
  Settle();
  EXPECT_EQ(answers, (std::vector<bool>{false, false}));
  EXPECT_EQ(cdm->messages.size(), messages);
  EXPECT_EQ(player->errors, 1);
  EXPECT_EQ(other_player->errors, 1);
  EXPECT_EQ(cdm->closed, std::vector<std::string>{session});
  EXPECT_EQ(other_cdm->closed, std::vector<std::string>{other_session});
  EXPECT_FALSE(pages_.alive());
  EXPECT_TRUE(process()->ShutdownRequested());
  EXPECT_TRUE(other->GetProcess()->ShutdownRequested());

  EXPECT_FALSE(Load()->remote.is_connected());
  EXPECT_FALSE(CreateCdm());
  for (Cdm* keys : {cdm.get(), other_cdm.get()}) {
    EXPECT_FALSE(keys->Create(SessionData("skd://second", 2)).first->success);
  }
  EXPECT_FALSE(cdm->Update(session, Bytes("ckc"))->success);
  EXPECT_FALSE(other_cdm->Update(other_session, Bytes("ckc"))->success);
  NavigateAndCommit(GURL("https://elsewhere.example/"));
  OpenDocument();
  EXPECT_FALSE(Load()->remote.is_connected());
  EXPECT_EQ(pages_.Count("create"), creates);
  EXPECT_EQ(pages_.Count("update"), updates);
  EXPECT_EQ(pages_.created(), 2);
  EXPECT_TRUE(Recorded().contains(
      "key key-request=1 usable=0 code=6 system=-42656\nstopped key-error\n"));
  EXPECT_EQ(Stops(), 1);
}

TEST_F(ProtectedMediaRecordedTest, EveryWayAKeyFailsIsAFailure) {
  using Fail =
      void (*)(ProtectedMediaRecordedTest&, Cdm&, std::unique_ptr<Player>&);
  constexpr std::pair<const char*, Fail> kWays[] = {
      {"key-late",
       [](ProtectedMediaRecordedTest& test, Cdm&, std::unique_ptr<Player>&) {
         test.Pass(base::Seconds(16));
       }},
      {"key-abandoned",
       [](ProtectedMediaRecordedTest& test, Cdm&,
          std::unique_ptr<Player>& player) { player = test.Load(); }},
      {"key-abandoned",
       [](ProtectedMediaRecordedTest&, Cdm&, std::unique_ptr<Player>& player) {
         player.reset();
       }},
      {"session",
       [](ProtectedMediaRecordedTest&, Cdm& cdm, std::unique_ptr<Player>&) {
         cdm.Create(SessionData("skd://another"));
       }},
      {"session",
       [](ProtectedMediaRecordedTest&, Cdm& cdm, std::unique_ptr<Player>&) {
         cdm.Create(Bytes("skd://key-1"));
       }},
      {"session",
       [](ProtectedMediaRecordedTest& test, Cdm& cdm,
          std::unique_ptr<Player>&) {
         test.AnswerWithFailure("create");
         cdm.Create(SessionData("skd://key-1"));
       }},
      {"update",
       [](ProtectedMediaRecordedTest& test, Cdm& cdm,
          std::unique_ptr<Player>&) {
         const std::string session =
             cdm.Create(SessionData("skd://key-1")).second;
         test.AnswerWithFailure("update");
         cdm.Update(session, Bytes("ckc"));
       }},
      {"update",
       [](ProtectedMediaRecordedTest&, Cdm& cdm, std::unique_ptr<Player>&) {
         cdm.Update("ararat-9", Bytes("ckc"));
       }},
      {"playlist",
       [](ProtectedMediaRecordedTest& test, Cdm&, std::unique_ptr<Player>&) {
         test.Load("data:application/vnd.apple.mpegurl,%23EXTM3U");
       }},
  };
  for (const auto& [why, fail] : kWays) {
    SCOPED_TRACE(why);
    Restart();
    auto cdm = CreateCdm();
    auto player = Load();
    EXPECT_EQ(Stops(), 0);
    fail(*this, *cdm, player);
    Settle();
    EXPECT_TRUE(Recorded().contains(base::StrCat({"stopped ", why, "\n"})))
        << Recorded();
    EXPECT_EQ(Stops(), 1);
    EXPECT_FALSE(pages_.alive());
    EXPECT_TRUE(process()->ShutdownRequested());
    EXPECT_FALSE(Load()->remote.is_connected());
    EXPECT_FALSE(CreateCdm());
  }
}

TEST_F(ProtectedMediaRecordedTest, ARefusedPostIsAFailureWhileAKeyIsAwaited) {
  const auto post = [&](std::string method, int http, int net) {
    blink::mojom::ResourceLoadInfo info;
    info.method = std::move(method);
    info.http_status_code = http;
    info.net_error = net;
    document()->ResourceLoadComplete(main_rfh(), content::GlobalRequestID(),
                                     GURL(), info);
    Settle();
  };
  auto cdm = CreateCdm();
  post("POST", 403, net::OK);
  auto player = Load();
  post("POST", 200, net::OK);
  post("GET", 404, net::OK);
  post("POST", 0, net::ERR_ABORTED);
  EXPECT_EQ(Stops(), 0);
  MakeUsable(*cdm, *player);
  post("POST", 403, net::OK);
  EXPECT_EQ(Stops(), 0);

  AskForKey("skd://second");
  post("POST", 403, net::OK);
  EXPECT_TRUE(Recorded().ends_with("refused net=0 http=403\nstopped refused\n"))
      << Recorded();
  EXPECT_FALSE(pages_.alive());

  Restart();
  player = Load();
  post("POST", 0, net::ERR_CONNECTION_RESET);
  EXPECT_TRUE(
      Recorded().contains("refused net=-101 http=0\nstopped refused\n"));
}

TEST_F(ProtectedMediaRecordedTest, OnlyARendererThatCrashesIsAFailure) {
  auto* renderer = static_cast<content::MockRenderProcessHost*>(process());
  auto player = Load();
  auto cdm = CreateCdm();
  MakeUsable(*cdm, *player);
  renderer->SimulateRenderProcessExit(
      base::TERMINATION_STATUS_NORMAL_TERMINATION, 0);
  EXPECT_TRUE(Recorded().ends_with("ended left\n")) << Recorded();
  EXPECT_FALSE(pages_.alive());

  Restart();
  player = Load();
  cdm = CreateCdm();
  MakeUsable(*cdm, *player);
  static_cast<content::MockRenderProcessHost*>(process())
      ->SimulateRenderProcessExit(base::TERMINATION_STATUS_PROCESS_CRASHED, 1);
  EXPECT_TRUE(Recorded().ends_with("stopped renderer-ended\n")) << Recorded();
}

TEST_F(ProtectedMediaRecordedTest, ACrashBeforeAnythingPlaysIsAFailure) {
  std::unique_ptr<content::WebContents> other_tab = CreateTestWebContents();
  content::NavigationSimulator::NavigateAndCommitFromBrowser(
      other_tab.get(), GURL("https://open.spotify.com/"));
  content::RenderFrameHost* other = other_tab->GetPrimaryMainFrame();
  ProtectedMediaDocument::CreateForCurrentDocument(other);
  static_cast<content::MockRenderProcessHost*>(process())
      ->SimulateRenderProcessExit(base::TERMINATION_STATUS_PROCESS_CRASHED, 1);
  EXPECT_TRUE(Recorded().ends_with("stopped renderer-ended\n")) << Recorded();
  EXPECT_TRUE(other->GetProcess()->ShutdownRequested());
  EXPECT_FALSE(IsProtectedMediaAvailable());

  Restart();
  static_cast<content::MockRenderProcessHost*>(process())
      ->SimulateRenderProcessExit(base::TERMINATION_STATUS_NORMAL_TERMINATION,
                                  0);
  EXPECT_EQ(Stops(), 0);
  EXPECT_TRUE(IsProtectedMediaAvailable());
}

TEST_F(ProtectedMediaRecordedTest, APlaylistOverTheLimitIsAFailure) {
  for (const std::string& url : {Playlist(kMegabyte + 1), std::string()}) {
    Restart();
    auto waiting = Load();
    EXPECT_EQ(Stops(), 0);
    EXPECT_FALSE(Load(url)->remote.is_connected());
    EXPECT_TRUE(Recorded().contains("stopped playlist\n")) << Recorded();
    EXPECT_EQ(Stops(), 1);
    EXPECT_FALSE(pages_.alive());
    EXPECT_TRUE(process()->ShutdownRequested());
    EXPECT_FALSE(Load()->remote.is_connected());
  }
}

TEST_F(ProtectedMediaRecordedTest, OnlyWhatWasPlayedCountsAsPlayed) {
  auto cdm = CreateCdm();
  auto player = Load();
  MakeUsable(*cdm, *player);
  player->remote->SetRate(1);
  Settle();
  PlayTo(12);
  Tell(12, 0);
  Tell(100, 0);
  Tell(100);
  PlayTo(107);
  Tell(3);
  PlayTo(14.5);
  player = Load();
  MakeUsable(*cdm, *player);
  player->remote->SetRate(1);
  Settle();
  const std::string text = Recorded();
  std::vector<std::string> states;
  std::string_view rest = text;
  std::string line;
  while (re2::RE2::FindAndConsume(&rest, "(?m)^(state .*|ended .*)$", &line)) {
    states.push_back(line);
  }
  EXPECT_EQ(states, (std::vector<std::string>{
                        "state playing=1 second=0 played=0",
                        "state playing=1 second=10 played=10",
                        "state playing=0 second=12 played=12",
                        "state playing=1 second=100 played=12",
                        "state playing=1 second=4 played=20",
                        "state playing=1 second=14 played=30",
                        "ended replaced",
                        "state playing=1 second=0 played=0"}));
  player.reset();
  Settle();
}

TEST_F(ProtectedMediaRecordedTest, AnotherTrackIsNotAFailure) {
  auto cdm = CreateCdm();
  auto player = Load();
  MakeUsable(*cdm, *player);
  player = Load();
  EXPECT_TRUE(player->remote.is_connected());
  EXPECT_TRUE(Recorded().contains("ended replaced\n"));
  EXPECT_EQ(Stops(), 0);
}

TEST_F(ProtectedMediaRecordedTest, AsksForThreeKeysAtMost) {
  auto cdm = CreateCdm();
  std::unique_ptr<Player> player;
  for (uint32_t track = 1; track <= 3; ++track) {
    player = Load();
    MakeUsable(*cdm, *player);
  }
  player = Load();
  EXPECT_FALSE(
      cdm->Create(SessionData(player->key_requests[0], 4)).first->success);
  EXPECT_EQ(pages_.Count("create"), 3);
  EXPECT_TRUE(Recorded().contains("stopped session-limit\n"));
  EXPECT_FALSE(Load()->remote.is_connected());
}

TEST_F(ProtectedMediaBrowserTest, APageComesBackThreeTimesAMinute) {
  auto player = Load();
  auto crash_and_load = [&] {
    pages_.Crash();
    Settle();
    player = Load();
    return player->remote.is_connected();
  };
  EXPECT_TRUE(crash_and_load());
  EXPECT_TRUE(crash_and_load());
  task_environment()->FastForwardBy(base::Seconds(61));
  EXPECT_TRUE(crash_and_load());
  EXPECT_TRUE(crash_and_load());
  EXPECT_TRUE(crash_and_load());
  EXPECT_FALSE(crash_and_load());
  EXPECT_EQ(SpotifyPlaybackStatus(web_contents()), "retry");
  EXPECT_EQ(pages_.created(), 6);
  task_environment()->FastForwardBy(base::Minutes(2));
  EXPECT_FALSE(Load()->remote.is_connected());

  player.reset();
  NavigateAndCommit(GURL("https://elsewhere.example/"));
  OpenDocument();
  EXPECT_TRUE(Load()->remote.is_connected());
}

TEST(ProtectedMediaSitesTest, OnlyTheSecureSpotifyPlayer) {
  for (const char* url :
       {"https://open.spotify.com/", "https://open.spotify.com:443/track/1"}) {
    EXPECT_TRUE(IsProtectedMediaUrl(GURL(url))) << url;
  }
  for (const char* url :
       {"http://open.spotify.com/", "https://open.spotify.com:8443/",
        "https://accounts.spotify.com/", "https://spotify.com/",
        "https://open.spotify.com.example/", "https://open.spotify.com./",
        "https://a.open.spotify.com/", "about:blank", "data:text/html,",
        "blob:https://open.spotify.com/1"}) {
    EXPECT_FALSE(IsProtectedMediaUrl(GURL(url))) << url;
  }
}

}  // namespace
}  // namespace ararat
