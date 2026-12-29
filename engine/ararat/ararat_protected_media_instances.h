#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_INSTANCES_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_INSTANCES_H_

#include <atomic>

namespace content {
class RenderFrame;
}

namespace ararat {

struct ProtectedMediaInstances {
  void (*bind)(content::RenderFrame*);
  std::atomic_int readers{0};
  std::atomic_int factories{0};
  std::atomic_int demuxers{0};
  std::atomic_int renderers{0};
  std::atomic_int key_systems{0};
  std::atomic_int cdm_factories{0};
};

inline ProtectedMediaInstances* g_media_instances_for_testing = nullptr;

template <std::atomic_int ProtectedMediaInstances::* field>
struct CountMediaInstance {
  CountMediaInstance() {
    if (g_media_instances_for_testing)
      ++(g_media_instances_for_testing->*field);
  }
  ~CountMediaInstance() {
    if (g_media_instances_for_testing)
      --(g_media_instances_for_testing->*field);
  }
  CountMediaInstance(const CountMediaInstance&) = delete;
  CountMediaInstance& operator=(const CountMediaInstance&) = delete;
};

}

#endif
