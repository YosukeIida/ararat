// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player_factory_impl.{h,cc}
// and webkit_player_page.mm.
// Changes: see the header.

#include "ararat/core/ararat_protected_media_host.h"

#include <algorithm>
#include <utility>

#include "ararat/core/ararat_protected_media_cdm.h"
#include "ararat/core/ararat_protected_media_player.h"
#include "ararat/core/ararat_protected_media_playlist.h"
#include "ararat/core/ararat_protected_media_record.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "base/base64.h"
#include "base/containers/extend.h"
#include "base/containers/fixed_flat_map.h"
#include "base/containers/to_vector.h"
#include "base/functional/bind.h"
#include "base/json/json_reader.h"
#include "base/json/json_writer.h"
#include "base/no_destructor.h"
#include "base/numerics/byte_conversions.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "base/strings/string_util.h"
#include "content/public/browser/back_forward_cache.h"
#include "content/public/browser/browser_context.h"
#include "content/public/browser/devtools_agent_host.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/render_process_host.h"
#include "content/public/browser/web_contents.h"
#include "content/public/common/result_codes.h"
#include "media/base/limits.h"
#include "net/base/net_errors.h"
#include "net/http/http_request_headers.h"
#include "third_party/blink/public/mojom/loader/resource_load_info.mojom.h"
#include "url/gurl.h"

