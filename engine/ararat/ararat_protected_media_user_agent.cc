// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/present_as_user_agent.{h,cc}.
// Changes: see the header.

#include "ararat/core/ararat_protected_media_user_agent.h"

#include <cstdint>
#include <map>
#include <memory>
#include <set>
#include <utility>

#include "ararat/core/ararat_protected_media_host.h"
#include "ararat/core/ararat_protected_media_record.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "base/functional/bind.h"
#include "base/memory/weak_ptr.h"
#include "base/task/sequenced_task_runner.h"
#include "chrome/browser/profiles/profile.h"
#include "components/sessions/content/content_serialized_navigation_builder.h"
#include "components/sessions/core/serialized_navigation_entry.h"
#include "content/public/browser/navigation_controller.h"
#include "content/public/browser/navigation_entry.h"
#include "content/public/browser/navigation_entry_restore_context.h"
#include "content/public/browser/navigation_handle.h"
#include "content/public/browser/navigation_throttle.h"
#include "content/public/browser/navigation_throttle_registry.h"
#include "content/public/browser/page_navigator.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/web_contents.h"
#include "content/public/browser/web_contents_observer.h"
#include "content/public/browser/web_contents_user_data.h"
#include "third_party/blink/public/common/user_agent/user_agent_metadata.h"

namespace ararat {
namespace {

class ProtectedMediaTab
    : public content::WebContentsObserver,
      public content::WebContentsUserData<ProtectedMediaTab> {
 public:
  ~ProtectedMediaTab() override = default;

  bool Overrides(content::NavigationHandle& handle) const {
    return overridden_.contains(handle.GetNavigationId());
  }

  void Restart(content::NavigationHandle& handle) {
    UnlessTheFrameGoesOn(
        handle,
        base::BindOnce(&ProtectedMediaTab::Load, base::Unretained(this),
                       content::OpenURLParams::FromNavigationHandle(&handle)));
  }

  void DidStartNavigation(content::NavigationHandle* handle) override {
    if (handle->IsSameDocument()) {
      return;
    }
    latest_[handle->GetFrameTreeNodeId()] = handle->GetNavigationId();
    if (handle->IsServedFromBackForwardCache() ||
        handle->IsPrerenderedPageActivation()) {
      return;
    }
    const bool protect = Protects(handle);
    if (protect) {
      web_contents()->SetUserAgentOverride(
          blink::UserAgentOverride::UserAgentOnly(kSafariUserAgent),
          /*override_in_new_tabs=*/false);
      overridden_.insert(handle->GetNavigationId());
    } else if (web_contents()->GetUserAgentOverride().ua_string_override !=
               kSafariUserAgent) {
      return;
    }
    handle->SetIsOverridingUserAgent(protect);
  }

  void DidFinishNavigation(content::NavigationHandle* handle) override {
    const bool overridden = overridden_.erase(handle->GetNavigationId());
    if (!handle->HasCommitted() || handle->IsSameDocument() ||
        handle->IsServedFromBackForwardCache() ||
        !handle->IsInPrimaryMainFrame()) {
      return;
    }
    content::RenderFrameHost* frame = handle->GetRenderFrameHost();
    const bool reload = !std::exchange(reloaded_, false);
    if (reload) {
      asked_to_reload_ = handle->GetReloadType() != content::ReloadType::NONE;
      asked_by_page_ = handle->IsRendererInitiated();
    }
    if (handle->IsErrorPage() || !Allowed() ||
        !IsProtectedMediaUrl(handle->GetURL()) ||
        !IsProtectedMediaOrigin(frame->GetLastCommittedOrigin())) {
      return;
    }
    if (overridden) {
      if (auto* record = ProtectedMediaRecord::Get()) {
        record->Add("load", {{"reload", asked_to_reload_},
                             {"by-page", asked_by_page_}});
      }
      ProtectedMediaDocument::CreateForCurrentDocument(frame);
    } else if (reload && !handle->IsPost()) {
      UnlessTheFrameGoesOn(*handle, base::BindOnce(&ProtectedMediaTab::Reload,
                                                   base::Unretained(this)));
    }
  }

  void FrameDeleted(content::FrameTreeNodeId frame) override {
    latest_.erase(frame);
  }

 private:
  friend class content::WebContentsUserData<ProtectedMediaTab>;
  WEB_CONTENTS_USER_DATA_KEY_DECL();

  explicit ProtectedMediaTab(content::WebContents* contents)
      : content::WebContentsObserver(contents),
        content::WebContentsUserData<ProtectedMediaTab>(*contents) {}

  bool Allowed() {
    return IsProtectedMediaAvailable() &&
           Profile::FromBrowserContext(web_contents()->GetBrowserContext())
               ->IsRegularProfile();
  }

  bool Protects(content::NavigationHandle* handle) {
    if (!IsProtectedMediaUrl(handle->GetURL()) || !Allowed()) {
      return false;
    }
    content::RenderFrameHost* parent = handle->GetParentFrame();
    return parent ? ProtectedMediaDocument::GetForCurrentDocument(
                        parent->GetMainFrame()) != nullptr
                  : handle->IsInPrimaryMainFrame();
  }

  void UnlessTheFrameGoesOn(content::NavigationHandle& handle,
                            base::OnceClosure action) {
    base::SequencedTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE,
        base::BindOnce(
            [](base::WeakPtr<ProtectedMediaTab> tab,
               content::FrameTreeNodeId frame, int64_t navigation,
               base::OnceClosure action) {
              if (tab) {
                auto it = tab->latest_.find(frame);
                if (it != tab->latest_.end() && it->second == navigation) {
                  std::move(action).Run();
                }
              }
            },
            weak_factory_.GetWeakPtr(), handle.GetFrameTreeNodeId(),
            handle.GetNavigationId(), std::move(action)));
  }

