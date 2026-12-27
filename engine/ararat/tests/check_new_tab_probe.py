from pathlib import Path
import sys

host = Path("engine/ararat/ararat_window_host.mm").read_text()
controller = (Path(sys.argv[1]) / "content/browser/renderer_host/navigation_controller_impl.cc").read_text()
start = controller.index("void RewriteUrlForNavigation(")
rewrite = controller[start:controller.index("\n}", start) + 2]
start = host.index("- (content::WebContents*)presentedActiveContents {")
presentation = host[start:host.index("\n}", start) + 2].replace("- (content::WebContents*)", "content::WebContents* ").replace("Contents {", "Contents() {")
hook = host.partition("  content::g_ararat_use_blank_tab = ")[2].partition(";")[0]
pre = r'''
#include <cstdio>
#include <string_view>
using GURL = std::string_view;
using BrowserContext = void;
namespace url { constexpr auto kAboutBlankURL = "about:blank"; }
namespace search {
bool IsWebUINewTabPageOrigin(const GURL& url) {
  return url.starts_with("chrome://newtab/") || url.starts_with("chrome://new-tab-page/");
}
}
namespace content {
const GURL* g_ararat_requested_tab_url = nullptr;
bool (*g_ararat_use_blank_tab)(const GURL&) = nullptr;
struct WebContents {
  void* data = nullptr;
  void* GetUserData(int) { return data; }
};
'''
install = "void Install() {\n" + ("g_ararat_use_blank_tab = " + hook + ";" if hook else "") + "\n}"
stub = r'''
struct BrowserURLHandlerImpl {
  static BrowserURLHandlerImpl* GetInstance() { static BrowserURLHandlerImpl handler; return &handler; }
  static inline GURL replacement = "chrome://new-tab-page/";
  void RewriteURLIfNecessary(GURL* url, BrowserContext*, bool*) {
    if (*url == "chrome://newtab/") *url = replacement;
  }
};
'''
post = r'''
}
struct TabIdentity { int item_id; };
constexpr int kTabIdentityKey = 0;
struct Host {
  bool workspace_page_hidden_ = false, workspace_remote_ = false, is_popup = false;
  bool popup() { return is_popup; }
  Host* core_ = this;
  Host* browser_ = this;
  Host* GetTabStripModel() { return this; }
  content::WebContents page;
  content::WebContents* GetActiveWebContents() { return &page; }
  struct { int count = 0; bool operator[](int) { return false; } } split_frames_;
'''
main = r'''
};
int main() {
  content::Install();
  int failed = 0;
  auto check = [&](bool ok, const char* name) {
    std::printf("%s %s\n", ok ? "PASS" : "FAIL", name);
    failed += !ok;
  };
  auto loads = [](GURL input, GURL expected, const GURL* request = nullptr, GURL display = {}) {
    content::g_ararat_requested_tab_url = request;
    GURL actual, visible;
    bool reverse = false;
    content::RewriteUrlForNavigation(input, nullptr, &actual, &visible, &reverse);
    return actual == expected && visible == (display.empty() ? expected : display);
  };
  const GURL ntp = "chrome://newtab/", site = "https://example.org/";
  check(loads(ntp, "about:blank"), "default tab in a window or extension");
  check(loads("chrome://new-tab-page/", "about:blank"), "direct default page");
  check(loads(ntp, "about:blank", &site), "unrelated row opening");
  check(loads(ntp, "chrome://new-tab-page/", &ntp, ntp), "split or typed address");
  check(loads(site, site), "ordinary extension URL");
  const GURL extension = "chrome-extension://override/index.html";
  content::BrowserURLHandlerImpl::replacement = extension;
  check(loads(ntp, extension, nullptr, ntp), "extension replaces default page");
  Host host;
  TabIdentity identity{1};
  host.page.data = &identity;
  check(host.presentedActiveContents(), "adopted tab");
  host.split_frames_.count = 1;
  check(!host.presentedActiveContents(), "unrelated tab outside the visible split");
  host.split_frames_.count = 0;
  host.is_popup = true;
  host.page.data = nullptr;
  check(host.presentedActiveContents(), "page-only popup");
  return failed;
}
'''
print(pre + install + stub + rewrite + post + presentation + main)
