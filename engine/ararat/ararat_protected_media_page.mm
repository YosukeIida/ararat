// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_player_page.{h,mm}.
// Changes: no private API; a per-profile data store and a window that is never shown;
// WebKit is loaded on first use; http and https are blocked, and the
// browser answers for the media segments; the view shows one page, opens no window,
// downloads nothing, and only that page's own script is heard.

#include "ararat/core/ararat_protected_media_page.h"

#import <AppKit/AppKit.h>
#import <WebKit/WebKit.h>
#include <dlfcn.h>

#include <utility>

#include "ararat/core/ararat_protected_media_sites.h"
#include "base/memory/raw_ptr.h"
#include "base/strings/string_number_conversions.h"
#include "base/strings/sys_string_conversions.h"

namespace {

constexpr char kPlayerPage[] =
#include "ararat/core/ararat_protected_media_page.inc"
    ;
NSString* const kPlayerUrl = @"https://player.ararat.invalid/";
NSString* const kNoNetwork =
    @"[{\"trigger\":{\"url-filter\":\"^https?://\"},"
     "\"action\":{\"type\":\"block\"}}]";

}  // namespace

@interface ARProtectedMediaPage
    : NSObject <WKNavigationDelegate, WKScriptMessageHandler, WKUIDelegate,
                WKURLSchemeHandler>
- (instancetype)initWithClient:(ararat::ProtectedMediaPage::Client*)client identifier:(NSUUID*)identifier;
- (void)close;
- (void)post:(NSString*)json;
- (void)answer:(int)number with:(NSData*)bytes;
@end

@implementation ARProtectedMediaPage {
  raw_ptr<ararat::ProtectedMediaPage::Client> _client;
  NSWindow* __strong _window;
  WKWebView* __strong _view;
  NSMutableDictionary<NSNumber*, id<WKURLSchemeTask>>* __strong _tasks;
  int _lastTask;
  BOOL _opened;
}

- (instancetype)initWithClient:(ararat::ProtectedMediaPage::Client*)client identifier:(NSUUID*)identifier {
  if ((self = [super init])) {
    _client = client;
    _tasks = [NSMutableDictionary dictionary];
    NSURL* folder = [NSURL
        fileURLWithPath:[NSTemporaryDirectory()
                            stringByAppendingPathComponent:NSUUID.UUID
                                                               .UUIDString]];
    __weak ARProtectedMediaPage* weakSelf = self;
    [[NSClassFromString(@"WKContentRuleListStore") storeWithURL:folder]
        compileContentRuleListForIdentifier:@"no-network"
                     encodedContentRuleList:kNoNetwork
                          completionHandler:^(WKContentRuleList* rules,
                                              NSError* error) {
                            [NSFileManager.defaultManager
                                removeItemAtURL:folder
                                          error:nil];
                            [weakSelf openWithRules:rules identifier:identifier];
                          }];
  }
  return self;
}

- (void)openWithRules:(WKContentRuleList*)rules identifier:(NSUUID*)identifier {
  if (!_client) {
    return;
  }
  if (!rules) {
    _client->OnPageGone();
    return;
  }
  WKWebViewConfiguration* configuration =
      [[NSClassFromString(@"WKWebViewConfiguration") alloc] init];
  Class stores = NSClassFromString(@"WKWebsiteDataStore");
  WKWebsiteDataStore* store = nil;
  if (identifier) {
    if (@available(macOS 14.0, *)) {
      store = [stores dataStoreForIdentifier:identifier];
      if (![store.identifier isEqual:identifier]) {
        _client->OnPageGone();
        return;
      }
    }
  } else {
    store = [stores nonPersistentDataStore];
  }
  if (!store) {
    _client->OnPageGone();
    return;
  }
  configuration.websiteDataStore = store;
  configuration.mediaTypesRequiringUserActionForPlayback =
      WKAudiovisualMediaTypeNone;
  configuration.allowsAirPlayForMediaPlayback = NO;
  configuration.preferences.javaScriptCanOpenWindowsAutomatically = NO;
  configuration.preferences.inactiveSchedulingPolicy =
      WKInactiveSchedulingPolicyNone;
  [configuration.userContentController addContentRuleList:rules];
  [configuration.userContentController addScriptMessageHandler:self
                                                          name:@"ararat"];
  [configuration setURLSchemeHandler:self
                        forURLScheme:@(ararat::kProtectedMediaScheme)];
  const NSRect frame = NSMakeRect(0, 0, 1, 1);
  _view = [[NSClassFromString(@"WKWebView") alloc] initWithFrame:frame
                                                   configuration:configuration];
  _view.navigationDelegate = self;
  _view.UIDelegate = self;
  _window = [[NSWindow alloc] initWithContentRect:frame
                                        styleMask:NSWindowStyleMaskBorderless
                                          backing:NSBackingStoreBuffered
                                            defer:YES];
  _window.releasedWhenClosed = NO;
  _window.excludedFromWindowsMenu = YES;
  [_window.contentView addSubview:_view];
  [_view loadSimulatedRequest:[NSURLRequest
                                  requestWithURL:[NSURL
                                                     URLWithString:kPlayerUrl]]
           responseHTMLString:@(kPlayerPage)];
}