  void Load(content::OpenURLParams params) {
    web_contents()->GetController().LoadURLWithParams(
        content::NavigationController::LoadURLParams(params));
  }

  void Reload() {
    reloaded_ = true;
    web_contents()->GetController().Reload(content::ReloadType::NORMAL,
                                           /*check_for_repost=*/false);
  }

  std::map<content::FrameTreeNodeId, int64_t> latest_;
  std::set<int64_t> overridden_;
  bool reloaded_ = false;
  bool asked_to_reload_ = false;
  bool asked_by_page_ = false;
  base::WeakPtrFactory<ProtectedMediaTab> weak_factory_{this};
};

WEB_CONTENTS_USER_DATA_KEY_IMPL(ProtectedMediaTab);

class ProtectedMediaThrottle : public content::NavigationThrottle {
 public:
  using content::NavigationThrottle::NavigationThrottle;

  ThrottleCheckResult WillRedirectRequest() override {
    auto* tab =
        ProtectedMediaTab::FromWebContents(navigation_handle()->GetWebContents());
    if (!tab || !tab->Overrides(*navigation_handle()) ||
        IsProtectedMediaUrl(navigation_handle()->GetURL())) {
      return PROCEED;
    }
    if (!navigation_handle()->IsPost()) {
      tab->Restart(*navigation_handle());
    }
    return CANCEL_AND_IGNORE;
  }

  const char* GetNameForLogging() override { return "ProtectedMediaThrottle"; }
};

}  // namespace

void AttachProtectedMediaUserAgent(content::WebContents* contents) {
  ProtectedMediaTab::CreateForWebContents(contents);
}

void AddProtectedMediaNavigationThrottle(
    content::NavigationThrottleRegistry& registry) {
  if (ProtectedMediaTab::FromWebContents(
          registry.GetNavigationHandle().GetWebContents())) {
    registry.AddThrottle(std::make_unique<ProtectedMediaThrottle>(registry));
  }
}

void DropUserAgentOverrides(
    std::vector<sessions::SerializedNavigationEntry>& history,
    content::BrowserContext* context) {
  using Builder = sessions::ContentSerializedNavigationBuilder;
  for (sessions::SerializedNavigationEntry& saved : history) {
    if (saved.is_overriding_user_agent()) {
      auto restore_context = content::NavigationEntryRestoreContext::Create();
      auto entry =
          Builder::ToNavigationEntry(&saved, context, restore_context.get());
      entry->SetIsOverridingUserAgent(false);
      saved = Builder::FromNavigationEntry(saved.index(), entry.get());
    }
  }
}

}  // namespace ararat
