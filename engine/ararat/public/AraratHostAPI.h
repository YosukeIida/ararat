#ifndef ARARAT_PUBLIC_ARARAT_HOST_API_H_
#define ARARAT_PUBLIC_ARARAT_HOST_API_H_

#import <AppKit/AppKit.h>

NS_ASSUME_NONNULL_BEGIN

typedef NS_ENUM(NSInteger, ARTabMediaAction) {
  ARTabMediaActionPlay,
  ARTabMediaActionPause,
  ARTabMediaActionPrevious,
  ARTabMediaActionNext,
  ARTabMediaActionMute,
  ARTabMediaActionUnmute,
  ARTabMediaActionEnterPiP,
};

typedef NS_ENUM(NSInteger, ARPasswordsState) {
  ARPasswordsStateLoading,
  ARPasswordsStateReady,
  ARPasswordsStateFailed,
};

typedef NS_ENUM(NSInteger, ARTouchIDCheckOutcome) {
  ARTouchIDCheckOutcomeSuccess,
  ARTouchIDCheckOutcomeFailure,
  ARTouchIDCheckOutcomeUnresolved,
};

typedef NS_ENUM(NSInteger, ARPaneKeyCheckRoute) {
  ARPaneKeyCheckRoutePre,
  ARPaneKeyCheckRoutePost,
  ARPaneKeyCheckRouteRedispatch,
};

typedef NS_ENUM(NSInteger, ARArcHistoryImportStatus) {
  ARArcHistoryImportStatusImported,
  ARArcHistoryImportStatusUnreadable,
  ARArcHistoryImportStatusStoreUnavailable,
};

typedef struct {
  NSUInteger added;
  NSUInteger existing;
  NSUInteger expired;
} ARArcHistoryImportCounts;

typedef NS_ENUM(NSInteger, ARArcPasswordImportStatus) {
  ARArcPasswordImportStatusImported,
  ARArcPasswordImportStatusNoKey,
  ARArcPasswordImportStatusUnreadable,
  ARArcPasswordImportStatusUnsupportedVersion,
  ARArcPasswordImportStatusStoreUnavailable,
};

typedef struct {
  NSUInteger added;
  NSUInteger existing;
  NSUInteger conflicts;
  NSUInteger neverSaved;
  NSUInteger undecryptable;
  NSUInteger invalid;
} ARArcPasswordImportCounts;

typedef struct {
  NSUInteger syncTabsCalls;
  NSUInteger visibilityTransitions;
} ARTabSyncCounts;

@protocol ARPasswordRowAPI <NSObject>
@property(nonatomic, readonly, copy) NSString* rowID;
@property(nonatomic, readonly, copy) NSString* website;
@property(nonatomic, readonly, copy) NSString* username;
@end

NS_SWIFT_MAIN_ACTOR
@protocol ARPasswordsAPI <NSObject>
@property(nonatomic, readonly) BOOL enabled;
@property(nonatomic) BOOL offersToSave;
@property(nonatomic, readonly) BOOL showsFillAuthentication;
@property(nonatomic, readonly) BOOL authenticatesBeforeFilling;
@property(nonatomic, readonly) BOOL checkUsesFakeAuthentication;
@property(nonatomic, readonly) BOOL checkHadBiometricsAvailable;
- (BOOL)setManagerEnabled:(BOOL)enabled;
- (void)setAuthenticatesBeforeFilling:(BOOL)enabled
                          completion:(void (NS_SWIFT_MAIN_ACTOR ^)(BOOL changed))completion;
- (void)authenticate:(void (NS_SWIFT_MAIN_ACTOR ^)(BOOL authorized))completion;
- (void)cancelAuthentication;
- (void)snapshot:(void (NS_SWIFT_MAIN_ACTOR ^)(ARPasswordsState state, NSArray<id<ARPasswordRowAPI>>* rows))completion;
- (void)setChangedHandler:(nullable void (NS_SWIFT_MAIN_ACTOR ^)(void))handler;
- (BOOL)addWebsite:(NSString*)website username:(NSString*)username
          password:(const unichar*)password length:(NSUInteger)length;
- (BOOL)editRow:(NSString*)rowID username:(NSString*)username
       password:(const unichar* _Nullable)password length:(NSUInteger)length;
- (BOOL)deleteRow:(NSString*)rowID;
// The borrowed password buffer is cleared as soon as completion returns.
- (void)revealRow:(NSString*)rowID
       completion:(void (NS_SWIFT_MAIN_ACTOR ^)(const unichar* _Nullable password, NSUInteger length))completion NS_SWIFT_DISABLE_ASYNC;
// `loginData` is one Arc profile's "Login Data". It is copied before reading;
// the key comes from the "Arc Safe Storage" Keychain item, so macOS asks the
// user first. Passwords never cross this API; only counts do.
- (BOOL)checkWriteArcFixture:(NSString*)path;
- (void)importArcPasswordsFrom:(NSString*)loginData
                    completion:(void (NS_SWIFT_MAIN_ACTOR ^)(ARArcPasswordImportStatus status,
                                                             ARArcPasswordImportCounts counts))completion;
- (void)invalidate;
@optional
@property(nonatomic, readonly) BOOL checkTouchIDWasActivated;
@property(nonatomic, readonly) BOOL checkTouchIDConsumedPrompt;
- (BOOL)checkStartTouchID;
- (BOOL)checkArmTouchID:(ARTouchIDCheckOutcome)outcome;
- (BOOL)checkEnableTouchIDFillPreference;
@end

typedef struct {
  NSUInteger generation;
  BOOL isUpdate;
} ARPasswordOfferState;

@protocol ARCheckPageAPI <NSObject>
@property(nonatomic, readonly, nullable) NSView* view;
- (NSDictionary<NSString*, id>*)checkMouseInputRouter;
@end

