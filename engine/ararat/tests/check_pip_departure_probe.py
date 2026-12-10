from pathlib import Path
import re
import sys

host = Path(sys.argv[1]).read_text()
helper = Path(sys.argv[2]).read_text()
tab = Path(sys.argv[1]).with_name("ararat_tab.mm").read_text()

def card_method(name):
    match = re.search(r"  (bool|void) " + name + r"\([^)]*\)(?: const)?(?: override)? \{.*?\n  }", tab[tab.index("class MediaCardPiP :"):], re.S)
    return match[0].replace(" override", "")

def method(name):
    match = re.search(r"(bool|void) AutoPictureInPictureTabHelper::" + name + r"\(.*?\n}", helper, re.S)
    return match[0].replace("AutoPictureInPictureTabHelper::", "")

start = host.index("    const bool presenting = will_present")
update = host[host.index(";", start) + 1:host.index("    const bool newly_presented", start)]
end = host.index("  for (NSValue* key in [tabs_.allKeys copy])", start)
finish = host[host.rindex("   }\n  }\n", start, end) + len("   }\n  }\n"):end]

print("""
#include <cassert>
#include <cstdint>
#include <optional>

namespace base {
using TimeTicks = int;
template<class T> struct WeakPtr {
  T* value = nullptr;
  T* get() const { return value; }
  void reset() { value = nullptr; }
  explicit operator bool() const { return value; }
};
}

struct PictureInPictureWindowManager {
  static auto GetInstance() { static PictureInPictureWindowManager manager; return &manager; }
  void* opener = nullptr;
  auto* GetWebContents() { return opener; }
};
struct AutoPictureInPictureTabHelper;
namespace content { using WebContents = AutoPictureInPictureTabHelper; }
struct AutoPictureInPictureTabHelper {
  static inline AutoPictureInPictureTabHelper* overlay = nullptr;
  bool ararat_departed_ = false, is_enter_auto_picture_in_picture_available_ = true;
  std::optional<bool> ararat_pane_visible_;
  base::TimeTicks auto_picture_in_picture_activation_time_ = 0;
  int entries = 0, exits = 0;
  void MaybeEnterAutoPictureInPicture() {
    if (!overlay) { overlay = this; ++entries; }
  }
  void MaybeScheduleAsyncTasks() {}
  void OnTabBecameActive() {
    if (overlay == this) { overlay = nullptr; ++exits; }
  }
  auto GetWeakPtr() { return base::WeakPtr<content::WebContents>{this}; }
  static auto FromWebContents(content::WebContents* contents) { return contents; }
""")
print(method("SetAraratPaneVisibility"), method("OnAraratPaneDeparture"))
print(method("BeginAraratMediaCardRequest"))
print("""
};
struct Card {
  unsigned pending_ = 1;
  base::WeakPtr<content::WebContents> pending_opener_;
  struct Timer { void Stop() {} } request_timeout_;
  void AraratRefreshMediaSessions() {}
  void* observed = nullptr;
  void Observe(void* p) { observed = p; }
  void* web_contents() { return observed; }
""")
print(*(card_method(name) for name in ["RejectAraratMediaCardEntry", "Release", "OnEnterPictureInPicture", "OnExitPictureInPicture"]))
print("""
};
struct Host {
  base::WeakPtr<content::WebContents> pip_selected_;
  content::WebContents first, second;
  void sync(content::WebContents* active, bool split = false, bool sync_pip = true,
            bool allow_pip_departure = true) {
    base::WeakPtr<content::WebContents> pip_departure;
    for (auto* contents : {&first, &second}) {
      bool new_tab = false;
      const bool presenting = split || contents == active;
""")
print(update, "    }", finish)
print("""
  }
};
int main() {
  {
    Host h;
    h.first.ararat_departed_ = true;
    h.first.auto_picture_in_picture_activation_time_ = 5;
    h.first.BeginAraratMediaCardRequest();
    assert(!h.first.ararat_departed_ && !h.first.auto_picture_in_picture_activation_time_);
    Card card;
    card.pending_opener_ = h.first.GetWeakPtr();
    assert(!card.RejectAraratMediaCardEntry(&h.first));
    assert(card.RejectAraratMediaCardEntry(&h.second));
    PictureInPictureWindowManager::GetInstance()->opener = &h.second;
    card.OnEnterPictureInPicture();
    card.OnExitPictureInPicture();
    card.Release(2);
    assert(card.RejectAraratMediaCardEntry(&h.second));
    PictureInPictureWindowManager::GetInstance()->opener = &h.first;
    card.OnEnterPictureInPicture();
    assert(!card.RejectAraratMediaCardEntry(&h.second));
    card.pending_ = 3;
    card.pending_opener_ = h.first.GetWeakPtr();
    card.Release(3);
    assert(!card.RejectAraratMediaCardEntry(&h.second));
  }
  for (bool reverse : {false, true}) {
    Host h;
    auto* video = reverse ? &h.second : &h.first;
    auto* other = reverse ? &h.first : &h.second;
    h.sync(video);
    h.sync(nullptr, false, false);
    assert(video->entries == 0);
    h.sync(other);
    h.sync(other);
    assert(video->entries == 1);
    h.sync(video);
    assert(video->exits == 1 && other->entries == 1);
    h.sync(other, true);
    assert(video->entries == 1 && other->exits == 1);
    h.sync(video, true);
    h.sync(video);
    assert(other->entries == 1);
    h.sync(other, false, true, false);
    assert(video->entries == 1);
  }
}
""")
