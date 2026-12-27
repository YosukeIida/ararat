#ifndef ARARAT_ARARAT_TAB_H_
#define ARARAT_ARARAT_TAB_H_

#import "ararat/core/public/ARTab.h"
#import "ararat/core/public/ARWindowHost.h"

namespace content {
class WebContents;
}
@class ARWindowHost;

NSDictionary* AraratCheckMouseInputRouter(content::WebContents* contents);
bool AraratCountsTabSyncForCheck();

@interface ARTab ()
@property(nonatomic) BOOL waitingForCloseBeforeUnload;
- (instancetype)initWithContents:(content::WebContents*)contents
                          liveId:(NSString*)liveId
                            host:(ARWindowHost*)host;
- (content::WebContents*)contents;
- (ARWindowHost*)ownerHost;
- (NSDictionary*)mediaSessionSnapshot;
- (BOOL)performMediaAction:(ARTabMediaAction)action generation:(uint64_t)generation;
- (void)setMuted:(BOOL)muted;
- (void)refresh;
- (void)audioStateChanged:(NSString*)field;
- (void)navigationFinished;
- (void)setNetworkError:(NSInteger)error;
- (void)rendererCrashed;
- (void)pageFocused;
- (BOOL)takePendingNavigation;
- (void)invalidate;
- (void)replaceContents:(content::WebContents*)contents;
- (void)invalidateSwitcherThumbnail;
- (void)reserveSwitcherThumbnail;
@end

@interface ARWindowHost (ARTabCommands)
- (void)activateTab:(ARTab*)tab commandId:(NSString*)commandId;
- (void)closeTab:(ARTab*)tab commandId:(NSString*)commandId;
- (void)setItemId:(NSString*)itemId forTab:(ARTab*)tab;
- (NSString*)itemIdForTab:(ARTab*)tab;
- (void)checkFlushHistoryForTab:(ARTab*)tab completion:(void (^)(BOOL))completion;
- (BOOL)isActiveTab:(ARTab*)tab;
- (BOOL)isVisibleSplitTab:(ARTab*)tab;
- (void)focusSplitTab:(ARTab*)tab;
- (void)noteNavigationForTab:(ARTab*)tab;
- (void)recordVisibilityTransitionForCheck;
- (BOOL)takePendingNavigationForTab:(ARTab*)tab;
- (void)tabMetadataChanged:(NSString*)field tab:(ARTab*)tab;
- (void)queueMediaSessionsChanged;
- (void)queuePasswordOfferChanged;
- (void)traceTabEvent:(NSString*)field tab:(ARTab*)tab;
- (BOOL)checkDialogHostForContents:(content::WebContents*)contents;
@end

#endif  // ARARAT_ARARAT_TAB_H_
