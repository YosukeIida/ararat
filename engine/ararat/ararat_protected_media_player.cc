// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player_impl.{h,cc}.
// Changes: see the header.

#include "ararat/core/ararat_protected_media_player.h"

#include <algorithm>
#include <cmath>
#include <optional>
#include <utility>

#include "ararat/core/ararat_protected_media_host.h"
#include "ararat/core/ararat_protected_media_record.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "base/feature_list.h"
#include "base/functional/bind.h"
#include "base/numerics/safe_conversions.h"
#include "content/public/browser/media_session.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/web_contents.h"
#include "net/base/load_flags.h"
#include "net/base/net_errors.h"
#include "net/http/http_request_headers.h"
#include "net/http/http_response_headers.h"
#include "net/http/http_status_code.h"
#include "net/traffic_annotation/network_traffic_annotation.h"
#include "services/network/public/cpp/features.h"
#include "services/network/public/cpp/resource_request.h"
#include "services/network/public/cpp/simple_url_loader.h"
#include "services/network/public/mojom/fetch_api.mojom.h"
#include "services/network/public/mojom/url_response_head.mojom.h"
#include "third_party/blink/public/mojom/loader/resource_load_info.mojom.h"

namespace ararat {
namespace {

constexpr double kMaxRate = 16;
constexpr double kMaxStep = 2;
constexpr base::TimeDelta kKeyTimeout = base::Seconds(15);
constexpr base::TimeDelta kSegmentTimeout = base::Seconds(9);

constexpr net::NetworkTrafficAnnotationTag kTraffic =
    net::DefineNetworkTrafficAnnotation("ararat_protected_media_segment", R"(
      semantics {
        sender: "Ararat protected media"
        description:
          "Fetches the audio segments that a protected page's HLS playlist "
          "lists, for the macOS player that plays them."
        trigger: "A listed page plays protected audio."
        data: "The segment's URL and byte range. No cookies or credentials."
        destination: WEBSITE
      }
      policy {
        cookies_allowed: NO
        setting: "Play Spotify with the macOS player in Settings > Websites."
        policy_exception_justification: "Off by default."
      })");

bool IsWhole(const ProtectedMediaSegment& segment,
             const network::mojom::URLResponseHead* head,
             size_t size) {
  if (!head || !head->headers || size == 0) {
    return false;
  }
  if (!segment.range) {
    return head->headers->response_code() == net::HTTP_OK;
  }
  int64_t first = 0;
  int64_t last = 0;
  int64_t length = 0;
  return head->headers->response_code() == net::HTTP_PARTIAL_CONTENT &&
         head->headers->GetContentRangeFor206(&first, &last, &length) &&
         first == segment.range->first_byte_position() &&
         last == segment.range->last_byte_position() &&
         size == static_cast<size_t>(last - first + 1);
}

}  // namespace

ProtectedMediaPlayer::ProtectedMediaPlayer(
    ProtectedMediaDocument& document,
    content::WebContents* contents,
    mojo::PendingReceiver<mojom::ProtectedMediaPlayer> receiver,
    mojo::PendingRemote<mojom::ProtectedMediaPlayerClient> client,
    std::vector<ProtectedMediaSegment> segments)
    : document_(document),
      contents_(contents),
      receiver_(this, std::move(receiver)),
      client_(std::move(client)),
      segments_(std::move(segments)) {
  receiver_.set_disconnect_handler(
      base::BindOnce(&ProtectedMediaDocument::PlayerGone,
                     base::Unretained(&document), id_));
}

ProtectedMediaPlayer::~ProtectedMediaPlayer() = default;

void ProtectedMediaPlayer::End(std::string_view why) {
  if (!client_) {
    return;
  }
  const bool waited_for_key = waits_for_key();
  if (!document_->load_failed()) {
    if (why == "key-late" || why == "segment")
      document_->SetPlaybackStatus("network");
    if (why == "webkit-error") document_->SetPlaybackStatus("stopped");
  }
  if (why == "replaced") {
    receiver_.reset();
    client_->OnReplaced();
  } else {
    client_->OnError();
  }
  client_.reset();
  page_rate_ = 0;
  key_timers_.clear();
  audible_.RunAndReset();
  document_->Post(base::DictValue().Set("op", "stop"));
  if (auto* record = ProtectedMediaRecord::Get()) {
    record->AddEnd(why, waited_for_key);
  }
}

void ProtectedMediaPlayer::OnKeyRequest(uint32_t number,
                                        const std::vector<uint8_t>& init_data) {
  if (client_) {
    client_->OnKeyRequest(init_data);
    key_timers_[number].Start(FROM_HERE, kKeyTimeout,
                              base::BindOnce(&ProtectedMediaPlayer::End,
                                             base::Unretained(this),
                                             "key-late"));
  }
}

void ProtectedMediaPlayer::OnKeyUsable(uint32_t number) {
  key_timers_.erase(number);
}

void ProtectedMediaPlayer::LoadSegment(int task, size_t index) {
  const size_t size =
      index >= segments_.size() ? 0
      : segments_[index].range
          ? segments_[index].range->last_byte_position() -
                segments_[index].range->first_byte_position() + 1
          : kMaxProtectedMediaSegment;
  const bool checked = !GetProtectedMediaSources().public_addresses_only ||
                       base::FeatureList::IsEnabled(
                           network::features::kLocalNetworkAccessChecks);
  if (!client_ || size == 0 || !checked || !document_->HasRoomFor(size)) {
    document_->AnswerSegment(task, std::nullopt);
    End("segment");
    return;
  }
  const int request = document_->Reserve(
      size, id_,
      base::BindOnce(&ProtectedMediaPlayer::FinishSegment,
                     base::Unretained(this), task));
  StartFetch(task, fetches_[task] = Fetch(index, request));
}

void ProtectedMediaPlayer::StartFetch(int task, Fetch& fetch) {
  content::RenderFrameHost& frame = document_->render_frame_host();
  if (!network_ || !network_.is_connected()) {
    network_.reset();
    frame.CreateNetworkServiceDefaultFactory(
        network_.BindNewPipeAndPassReceiver());
  }
  const ProtectedMediaSegment& segment = segments_[fetch.segment];
  const bool public_only = GetProtectedMediaSources().public_addresses_only;
  auto request = std::make_unique<network::ResourceRequest>();
  request->url = segment.url;
  request->request_initiator = frame.GetLastCommittedOrigin();
  request->mode = network::mojom::RequestMode::kCors;
  request->credentials_mode =
      network::mojom::CredentialsMode::kOmitBug_775438_Workaround;
  request->redirect_mode = network::mojom::RedirectMode::kError;
  request->load_flags = net::LOAD_DISABLE_CACHE;
  request->destination = network::mojom::RequestDestination::kAudio;
  request->resource_type =
      static_cast<int>(blink::mojom::ResourceType::kMedia);
  request->headers.SetHeader(net::HttpRequestHeaders::kUserAgent,
                             kSafariUserAgent);
  if (segment.range) {
    request->headers.SetHeader(net::HttpRequestHeaders::kRange,
                               segment.range->GetHeaderValue());
  }
  if (public_only) {
    request->required_ip_address_space =
        network::mojom::IPAddressSpace::kPublic;
  }
  fetch.loader = network::SimpleURLLoader::Create(std::move(request), kTraffic);
  if (public_only) {
    fetch.loader->SetURLLoaderFactoryOptions(
        network::mojom::kURLLoadOptionBlockLocalRequest);
  }
  fetch.loader->SetOnRedirectCallback(base::BindRepeating(
      [](ProtectedMediaDocument* document, int request, const GURL&,
         const net::RedirectInfo&, const network::mojom::URLResponseHead&,
         std::vector<std::string>*) {
        document->FinishRequest(request, false);
      },
      base::Unretained(&*document_), fetch.request));
  fetch.loader->SetTimeoutDuration(kSegmentTimeout);
  fetch.loader->DownloadToString(
      network_.get(),
      base::BindOnce(&ProtectedMediaPlayer::OnFetched, base::Unretained(this),
                     task),
      kMaxProtectedMediaSegment);
}

void ProtectedMediaPlayer::OnFetched(int task,
                                     std::optional<std::string> bytes) {
  Fetch& fetch = fetches_.at(task);
  const network::mojom::URLResponseHead* head = fetch.loader->ResponseInfo();
  const bool whole = bytes && IsWhole(segments_[fetch.segment], head,
                                      bytes->size());
  if (auto* record = ProtectedMediaRecord::Get()) {
    record->Add(
        "segment",
        {{"whole", whole},
         {"net", fetch.loader->NetError()},
         {"http",
          head && head->headers ? head->headers->response_code() : 0},
         {"bytes", bytes ? bytes->size() : 0}});
  }
  if (whole) {
    fetch.bytes = std::move(bytes);
  } else if (const auto& status = fetch.loader->CompletionStatus();
             client_ && status && status->cors_error_status &&
             status->cors_error_status->cors_error ==
                 network::mojom::CorsError::kInvalidLocalNetworkAccess &&
             status->cors_error_status->inconsistent_address_space ==
                 network::mojom::IPAddressSpace::kPublic &&
             status->cors_error_status->resource_address_space ==
                 network::mojom::IPAddressSpace::kUnknown) {
    document_->SetPlaybackStatus("proxy");
  }
  document_->FinishRequest(fetch.request, whole);
}

void ProtectedMediaPlayer::FinishSegment(int task, bool done) {
  auto fetch = fetches_.extract(task);
  if (fetch.empty()) {
    return;
  }
  document_->AnswerSegment(task, std::move(fetch.mapped().bytes));
  if (!done) {
    End("segment");
  }
}

void ProtectedMediaPlayer::CancelSegment(int task) {
  auto fetch = fetches_.extract(task);
  if (!fetch.empty()) {
    document_->FinishRequest(fetch.mapped().request, false);
  }
}

void ProtectedMediaPlayer::OnPageMessage(std::string_view op,
                                         const base::DictValue& message) {
  if (!client_) {
    return;
  }
  if (op == "state") {
    const std::optional<double> time = message.FindDouble("time");
    const std::optional<double> rate = message.FindDouble("rate");
    const std::optional<bool> enough = message.FindBool("enough");
    if (!time || !rate || !enough) {
      return;
    }
    page_rate_ = *rate;
    UpdateAudible();
    RecordProgress(*time);
    std::optional<base::TimeDelta> duration;
    if (std::optional<double> seconds = message.FindDouble("duration")) {
      duration = base::Seconds(*seconds);
    }
    client_->OnState(mojom::ProtectedMediaState::New(
        base::Seconds(*time), page_rate_, *enough, duration));
  } else if (op == "ended") {
    client_->OnEnded();
  } else if (op == "paused") {
    content::MediaSession::Get(contents_)->Suspend(
        content::MediaSession::SuspendType::kUI);
  } else if (op == "resumed") {
    content::MediaSession::Get(contents_)->Resume(
        content::MediaSession::SuspendType::kUI);
  } else if (op == "error") {
    End("webkit-error");
  }
}

void ProtectedMediaPlayer::RecordProgress(double time) {
  auto* record = ProtectedMediaRecord::Get();
  const double passed = time - std::exchange(last_time_, time);
  if (passed > 0 && passed <= kMaxStep) {
    played_ += passed;
    if (page_rate_ > 0 && document_->playback_status() != "player")
      document_->SetPlaybackStatus("player");
  }
  const int played = base::saturated_cast<int>(played_);
  const int progress = page_rate_ == 0 ? 0 : 1 + played / 10;
  if (record && std::exchange(recorded_, progress) != progress) {
    record->Add("state", {{"playing", page_rate_ != 0},
                          {"second", base::saturated_cast<int>(time)},
                          {"played", played}});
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
