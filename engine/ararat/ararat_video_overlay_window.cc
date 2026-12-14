#include "ararat/core/ararat_video_overlay_window.h"

#include <algorithm>
#include <memory>

#include "ararat/core/ararat_hooks.h"
#include "base/functional/bind.h"
#include "base/timer/timer.h"
#include "chrome/browser/picture_in_picture/picture_in_picture_window_manager.h"
#include "chrome/browser/ui/browser_window/public/global_browser_collection.h"
#include "chrome/browser/ui/views/overlay/back_to_tab_button.h"
#include "chrome/browser/ui/views/overlay/close_image_button.h"
#include "chrome/browser/ui/views/overlay/minimize_button.h"
#include "chrome/browser/ui/views/overlay/overlay_window_live_caption_button.h"
#include "chrome/browser/ui/views/overlay/overlay_window_live_caption_dialog.h"
#include "chrome/browser/ui/views/overlay/playback_image_button.h"
#include "chrome/browser/ui/views/overlay/simple_overlay_window_image_button.h"
#include "chrome/browser/ui/views/overlay/skip_ad_label_button.h"
#include "chrome/browser/ui/views/overlay/toggle_mute_button.h"
#include "chrome/browser/ui/views/overlay/video_overlay_window_views.h"
#include "components/url_formatter/elide_url.h"
#include "content/public/browser/web_contents.h"
#include "ui/compositor/layer.h"
#include "ui/events/event.h"
#include "ui/views/accessibility/view_accessibility.h"
#include "ui/views/background.h"
#include "ui/views/controls/image_view.h"
#include "ui/views/controls/label.h"
#include "ui/views/controls/progress_bar.h"

namespace {

views::Label* LabelButton(views::ImageButton* button,
                          std::u16string text,
                          std::u16string name,
                          int width,
                          int height,
                          int font_size,
                          bool pill) {
  auto* label = button->AddChildView(std::make_unique<views::Label>(text));
  label->SetEnabledColor(SK_ColorWHITE);
  label->SetFontList(label->font_list().DeriveWithSizeDelta(
      font_size - label->font_list().GetFontSize()));
  label->SetCanProcessEventsWithinSubtree(false);
  label->GetViewAccessibility().SetIsIgnored(true);
  label->SetBounds(0, 0, width, height);
  button->SetSize({width, height});
  button->SetImageModel(views::Button::STATE_NORMAL, {});
  button->SetImageModel(views::Button::STATE_DISABLED, {});
  button->SetBackground(pill ? views::CreateRoundedRectBackground(
                                   SkColorSetARGB(150, 46, 46, 46), 5)
                             : nullptr);
  button->GetViewAccessibility().SetName(name);
  button->SetTooltipText(name);
  return label;
}

}

class AraratVideoOverlayWindow final : public VideoOverlayWindowViews {
 public:
  explicit AraratVideoOverlayWindow(
      content::VideoPictureInPictureWindowController* controller)
      : VideoOverlayWindowViews(controller) {
    ararat_initial_size_ = {622, 350};
    min_size_.SetToMax({384, 160});
  }

