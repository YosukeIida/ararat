// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/renderer/webkit_renderer_hooks.{h,cc},
// webkit_cdm_factory.{h,cc}, fairplay_key_system_info.{h,cc} and safari_page.{h,cc}.
// Changes: see the header.

#include "ararat/core/ararat_protected_media_renderer.h"

#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <tuple>
#include <utility>
#include <vector>

#include "ararat/core/ararat_protected_media.mojom.h"
#include "ararat/core/ararat_protected_media_audio_renderer.h"
#include "ararat/core/ararat_protected_media_demuxer.h"
#include "ararat/core/ararat_protected_media_instances.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "base/base64.h"
#include "base/functional/bind.h"
#include "base/memory/ref_counted.h"
#include "base/memory/weak_ptr.h"
#include "base/strings/strcat.h"
#include "base/threading/sequence_bound.h"
#include "content/public/renderer/render_frame.h"
#include "content/public/renderer/render_frame_observer.h"
#include "content/public/renderer/render_frame_observer_tracker.h"
#include "media/base/cdm_config.h"
#include "media/base/cdm_factory.h"
#include "media/base/eme_constants.h"
#include "media/base/renderer_factory.h"
#include "media/base/renderer_factory_selector.h"
#include "media/filters/demuxer_manager.h"
#include "media/filters/hls_data_source_provider.h"
#include "media/mojo/clients/mojo_cdm.h"
#include "mojo/public/cpp/bindings/remote.h"
#include "third_party/blink/public/common/tokens/tokens.h"
#include "third_party/blink/public/platform/browser_interface_broker_proxy.h"
#include "third_party/blink/public/platform/scheduler/web_agent_group_scheduler.h"
#include "third_party/blink/public/platform/web_security_origin.h"
#include "third_party/blink/public/platform/web_string.h"
#include "third_party/blink/public/web/web_document.h"
#include "third_party/blink/public/web/web_local_frame.h"
#include "third_party/blink/public/web/web_script_source.h"
#include "url/gurl.h"
#include "url/origin.h"
#include "url/url_constants.h"
#include "v8/include/v8.h"

extern void (*g_ararat_add_media_renderer_factory)(
    content::RenderFrame*,
    const GURL&,
    media::RendererFactorySelector*);
extern std::unique_ptr<media::CdmFactory> (*g_ararat_wrap_cdm_factory)(
    content::RenderFrame*,
    std::unique_ptr<media::CdmFactory>);
extern bool (*g_ararat_accepts_skd)(v8::Local<v8::Context> session);

namespace ararat {
namespace {

constexpr char kSafariPageScript[] =
#include "ararat/core/ararat_safari_page.inc"
    ;
constexpr char kSafariRecordScript[] =
#include "ararat/core/ararat_safari_record.inc"
    ;

class PlaylistReader {
 public:
  using DoneCallback = base::OnceCallback<void(const GURL&)>;

  PlaylistReader(base::SequenceBound<media::HlsDataSourceProvider> source,
                 const GURL& url,
                 DoneCallback done)
      : source_(std::move(source)), done_(std::move(done)) {
    source_.AsyncCall(&media::HlsDataSourceProvider::ReadFromUrl)
        .WithArgs(media::HlsDataSourceProvider::UrlDataSegment(
                      url, std::nullopt,
                      media::DataSource::CacheMode::kHitCache),
                  base::BindOnce(&PlaylistReader::OnRead,
                                 weak_factory_.GetWeakPtr()));
  }

 private:
  void OnRead(media::HlsDataSourceProvider::ReadResult result) {
    if (!result.has_value()) {
      done_.Reset();
      return;
    }
    std::unique_ptr<media::HlsDataSourceStream> stream =
        std::move(result).value();
    if (stream->CanReadMore() &&
        stream->buffer_size() <= kMaxProtectedMediaPlaylistUrl) {
      source_.AsyncCall(&media::HlsDataSourceProvider::ReadFromExistingStream)
          .WithArgs(std::move(stream),
                    base::BindOnce(&PlaylistReader::OnRead,
                                   weak_factory_.GetWeakPtr()));
      return;
    }
    std::move(done_).Run(
        GURL(base::StrCat({"data:application/vnd.apple.mpegurl;base64,",
                           base::Base64Encode(stream->data())})));
  }

