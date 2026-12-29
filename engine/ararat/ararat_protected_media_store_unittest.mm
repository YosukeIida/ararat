#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>

#include "ararat/core/ararat_protected_media_page.h"
#include "base/test/multiprocess_test.h"
#include "base/test/test_timeouts.h"
#include "testing/gtest/include/gtest/gtest.h"
#include "testing/multiprocess_func_list.h"

namespace ararat {

MULTIPROCESS_TEST_MAIN(ListMediaStoresBeforePlayback) {
  @autoreleasepool {
    [NSApplication sharedApplication];
    if (!LoadProtectedMediaWebKit()) return 1;
    if (@available(macOS 14.0, *)) {
      __block bool listed = false;
      [NSClassFromString(@"WKWebsiteDataStore")
          fetchAllDataStoreIdentifiers:^(NSArray<NSUUID*>* identifiers) {
            listed = identifiers != nil && NSThread.isMainThread;
            CFRunLoopStop(CFRunLoopGetMain());
          }];
      CFRunLoopRunInMode(kCFRunLoopDefaultMode, 5, false);
      return listed ? 0 : 1;
    }
    return 1;
  }
}

using ProtectedMediaStoreTest = base::MultiProcessTest;

TEST_F(ProtectedMediaStoreTest, ListsStoresBeforeFirstPlayback) {
  if (@available(macOS 14.0, *)) {
    auto child = SpawnChild("ListMediaStoresBeforePlayback");
    ASSERT_TRUE(child.IsValid());
    int status = -1;
    ASSERT_TRUE(base::WaitForMultiprocessTestChildExit(child, TestTimeouts::action_timeout(),
                                                       &status));
    EXPECT_EQ(0, status);
  } else {
    GTEST_SKIP();
  }
}

}