@protocol ARTabAPI <ARCheckPageAPI>
@property(nonatomic, readonly) BOOL translationSuppressed;
@property(nonatomic, readonly, nullable) NSString* translationDocument;
@property(nonatomic, readonly, nullable) NSString* translationSourceLanguage;
- (void)beginTranslation:(NSString*)generation document:(NSString*)document source:(NSString*)source
              completion:(void (^)(BOOL started))completion NS_SWIFT_NAME(beginTranslation(_:document:source:completion:));
- (void)takeTranslationBatch:(NSString*)generation completion:(void (^)(NSString* _Nullable json))completion
    NS_SWIFT_NAME(takeTranslationBatch(_:completion:));
- (void)applyTranslation:(NSString*)generation request:(NSString*)request text:(NSString*)text
              completion:(void (^)(BOOL applied))completion NS_SWIFT_NAME(applyTranslation(_:request:text:completion:));
- (void)restoreTranslation:(NSString*)generation;
@property(nonatomic, readonly, copy) NSString* liveId;
@property(nonatomic, copy, nullable) NSString* itemId;
@property(nonatomic, readonly, copy) NSString* title;
@property(nonatomic, readonly, copy) NSString* url;
@property(nonatomic, readonly, nullable) NSString* registrableDomain;
@property(nonatomic, readonly, nullable) NSImage* favicon;
- (NSDictionary<NSString*, id>*)checkFaviconState;
@property(nonatomic, readonly) BOOL isLoading;
@property(nonatomic, readonly) BOOL audible;
@property(nonatomic, readonly) BOOL audioMuted;
@property(nonatomic, readonly) BOOL capturingMedia;
@property(nonatomic, readonly) NSUInteger navigationCount;
@property(nonatomic, readonly) NSUInteger entryCount;
@property(nonatomic, readonly) BOOL canGoBack;
@property(nonatomic, readonly) BOOL crashed;
@property(nonatomic, readonly) NSInteger networkError;
- (void)reload;
- (void)focus;
- (void)checkFlushHistory:(void (^)(BOOL written))completion;
- (void)captureSnapshot:(void (^)(NSImage* _Nullable image))completion;
- (void)captureSwitcherThumbnailForReserve:(BOOL)reserve
                                    retry:(BOOL)retry
                               completion:(BOOL (^)(NSImage* _Nullable image, NSNumber* _Nullable retryDelay))completion;
- (void)checkStopSwitcherNavigation;
- (void)activateWithCommandId:(NSString*)commandId;
- (void)closeWithCommandId:(NSString*)commandId;
- (BOOL)sendCheckMouseMoved:(NSEvent*)event;
- (BOOL)checkCrashRenderer;
- (void)prepareCheckBeforeUnload;
- (BOOL)checkHasBeforeUnload;
- (void)focusCheckPage;
- (void)openCheckPopup;
- (void)probeCheckOpener;
- (BOOL)checkOpenerAlive;
- (void)closeCheckPopup;
- (void)checkFocusExtensionWindow;
- (void)checkPrepareExtensionFocus;
- (void)checkPrepareExtensionWindows;
- (void)checkReportExtensionWindow;
- (void)checkReloadExtensionWindow;
- (void)checkExtensionPopupWindow:(BOOL)remove;
- (void)checkOpenActionPopup;
- (void)checkStartWebStoreFixture:(void (^)(BOOL started))completion;
- (NSDictionary<NSString*, id>*)checkHttpWarningButton:(BOOL)proceed;
- (BOOL)checkIsDialogActive;
- (BOOL)checkDialogHostIsOurs;
- (BOOL)checkAcceptJavaScriptDialog:(NSString*)text;
- (BOOL)checkCancelJavaScriptDialog;
- (void)checkRunJavaScriptDialog:(NSInteger)dialog;
- (void)checkDialogResults:(void (^)(NSString*))completion;
- (void)checkScreenWebAuthn:(BOOL)create;
- (BOOL)checkScreenAddress:(BOOL)seed;
- (void)checkScreenFocusAddress;
- (NSDictionary<NSString*, id>*)checkProtocol:(NSString*)scheme launch:(BOOL)launch;
- (BOOL)checkCloseModalDialogs;
- (BOOL)checkCancelScreenDialog:(NSWindow*)window;
- (NSUInteger)checkPermissionShownCount;
- (BOOL)checkPermissionDecision:(NSInteger)decision;
- (NSDictionary<NSString*, id>*)checkPermissionBlockButton;
- (BOOL)checkPermissionWidgetVisible;
- (NSDictionary<NSString*, id>*)checkPermissionWidgetState;
- (BOOL)checkPermissionPending;
- (void)checkRequestPermission:(NSInteger)request;
- (void)checkActivateSplitPane;
- (void)checkPermissionResults:(void (^)(NSString*))completion;
- (BOOL)checkAutofillBubble:(BOOL)card decline:(BOOL)decline;
- (NSDictionary<NSString*, id>*)checkAutofillState;
- (void)checkRefreshAutofillData;
- (void)checkAutofillAction:(NSInteger)action;
- (BOOL)checkFillPasswordFixture:(void (^)(NSString*))completion;
- (BOOL)checkSubmitPasswordFixture;
- (BOOL)checkStartPasswordConfirmation:(void (^)(NSString*))completion;
@property(nonatomic, readonly) ARPasswordOfferState passwordOffer;
- (BOOL)reopenPasswordOffer:(NSUInteger)generation;
- (NSInteger)checkPasswordPromptState;
- (nullable NSWindow*)checkPasswordPromptWindow;
- (BOOL)checkPasswordPromptAction:(NSString*)action;
- (NSInteger)checkPasswordPromptNotNowCount;
- (BOOL)checkHasPasswordPrompt;
- (void)checkFullscreenRequest:(BOOL)enter;
- (void)checkFullscreenElement:(void (^)(BOOL))completion;
- (BOOL)checkPipAudible;
- (void)checkPipPlayback:(void (^)(NSString*))completion;
- (void)checkKeyboardScript:(NSInteger)script completion:(void (^)(NSString*))completion;
- (BOOL)checkKeyboardIME;
- (NSArray<NSDictionary<NSString*, id>*>*)checkKeyboardIMEState;
- (NSDictionary<NSString*, id>*)checkNavigationState;
- (void)checkStartBackgroundFind:(NSString*)text;
- (NSDictionary<NSString*, id>*)checkBackgroundFindState;
- (BOOL)checkHoldFindReply:(NSString*)text;
- (BOOL)checkHeldFindTargetAlive;
- (NSDictionary<NSString*, id>*)checkDeliverHeldFindReply;
@optional
- (BOOL)checkTouchIDFixture:(NSString*)url
                      focus:(BOOL)focus
                 completion:(void (NS_SWIFT_MAIN_ACTOR ^)(NSString*))completion;