  [[no_unique_address]] CountMediaInstance<&ProtectedMediaInstances::readers>
      count_;
  base::SequenceBound<media::HlsDataSourceProvider> source_;
  DoneCallback done_;
  base::WeakPtrFactory<PlaylistReader> weak_factory_{this};
};

class ProtectedMediaFrame
    : public content::RenderFrameObserver,
      public content::RenderFrameObserverTracker<ProtectedMediaFrame> {
 public:
  static ProtectedMediaFrame* For(content::RenderFrame* frame) {
    ProtectedMediaFrame* observer = Get(frame);
    return observer ? observer : new ProtectedMediaFrame(frame);
  }

  base::WeakPtr<ProtectedMediaFrame> GetWeakPtr() {
    return weak_factory_.GetWeakPtr();
  }

  mojom::ProtectedMediaHost* Host() {
    blink::WebDocument document = render_frame()->GetWebFrame()->GetDocument();
    if (!render_frame()->IsMainFrame() || document.IsNull() ||
        document.IsPrerendering() ||
        !IsProtectedMediaOrigin(url::Origin(document.GetSecurityOrigin()))) {
      return nullptr;
    }
    if (document_ != document.Token()) {
      document_ = document.Token();
      host_.reset();
      render_frame()->GetBrowserInterfaceBroker().GetInterface(
          host_.BindNewPipeAndPassReceiver());
      bool is_protected = false;
      if (!host_->IsProtectedDocument(&is_protected) || !is_protected) {
        host_.reset();
      }
    }
    return host_ ? host_.get() : nullptr;
  }

  void Read(base::SequenceBound<media::HlsDataSourceProvider> source,
            const GURL& url,
            PlaylistReader::DoneCallback done) {
    playlist_ = std::make_unique<PlaylistReader>(std::move(source), url,
                                                 std::move(done));
  }

 private:
  explicit ProtectedMediaFrame(content::RenderFrame* frame)
      : content::RenderFrameObserver(frame),
        content::RenderFrameObserverTracker<ProtectedMediaFrame>(frame) {
    if (g_media_instances_for_testing)
      g_media_instances_for_testing->bind(frame);
  }

  void OnDestruct() override { delete this; }

  std::optional<blink::DocumentToken> document_;
  mojo::Remote<mojom::ProtectedMediaHost> host_;
  std::unique_ptr<PlaylistReader> playlist_;
  base::WeakPtrFactory<ProtectedMediaFrame> weak_factory_{this};
};

bool IsFairPlayKeySystem(const std::string& key_system) {
  return key_system == kFairPlayKeySystem ||
         key_system.starts_with(std::string(kFairPlayKeySystem) + ".");
}

class OutsideProtectedDocuments : public media::KeySystemInfo {
 public:
  OutsideProtectedDocuments(base::WeakPtr<ProtectedMediaFrame> frame,
                            std::unique_ptr<media::KeySystemInfo> info)
      : frame_(std::move(frame)), info_(std::move(info)) {}

  std::string GetBaseKeySystemName() const override {
    return info_->GetBaseKeySystemName();
  }
  bool IsSupportedKeySystem(const std::string& key_system) const override {
    return info_->IsSupportedKeySystem(key_system) &&
           !(frame_ && frame_->Host());
  }
  bool ShouldUseBaseKeySystemName() const override {
    return info_->ShouldUseBaseKeySystemName();
  }
  bool IsSupportedInitDataType(media::EmeInitDataType type) const override {
    return info_->IsSupportedInitDataType(type);
  }
  media::EmeConfig::Rule GetEncryptionSchemeConfigRule(
      media::EncryptionScheme scheme) const override {
    return info_->GetEncryptionSchemeConfigRule(scheme);
  }
  media::SupportedCodecs GetSupportedCodecs() const override {
    return info_->GetSupportedCodecs();
  }
  media::SupportedCodecs GetSupportedHwSecureCodecs() const override {
    return info_->GetSupportedHwSecureCodecs();
  }
  media::EmeConfig::Rule GetRobustnessConfigRule(
      const std::string& key_system,
      media::EmeMediaType media_type,
      const std::string& requested_robustness,
      const bool* hw_secure_requirement) const override {
    return info_->GetRobustnessConfigRule(
        key_system, media_type, requested_robustness, hw_secure_requirement);
  }
  media::EmeConfig::Rule GetPersistentLicenseSessionSupport() const override {
    return info_->GetPersistentLicenseSessionSupport();
  }
  media::EmeFeatureSupport GetPersistentStateSupport() const override {
    return info_->GetPersistentStateSupport();
  }
  media::EmeFeatureSupport GetDistinctiveIdentifierSupport() const override {
    return info_->GetDistinctiveIdentifierSupport();
  }
  bool UseAesDecryptor() const override { return info_->UseAesDecryptor(); }

