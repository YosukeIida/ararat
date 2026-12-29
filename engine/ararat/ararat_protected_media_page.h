// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player_page.h.
// Changes: an interface with a factory, so that checks can stand in for WebKit; messages
// are JSON text; one client, the document, which also answers for the media segments; no
// layer. The browser supplies the verified store identifier.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_PAGE_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_PAGE_H_

#include <cstddef>
#include <memory>
#include <optional>
#include <string>
#include <string_view>

#include "base/functional/callback.h"

namespace content { class BrowserContext; }

namespace ararat {

class ProtectedMediaPage {
 public:
  class Client {
   public:
    virtual void OnPageReady() = 0;
    virtual void OnPageMessage(std::string_view json) = 0;
    virtual void OnPageGone() = 0;
    virtual void OnPlaybackDataClearing() { OnPageGone(); }
    virtual void OnPageTerminated() { OnPageGone(); }
    virtual void OnSegmentRequested(int task,
                                    int generation,
                                    size_t segment) = 0;
    virtual void OnSegmentCancelled(int task) = 0;

   protected:
    virtual ~Client() = default;
  };

  virtual ~ProtectedMediaPage() = default;
  virtual void Post(const std::string& json) = 0;
  virtual void AnswerSegment(int task, std::optional<std::string> bytes) = 0;
};

using ProtectedMediaPageFactory =
    base::RepeatingCallback<std::unique_ptr<ProtectedMediaPage>(
        content::BrowserContext*,
        ProtectedMediaPage::Client*)>;

bool LoadProtectedMediaWebKit();
std::unique_ptr<ProtectedMediaPage> CreateProtectedMediaPage(
    ProtectedMediaPage::Client* client,
    const std::string& identifier);

void SetProtectedMediaPageFactory(ProtectedMediaPageFactory factory);
bool IsProtectedMediaAvailable();

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_PAGE_H_