- (BOOL)checkTouchIDPasswordSuggestion:(NSString*)url accept:(BOOL)accept;
@end

typedef NS_ENUM(NSInteger, ARPeekActivation) {
  ARPeekActivationPrimaryClick,
  ARPeekActivationShiftClick,
  ARPeekActivationContextMenu,
};

typedef NS_ENUM(NSInteger, ARPeekRouting) {
  ARPeekRoutingUnhandled,
  ARPeekRoutingRegular,
  ARPeekRoutingPrivateBrowsing,
  ARPeekRoutingForegroundTab,
};

@protocol ARPeekAPI <ARCheckPageAPI>
@property(nonatomic, readonly, copy) NSString* security;
@property(nonatomic, readonly) double loadProgress;
@property(nonatomic, readonly, copy) NSString* liveId;
@property(nonatomic, readonly, copy) NSString* title;
@property(nonatomic, readonly, copy) NSString* url;
@property(nonatomic, readonly) BOOL sourceValid;
@property(nonatomic, readonly) BOOL canGoBack;
@property(nonatomic, readonly) BOOL canGoForward;
@property(nonatomic, readonly) BOOL failed;
@property(nonatomic, readonly) BOOL readyForFocus;
@property(nonatomic, readonly) BOOL hasModalDialog;
@property(nonatomic, readonly) BOOL showsOpenAsTabHint;
- (NSDictionary<NSString*, id>*)checkPrintPreviewInputRouter;
- (void)setPresented:(BOOL)presented;
- (void)focus;
- (BOOL)focusPageReverse:(BOOL)reverse NS_SWIFT_NAME(focusPage(reverse:));
- (void)restoreSourceFocus;
- (void)goBack;
- (void)goForward;
- (void)reload;
- (void)requestClose:(void (NS_SWIFT_MAIN_ACTOR ^)(BOOL accepted))completion NS_SWIFT_DISABLE_ASYNC;
- (BOOL)promoteToItem:(NSString*)itemId NS_SWIFT_NAME(promote(toItem:));
@end

typedef NS_ENUM(NSInteger, ARProfileDeletionPhase) {
  ARProfileDeletionPhasePreparing,
  ARProfileDeletionPhaseDownloads,
  ARProfileDeletionPhaseBeforeUnload,
  ARProfileDeletionPhaseDeleting,
};

typedef NS_ENUM(NSInteger, ARProfileDeletionResult) {
  ARProfileDeletionResultCompleted,
  ARProfileDeletionResultCancelled,
  ARProfileDeletionResultFailed,
  ARProfileDeletionResultBlocked,
};

@protocol ARMediaStoreCheckAPI <NSObject>
- (void)checkMediaStore:(NSString*)step reply:(void (NS_SWIFT_MAIN_ACTOR ^)(BOOL))reply;
@end

@protocol ARProfileDeletionAPI <NSObject>
- (void)configureBlocked:(NSArray<NSString*>*)directories pending:(nullable NSString*)pending fallback:(nullable NSString*)fallback
  checkpointForCheck:(nullable NSString*)checkpoint;
- (void)cancelBlockedDirectory:(NSString*)directory
                     keepState:(BOOL (NS_SWIFT_MAIN_ACTOR ^)(BOOL registered))keepState
                    completion:(void (NS_SWIFT_MAIN_ACTOR ^)(NSString* _Nullable error))completion;
- (NSArray<NSString*>*)regularDirectories;
- (void)reconcileReusedDirectories:(NSArray<NSString*>*)confirmed
                             commit:(BOOL (NS_SWIFT_MAIN_ACTOR ^)(NSArray<NSString*>*))commit;
- (void)deleteDirectory:(NSString*)directory fallback:(NSString*)fallback
                 resume:(BOOL)resume begin:(BOOL (NS_SWIFT_MAIN_ACTOR ^)(void))begin
               progress:(void (NS_SWIFT_MAIN_ACTOR ^)(ARProfileDeletionPhase))progress
             completion:(void (NS_SWIFT_MAIN_ACTOR ^)(ARProfileDeletionResult result, NSString* _Nullable error))completion;
- (void)cancel;
@end

@protocol ARWindowHostAPI;

@protocol ARWindowHostDelegate <NSObject>
- (NSView*)pageCardForWindowHost:(id<ARWindowHostAPI>)host;
- (void)windowHost:(id<ARWindowHostAPI>)host
    didReceiveTransaction:(NSDictionary<NSString*, id>*)transaction;
- (void)windowHost:(id<ARWindowHostAPI>)host showProfile:(NSString*)profile;
- (void)windowHostClosingAllCancelled:(id<ARWindowHostAPI>)host;
- (void)windowHostBrowsersOnlyClosed:(id<ARWindowHostAPI>)host;
- (void)windowHostWillBeginClosing:(id<ARWindowHostAPI>)host;
- (void)windowHost:(id<ARWindowHostAPI>)host pageFullscreenChanged:(BOOL)fullscreen;
- (void)windowHost:(id<ARWindowHostAPI>)host windowFullscreenChanged:(BOOL)fullscreen;
- (void)windowHost:(id<ARWindowHostAPI>)host performWorkspaceCommand:(NSString*)command;
- (void)windowHost:(id<ARWindowHostAPI>)host updateFindBar:(NSDictionary<NSString*, id>*)state;
- (BOOL)findBarHasFocusForWindowHost:(id<ARWindowHostAPI>)host;
- (void)windowHost:(id<ARWindowHostAPI>)host findPageRectChanged:(NSRect)rect;
@optional
- (BOOL)windowHost:(id<ARWindowHostAPI>)host showToast:(NSString*)message;
- (nullable NSMenuItem*)pageTranslationItemForWindowHost:(id<ARWindowHostAPI>)host;
- (BOOL)windowHost:(id<ARWindowHostAPI>)host performTabSwitcherKeyEquivalent:(NSEvent*)event;
- (void)windowHost:(id<ARWindowHostAPI>)host
    savedFaviconsChangedForProfile:(NSString*)directory
                     changedHosts:(NSSet<NSString*>*)hosts;