 private:
  const base::WeakPtr<ProtectedMediaFrame> frame_;
  [[no_unique_address]] CountMediaInstance<
      &ProtectedMediaInstances::key_systems> count_;
  const std::unique_ptr<media::KeySystemInfo> info_;
};

class FairPlayInProtectedDocuments : public media::KeySystemInfo {
 public:
  explicit FairPlayInProtectedDocuments(
      base::WeakPtr<ProtectedMediaFrame> frame)
      : frame_(std::move(frame)) {}

  std::string GetBaseKeySystemName() const override {
    return kFairPlayKeySystem;
  }
  bool IsSupportedKeySystem(const std::string& key_system) const override {
    return IsFairPlayKeySystem(key_system) && frame_ && frame_->Host();
  }
  bool ShouldUseBaseKeySystemName() const override { return true; }
  bool IsSupportedInitDataType(media::EmeInitDataType type) const override {
    return type == media::EmeInitDataType::CENC ||
           type == media::EmeInitDataType::SINF ||
           type == media::EmeInitDataType::SKD;
  }
  media::EmeConfig::Rule GetEncryptionSchemeConfigRule(
      media::EncryptionScheme scheme) const override {
    return scheme == media::EncryptionScheme::kUnencrypted
               ? media::EmeConfig::UnsupportedRule()
               : media::EmeConfig::SupportedRule();
  }
  media::SupportedCodecs GetSupportedCodecs() const override {
    return media::EME_CODEC_AVC1 | media::EME_CODEC_HEVC_PROFILE_MAIN |
           media::EME_CODEC_HEVC_PROFILE_MAIN10 | media::EME_CODEC_AAC;
  }
  media::EmeConfig::Rule GetRobustnessConfigRule(
      const std::string& key_system,
      media::EmeMediaType media_type,
      const std::string& requested_robustness,
      const bool* hw_secure_requirement) const override {
    return requested_robustness.empty() ? media::EmeConfig::SupportedRule()
                                        : media::EmeConfig::UnsupportedRule();
  }
  media::EmeConfig::Rule GetPersistentLicenseSessionSupport() const override {
    return media::EmeConfig::UnsupportedRule();
  }
  media::EmeFeatureSupport GetPersistentStateSupport() const override {
    return media::EmeFeatureSupport::NOT_SUPPORTED;
  }
  media::EmeFeatureSupport GetDistinctiveIdentifierSupport() const override {
    return media::EmeFeatureSupport::NOT_SUPPORTED;
  }

 private:
  [[no_unique_address]] CountMediaInstance<
      &ProtectedMediaInstances::key_systems> count_;
  const base::WeakPtr<ProtectedMediaFrame> frame_;
};

class ProtectedMediaCdmFactory : public media::CdmFactory {
 public:
  ProtectedMediaCdmFactory(base::WeakPtr<ProtectedMediaFrame> frame,
                           std::unique_ptr<media::CdmFactory> other)
      : frame_(std::move(frame)), other_(std::move(other)) {}

  void Create(const media::CdmConfig& config,
              const media::SessionMessageCB& message_cb,
              const media::SessionClosedCB& closed_cb,
              const media::SessionKeysChangeCB& keys_change_cb,
              const media::SessionExpirationUpdateCB& expiration_update_cb,
              media::CdmCreatedCB created_cb) override {
    mojom::ProtectedMediaHost* host =
        frame_ && IsFairPlayKeySystem(config.key_system) ? frame_->Host()
                                                         : nullptr;
    if (!host) {
      other_->Create(config, message_cb, closed_cb, keys_change_cb,
                     expiration_update_cb, std::move(created_cb));
      return;
    }
    host->CreateCdm(base::BindOnce(
        [](const media::CdmConfig& config,
           const media::SessionMessageCB& message_cb,
           const media::SessionClosedCB& closed_cb,
           const media::SessionKeysChangeCB& keys_change_cb,
           const media::SessionExpirationUpdateCB& expiration_update_cb,
           media::CdmCreatedCB created_cb,
           mojo::PendingRemote<media::mojom::ContentDecryptionModule> cdm,
           media::mojom::CdmContextPtr context) {
          if (!cdm || !context) {
            std::move(created_cb)
                .Run(nullptr, media::CreateCdmStatus::kUnknownError);
            return;
          }
          std::move(created_cb)
              .Run(base::MakeRefCounted<media::MojoCdm>(
                       mojo::Remote<media::mojom::ContentDecryptionModule>(
                           std::move(cdm)),
                       std::move(context), config, message_cb, closed_cb,
                       keys_change_cb, expiration_update_cb),
                   media::CreateCdmStatus::kSuccess);
        },
        config, message_cb, closed_cb, keys_change_cb, expiration_update_cb,
        std::move(created_cb)));
  }