- (void)close {
  _client = nullptr;
  [_tasks removeAllObjects];
  [_view.configuration.userContentController
      removeScriptMessageHandlerForName:@"ararat"];
  _view.navigationDelegate = nil;
  _view.UIDelegate = nil;
  [_view removeFromSuperview];
  [_window close];
  _view = nil;
  _window = nil;
}

- (void)post:(NSString*)json {
  [_view callAsyncJavaScript:@"return receive(json)"
                   arguments:@{@"json" : json}
                     inFrame:nil
              inContentWorld:[NSClassFromString(@"WKContentWorld") pageWorld]
           completionHandler:nil];
}

- (void)answer:(int)number with:(NSData*)bytes {
  id<WKURLSchemeTask> task = _tasks[@(number)];
  [_tasks removeObjectForKey:@(number)];
  if (!task) {
    return;
  }
  if (!bytes) {
    [task didFailWithError:[NSError errorWithDomain:NSURLErrorDomain
                                               code:NSURLErrorCannotLoadFromNetwork
                                           userInfo:nil]];
    return;
  }
  NSMutableDictionary<NSString*, NSString*>* headers = [@{
    @"Content-Type" : @"audio/mp4",
    @"Content-Length" : @(bytes.length).stringValue,
  } mutableCopy];
  const BOOL ranged = [task.request valueForHTTPHeaderField:@"Range"] != nil;
  if (ranged) {
    headers[@"Content-Range"] =
        [NSString stringWithFormat:@"bytes 0-%lu/%lu", bytes.length - 1,
                                   bytes.length];
  }
  [task didReceiveResponse:[[NSHTTPURLResponse alloc]
                               initWithURL:task.request.URL
                                statusCode:ranged ? 206 : 200
                               HTTPVersion:@"HTTP/1.1"
                              headerFields:headers]];
  [task didReceiveData:bytes];
  [task didFinish];
}

- (void)webView:(WKWebView*)view
    startURLSchemeTask:(id<WKURLSchemeTask>)task {
  const int number = ++_lastTask;
  _tasks[@(number)] = task;
  NSURL* url = task.request.URL;
  NSString* range = [task.request valueForHTTPHeaderField:@"Range"];
  int generation = 0;
  size_t segment = 0;
  if (_client && url.path.length > 1 &&
      (!range || [range isEqualToString:@"bytes=0-"]) &&
      base::StringToInt(base::SysNSStringToUTF8(url.host), &generation) &&
      base::StringToSizeT(
          base::SysNSStringToUTF8([url.path substringFromIndex:1]),
          &segment)) {
    _client->OnSegmentRequested(number, generation, segment);
  } else {
    [self answer:number with:nil];
  }
}

- (void)webView:(WKWebView*)view
    stopURLSchemeTask:(id<WKURLSchemeTask>)task {
  NSNumber* number = [_tasks allKeysForObject:task].firstObject;
  if (number) {
    [_tasks removeObjectForKey:number];
    _client->OnSegmentCancelled(number.intValue);
  }
}

