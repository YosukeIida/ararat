// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player_factory_impl.{h,cc}.
// Changes: the document, not a CDM, owns the page; every load is a generation; key
// requests, requests and the page have limits; it can be recorded, and a recorded run
// ends at its first failure, a refused POST while a key is awaited included; no GPU
// plane, no MediaSource players.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_HOST_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_HOST_H_

#include <cstdint>
#include <map>
#include <memory>
#include <optional>
#include <string>
#include <string_view>
#include <vector>

#include "ararat/core/ararat_protected_media.mojom.h"
#include "ararat/core/ararat_protected_media_page.h"
#include "base/callback_list.h"
#include "base/containers/circular_deque.h"
#include "base/containers/flat_set.h"
#include "base/containers/span.h"
#include "base/functional/callback.h"
#include "base/time/time.h"
#include "base/timer/timer.h"
#include "base/unguessable_token.h"
#include "base/values.h"
#include "content/public/browser/document_user_data.h"
#include "content/public/browser/web_contents_observer.h"
#include "mojo/public/cpp/bindings/binder_map.h"
#include "mojo/public/cpp/bindings/receiver_set.h"

namespace ararat {

class ProtectedMediaCdm;
class ProtectedMediaPlayer;
class ProtectedMediaRecord;

std::string_view SpotifyPlaybackStatus(content::WebContents* contents);
base::RepeatingCallbackList<void(content::WebContents*, std::string_view)>&
SpotifyPlaybackChanges();

class ProtectedMediaDocument
    : public content::DocumentUserData<ProtectedMediaDocument>,
      public content::WebContentsObserver,
      public mojom::ProtectedMediaHost,
      public mojom::ProtectedMediaFrameRecorder,
      public ProtectedMediaPage::Client {
 public:
  using ReplyCallback = base::OnceCallback<void(bool done)>;

  ~ProtectedMediaDocument() override;
  std::string_view playback_status() const { return playback_status_; }
  bool load_failed() const { return load_failed_; }
  void SetPlaybackStatus(std::string_view status);

  void Bind(mojo::PendingReceiver<mojom::ProtectedMediaHost> receiver);
  void BindFrame(
      mojo::PendingReceiver<mojom::ProtectedMediaFrameRecorder> receiver);

  void Post(base::DictValue message, size_t payload = 0);
  bool HasRoomFor(size_t payload) const;
  int Reserve(size_t payload,
              const base::UnguessableToken& owner,
              ReplyCallback callback);
  void FinishRequest(int sequence, bool done);
  void Request(base::DictValue message,
               size_t payload,
               const base::UnguessableToken& owner,
               ReplyCallback callback);
  bool TakeKeyRequest(uint32_t number, base::span<const uint8_t> session_data);
  std::string NextSessionId();
  void AnswerSegment(int task, std::optional<std::string> bytes);
  void PlayerGone(const base::UnguessableToken& id);
  void RemoveCdm(const base::UnguessableToken& id);

  void IsProtectedDocument(IsProtectedDocumentCallback callback) override;
  void CreatePlayer(
      mojo::PendingReceiver<mojom::ProtectedMediaPlayer> player,
      mojo::PendingRemote<mojom::ProtectedMediaPlayerClient> client,
      const GURL& playlist) override;
  void RecordSource(mojom::ProtectedMediaSource source) override;
  void RecordPage(const std::vector<uint8_t>& words) override;
  void RecordFrameSource(mojom::ProtectedMediaSource source) override;
  void CreateCdm(CreateCdmCallback callback) override;

  void OnPageReady() override;
  void OnPageMessage(std::string_view json) override;
  void OnPageGone() override;
  void OnPlaybackDataClearing() override;
  void OnPageTerminated() override;
  void OnSegmentRequested(int task, int generation, size_t segment) override;
  void OnSegmentCancelled(int task) override;

  void PrimaryMainFrameRenderProcessGone(
      base::TerminationStatus status) override;
  void WebContentsDestroyed() override;
  void ResourceLoadComplete(
      content::RenderFrameHost* frame,
      const content::GlobalRequestID& id,
      const GURL& original_url,
      const blink::mojom::ResourceLoadInfo& info) override;
  void DidUpdateAudioMutingState(bool muted) override;

 private:
  friend class content::DocumentUserData<ProtectedMediaDocument>;
  DOCUMENT_USER_DATA_KEY_DECL();

  struct PendingRequest {
    base::UnguessableToken owner;
    size_t payload;
    ReplyCallback callback;
    std::unique_ptr<base::OneShotTimer> timer;
  };

  explicit ProtectedMediaDocument(content::RenderFrameHost* rfh);

  bool IsUsable();
  bool EnsurePage();
  void DestroyPage(std::string_view why);
  void EndGeneration();
  void FailRequests(const base::UnguessableToken* owner);
  void OnKeys(uint32_t key_request, const base::DictValue& message);
  void DisableBackForwardCache();
  ProtectedMediaRecord* Record();
  void AddPageLine(const std::string& line);

  std::string playback_status_ = "player";
  base::flat_set<std::string> notified_;
  bool load_failed_ = false;
  mojo::ReceiverSet<mojom::ProtectedMediaHost> receivers_;
  mojo::ReceiverSet<mojom::ProtectedMediaFrameRecorder> frame_receivers_;
  std::unique_ptr<ProtectedMediaPage> page_;
  bool page_ready_ = false;
  bool page_started_ = false;
  bool page_refused_ = false;
  base::OneShotTimer page_timer_;
  base::circular_deque<base::TimeTicks> page_restarts_;
  std::vector<std::string> queue_;
  size_t queue_payload_ = 0;

  int generation_ = 0;
  std::unique_ptr<ProtectedMediaPlayer> player_;
  uint32_t last_key_request_ = 0;
  std::map<uint32_t, std::vector<uint8_t>> key_requests_;
  std::map<base::UnguessableToken, std::unique_ptr<ProtectedMediaCdm>> cdms_;
  int next_session_ = 0;

  int next_request_ = 0;
  std::map<int, PendingRequest> requests_;
  size_t request_payload_ = 0;

  bool devtools_ = false;
  int page_lines_ = 0;
  std::map<std::string, base::TimeTicks> last_page_lines_;

  base::CallbackListSubscription availability_;
};

void PopulateProtectedMediaBinders(
    mojo::BinderMapWithContext<content::RenderFrameHost*>* map);

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_HOST_H_