- (void)windowHost:(id<ARWindowHostAPI>)host captureSwitcherThumbnailsForTabs:(NSArray<id<ARTabAPI>>*)tabs;
- (void)windowHost:(id<ARWindowHostAPI>)host reserveSwitcherThumbnailForTab:(id<ARTabAPI>)tab afterDelay:(NSTimeInterval)delay;
- (void)windowHost:(id<ARWindowHostAPI>)host switcherThumbnailTrace:(NSDictionary<NSString*, id>*)event;
- (void)windowHost:(id<ARWindowHostAPI>)host invalidateSwitcherThumbnailForTab:(id<ARTabAPI>)tab;
- (nullable NSString*)windowHost:(id<ARWindowHostAPI>)host windowTitleForPresentedPage:(nullable NSString*)pageTitle;
- (void)tabCloseCancelled:(NSString*)itemId commandId:(NSString*)commandId;
- (BOOL)windowHost:(id<ARWindowHostAPI>)host takeLittleWindowFocus:(BOOL)reverse;
- (BOOL)isLittleWindowForWindowHost:(id<ARWindowHostAPI>)host;
- (void)windowHost:(id<ARWindowHostAPI>)host openLittleLink:(NSString*)url
          navigate:(NSString* _Nullable (^)(id<ARWindowHostAPI> destination, NSString* _Nullable item))navigate;
- (BOOL)shiftClickPeekEnabledForWindowHost:(id<ARWindowHostAPI>)host;
- (BOOL)windowHost:(id<ARWindowHostAPI>)host allowsAutomaticPeekFromTab:(id<ARTabAPI>)tab;
- (ARPeekRouting)windowHost:(id<ARWindowHostAPI>)host routePeekFromTab:(id<ARTabAPI>)tab
                activation:(ARPeekActivation)activation crossSite:(BOOL)crossSite destination:(NSString*)destination;
- (BOOL)windowHost:(id<ARWindowHostAPI>)host takeFocusFromPeek:(id<ARPeekAPI>)peek reverse:(BOOL)reverse
    NS_SWIFT_NAME(windowHost(_:takeFocusFromPeek:reverse:));
- (BOOL)windowHost:(id<ARWindowHostAPI>)host retainPeek:(id<ARPeekAPI>)peek source:(id<ARTabAPI>)source;
- (BOOL)windowHost:(id<ARWindowHostAPI>)host revealTab:(id<ARTabAPI>)tab;
- (void)windowHost:(id<ARWindowHostAPI>)host discardQuitTab:(id<ARTabAPI>)tab;
- (void)peekStateChangedForWindowHost:(id<ARWindowHostAPI>)host;
- (void)siteStateChangedForWindowHost:(id<ARWindowHostAPI>)host;
- (void)windowHost:(id<ARWindowHostAPI>)host spotifyPlayback:(NSString*)status forTab:(id<ARTabAPI>)tab
    NS_SWIFT_NAME(windowHost(_:spotifyPlayback:forTab:));
- (void)mediaSessionsChangedForWindowHost:(id<ARWindowHostAPI>)host;
- (void)extensionActionsChangedForWindowHost:(id<ARWindowHostAPI>)host;
- (void)windowHost:(id<ARWindowHostAPI>)host downloadsChanged:(NSArray<NSDictionary<NSString*, id>*>*)items newDownload:(nullable NSString*)identifier flight:(BOOL)flight;
- (void)windowHost:(id<ARWindowHostAPI>)host pageDialogDim:(NSString*)identifier
        container:(nullable NSView*)container frame:(NSRect)frame visible:(BOOL)visible;
- (BOOL)windowHost:(id<ARWindowHostAPI>)host shouldOpenCommand:(NSString*)commandId itemId:(NSString*)itemId;
- (void)windowHost:(id<ARWindowHostAPI>)host prepareCloseHandoff:(void (^)(BOOL ready))completion;
- (BOOL)windowHost:(id<ARWindowHostAPI>)host installSplitMeasurement:(NSUInteger)count;
- (BOOL)windowHost:(id<ARWindowHostAPI>)host dragSplitMeasurement:(CGFloat)delta finished:(BOOL)finished;
@end

