from pathlib import Path
import re
import sys

host = Path(sys.argv[1]).read_text()
helper = Path(sys.argv[2]).read_text()

def method(name):
    match = re.search(r"(bool|void) AutoPictureInPictureTabHelper::" + name + r"\(.*?\n}", helper, re.S)
    return match[0].replace("AutoPictureInPictureTabHelper::", "")

start = host.index("    const bool presenting = will_present")
update = host[host.index(";", start) + 1:host.index("    const bool newly_presented", start)]
end = host.index("  for (NSValue* key in [tabs_.allKeys copy])", start)
finish = host[host.rindex("   }\n  }\n", start, end) + len("   }\n  }\n"):end]

print("""
#include <cassert>
#include <optional>

namespace base {
using TimeTicks = int;
template<class T> struct WeakPtr {
  T* value = nullptr;
  T* get() const { return value; }
  explicit operator bool() const { return value; }
};
}

struct PictureInPictureWindowManager {
  static auto GetInstance() { static PictureInPictureWindowManager manager; return &manager; }
  bool IsInPictureInPicture() const;
};
struct AutoPictureInPictureTabHelper;
namespace content { using WebContents = AutoPictureInPictureTabHelper; }
struct AutoPictureInPictureTabHelper {
  static inline AutoPictureInPictureTabHelper* overlay = nullptr;
  bool ararat_departed_ = false, is_enter_auto_picture_in_picture_available_ = true;
  std::optional<bool> ararat_pane_visible_;
  bool ararat_media_card_request_ = false;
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
print(method("BeginAraratMediaCardRequest"), method("ShouldRejectAraratMediaCardEntry"))
print("""
};
bool PictureInPictureWindowManager::IsInPictureInPicture() const {
  return AutoPictureInPictureTabHelper::overlay != nullptr;
}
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
    assert(!h.first.ShouldRejectAraratMediaCardEntry());
    h.first.BeginAraratMediaCardRequest();
    h.second.MaybeEnterAutoPictureInPicture();
    assert(h.first.ShouldRejectAraratMediaCardEntry());
    assert(h.first.overlay == &h.second);
    assert(!h.first.ShouldRejectAraratMediaCardEntry());
    h.second.OnTabBecameActive();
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
