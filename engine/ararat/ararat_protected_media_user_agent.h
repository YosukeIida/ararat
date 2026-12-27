// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/present_as_user_agent.{h,cc}.
// Changes: iframes and redirects across the site's edge keep the right user agent; a
// commit under Safari's user agent makes the document a protected one; restored history
// forgets that it said Safari; no Edge.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_USER_AGENT_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_USER_AGENT_H_

#include <vector>

namespace content {
class BrowserContext;
class NavigationThrottleRegistry;
class WebContents;
}
namespace sessions { class SerializedNavigationEntry; }

namespace ararat {

void AttachProtectedMediaUserAgent(content::WebContents* contents);
void AddProtectedMediaNavigationThrottle(
    content::NavigationThrottleRegistry& registry);
void DropUserAgentOverrides(
    std::vector<sessions::SerializedNavigationEntry>& history,
    content::BrowserContext* context);

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_USER_AGENT_H_