 private:
  void SetUpViews() override {
    VideoOverlayWindowViews::SetUpViews();
    LabelButton(back_to_tab_button_, u"↖  Back to Tab", u"Back to Tab", 89, 24,
                12, true);
    LabelButton(minimize_button_, u"−  Minimize", u"Minimize", 80, 24, 12,
                true);
    LabelButton(close_controls_view_, u"×  Close", u"Close", 62, 24, 12, true);
    LabelButton(replay_10_seconds_button_, u"↶15", u"Back 15 seconds", 44, 44,
                20, false);
    LabelButton(forward_10_seconds_button_, u"15↷", u"Forward 15 seconds", 44,
                44, 20, false);
    playback_label_ = LabelButton(play_pause_controls_view_, u"▶", u"Play", 60,
                                  60, 38, false);
    back_to_tab_button_->SetCallback(base::BindRepeating(
        [](AraratVideoOverlayWindow* window) {
          auto opener = window->controller_->GetWebContents()->GetWeakPtr();
          PictureInPictureWindowManager::GetInstance()
              ->ExitPictureInPictureViaWindowUi(
                  PictureInPictureWindowManager::UiBehavior::
                      kCloseWindowAndFocusOpener);
          if (opener)
            AraratRevealPictureInPictureTab(opener.get());
        },
        base::Unretained(this)));
    skip_ad_controls_view_ = controls_container_view_->AddChildView(
        std::make_unique<SkipAdLabelButton>(base::BindRepeating(
            &content::VideoPictureInPictureWindowController::SkipAd,
            base::Unretained(controller_.get()))));
    minimize_button_->SetCallback(base::BindRepeating(
        &AraratVideoOverlayWindow::Tuck, base::Unretained(this)));
    progress_ = playback_controls_container_view_->AddChildView(
        std::make_unique<views::ProgressBar>());
    progress_->SetForegroundColor(SK_ColorWHITE);
    progress_->SetBackgroundColor(SkColorSetARGB(150, 128, 128, 128));
    progress_->SetCanProcessEventsWithinSubtree(false);
    progress_->GetViewAccessibility().SetName(u"Video progress");
    favicon_view_->SetVisible(false);
    origin_->SetHorizontalAlignment(gfx::ALIGN_CENTER);
    SetSourceTitle({});
  }

  void ShowInactive() override {
    VideoOverlayWindowViews::ShowInactive();
    if (auto* layer = GetLayer()) {
      layer->SetRoundedCornerRadius(gfx::RoundedCornersF(6));
      layer->SetMasksToBounds(true);
    }
  }

  void SetSourceTitle(const std::u16string&) override {
    origin_->SetText(url_formatter::FormatOriginForSecurityDisplay(
        controller_->GetWebContents()
            ->GetPrimaryMainFrame()
            ->GetLastCommittedOrigin(),
        url_formatter::SchemeDisplay::OMIT_CRYPTOGRAPHIC));
  }

  void SetPlaybackState(PlaybackState state) override {
    VideoOverlayWindowViews::SetPlaybackState(state);
    play_pause_controls_view_->SetImageModel(views::Button::STATE_NORMAL, {});
    play_pause_controls_view_->SetBackground(nullptr);
    playback_label_->SetText(state == kPlaying  ? u"❚❚"
                             : state == kPaused ? u"▶"
                                                : u"↻");
  }

  void OnUpdateControlsBounds() override {
    VideoOverlayWindowViews::OnUpdateControlsBounds();
    const int w = GetBounds().width();
    const int h = GetBounds().height();
    title_view_->SetBounds(0, 0, w, 38);
    origin_->SetBounds(160, 8, std::max(0, w - 320), 24);
    back_to_tab_button_->SetBounds(12, 8, 89, 24);
    minimize_button_->SetBounds(w - 160, 8, 80, 24);
    close_controls_view_->SetBounds(w - 74, 8, 62, 24);
    play_pause_controls_view_->SetBounds(w / 2 - 30, h / 2 - 30, 60, 60);
    for (auto* seek :
         {replay_10_seconds_button_.get(), forward_10_seconds_button_.get()}) {
      if (seek->GetVisible())
        seek->SetBounds(w / 2 + (seek == replay_10_seconds_button_ ? -90 : 46),
                      h / 2 - 22, 44, 44);
      seek->SetImageModel(views::Button::STATE_NORMAL, {});
      seek->SetImageModel(views::Button::STATE_DISABLED, {});
    }
    skip_ad_controls_view_->SetVisible(show_skip_ad_button_ &&
                                       !live_caption_dialog_->GetVisible());
    skip_ad_controls_view_->SetPosition({w, h});
    timestamp_->SetVisible(false);
    progress_view_->SetBounds(0, 0, 0, 0);
    progress_->SetBounds(12, h - 10, std::max(0, w - 24), 4);
    previous_track_controls_view_->SetPosition({12, h - 48});
    next_track_controls_view_->SetPosition({44, h - 48});
    live_status_->SetY(h - 20);
    if (toggle_mute_button_)
      toggle_mute_button_->SetY(h - 48);
    live_caption_button_->SetY(h - 48);
    live_caption_dialog_->SetY(h - 48 - live_caption_dialog_->height());
    UpdateProgress();
  }