@protocol ARWindowHostAPI <NSObject>
// A missing site setting is NSNull; allowed includes valid mixed geolocation values.
// The blocked flag includes cookie and policy blocks, but excludes automatic downloads and storage access.
// An embargo alone does not count as a site-specific block until content is refused.
// Security and certificates use the visible entry and can differ from the committed origin while navigating; error includes Safe Browsing.
// Closing after a change drops the reload hint; focus and navigation recreate PageInfo and record its open metrics.
// Swift wrappers and focused bridge tests are left to the UI integration.
- (NSDictionary<NSString*, id>*)siteState;
- (BOOL)changeSitePermission:(NSDictionary<NSString*, id>*)request;
- (void)closeSiteControls;
// Capture completions are asynchronous; devtoolsBusy includes an existing capture.
- (void)captureFullPageForDocument:(NSString*)document completion:(void (^)(NSData* _Nullable png, NSString* _Nullable error))completion;
// The rectangle uses the focused page's contents->GetNativeView() points, with the origin at its top left.
- (void)captureRegion:(NSRect)rect document:(NSString*)document completion:(void (^)(NSData* _Nullable png, NSString* _Nullable error))completion;
- (NSArray<NSDictionary<NSString*, id>*>*)downloads;
- (BOOL)performDownloadAction:(NSString*)action identifier:(NSString*)identifier;
- (NSArray<NSDictionary<NSString*, id>*>*)extensionActions;
- (NSArray<NSDictionary<NSString*, id>*>*)extensionActionsWithIconSize:(NSUInteger)size;
- (NSString*)setExtensionPinned:(NSString*)identifier pinned:(BOOL)pinned;
// Open the returned URL through the shown space's existing new-tab command path.
- (nullable NSString*)extensionManagementURL:(NSString*)identifier;
// Completion is asynchronous. Chrome's browser-modal fallback requires VM verification.
// Report-abuse and setUninstallURL tabs require VM verification in the hosted window.
- (void)removeExtension:(NSString*)identifier completion:(void (^)(NSString* result, NSString* detail))completion;
- (void)setExtensionAnchor:(NSRect)rect;
- (void)runExtensionAction:(NSString*)identifier;
- (BOOL)checkIsExtensionAppPopup;
- (void)checkExtensionAction:(NSInteger)command;
- (NSDictionary<NSString*, id>*)checkExtensionActionState;
- (NSDictionary<NSString*, id>*)checkExtensionActionPopup;
- (void)checkDismissExtensionActionPopup;
- (void)checkOpenDevTools;
- (void)checkCloseDevTools;
- (NSDictionary<NSString*, id>*)checkDevToolsState;
- (NSDictionary<NSString*, id>*)checkPagePresentation:(NSString*)liveId;
- (NSDictionary<NSString*, id>*)checkDevToolsTabState:(NSString*)liveId;
- (BOOL)checkSetDevToolsDocked:(BOOL)docked;
- (NSUInteger)checkDevToolsHostCount;
- (void)checkNewTabPage:(void (^)(BOOL ready, BOOL hasCustomizeButton))completion;
- (BOOL)checkStoragePressure;
- (BOOL)checkAutoSignInToast;
- (BOOL)checkCopyCommand:(NSString*)command menu:(NSMenu*)menu;
- (BOOL)checkInspectElement;
- (BOOL)checkFocusDevTools;
- (void)checkDevToolsFrontend:(void (^)(NSString*))completion;
@property(nonatomic, weak, nullable) id<ARWindowHostDelegate> delegate;
- (NSWindow*)window;
- (BOOL)hasBrowser;
- (void)activateBrowser;
- (BOOL)isClosing;
- (BOOL)setProfileDirectory:(NSString*)directory;
- (BOOL)setClosePresentationProfile:(NSString*)directory;
- (NSString*)profileDirectory;
- (BOOL)hasProfileDirectory:(NSString*)directory;
- (BOOL)hasBrowserForProfile:(NSString*)directory;
- (BOOL)isClosingAll;
- (BOOL)hasPendingCloseBeforeUnload;
- (void)checkCreateRestoreBrowser;
- (void)duplicateSessionStorage:(NSString*)source destination:(NSString*)destination profile:(NSString*)profile
                           url:(NSString*)url stamp:(uint64_t)stamp NS_SWIFT_NAME(duplicateSessionStorage(_:destination:profile:url:stamp:));
- (BOOL)openURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId;
- (BOOL)openExternalURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId untrusted:(BOOL)untrusted;
- (BOOL)openURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId profile:(NSString*)profile external:(BOOL)external untrusted:(BOOL)untrusted historyStamp:(uint64_t)stamp;
- (BOOL)openBackgroundURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId profile:(NSString*)profile historyStamp:(uint64_t)stamp;
- (BOOL)cancelPendingOpen:(NSString*)commandId;
- (NSArray*)tabs;
- (void)discardProfileTab:(NSString*)liveId;
- (NSArray<NSDictionary<NSString*, id>*>*)mediaSessions;
- (BOOL)performMediaAction:(ARTabMediaAction)action liveId:(NSString*)liveId generation:(uint64_t)generation;
- (void)setTabMuted:(BOOL)muted itemId:(NSString*)itemId;
- (BOOL)hasActiveTab;
- (void)setWorkspacePageHidden:(BOOL)hidden;
- (void)refreshPeekPreferences;
- (void)refreshWorkspaceWindowTitle;
- (void)setWorkspaceRemote:(BOOL)remote;
- (BOOL)setSplitFrames:(NSDictionary<NSString*, NSValue*>*)frames frozen:(BOOL)frozen;
- (ARTabSyncCounts)checkTabSyncCounts;
- (BOOL)transferTab:(id<ARTabAPI>)tab commandId:(NSString*)commandId;
- (BOOL)handoffTab:(id<ARTabAPI>)tab activate:(BOOL)activate;
// U27h: a page-only Little Window in this host's profile Browser, at an AppKit screen frame.
// NO when the profile's Browser is not in this host; the caller keeps the current window.
- (BOOL)openLittleWindow:(NSString*)url profile:(NSString*)profile frame:(NSRect)frame external:(BOOL)external untrusted:(BOOL)untrusted;
- (void)prepareTransferProfile:(NSString*)profile;
- (BOOL)checkMoveTab:(id<ARTabAPI>)tab toHost:(id<ARWindowHostAPI>)destination;
- (nullable NSDictionary<NSString*, id>*)navigationTarget;
- (BOOL)navigateURL:(NSString*)url target:(NSDictionary<NSString*, id>*)target;
- (BOOL)focusLittleWindowPageReverse:(BOOL)reverse NS_SWIFT_NAME(focusLittleWindowPage(reverse:));
- (BOOL)navigateLittleWindow:(NSString*)url;
- (void)findAction:(NSString*)action text:(NSString*)text selection:(NSRange)selection liveId:(NSString*)liveId profile:(NSString*)profile;
- (nullable NSString*)activeItemId;
- (BOOL)runCommand:(NSString*)command;
- (nullable NSString*)currentSiteDomain;
- (nullable NSString*)favoriteIconText:(NSString*)url;
- (BOOL)faviconForPageURL:(NSString*)url
        profileDirectory:(NSString*)directory
               completion:(void (^)(NSImage* _Nullable))completion
    NS_SWIFT_NAME(favicon(forPageURL:profileDirectory:completion:));