 private:
  const base::WeakPtr<ProtectedMediaFrame> frame_;
  [[no_unique_address]] CountMediaInstance<
      &ProtectedMediaInstances::cdm_factories> count_;
  const std::unique_ptr<media::CdmFactory> other_;
};

using DemuxerSlot =
    base::RefCountedData<base::WeakPtr<ProtectedMediaDemuxer>>;

class ProtectedMediaRendererFactory : public media::RendererFactory {
 public:
  explicit ProtectedMediaRendererFactory(scoped_refptr<DemuxerSlot> demuxer)
      : demuxer_(std::move(demuxer)) {}

  std::unique_ptr<media::Renderer> CreateRenderer(
      const scoped_refptr<base::SequencedTaskRunner>& media_task_runner,
      const scoped_refptr<base::TaskRunner>& worker_task_runner,
      media::AudioRendererSink* audio_renderer_sink,
      media::VideoRendererSink* video_renderer_sink,
      media::RequestOverlayInfoCB request_overlay_info_cb,
      const gfx::ColorSpace& target_color_space) override {
    return std::make_unique<ProtectedMediaAudioRenderer>(demuxer_->data);
  }

 private:
  [[no_unique_address]] CountMediaInstance<&ProtectedMediaInstances::factories>
      count_;
  const scoped_refptr<DemuxerSlot> demuxer_;
};

void CreatePlayer(
    base::WeakPtr<ProtectedMediaFrame> frame,
    scoped_refptr<DemuxerSlot> slot,
    mojo::PendingReceiver<mojom::ProtectedMediaPlayer> player,
    mojo::PendingRemote<mojom::ProtectedMediaPlayerClient> client,
    const GURL& playlist) {
  mojom::ProtectedMediaHost* host =
      frame && slot->data.MaybeValid() ? frame->Host() : nullptr;
  if (host) {
    host->CreatePlayer(std::move(player), std::move(client), playlist);
  }
}

std::unique_ptr<media::Demuxer> CreateDemuxer(
    base::WeakPtr<ProtectedMediaFrame> frame,
    const GURL& url,
    scoped_refptr<DemuxerSlot> slot,
    media::Demuxer::EncryptedMediaInitDataCB encrypted_media_init_data_cb,
    base::OnceClosure on_replaced,
    base::SequenceBound<media::HlsDataSourceProvider> source) {
  if (!frame || !frame->Host()) {
    return nullptr;
  }
  mojo::PendingRemote<mojom::ProtectedMediaPlayer> player;
  mojo::PendingRemote<mojom::ProtectedMediaPlayerClient> client;
  auto player_receiver = player.InitWithNewPipeAndPassReceiver();
  auto demuxer = std::make_unique<ProtectedMediaDemuxer>(
      std::move(player), client.InitWithNewPipeAndPassReceiver(),
      std::move(encrypted_media_init_data_cb), std::move(on_replaced));
  slot->data = demuxer->GetWeakPtr();
  auto create = base::BindOnce(&CreatePlayer, frame, slot,
                               std::move(player_receiver), std::move(client));
  if (url.SchemeIsBlob()) {
    frame->Read(std::move(source), url, std::move(create));
  } else {
    std::move(create).Run(url);
  }
  return demuxer;
}

mojom::ProtectedMediaSource SourceOf(const GURL& url) {
  return IsHlsDataUrl(url)                 ? mojom::ProtectedMediaSource::kHlsData
         : url.SchemeIs(url::kDataScheme)  ? mojom::ProtectedMediaSource::kOtherData
         : url.SchemeIs(url::kBlobScheme)  ? mojom::ProtectedMediaSource::kBlob
         : url.SchemeIsHTTPOrHTTPS()       ? mojom::ProtectedMediaSource::kHttp
                                           : mojom::ProtectedMediaSource::kOther;
}

void AddRendererFactory(content::RenderFrame* frame,
                        const GURL& url,
                        media::RendererFactorySelector* selector) {
  const bool records = base::FeatureList::IsEnabled(kProtectedMediaRecord);
  if (records && !frame->IsMainFrame()) {
    mojo::Remote<mojom::ProtectedMediaFrameRecorder> recorder;
    frame->GetBrowserInterfaceBroker().GetInterface(
        recorder.BindNewPipeAndPassReceiver());
    recorder->RecordFrameSource(SourceOf(url));
    return;
  }
  const bool may_be_playlist = IsHlsDataUrl(url) || url.SchemeIsBlob();
  if (!may_be_playlist && !records) {
    return;
  }
  mojom::ProtectedMediaHost* host = ProtectedMediaFrame::For(frame)->Host();
  if (!host) {
    return;
  }
  if (records) {
    host->RecordSource(SourceOf(url));
  }
  if (!may_be_playlist) {
    return;
  }
  auto slot = base::MakeRefCounted<DemuxerSlot>();
  selector->AddConditionalFactory(
      media::RendererType::kContentEmbedderDefined,
      std::make_unique<ProtectedMediaRendererFactory>(slot),
      base::BindRepeating(
          [](scoped_refptr<DemuxerSlot> slot) {
            return slot->data.MaybeValid();
          },
          slot));
  media::DemuxerManager::SetNextEmbedderHlsDemuxerFactory(
      base::BindRepeating(&CreateDemuxer,
                          ProtectedMediaFrame::For(frame)->GetWeakPtr(), url,
                          slot));
}

std::unique_ptr<media::CdmFactory> WrapCdmFactory(
    content::RenderFrame* frame,
    std::unique_ptr<media::CdmFactory> factory) {
  return std::make_unique<ProtectedMediaCdmFactory>(
      ProtectedMediaFrame::For(frame)->GetWeakPtr(), std::move(factory));
}

bool AcceptsSkd(v8::Local<v8::Context> session) {
  blink::WebLocalFrame* web_frame =
      blink::WebLocalFrame::FrameForContext(session);
  content::RenderFrame* frame =
      web_frame ? content::RenderFrame::FromWebFrame(web_frame) : nullptr;
  return frame && session == web_frame->MainWorldScriptContext() &&
         session == v8::Isolate::GetCurrent()->GetIncumbentContext() &&
         ProtectedMediaFrame::For(frame)->Host();
}

void Report(const v8::FunctionCallbackInfo<v8::Value>& info) {
  v8::Isolate* isolate = info.GetIsolate();
  blink::WebLocalFrame* web_frame =
      blink::WebLocalFrame::FrameForContext(isolate->GetCurrentContext());
  content::RenderFrame* frame =
      web_frame ? content::RenderFrame::FromWebFrame(web_frame) : nullptr;
  mojom::ProtectedMediaHost* host =
      frame ? ProtectedMediaFrame::For(frame)->Host() : nullptr;
  if (!host) {
    return;
  }
  std::vector<uint8_t> words;
  for (int i = 0; i < info.Length(); ++i) {
    v8::String::Utf8Value text(isolate, info[i]->IsString()
                                            ? info[i]
                                            : v8::Local<v8::Value>());
    words.push_back(ProtectedMediaWordOf(
        *text ? std::string_view(*text, text.length()) : ""));
  }
  host->RecordPage(words);
}

void CallAndTell(const v8::FunctionCallbackInfo<v8::Value>& info) {
  v8::Isolate* isolate = info.GetIsolate();
  v8::Local<v8::Context> context = isolate->GetCurrentContext();
  v8::Local<v8::Array> functions = info.DataV2().As<v8::Value>().As<v8::Array>();
  v8::Local<v8::Value> original, seen;
  if (!functions->Get(context, 0).ToLocal(&original) ||
      !functions->Get(context, 1).ToLocal(&seen)) {
    return;
  }
  v8::LocalVector<v8::Value> args(isolate);
  for (int i = 0; i < info.Length(); ++i) {
    args.push_back(info[i]);
  }
  v8::TryCatch caught(isolate);
  v8::Local<v8::Value> result;
  const bool returned =
      original.As<v8::Function>()
          ->Call(context, info.This(), args.size(), args.data())
          .ToLocal(&result);
  if (returned || caught.CanContinue()) {
    v8::TryCatch ignored(isolate);
    v8::Local<v8::Value> told[] = {
        info.This(), v8::Array::New(isolate, args.data(), args.size()),
        returned ? result : caught.Exception(),
        v8::Boolean::New(isolate, returned)};
    std::ignore = seen.As<v8::Function>()->Call(
        context, v8::Undefined(isolate), std::size(told), told);
  }
  if (returned) {
    info.GetReturnValue().Set(result);
  } else {
    caught.ReThrow();
  }
}

void Wrap(const v8::FunctionCallbackInfo<v8::Value>& info) {
  v8::Isolate* isolate = info.GetIsolate();
  v8::Local<v8::Context> context = isolate->GetCurrentContext();
  v8::Local<v8::Function> original = info[0].As<v8::Function>();
  v8::Local<v8::Value> functions[] = {original, info[1]};
  v8::Local<v8::Value> length;
  v8::Local<v8::Function> wrapped;
  if (original->Get(context, v8::String::NewFromUtf8Literal(isolate, "length"))
          .ToLocal(&length) &&
      v8::Function::New(
          context, &CallAndTell,
          v8::Array::New(isolate, functions, std::size(functions)),
          length->Int32Value(context).FromMaybe(0),
          v8::ConstructorBehavior::kThrow)
          .ToLocal(&wrapped)) {
    wrapped->SetName(original->GetName().As<v8::String>());
    info.GetReturnValue().Set(wrapped);
  }
}

void ObservePage(blink::WebLocalFrame* frame) {
  v8::Isolate* isolate = frame->GetAgentGroupScheduler()->Isolate();
  v8::HandleScope handles(isolate);
  v8::Local<v8::Context> context = frame->MainWorldScriptContext();
  v8::Context::Scope scope(context);
  v8::Local<v8::Value> observe =
      frame->ExecuteScriptAndReturnValue(blink::WebScriptSource(
          blink::WebString::FromUtf8(kSafariRecordScript)));
  v8::Local<v8::Function> wrap, report;
  if (observe.IsEmpty() || !observe->IsFunction() ||
      !v8::Function::New(context, &Wrap).ToLocal(&wrap) ||
      !v8::Function::New(context, &Report).ToLocal(&report)) {
    return;
  }
  v8::Local<v8::Value> tools[] = {wrap, report};
  std::ignore = frame->CallFunctionEvenIfScriptDisabled(
      observe.As<v8::Function>(), v8::Undefined(isolate), std::size(tools),
      tools);
}

}  // namespace

void InstallProtectedMediaRendererHooks() {
  if (base::FeatureList::IsEnabled(kProtectedMedia)) {
    g_ararat_add_media_renderer_factory = &AddRendererFactory;
    g_ararat_wrap_cdm_factory = &WrapCdmFactory;
    g_ararat_accepts_skd = &AcceptsSkd;
  }
}

media::GetSupportedKeySystemsCB WrapProtectedMediaKeySystems(
    content::RenderFrame* frame,
    media::GetSupportedKeySystemsCB callback) {
  if (!base::FeatureList::IsEnabled(kProtectedMedia)) {
    return callback;
  }
  return base::BindRepeating(
      [](base::WeakPtr<ProtectedMediaFrame> frame,
         const media::GetSupportedKeySystemsCB& callback,
         media::KeySystemInfos infos, base::flat_set<std::string> pending) {
        for (std::unique_ptr<media::KeySystemInfo>& info : infos) {
          info = std::make_unique<OutsideProtectedDocuments>(frame,
                                                             std::move(info));
        }
        infos.push_back(std::make_unique<FairPlayInProtectedDocuments>(frame));
        callback.Run(std::move(infos), std::move(pending));
      },
      ProtectedMediaFrame::For(frame)->GetWeakPtr(), std::move(callback));
}

void MaybeInjectSafariPage(content::RenderFrame* frame) {
  if (base::FeatureList::IsEnabled(kProtectedMedia) &&
      ProtectedMediaFrame::For(frame)->Host()) {
    frame->GetWebFrame()->ExecuteScript(blink::WebScriptSource(
        blink::WebString::FromUtf8(kSafariPageScript)));
    if (base::FeatureList::IsEnabled(kProtectedMediaRecord)) {
      ObservePage(frame->GetWebFrame());
    }
  }
}

}  // namespace ararat