  bool CanSeek() const {
    return position_.duration().is_positive() && !position_.duration().is_max();
  }

  void Replay10Seconds() override { Seek(-15); }
  void Forward10Seconds() override { Seek(15); }

  void Seek(int seconds) {
    if (CanSeek())
      controller_->SeekTo(
          std::clamp(position_.GetPosition() + base::Seconds(seconds),
                     base::TimeDelta(), position_.duration()));
  }

  void SetMediaPosition(const media_session::MediaPosition& position) override {
    VideoOverlayWindowViews::SetMediaPosition(position);
    UpdateProgress();
    progress_timer_.Stop();
    if (CanSeek() && position.playback_rate() != 0)
      progress_timer_.Start(FROM_HERE, base::Milliseconds(250), this,
                            &AraratVideoOverlayWindow::UpdateProgress);
  }

  void UpdateProgress() {
    const bool enable_seek = CanSeek() && !live_caption_dialog_->GetVisible();
    replay_10_seconds_button_->SetEnabled(enable_seek);
    forward_10_seconds_button_->SetEnabled(enable_seek);
    progress_->SetVisible(CanSeek());
    if (CanSeek())
      progress_->SetValue(
          std::clamp(position_.GetPosition() / position_.duration(), 0., 1.));
  }

  bool ControlsHitTestContainsPoint(const gfx::Point& point) override {
    if (!IsOverlayViewShown() &&
        ((user_tucked_ && !dialog_tucked_) ||
         (AreControlsVisible() && skip_ad_controls_view_->GetVisible() &&
          skip_ad_controls_view_->GetMirroredBounds().Contains(point))))
      return true;
    return VideoOverlayWindowViews::ControlsHitTestContainsPoint(point);
  }

  void Hide() override {
    progress_timer_.Stop();
    position_ = {};
    if (user_tucked_) {
      user_tucked_ = false;
      VideoOverlayWindowViews::SetForcedTucking(dialog_tucked_);
    }
    VideoOverlayWindowViews::Hide();
  }

  void Tuck() {
    user_tucked_ = true;
    VideoOverlayWindowViews::SetForcedTucking(true);
  }

  void SetForcedTucking(bool forced) override {
    dialog_tucked_ = forced;
    VideoOverlayWindowViews::SetForcedTucking(forced || user_tucked_);
  }

  void OnMouseEvent(ui::MouseEvent* event) override {
    if (user_tucked_ && !dialog_tucked_ &&
        event->type() == ui::EventType::kMousePressed) {
      user_tucked_ = false;
      VideoOverlayWindowViews::SetForcedTucking(false);
      event->SetHandled();
      return;
    }
    VideoOverlayWindowViews::OnMouseEvent(event);
  }

  raw_ptr<views::Label> playback_label_ = nullptr;
  raw_ptr<views::ProgressBar> progress_ = nullptr;
  base::RepeatingTimer progress_timer_;
  bool user_tucked_ = false;
  bool dialog_tucked_ = false;
};

void AraratInstallVideoOverlayWindow() {
  VideoOverlayWindowViews::ararat_create =
      [](content::VideoPictureInPictureWindowController* controller)
      -> std::unique_ptr<VideoOverlayWindowViews> {
    auto* window = GlobalBrowserCollection::GetInstance()->FindBrowserWithTab(
        controller->GetWebContents());
    if (!window || !g_ararat_is_window || !g_ararat_is_window(window))
      return nullptr;
    return std::make_unique<AraratVideoOverlayWindow>(controller);
  };
}