namespace ararat {
namespace {

constexpr size_t kMaxCdms = 32;
constexpr size_t kMaxKeyRequests = 64;
constexpr size_t kMaxRequests = 64;
constexpr size_t kMaxRequestPayload = 16 * 1024 * 1024;
constexpr size_t kMaxQueue = 64;
constexpr size_t kMaxQueuePayload = 2 * 1024 * 1024;
constexpr size_t kMaxPageMessage = 256 * 1024;
constexpr size_t kMaxPageRestarts = 3;
constexpr base::TimeDelta kPageRestartWindow = base::Minutes(1);
constexpr base::TimeDelta kRequestTimeout = base::Seconds(15);
constexpr int kMaxPageLines = 300;
constexpr size_t kMaxPageWords = 24;
constexpr base::TimeDelta kPageLineInterval = base::Seconds(1);

constexpr auto kSourceNames =
    base::MakeFixedFlatMap<mojom::ProtectedMediaSource, std::string_view>(
        {{mojom::ProtectedMediaSource::kHlsData, "source hls-data"},
         {mojom::ProtectedMediaSource::kOtherData, "source other-data"},
         {mojom::ProtectedMediaSource::kBlob, "source blob"},
         {mojom::ProtectedMediaSource::kHttp, "source http"},
         {mojom::ProtectedMediaSource::kOther, "source other"}});

ProtectedMediaPageFactory& PageFactory() {
  static base::NoDestructor<ProtectedMediaPageFactory> factory;
  return *factory;
}

base::RepeatingClosureList& AvailabilityCallbacks() {
  static base::NoDestructor<base::RepeatingClosureList> callbacks;
  return *callbacks;
}

}  // namespace

void SetProtectedMediaPageFactory(ProtectedMediaPageFactory factory) {
  PageFactory() = std::move(factory);
  AvailabilityCallbacks().Notify();
}

bool IsProtectedMediaAvailable() {
  return base::FeatureList::IsEnabled(kProtectedMedia) && PageFactory();
}

DOCUMENT_USER_DATA_KEY_IMPL(ProtectedMediaDocument);

std::string_view SpotifyPlaybackStatus(content::WebContents* contents) {
  if (!IsProtectedMediaAvailable()) return {};
  auto* frame = contents->GetPrimaryMainFrame();
  if (auto* doc = ProtectedMediaDocument::GetForCurrentDocument(frame))
    return doc->playback_status();
  if (contents->GetBrowserContext()->IsOffTheRecord() &&
      IsProtectedMediaUrl(frame->GetLastCommittedURL()) &&
      IsProtectedMediaOrigin(frame->GetLastCommittedOrigin()))
    return "private";
  return {};
}

base::RepeatingCallbackList<void(content::WebContents*, std::string_view)>&
SpotifyPlaybackChanges() {
  static base::NoDestructor<base::RepeatingCallbackList<
      void(content::WebContents*, std::string_view)>> changes;
  return *changes;
}

void ProtectedMediaDocument::SetPlaybackStatus(std::string_view status) {
  if (!IsUsable()) return;
  load_failed_ = status != "player";
  if (playback_status_ == status) return;
  playback_status_ = status;
  if (!load_failed_) notified_.clear();
  const bool repeat = load_failed_ && !notified_.insert(playback_status_).second;
  SpotifyPlaybackChanges().Notify(web_contents(), repeat ? "" : status);
}

ProtectedMediaDocument::ProtectedMediaDocument(content::RenderFrameHost* rfh)
    : content::DocumentUserData<ProtectedMediaDocument>(rfh),
      content::WebContentsObserver(
          content::WebContents::FromRenderFrameHost(rfh)),
      availability_(AvailabilityCallbacks().Add(base::BindRepeating(
          [](ProtectedMediaDocument* document) {
            if (IsProtectedMediaAvailable()) {
              return;
            }
            document->DestroyPage("off");
            if (auto* record = ProtectedMediaRecord::Get();
                record && record->failed()) {
              document->render_frame_host().GetProcess()->Shutdown(
                  content::RESULT_CODE_KILLED);
            }
          },
          base::Unretained(this)))) {}

ProtectedMediaDocument::~ProtectedMediaDocument() {
  availability_ = {};
  DestroyPage("left");
}

void ProtectedMediaDocument::Bind(
    mojo::PendingReceiver<mojom::ProtectedMediaHost> receiver) {
  receivers_.Add(this, std::move(receiver));
}

void ProtectedMediaDocument::BindFrame(
    mojo::PendingReceiver<mojom::ProtectedMediaFrameRecorder> receiver) {
  frame_receivers_.Add(this, std::move(receiver));
}

void ProtectedMediaDocument::Post(base::DictValue message, size_t payload) {
  if (!page_) {
    return;
  }
  message.Set("generation", generation_);
  std::string json = base::WriteJson(message).value_or(std::string());
  if (page_ready_) {
    page_->Post(json);
    return;
  }
  queue_payload_ += payload;
  queue_.push_back(std::move(json));
  if (queue_.size() > kMaxQueue || queue_payload_ > kMaxQueuePayload) {
    DestroyPage("page-queue");
  }
}

bool ProtectedMediaDocument::HasRoomFor(size_t payload) const {
  return page_ && requests_.size() < kMaxRequests &&
         payload <= kMaxRequestPayload - request_payload_;
}

void ProtectedMediaDocument::Request(base::DictValue message,
                                     size_t payload,
                                     const base::UnguessableToken& owner,
                                     ReplyCallback callback) {
  if (!HasRoomFor(payload)) {
    std::move(callback).Run(false);
    return;
  }
  message.Set("seq", Reserve(payload, owner, std::move(callback)));
  Post(std::move(message), payload);
}

int ProtectedMediaDocument::Reserve(size_t payload,
                                    const base::UnguessableToken& owner,
                                    ReplyCallback callback) {
  const int sequence = ++next_request_;
  auto timer = std::make_unique<base::OneShotTimer>();
  timer->Start(FROM_HERE, kRequestTimeout,
               base::BindOnce(&ProtectedMediaDocument::FinishRequest,
                              base::Unretained(this), sequence, false));
  request_payload_ += payload;
  requests_.emplace(sequence, PendingRequest(owner, payload, std::move(callback),
                                             std::move(timer)));
  return sequence;
}

void ProtectedMediaDocument::FinishRequest(int sequence, bool done) {
  auto it = requests_.find(sequence);
  if (it == requests_.end()) {
    return;
  }
  request_payload_ -= it->second.payload;
  ReplyCallback callback = std::move(it->second.callback);
  requests_.erase(it);
  std::move(callback).Run(done);
}

void ProtectedMediaDocument::FailRequests(const base::UnguessableToken* owner) {
  std::vector<int> failing;
  for (const auto& [sequence, request] : requests_) {
    if (!owner || request.owner == *owner) {
      failing.push_back(sequence);
    }
  }
  for (int sequence : failing) {
    FinishRequest(sequence, false);
  }
}

bool ProtectedMediaDocument::TakeKeyRequest(
    uint32_t number,
    base::span<const uint8_t> session_data) {
  auto it = key_requests_.find(number);
  if (it == key_requests_.end() || it->second.size() > session_data.size() ||
      !std::ranges::equal(it->second, session_data.first(it->second.size()))) {
    return false;
  }
  key_requests_.erase(it);
  return true;
}

std::string ProtectedMediaDocument::NextSessionId() {
  return "ararat-" + base::NumberToString(++next_session_);
}

void ProtectedMediaDocument::AnswerSegment(int task,
                                           std::optional<std::string> bytes) {
  if (page_) {
    page_->AnswerSegment(task, std::move(bytes));
  }
}

void ProtectedMediaDocument::PlayerGone(const base::UnguessableToken& id) {
  player_->End("closed");
  FailRequests(&id);
  player_.reset();
}

void ProtectedMediaDocument::RemoveCdm(const base::UnguessableToken& id) {
  FailRequests(&id);
  cdms_.erase(id);
  Post(base::DictValue().Set("op", "drop").Set("cdm", id.ToString()));
}

void ProtectedMediaDocument::IsProtectedDocument(
    IsProtectedDocumentCallback callback) {
  const bool usable = IsUsable();
  if (auto* record = ProtectedMediaRecord::Get(); record && usable) {
    record->Add("document");
    Record();
  }
  std::move(callback).Run(usable);
}

ProtectedMediaRecord* ProtectedMediaDocument::Record() {
  auto* record = ProtectedMediaRecord::Get();
  if (record && !devtools_ &&
      content::DevToolsAgentHost::IsDebuggerAttached(web_contents())) {
    devtools_ = true;
    record->Add("devtools");
  }
  return record;
}

void ProtectedMediaDocument::AddPageLine(const std::string& line) {
  auto* record = Record();
  if (!record || page_lines_ == kMaxPageLines) {
    return;
  }
  const base::TimeTicks now = base::TimeTicks::Now();
  auto [last, added] = last_page_lines_.try_emplace(line, now);
  if (!added && now - last->second < kPageLineInterval) {
    return;
  }
  last->second = now;
  record->Add(++page_lines_ == kMaxPageLines ? "page-full" : line);
}

void ProtectedMediaDocument::RecordPage(const std::vector<uint8_t>& words) {
  const auto known = GetProtectedMediaWords();
  std::vector<std::string_view> line;
  for (uint8_t word : words) {
    if (word < known.size() && line.size() < kMaxPageWords) {
      line.push_back(known[word]);
    }
  }
  if (!line.empty()) {
    AddPageLine(base::JoinString(line, " "));
  }
}

void ProtectedMediaDocument::RecordSource(mojom::ProtectedMediaSource source) {
  if (auto* record = Record()) {
    record->Add(kSourceNames.at(source),
                {{"while-playing", player_ && player_->playing()}});
  }
}

void ProtectedMediaDocument::RecordFrameSource(
    mojom::ProtectedMediaSource source) {
  AddPageLine(base::StrCat({"frame-", kSourceNames.at(source)}));
}

void ProtectedMediaDocument::CreatePlayer(
    mojo::PendingReceiver<mojom::ProtectedMediaPlayer> player,
    mojo::PendingRemote<mojom::ProtectedMediaPlayerClient> client,
    const GURL& playlist) {
  if (!IsUsable()) {
    return;
  }
  auto* record = ProtectedMediaRecord::Get();
  if (!IsHlsDataUrl(playlist) ||
      playlist.spec().size() > kMaxProtectedMediaPlaylistUrl) {
    SetPlaybackStatus("format");
    if (record) {
      record->Fail("playlist");
    }
    return;
  }
  std::optional<ProtectedMediaPlaylist> rebuilt =
      RebuildProtectedMediaPlaylist(playlist, generation_ + 1);
  if (record) {
    record->AddPlaylist(playlist);
    record->Add("playlist", {{"accepted", rebuilt.has_value()}});
  }
  if (!rebuilt) {
    SetPlaybackStatus("format");
    if (record) {
      record->Fail("playlist");
    }
    return;
  }
  if (player_) {
    player_->End("replaced");
  }
  EndGeneration();
  player_.reset();
  if (!IsUsable() || !EnsurePage()) {
    SetPlaybackStatus(page_refused_ ? "retry" : "unavailable");
    return;
  }
  load_failed_ = false;
  player_ = std::make_unique<ProtectedMediaPlayer>(
      *this, web_contents(), std::move(player), std::move(client),
      std::move(rebuilt->segments));
  Post(base::DictValue()
           .Set("op", "load")
           .Set("url", base::StrCat({"data:application/vnd.apple.mpegurl;base64,",
                                     base::Base64Encode(rebuilt->text)}))
           .Set("muted", web_contents()->IsAudioMuted()),
       rebuilt->text.size());
}

void ProtectedMediaDocument::CreateCdm(CreateCdmCallback callback) {
  if (!IsUsable() || cdms_.size() >= kMaxCdms) {
    std::move(callback).Run({}, nullptr);
    return;
  }
  DisableBackForwardCache();
  const auto id = base::UnguessableToken::Create();
  mojo::PendingRemote<media::mojom::ContentDecryptionModule> remote;
  cdms_.emplace(id, std::make_unique<ProtectedMediaCdm>(
                        *this, id, remote.InitWithNewPipeAndPassReceiver()));
  auto context = media::mojom::CdmContext::New();
  context->cdm_id = id;
  std::move(callback).Run(std::move(remote), std::move(context));
}

bool ProtectedMediaDocument::IsUsable() {
  return IsProtectedMediaAvailable() &&
         render_frame_host().IsInPrimaryMainFrame();
}

bool ProtectedMediaDocument::EnsurePage() {
  if (page_) {
    return true;
  }
  if (page_refused_) {
    return false;
  }
  if (page_started_) {
    const base::TimeTicks now = base::TimeTicks::Now();
    while (!page_restarts_.empty() &&
           now - page_restarts_.front() >= kPageRestartWindow) {
      page_restarts_.pop_front();
    }
    if (page_restarts_.size() >= kMaxPageRestarts) {
      page_refused_ = true;
      return false;
    }
    page_restarts_.push_back(now);
  }
  page_started_ = true;
  DisableBackForwardCache();
  page_ = PageFactory().Run(web_contents()->GetBrowserContext(), this);
  if (!page_) return false;
  page_timer_.Start(FROM_HERE, kRequestTimeout,
                    base::BindOnce(&ProtectedMediaDocument::DestroyPage,
                                   base::Unretained(this), "page-late"));
  return true;
}

void ProtectedMediaDocument::DestroyPage(std::string_view why) {
  if (why == "page-late" || why == "page-message" || why == "page-queue")
    SetPlaybackStatus("retry");
  page_timer_.Stop();
  page_ready_ = false;
  page_.reset();
  if (player_) {
    player_->End(why);
  }
  EndGeneration();
}

void ProtectedMediaDocument::EndGeneration() {
  queue_.clear();
  FailRequests(nullptr);
  for (auto& [id, cdm] : cdms_) {
    cdm->CloseSessions();
  }
  queue_.clear();
  queue_payload_ = 0;
  key_requests_.clear();
  ++generation_;
}

void ProtectedMediaDocument::OnPageReady() {
  page_timer_.Stop();
  page_ready_ = true;
  queue_payload_ = 0;
  for (const std::string& json : std::exchange(queue_, {})) {
    page_->Post(json);
  }
}

void ProtectedMediaDocument::OnPageMessage(std::string_view json) {
  if (json.size() > kMaxPageMessage) {
    DestroyPage("page-message");
    return;
  }
  const std::optional<base::DictValue> message =
      base::JSONReader::ReadDict(json, base::JSON_PARSE_RFC);
  const std::string* op = message ? message->FindString("op") : nullptr;
  if (!op || message->FindInt("generation") != generation_) {
    return;
  }
  if (*op == "reply") {
    const std::optional<int> sequence = message->FindInt("seq");
    const std::optional<bool> ok = message->FindBool("ok");
    if (sequence && ok) {
      FinishRequest(*sequence, *ok);
    }
  } else if (*op == "needkey") {
    const std::string* data = message->FindString("data");
    std::optional<std::vector<uint8_t>> bytes =
        data ? base::Base64Decode(*data) : std::nullopt;
    if (player_ && bytes && !bytes->empty() &&
        bytes->size() <= media::limits::kMaxInitDataLength &&
        key_requests_.size() < kMaxKeyRequests) {
      const uint32_t number = ++last_key_request_;
      std::vector<uint8_t> numbered =
          base::ToVector(base::U32ToBigEndian(number));
      base::Extend(numbered, *bytes);
      if (auto* record = ProtectedMediaRecord::Get()) {
        record->Add("key-request",
                    {{"number", number}, {"bytes", bytes->size()}});
      }
      key_requests_.emplace(number, std::move(*bytes));
      player_->OnKeyRequest(number, numbered);
    }
  } else if (const std::string* session = message->FindString("session")) {
    for (auto& [id, cdm] : cdms_) {
      if (cdm->HasSession(*session)) {
        const uint32_t key_request = cdm->KeyRequestOf(*session);
        cdm->OnPageMessage(*op, *session, *message);
        if (*op == "keys") {
          OnKeys(key_request, *message);
        }
        break;
      }
    }
  } else if (player_) {
    player_->OnPageMessage(*op, *message);
  }
}

void ProtectedMediaDocument::OnKeys(uint32_t key_request,
                                    const base::DictValue& message) {
  auto* record = ProtectedMediaRecord::Get();
  const std::optional<bool> usable = message.FindBool("usable");
  if (!usable || !player_) {
    return;
  }
  if (record) {
    record->Add("key", {{"key-request", key_request},
                        {"usable", *usable},
                        {"code", message.FindInt("code").value_or(0)},
                        {"system", message.FindInt("system").value_or(0)}});
  }
  if (*usable) {
    player_->OnKeyUsable(key_request);
  } else {
    SetPlaybackStatus("refused");
    if (record) player_->End("key-error");
  }
}

void ProtectedMediaDocument::OnPageGone() {
  SetPlaybackStatus("unavailable");
  DestroyPage("webkit-ended");
}

void ProtectedMediaDocument::OnPlaybackDataClearing() {
  SetPlaybackStatus(page_ready_ ? "cleared" : "retry");
  DestroyPage("webkit-ended");
}

void ProtectedMediaDocument::OnPageTerminated() {
  SetPlaybackStatus(page_ready_ ? "stopped" : "retry");
  DestroyPage("webkit-ended");
}

void ProtectedMediaDocument::OnSegmentRequested(int task,
                                                int generation,
                                                size_t segment) {
  if (player_ && generation == generation_) {
    player_->LoadSegment(task, segment);
  } else {
    AnswerSegment(task, std::nullopt);
  }
}

void ProtectedMediaDocument::OnSegmentCancelled(int task) {
  if (player_) {
    player_->CancelSegment(task);
  }
}

void ProtectedMediaDocument::PrimaryMainFrameRenderProcessGone(
    base::TerminationStatus status) {
  const bool failed =
      IsUsable() && status != base::TERMINATION_STATUS_NORMAL_TERMINATION;
  DestroyPage(failed ? "renderer-ended" : "left");
  if (auto* record = ProtectedMediaRecord::Get(); record && failed) {
    record->Fail("renderer-ended");
  }
}

void ProtectedMediaDocument::WebContentsDestroyed() {
  DeleteForCurrentDocument(&render_frame_host());
}

void ProtectedMediaDocument::ResourceLoadComplete(
    content::RenderFrameHost* frame,
    const content::GlobalRequestID& id,
    const GURL& original_url,
    const blink::mojom::ResourceLoadInfo& info) {
  auto* record = ProtectedMediaRecord::Get();
  if (record && player_ && player_->waits_for_key() &&
      info.method == net::HttpRequestHeaders::kPostMethod &&
      (info.http_status_code >= 400 ||
       (info.net_error != net::OK && info.net_error != net::ERR_ABORTED))) {
    record->Add("refused",
                {{"net", info.net_error}, {"http", info.http_status_code}});
    player_->End("refused");
  }
}

void ProtectedMediaDocument::DidUpdateAudioMutingState(bool muted) {
  Post(base::DictValue().Set("op", "muted").Set("muted", muted));
}

void ProtectedMediaDocument::DisableBackForwardCache() {
  content::BackForwardCache::DisableForRenderFrameHost(
      &render_frame_host(),
      content::BackForwardCache::DisabledReason(
          content::BackForwardCache::DisabledSource::kEmbedder, 0,
          "Ararat protected media", "", "protected-media"));
}

void PopulateProtectedMediaBinders(
    mojo::BinderMapWithContext<content::RenderFrameHost*>* map) {
  map->Add<mojom::ProtectedMediaHost>(
      [](content::RenderFrameHost* rfh,
         mojo::PendingReceiver<mojom::ProtectedMediaHost> receiver) {
        if (auto* document =
                ProtectedMediaDocument::GetForCurrentDocument(rfh)) {
          document->Bind(std::move(receiver));
        }
      });
  map->Add<mojom::ProtectedMediaFrameRecorder>(
      [](content::RenderFrameHost* rfh,
         mojo::PendingReceiver<mojom::ProtectedMediaFrameRecorder> receiver) {
        auto* document =
            ProtectedMediaDocument::GetForCurrentDocument(rfh->GetMainFrame());
        if (document && ProtectedMediaRecord::Get()) {
          document->BindFrame(std::move(receiver));
        }
      });
}

}  // namespace ararat
