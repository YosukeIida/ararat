// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player_page.h.
// Changes: an interface with a factory, so that checks can stand in for WebKit; messages
// are JSON text; one client, the document; no layer, chunks or data store.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_PAGE_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_PAGE_H_

#include <memory>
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

   protected:
    virtual ~Client() = default;
  };

  virtual ~ProtectedMediaPage() = default;
  virtual void Post(const std::string& json) = 0;
};

using ProtectedMediaPageFactory =
    base::RepeatingCallback<std::unique_ptr<ProtectedMediaPage>(
        content::BrowserContext*,
        ProtectedMediaPage::Client*)>;

void SetProtectedMediaPageFactory(ProtectedMediaPageFactory factory);
bool IsProtectedMediaAvailable();

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_PAGE_H_