- (void)importArcHistoryFrom:(NSString*)arcDirectory
             profileDirectory:(NSString*)directory
                 createProfile:(BOOL)createProfile
                   completion:(void (NS_SWIFT_MAIN_ACTOR ^)(ARArcHistoryImportStatus status,
                                                            ARArcHistoryImportCounts counts))completion
    NS_SWIFT_NAME(importArcHistory(from:profileDirectory:createProfile:completion:));
- (void)importArcFaviconsFrom:(NSString*)arcDirectory
             profileDirectory:(NSString*)directory
                     pageURLs:(NSArray<NSString*>*)pageURLs
                     backfill:(BOOL)backfill
                   completion:(void (NS_SWIFT_MAIN_ACTOR ^)(BOOL))completion
    NS_SWIFT_NAME(importArcFavicons(from:profileDirectory:pageURLs:backfill:completion:));
- (void)checkFaviconHistoryRowsForPageURLs:(NSArray<NSString*>*)urls
                         profileDirectory:(NSString*)directory
                               completion:(void (NS_SWIFT_MAIN_ACTOR ^)(NSInteger))completion
    NS_SWIFT_NAME(checkFaviconHistoryRows(forPageURLs:profileDirectory:completion:));
- (double)checkZoomLevel;
- (NSDictionary<NSString*, id>*)checkSiteClearResults;
- (void)close;
- (void)installCheckDialogFactory;
- (void)expectCheckDialogs:(NSUInteger)limit;
- (BOOL)checkDialogIntegrity;
- (NSUInteger)checkDialogCount;
- (void)configureProfileCloseCheck:(NSUInteger)cancelDialog;
- (NSDictionary<NSString*, id>*)checkProfileCloseState;
- (NSArray<NSNumber*>*)checkClosingEvents;
- (BOOL)checkTryingToQuit;
- (NSUInteger)checkStockBrowsers;
- (NSDictionary<NSString*, id>*)checkPictureInPictureWindow;
- (NSUInteger)checkBrowserViews;
- (void)checkNavigate:(NSString*)url disposition:(NSString*)disposition;
- (NSDictionary<NSString*, NSNumber*>*)checkWebStoreRegistry:(NSString*)identifier;
- (void)checkCloseWebStoreTab;
- (void)checkReadWebStoreWorker:(NSString*)identifier;
- (void)checkWebStoreFixtureProof:(NSString*)identifier completion:(void (^)(BOOL valid))completion;
- (NSDictionary<NSString*, NSNumber*>*)checkPasswordGates;
- (void)checkCreateDeferredBrowsers;
- (void)checkMenuCommand:(BOOL)newWindow;
- (BOOL)checkFocusSearch;
- (NSDictionary<NSString*, id>*)checkEmptyMenuValidation;
- (NSDictionary<NSString*, id>*)checkEmptySessionRestore;
- (void)checkEnsureEmptyBrowser;
- (void)checkCloseAllTabs;
- (void)checkOpenURLs;
- (NSString*)checkOpenLinkNewWindowTitle;
- (NSDictionary<NSString*, id>*)checkProfileState;
- (void)checkCookieIsolation;
- (NSDictionary<NSString*, id>*)checkCookieState;
- (void)checkCloseTabsForProfile:(NSString*)profile;
- (void)checkActivateShownProfile;
- (void)checkCreateIncognito;
- (void)checkNewTab;
- (void)checkNewWindow;
- (void)checkNewIncognitoWindow;
- (void)checkSavePage;
- (void)checkNavigateOffTheRecord;
- (NSDictionary<NSString*, id>*)checkFullscreenState;
- (void)checkFullscreenAction:(NSInteger)action;
- (void)forceReload;
- (BOOL)isPrivateWindow;
- (BOOL)checkRefuseOpenWithoutBrowser;
- (BOOL)checkRoutingDomain;
- (int)checkInProgressDownloadCount;
- (BOOL)prepareCheckDownload;
- (NSString*)prepareDownloadsCheckDirectory:(NSString*)name;
// Check-only: this profile's download prefs — "directory" (DownloadPrefs::DownloadPath, which
// follows the pref and falls back to the default folder), "prompt" and "private". The downloads
// checks read it, and so does `settings-general` (P5b): the pane's folder and switch are only
// proved to reach Chromium by reading them back here.
- (NSDictionary<NSString*, id>*)downloadsCheckSettings;
- (void)resolveSearchURL:(NSString*)text completion:(void (^)(NSString* _Nullable))completion;
- (void)querySearchSuggestions:(NSString*)text completion:(void (^)(NSArray<NSDictionary<NSString*, NSString*>*>*))completion;
- (void)cancelSearchSuggestions;
- (BOOL)checkUseSearchSuggestionFixture:(uint16_t)port;
- (void)queryHistory:(NSString*)text completion:(void (^)(NSArray<NSDictionary<NSString*, id>*>*))completion;
- (void)checkKeyboardCommand:(NSString*)command;
- (BOOL)checkPaneKeyEquivalent:(NSEvent*)event route:(ARPaneKeyCheckRoute)route;
- (void)checkSetFindPasteboard:(NSString*)text;
- (BOOL)checkCloseFindEnabled;
- (NSUInteger)checkPageOnlySaveCount;
- (BOOL)checkReplaceActiveForKeyboard;
- (BOOL)checkKeyboardAccelerator:(BOOL)action;
- (BOOL)checkKeyboardDevTools;
- (BOOL)checkReassignInactiveAction;
- (BOOL)checkReassignProbeCommand:(BOOL)collision;
- (BOOL)checkReassignedAction;
- (BOOL)checkShortcutActivation;
- (BOOL)checkViewlessBubbleAnchor;
- (NSDictionary<NSString*, id>*)checkViewlessBubbleAnchorGeometry;
- (void)checkShowViewlessBubble:(NSInteger)kind;
- (NSDictionary<NSString*, id>*)checkViewlessBubbleState;
- (void)checkCloseViewlessBubble;
@end

