#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_TEST_COUNTS_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_TEST_COUNTS_H_

#include <cstddef>

namespace content {
class RenderFrameHost;
}

namespace ararat::protected_media_test {

struct Counts {
  size_t pages = 0;
  size_t cdms = 0;
  size_t sessions = 0;
  size_t pending = 0;
  size_t key_requests = 0;
  size_t key_timers = 0;
  size_t fetches = 0;
  size_t hosts = 0;
  size_t players = 0;

  bool operator==(const Counts&) const = default;
};

Counts ReadCounts(content::RenderFrameHost* frame);

}

#endif