- (BOOL)isPlayer:(WKFrameInfo*)frame {
  return frame.mainFrame &&
         [frame.request.URL.absoluteString isEqualToString:kPlayerUrl];
}

- (void)userContentController:(WKUserContentController*)controller
      didReceiveScriptMessage:(WKScriptMessage*)message {
  if (_client && message.webView == _view && [self isPlayer:message.frameInfo] &&
      [message.world isEqual:[NSClassFromString(@"WKContentWorld") pageWorld]] &&
      [message.body isKindOfClass:NSString.class]) {
    _client->OnPageMessage(base::SysNSStringToUTF8(message.body));
  }
}

- (void)webView:(WKWebView*)view
    decidePolicyForNavigationAction:(WKNavigationAction*)action
                    decisionHandler:
                        (void (^)(WKNavigationActionPolicy))decisionHandler {
  const BOOL allowed =
      !_opened && action.targetFrame.mainFrame && !action.shouldPerformDownload &&
      [action.request.URL.absoluteString isEqualToString:kPlayerUrl];
  _opened = _opened || allowed;
  decisionHandler(allowed ? WKNavigationActionPolicyAllow
                          : WKNavigationActionPolicyCancel);
}

- (void)webView:(WKWebView*)view
    decidePolicyForNavigationResponse:(WKNavigationResponse*)response
                      decisionHandler:(void (^)(WKNavigationResponsePolicy))
                                          decisionHandler {
  decisionHandler(response.forMainFrame && response.canShowMIMEType
                      ? WKNavigationResponsePolicyAllow
                      : WKNavigationResponsePolicyCancel);
}

- (WKWebView*)webView:(WKWebView*)view
    createWebViewWithConfiguration:(WKWebViewConfiguration*)configuration
               forNavigationAction:(WKNavigationAction*)action
                    windowFeatures:(WKWindowFeatures*)features {
  return nil;
}

- (void)webView:(WKWebView*)view didFinishNavigation:(WKNavigation*)navigation {
  if (_client) {
    _client->OnPageReady();
  }
}

- (void)gone {
  if (_client) {
    _client->OnPageTerminated();
  }
}

- (void)webView:(WKWebView*)view
    didFailNavigation:(WKNavigation*)navigation
            withError:(NSError*)error {
  [self gone];
}

- (void)webView:(WKWebView*)view
    didFailProvisionalNavigation:(WKNavigation*)navigation
                       withError:(NSError*)error {
  [self gone];
}

- (void)webViewWebContentProcessDidTerminate:(WKWebView*)view {
  [self gone];
}

@end

namespace ararat {
namespace {

class WebKitPage : public ProtectedMediaPage {
 public:
  WebKitPage(Client* client, NSUUID* identifier)
      : page_([[ARProtectedMediaPage alloc] initWithClient:client identifier:identifier]) {}
  ~WebKitPage() override { [page_ close]; }

  void Post(const std::string& json) override {
    [page_ post:base::SysUTF8ToNSString(json)];
  }

  void AnswerSegment(int task, std::optional<std::string> bytes) override {
    [page_ answer:task
             with:bytes ? [NSData dataWithBytes:bytes->data()
                                         length:bytes->size()]
                        : nil];
  }

 private:
  ARProtectedMediaPage* __strong page_;
};

}  // namespace

bool LoadProtectedMediaWebKit() {
  if (!NSThread.isMainThread) return false;
  static void* webkit = dlopen("/System/Library/Frameworks/WebKit.framework/WebKit", RTLD_LAZY);
  if (!webkit) return false;
  static WKPreferences* preferences = [[NSClassFromString(@"WKPreferences") alloc] init];
  return preferences && NSClassFromString(@"WKWebsiteDataStore");
}

std::unique_ptr<ProtectedMediaPage> CreateProtectedMediaPage(
    ProtectedMediaPage::Client* client,
    const std::string& identifier) {
  NSUUID* uuid = identifier.empty() ? nil : [[NSUUID alloc] initWithUUIDString:base::SysUTF8ToNSString(identifier)];
  if (!LoadProtectedMediaWebKit() || (!identifier.empty() && !uuid)) {
    return nullptr;
  }
  return std::make_unique<WebKitPage>(client, uuid);
}

}  // namespace ararat