#ifdef __cplusplus
extern "C" {
#endif
__attribute__((visibility("default")))
id<ARWindowHostAPI> AraratWindowHostCreate(NSView* contentView, NSString* windowId);
__attribute__((visibility("default")))
void AraratStartMeasure(id<ARWindowHostAPI> host, NSString* scenario);
__attribute__((visibility("default")))
NSString* _Nullable AraratUserDataDirectory(void);
__attribute__((visibility("default")))
NSString* _Nullable AraratNonMenuShortcutHolder(NSEvent* event);
__attribute__((visibility("default")))
void AraratPurgeTabHistory(NSString* profile, NSString* itemId, uint64_t changedAt, void (^completion)(BOOL ok));
__attribute__((visibility("default")))
void AraratFinishCrashRecovery(void);
__attribute__((visibility("default")))
NSDictionary* AraratCheckCrashState(NSString* profile);
// U27w: Settings › Websites. The app's synced core record is the source of the seven
// per-permission defaults; applying it writes every regular profile's HostContentSettingsMap
// default now and for a profile added later. A private profile inherits through Chromium. The
// core record refuses a value its kind cannot take as a default (camera and microphone take no
// Allow; pop-ups and sound take no Ask), so this call receives only accepted defaults.
__attribute__((visibility("default")))
void AraratApplySiteDefaults(NSDictionary<NSString*, NSString*>* defaults);
// One entry per stored user exception of the eight kinds: profile directory, origin, kind and
// the permission-setting dictionary the site snapshot uses. Policy, extension, one-time and
// default (wildcard) entries are not listed.
__attribute__((visibility("default")))
NSArray<NSDictionary<NSString*, id>*>* AraratSiteExceptions(void);
// Writes one origin's exception of one kind in one profile; a nil setting resets that kind.
__attribute__((visibility("default")))
BOOL AraratSetSiteException(NSString* profile, NSString* origin, NSString* kind,
                            NSDictionary<NSString*, id>* _Nullable setting);
// Clears the site's cookies, storage and cache for its registrable domain in one profile (W3):
// one BrowsingDataRemover task with a domain filter. The reply is the failed data types bitmask,
// not a count, and is always called.
__attribute__((visibility("default")))
void AraratClearSiteData(NSString* profile, NSString* origin, void (^completion)(uint64_t failedDataTypes));
__attribute__((visibility("default")))
void AraratClearPlaybackData(void (^completion)(bool));
// Replies on the UI thread with rows {id: sync GUID, name, selected}. An uncreated regular
// profile gets unselected built-in choices. The list is empty for invalid, guest or system
// profiles, or when no search service or choices are available.
__attribute__((visibility("default")))
void AraratSearchEngines(NSString* profile, void (^completion)(NSArray<NSDictionary<NSString*, id>*>*));
// Creates a regular profile on its first valid engine choice. Replies on the UI thread with
// NO if the default is locked, the engine is unknown, or the selection could not be applied.
__attribute__((visibility("default")))
void AraratSetDefaultSearchEngine(NSString* profile, NSString* engine, void (^completion)(BOOL));
// U27x: Settings › Extensions. One profile's extensions, as Chromium's own extensions page lists
// them: id, name, icon (NSImage or NSNull), enabled, needsReview (disabled for a permissions
// increase), disableReasons (raw values), siteAccess ("all", "specific", "click" or "none" when the
// extension requests no site access), pinned and canPin (the toolbar action and its pin prefs),
// canDisable (Chromium's rule for offering the switch), removable, fromWebStore. Entries with
// only hiddenInstalledID identify installed extensions omitted from the Settings list.
// The list is empty when the profile does not exist or is not regular. While an existing profile is
// being loaded it is one entry {"loading": true}, so the pane keeps its rows instead of drawing
// the empty state.
__attribute__((visibility("default")))
NSArray<NSDictionary<NSString*, id>*>* AraratExtensions(NSString* profile);
// Installs an ID the app selected from its Store extension records, with Chromium's permission prompt.
// The completion receives an empty string on success or the reason installation stopped.
__attribute__((visibility("default")))
void AraratInstallExtensionFromWebStore(NSString* profile, NSString* identifier,
                                      NSWindow* _Nullable window, void (^completion)(NSString* error));
// Enables or disables one extension: "done", "unchanged", "unknown", "policy", or "review" when
// Chromium disabled it for a permissions increase (only the re-enable prompt may enable it).
__attribute__((visibility("default")))
NSString* AraratSetExtensionEnabled(NSString* profile, NSString* identifier, BOOL enabled);
// Writes the profile's user site access for one extension: "all" or "click" (a site-by-site
// choice stays Chromium's page). The reply is "done", "unsupported" or "unknown".
__attribute__((visibility("default")))
NSString* AraratSetExtensionSiteAccess(NSString* profile, NSString* identifier, NSString* access);
// Pins or unpins one extension's action in the profile's toolbar, as the action menu does:
// "done", "unchanged", "forced", "unknown" or "incognito".
__attribute__((visibility("default")))
NSString* AraratSetExtensionPinned(NSString* profile, NSString* identifier, BOOL pinned);
// Opens Chromium's re-enable prompt for an extension disabled for a permissions increase; an
// accepted prompt grants the permissions and enables it. The completion reports whether it was
// accepted, and is always called.
__attribute__((visibility("default")))
void AraratReviewExtension(NSString* profile, NSString* identifier, NSWindow* _Nullable window,
                           void (^completion)(BOOL allowed));
// Called once with the number updated, or -1 if the check failed.
__attribute__((visibility("default")))
void AraratCheckForExtensionUpdates(NSString* profile, void (^completion)(NSInteger updated));
// U27x: the pane's Remove… asks in its own AppKit sheet (the app layer) and this entry performs the
// uninstall through the registrar, which re-applies the management policy. "" on success;
// "unknown" when the profile or extension is gone, "forced" when the policy forbids it, otherwise
// the registrar's error text. Chromium's own uninstall dialog is not used by the pane because it
// cannot host a Views modal under the settings window; the context-menu Remove… keeps it.
__attribute__((visibility("default")))
NSString* AraratRemoveExtension(NSString* profile, NSString* identifier);
// X5: called on the main thread when any regular profile's extension registry changes (install,
// removal, enable, disable). Pass nil to stop.
__attribute__((visibility("default")))
void AraratSetExtensionsChangedHandler(void (^ _Nullable handler)(void));
// Reports a regular profile's complete installed-extension snapshot on load, install and removal.
// Starting observation reports snapshots of the regular profiles already loaded.
__attribute__((visibility("default")))
void AraratSetWebStoreExtensionsHandler(void (^handler)(NSString* profile,
                                                        NSArray<NSDictionary<NSString*, id>*>* rows));
// Check-only: installs an unpacked fixture into one profile ("loaded" or an error). Refused
// outside a check run. Unpacked updates are trusted locations, so Chrome never disables them for
// a permissions increase; the next call produces that state for the settings check.
__attribute__((visibility("default")))
void AraratCheckLoadUnpackedExtension(NSString* profile, NSString* path,
                                      void (^completion)(NSString* result));
// Check-only: marks an installed extension as disabled for a permissions increase.
__attribute__((visibility("default")))
void AraratCheckDisableExtensionForReview(NSString* profile, NSString* identifier);
// Check-only. The VM's accessibility tree cannot drive Chromium's Views dialogs.
// The post-install and policy probes match the dialog model's internal name.
// A detached Web Store dialog reports its name and actual and expected parent window numbers.
// A missing dialog returns an empty string.
__attribute__((visibility("default")))
NSString* AraratCheckExtensionDialog(NSWindow* _Nullable parent, NSString* action);
// U27p: Settings › Privacy. The app's synced core record is the source of the third-party cookie
// mode, the Global Privacy Control signal and the browsing-history retention. Applying it writes
// every regular profile's cookie-controls pref and GPC pref now and for a profile added later,
// and sets the history expiry's retention in days (0 never expires anything: the pane's Forever
// and the state before the first window applies the record; a positive value replaces Chromium's
// 90-day threshold).
// Chromium 157's GPC needs kUniversalOptOut and kUniversalOptOutSettings enabled plus the
// universal_optout.enabled pref, which AraratMain adds to the process's feature list.
__attribute__((visibility("default")))
void AraratApplyPrivacySettings(NSDictionary<NSString*, id>* settings);
// P5b: Settings › General's downloads rows. The app's core device record is the source of the
// folder Chromium saves to and whether it asks where to save each file; applying it writes
// prefs::kDownloadDefaultDirectory and prefs::kPromptForDownload into every regular profile now
// and into one the engine creates later. An empty directory clears kDownloadDefaultDirectory, so
// Chromium's own default (the account's Downloads folder) applies and a folder set elsewhere does
// not outlive the pane. Private profiles keep their own rule: a private window saves to the
// regular profile's folder without a prompt, so nothing is written to them.
__attribute__((visibility("default")))
void AraratApplyDownloadSettings(NSString* directory, BOOL prompt);
__attribute__((visibility("default")))
BOOL AraratSearchSuggestionsEnabled(void);
__attribute__((visibility("default")))
void AraratSetSearchSuggestionsEnabled(BOOL enabled);
// P4: clears the chosen types (1 history, 2 cookies and other site data, 4 cached images and
// files) for the range in one profile, through one BrowsingDataRemover task. The begin is
// seconds since 1970 (0 is the beginning of time) and the end is Chromium's Time::Max(), as its
// own clear-browsing-data dialog uses. The reply is the failed data types bitmask, not a count,
// and is always called; a missing profile or remover answers the requested types as failed.
__attribute__((visibility("default")))
void AraratClearBrowsingData(NSString* profile, double beginSeconds, uint64_t types,
                             void (^completion)(uint64_t failedDataTypes));
// Check-only: adds one history visit for a URL at the given age, and answers whether the service
// accepted it. Refused outside a check run (`ararat-check` or `ararat-screen`), answering NO.
__attribute__((visibility("default")))
void AraratCheckSeedHistoryVisit(NSString* profile, NSString* url, double daysAgo,
                                 void (^completion)(BOOL done));
// Check-only: the URL's visit times, seconds since 1970, for the retention and clear conditions.
// Refused outside a check run, answering an empty array.
__attribute__((visibility("default")))
void AraratCheckHistoryVisitTimes(NSString* profile, NSString* url,
                                  void (^completion)(NSArray<NSNumber*>* times));
__attribute__((visibility("default")))
void AraratCheckCommitProfilePrefs(NSString* profile, void (^completion)(BOOL done));
__attribute__((visibility("default")))
void AraratCheckTabHistoryFile(NSString* profile, NSString* itemId, void (^completion)(NSDictionary* state));
__attribute__((visibility("default")))
void AraratCheckDeleteHistory(NSString* profile, NSInteger mode, void (^completion)(BOOL done));
__attribute__((visibility("default")))
id<ARPasswordsAPI> _Nullable AraratPasswords(
    NSString* profile, void (^_Nullable loaded)(id<ARPasswordsAPI> _Nullable));
typedef __typeof__(&AraratPasswords) AraratPasswordsFunction;
__attribute__((visibility("default")))
NSUInteger AraratBrowserCount(void);
__attribute__((visibility("default")))
NSUInteger AraratExclusiveInputCount(void);
__attribute__((visibility("default")))
void AraratFinishSliceCheck(BOOL passed);
#ifdef __cplusplus
}
#endif

NS_ASSUME_NONNULL_END
#endif
