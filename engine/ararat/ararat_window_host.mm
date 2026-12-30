
#include "ararat/core/ararat_window_host.h"
#include "ararat/core/ararat_video_overlay_window.h"
#include "ararat/core/ararat_profile_access.h"
#include "ararat/core/ararat_profile_deletion.h"
#include "ararat/core/ararat_protected_media_user_agent.h"

#import <AppKit/AppKit.h>
#import <QuartzCore/QuartzCore.h>

#include <algorithm>
#include <cmath>
#include <os/log.h>
#include <utility>
#include <cstdio>
#include <set>
#include <string>
#include <vector>
#include <unistd.h>

#include "ararat/core/ararat_arc_favicons.h"
#include "ararat/core/ararat_arc_history.h"
#include "ararat/core/ararat_browser_window.h"
#include "ararat/core/ararat_capture.h"
#include "ararat/core/ararat_downloads.h"
#include "ararat/core/ararat_extensions_container.h"
#include "ararat/core/ararat_hooks.h"
#include "ararat/core/ararat_permission_prompt.h"
#include "ararat/core/ararat_site_state.h"
#include "ararat/core/ararat_tab.h"
#include "ararat/core/ararat_tab_history.h"
#include "base/check.h"
#include "base/auto_reset.h"
#include "base/command_line.h"
#include "base/files/file_util.h"
#include "base/functional/bind.h"
#include "base/functional/callback_helpers.h"
#include "base/memory/ref_counted_memory.h"
#include "base/memory/weak_ptr.h"
#include "base/no_destructor.h"
#include "base/i18n/rtl.h"
#include "base/observer_list.h"
#include "base/process/process.h"
#include "base/scoped_observation.h"
#include "base/scoped_multi_source_observation.h"
#include "base/strings/string_util.h"
#include "base/strings/sys_string_conversions.h"
#include "base/supports_user_data.h"
#include "base/task/bind_post_task.h"
#include "base/task/single_thread_task_runner.h"
#include "base/task/thread_pool.h"
#include "base/task/cancelable_task_tracker.h"
#include "base/timer/timer.h"
#include "chrome/browser/autocomplete/chrome_autocomplete_scheme_classifier.h"
#include "base/time/time.h"
#include "base/threading/thread_restrictions.h"
#include "chrome/browser/favicon/favicon_service_factory.h"
#include "components/favicon/core/fallback_url_util.h"
#include "components/favicon/core/favicon_service.h"
#include "content/public/browser/weak_document_ptr.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/browsing_data_filter_builder.h"
#include "content/public/browser/browsing_data_remover.h"
#include "content/public/browser/host_zoom_map.h"
#include "content/public/browser/page_navigator.h"
#include "net/base/registry_controlled_domains/registry_controlled_domain.h"
#include "url/origin.h"
#include "chrome/app/chrome_command_ids.h"
#include "chrome/browser/printing/print_preview_dialog_controller.h"
#include "chrome/browser/profiles/keep_alive/profile_keep_alive_types.h"
#include "chrome/browser/profiles/keep_alive/scoped_profile_keep_alive.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/browser/password_manager/chrome_password_manager_client.h"
#include "chrome/browser/picture_in_picture/auto_picture_in_picture_tab_helper.h"
#include "chrome/browser/picture_in_picture/picture_in_picture_window_manager.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/ssl/https_upgrades_interceptor.h"
#include "chrome/browser/history/history_service_factory.h"
#include "components/history/core/browser/history_service.h"
#include "components/history/core/browser/history_backend.h"
#include "components/history/core/browser/history_database.h"
#include "components/history/core/browser/history_service_observer.h"
#include "components/history/core/browser/history_types.h"
#include "components/history/core/browser/url_database.h"
#include "chrome/browser/profiles/profile_observer.h"
#include "chrome/browser/prefs/session_startup_pref.h"
#include "chrome/browser/search_engines/template_url_service_factory.h"
#include "chrome/browser/sessions/session_service.h"
#include "chrome/browser/sessions/session_service_factory.h"
#include "chrome/browser/lifetime/application_lifetime_desktop.h"
#include "chrome/browser/search/search.h"
#include "chrome/browser/lifetime/browser_shutdown.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/browser_process_platform_part.h"
#include "chrome/browser/devtools/devtools_contents_resizing_strategy.h"
#include "chrome/browser/devtools/devtools_toggle_action.h"
#include "chrome/browser/devtools/devtools_ui_bindings.h"
#include "chrome/browser/devtools/devtools_window.h"
#include "chrome/browser/download/download_core_service.h"
#include "chrome/browser/download/download_core_service_factory.h"
#include "chrome/browser/download/download_prefs.h"
#include "chrome/browser/extensions/commands/command_service.h"
#include "chrome/browser/extensions/extension_commands_global_registry.h"
#include "chrome/browser/extensions/extension_uninstall_dialog.h"
#include "chrome/browser/extensions/updater/extension_updater.h"
#include "components/blocked_content/popup_tracker.h"
#include "components/crx_file/crx_verifier.h"
#include "chrome/browser/renderer_context_menu/render_view_context_menu.h"
#include "chrome/browser/ui/passwords/manage_passwords_ui_controller.h"
#include "chrome/browser/storage/storage_notification_service_impl.h"
#include "chrome/browser/ui/browser_window/public/global_browser_collection.h"
#include "third_party/blink/public/common/storage_key/storage_key.h"
#include "chrome/browser/ui/toasts/toast_controller.h"
#include "components/password_manager/core/browser/password_form.h"
#include "base/metrics/statistics_recorder.h"
#include "base/metrics/histogram_samples.h"
#include "base/metrics/histogram_base.h"
#include "chrome/browser/chrome_browser_application_mac.h"
#include "chrome/browser/ui/browser_tabstrip.h"
#include "chrome/browser/ui/browser_tabrestore.h"
#include "chrome/browser/ui/views/tab_contents/chrome_web_contents_view_focus_helper.h"
#include "components/sessions/core/serialized_user_agent_override.h"
#include "chrome/browser/ui/browser_commands.h"
#include "chrome/browser/ui/dialogs/browser_dialogs.h"
#include "chrome/browser/ui/browser_command_controller.h"
#include "chrome/browser/global_keyboard_shortcuts_mac.h"
#import "chrome/browser/ui/cocoa/browser_window_command_handler.h"
#import "chrome/browser/ui/cocoa/chrome_command_dispatcher_delegate.h"
#import "components/remote_cocoa/app_shim/native_widget_ns_window_bridge.h"
#include "components/input/native_web_keyboard_event.h"
#include "ui/base/accelerators/global_accelerator_listener/global_accelerator_listener.h"
#include "ui/views/focus/focus_manager.h"
#include "chrome/browser/ui/browser_window.h"
#include "chrome/browser/ui/bubble_anchor_util.h"
#include "chrome/browser/ui/exclusive_access/exclusive_access_manager.h"
#include "chrome/browser/ui/exclusive_access/exclusive_access_context.h"
#include "chrome/browser/ui/exclusive_access/fullscreen_controller.h"
#include "chrome/browser/ui/find_bar/find_bar.h"
#include "chrome/browser/ui/find_bar/find_bar_controller.h"
#include "chrome/browser/ui/extensions/extension_action_view_model.h"
#include "chrome/browser/ui/unload_controller.h"
#include "chrome/browser/ui/browser_init_state.h"
#include "chrome/browser/ui/browser_active_state_manager/browser_active_state_manager.h"
#include "chrome/browser/ui/navigator/browser_navigator.h"
#include "chrome/browser/ui/navigator/browser_navigator_params.h"
#include "chrome/browser/ui/navigator/browser_navigator_params_utils.h"
#include "chrome/browser/ui/singleton_tabs.h"
#include "chrome/browser/ui/startup/startup_tab.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface_iterator.h"
#include "chrome/browser/ui/browser_window/public/create_browser_window.h"
#include "chrome/browser/ui/browser_window/public/profile_browser_collection.h"
#include "chrome/browser/ui/chrome_pages.h"
#include "chrome/browser/ui/tabs/tab_enums.h"
#include "chrome/browser/ui/tabs/tab_strip_model.h"
#include "chrome/browser/ui/window_metadata/window_metadata_controller.h"
#include "chrome/browser/ui/tabs/public/tab_dialog_manager.h"
#include "chrome/browser/ui/tabs/public/tab_features.h"
#include "chrome/browser/ui/tabs/tab_model.h"
#include "chrome/browser/tab_list/tab_list_interface.h"
#include "chrome/browser/ui/tabs/tab_strip_model_observer.h"
#include "content/public/browser/navigation_controller.h"
#include "content/public/browser/navigation_handle.h"
#include "content/public/browser/file_select_listener.h"
#include "content/public/browser/javascript_dialog_manager.h"
#include "content/public/browser/media_stream_request.h"
#include "content/public/browser/select_audio_output_request.h"
#include "chrome/browser/ui/toolbar/toolbar_action_view_model.h"
#include "chrome/browser/ui/views/extensions/extension_popup.h"
#include "chrome/browser/ui/views/extensions/extension_keybinding_registry_views.h"
#include "chrome/browser/ui/views/bubble_anchor_util_views.h"
#include "chrome/browser/ui/views/download/download_in_progress_dialog_view.h"
#include "chrome/browser/ui/views/file_system_access/file_system_access_restore_permission_bubble_view.h"
#include "chrome/browser/web_applications/web_app_helpers.h"
#include "content/public/browser/web_contents.h"
#include "content/public/browser/render_frame_host.h"
#include "content/public/browser/render_widget_host.h"
#include "content/public/browser/render_widget_host_view.h"
#include "content/public/browser/visibility.h"
#include "content/public/browser/web_contents_delegate.h"
#include "content/public/browser/web_contents_observer.h"
#include "third_party/blink/public/common/renderer_preferences/renderer_preferences.h"
#include "third_party/blink/public/mojom/mediastream/media_stream.mojom.h"
#include "content/public/browser/storage_partition.h"
#include "net/base/load_flags.h"
#include "net/cookies/canonical_cookie.h"
#include "net/cookies/cookie_options.h"
#include "net/cookies/cookie_partition_key_collection.h"
#include "services/network/public/mojom/cookie_manager.mojom.h"
#include "components/javascript_dialogs/app_modal_dialog_controller.h"
#include "components/javascript_dialogs/app_modal_dialog_manager.h"
#include "components/javascript_dialogs/app_modal_dialog_view.h"
#include "components/permissions/chooser_controller.h"
#include "components/permissions/permission_request.h"
#include "components/permissions/permission_request_manager.h"
#include "components/find_in_page/find_tab_helper.h"
#include "components/find_in_page/find_types.h"
#include "ui/gfx/range/range.h"
#include "chrome/common/pref_names.h"
#include "components/omnibox/browser/autocomplete_input.h"
#include "components/omnibox/browser/remote_suggestions_service.h"
#include "components/omnibox/browser/search_suggestion_parser.h"
#include "components/search_engines/template_url.h"
#include "components/search_engines/template_url_service.h"
#include "services/network/public/cpp/resource_request.h"
#include "services/network/public/cpp/shared_url_loader_factory.h"
#include "services/network/public/cpp/simple_url_loader.h"
#include "components/prefs/pref_service.h"
#include "components/prefs/pref_change_registrar.h"
#include "components/tabs/public/tab_interface.h"
#include "components/web_modal/web_contents_modal_dialog_host.h"
#include "components/web_modal/web_contents_modal_dialog_manager.h"
#include "components/web_modal/web_contents_modal_dialog_manager_delegate.h"
#include "extensions/browser/extension_registry.h"
#include "extensions/browser/disable_reason.h"
#include "extensions/browser/extension_prefs.h"
#include "extensions/browser/extension_action.h"
#include "extensions/browser/extension_action_manager.h"
#include "extensions/browser/extension_system.h"
#include "extensions/browser/management_policy.h"
#include "components/sessions/content/session_tab_helper.h"
#include "extensions/common/manifest.h"
#include "extensions/common/manifest_handlers/background_info.h"
#include "extensions/browser/extension_host.h"
#include "extensions/browser/extension_host_registry.h"
#include "components/remote_cocoa/common/native_widget_ns_window.mojom.h"
#include "components/input/native_web_keyboard_event.h"
#include "chrome/common/pref_names.h"
#include "chrome/common/chrome_constants.h"
#include "chrome/common/webui_url_constants.h"
#include "chrome/grit/generated_resources.h"
#include "ui/gfx/geometry/rect.h"
#include "ui/gfx/image/image.h"
#include "ui/base/l10n/l10n_util_mac.h"
#include "ui/display/types/display_constants.h"
#include "ui/events/keycodes/keyboard_codes.h"
#import "ui/base/cocoa/command_dispatcher.h"
#import "ui/base/cocoa/nsmenu_additions.h"
#import "ui/base/cocoa/user_interface_item_command_handler.h"
#include "ui/views/accessibility/view_accessibility.h"
#include "ui/views/controls/button/button.h"
#include "ui/views/controls/native/native_view_host.h"
#include "ui/views/layout/fill_layout.h"
#include "ui/views/view.h"
#import "ui/base/cocoa/find_pasteboard.h"
#include "ui/base/models/menu_model.h"
#import "ui/menus/cocoa/menu_controller.h"
#include "ui/views/view_class_properties.h"
#include "ui/views/widget/widget.h"
#include "ui/views/window/frame_view.h"
#include "ui/views/window/non_client_view.h"
#include "ui/views/view_utils.h"
#include "ui/views/window/dialog_delegate.h"
#include "ui/views/widget/native_widget_mac.h"
#include "ui/views/cocoa/native_widget_mac_ns_window_host.h"
#include "ui/views/widget/widget_delegate.h"
#include "ui/views/widget/widget_observer.h"
#include "ui/views/window/client_view.h"
#include "url/gurl.h"
#include "url/origin.h"

@interface ARWindowHost (CloseHandoff)
- (void)prepareCloseHandoff:(void (^)(BOOL))completion;
- (NSString*)traceWindowID;
- (NSRect)modalPageRectForContents:(content::WebContents*)contents;
- (BOOL)refreshWorkspaceTitleFrom:(BrowserWindowInterface*)source;
- (void)refreshPageDialogDims;
@end

@interface NSObject (AraratCommandDispatch)
- (void)commandDispatch:(id)sender;
- (void)commandDispatchUsingKeyModifiers:(id)sender;
- (void)windowDidBecomeMain:(NSNotification*)notification;
- (Profile*)lastProfileIfLoaded;
@end

namespace {
struct WorkspaceKeyDispatch {
  ARWindowHost* host;
  NSEvent* event;
};

// Chromium's synchronous bridge ExecuteCommand carries the ID but no event.
const WorkspaceKeyDispatch* g_workspace_key_dispatch = nullptr;

NSString* WorkspaceKeyCommandName(NSInteger command) {
  switch (command) {
    case IDC_SELECT_NEXT_TAB: return @"focus_next_pane";
    case IDC_SELECT_PREVIOUS_TAB: return @"focus_previous_pane";
    case IDC_RELOAD_BYPASSING_CACHE: return @"force_reload";
    default: return nil;
  }
}

bool MatchesWorkspaceKeyCommand(NSString* name, NSEvent* event) {
  NSMenu* menu = NSApp.mainMenu;
  NSInteger tag = [name isEqualToString:@"force_reload"] ? IDC_VIEW_MENU : IDC_TAB_MENU;
  // Updating after the search would miss a stale disabled item entirely.
  [[menu itemWithTag:tag].submenu update];
  NSMenuItem* item = [menu cr_menuItemForKeyEquivalentEvent:event];
  return item.enabled && [item.identifier isEqualToString:name];
}
}  // namespace

@interface AraratCommandDispatcherDelegate : ChromeCommandDispatcherDelegate
@property(nonatomic, weak) ARWindowHost* host;
@end

@implementation AraratCommandDispatcherDelegate
- (ui::PerformKeyEquivalentResult)prePerformKeyEquivalent:(NSEvent*)event
                                                   window:(NSWindow*)window {
  ARWindowHost* host = self.host;
  id<ARWindowHostDelegate> delegate = host.delegate;
  // Why not the menu pass: WebContents can redispatch after currentEvent has changed.
  if ([delegate respondsToSelector:@selector(windowHost:performTabSwitcherKeyEquivalent:)] &&
      [delegate windowHost:host performTabSwitcherKeyEquivalent:event])
    return ui::PerformKeyEquivalentResult::kHandled;
  const WorkspaceKeyDispatch dispatch{host, event};
  base::AutoReset<const WorkspaceKeyDispatch*> scope(&g_workspace_key_dispatch, &dispatch);
  return [super prePerformKeyEquivalent:event window:window];
}

- (ui::PerformKeyEquivalentResult)postPerformKeyEquivalent:(NSEvent*)event
                                                    window:(NSWindow*)window
                                              isRedispatch:(BOOL)isRedispatch {
  if (isRedispatch) {
    NSMenu* appMenu = NSApp.mainMenu.itemArray.firstObject.submenu;
    NSMenuItem* appItem = [appMenu cr_menuItemForKeyEquivalentEvent:event];
    if ([appItem.representedObject isEqual:@"settings"])
      return ui::PerformKeyEquivalentResult::kPassToMainMenu;
  }
  const WorkspaceKeyDispatch dispatch{self.host, event};
  base::AutoReset<const WorkspaceKeyDispatch*> scope(&g_workspace_key_dispatch, &dispatch);
  return [super postPerformKeyEquivalent:event window:window isRedispatch:isRedispatch];
}
@end

bool AraratIsKeyboardShortcut(const input::NativeWebKeyboardEvent& event) {
  NSEvent* native = event.os_event.Get();
  if (!native || !EventUsesPerformKeyEquivalent(native)) return false;
  int command = CommandForKeyEvent(native).chrome_command;
  if (command == -1) command = DelayedWebContentsCommandForKeyEvent(native);
  if (command == IDC_SELECT_NEXT_TAB || command == IDC_SELECT_PREVIOUS_TAB) {
    return MatchesWorkspaceKeyCommand(WorkspaceKeyCommandName(command), native);
  }
  return command != -1;
}

bool AraratRedispatchKeyboardEvent(AraratWindowHostCore* host, const input::NativeWebKeyboardEvent& event) {
  if (event.skip_if_unhandled || event.GetType() == input::NativeWebKeyboardEvent::Type::kChar ||
      !event.os_event || event.os_event.Get().type != NSEventTypeKeyDown) return false;
  auto* window_host = views::NativeWidgetMacNSWindowHost::GetFromNativeWindow(host->GetNativeWindow());
  const WorkspaceKeyDispatch dispatch{(__bridge ARWindowHost*)host->owner(), event.os_event.Get()};
  base::AutoReset<const WorkspaceKeyDispatch*> scope(&g_workspace_key_dispatch, &dispatch);
  return window_host && window_host->RedispatchKeyEvent(event.os_event.Get());
}

static void PostCaptureError(void (^completion)(NSData*, NSString*), NSString* error) {
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
      FROM_HERE, base::BindOnce(^{ completion(nil, error); }));
}

static void PostExtensionRemoval(void (^completion)(NSString*, NSString*), NSString* result, NSString* detail) {
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
      FROM_HERE, base::BindOnce(^{ completion(result, detail); }));
}

namespace {
bool IsActiveForTabFocus(NSWindow* window) {
  return NSApp.isActive && (window.isMainWindow || window.isKeyWindow);
}

bool CanRemoveExtension(Profile* profile, const extensions::Extension* extension) {
  if (!profile || !extension || extensions::Manifest::IsComponentLocation(extension->location())) return false;
  auto* system = extensions::ExtensionSystem::Get(profile);
  auto* policy = system ? system->management_policy() : nullptr;
  return policy && policy->UserMayModifySettings(extension, nullptr) &&
         !policy->MustRemainInstalled(extension, nullptr);
}

class ExtensionUninstallRequest : public extensions::ExtensionUninstallDialog::Delegate {
 public:
  static void Start(Profile* profile, gfx::NativeWindow parent,
                    const extensions::Extension* extension,
                    void (^completion)(NSString*, NSString*)) {
    auto* request = new ExtensionUninstallRequest(completion);
    request->dialog_ = extensions::ExtensionUninstallDialog::Create(profile, parent, request);
    request->dialog_->ConfirmUninstall(extension, extensions::UNINSTALL_REASON_USER_INITIATED,
                                       extensions::UNINSTALL_SOURCE_TOOLBAR_CONTEXT_MENU);
  }

 private:
  explicit ExtensionUninstallRequest(void (^completion)(NSString*, NSString*)) : completion_([completion copy]) {}
  ~ExtensionUninstallRequest() override = default;
  void OnExtensionUninstallDialogClosed(bool started, const std::u16string& error) override {
    void (^completion)(NSString*, NSString*) = completion_;
    NSString* detail = base::SysUTF16ToNSString(error);
    NSString* result = started ? @"removed" : @"notRemoved";
    delete this;
    PostExtensionRemoval(completion, result, detail);
  }
  void (^completion_)(NSString*, NSString*);
  std::unique_ptr<extensions::ExtensionUninstallDialog> dialog_;
};

bool IsDevToolsCheck() {
  auto* command = base::CommandLine::ForCurrentProcess();
  return command->GetSwitchValueASCII("ararat-check") == "devtools" ||
         command->GetSwitchValueASCII("ararat-screen") == "devtools" ||
         command->GetSwitchValueASCII("ararat-check") == "keyboard" ||
         command->GetSwitchValueASCII("ararat-screen") == "keyboard";
}

class ExtensionPopupCheck : public extensions::ExtensionHostRegistry::Observer {
 public:
  explicit ExtensionPopupCheck(Profile* profile) {
    observation_.Observe(extensions::ExtensionHostRegistry::Get(profile));
  }
  void OnExtensionHostCompletedFirstLoad(content::BrowserContext*, extensions::ExtensionHost* host) override {
    if (host->extension_host_type() == extensions::mojom::ViewType::kExtensionPopup) {
      current = host;
      ++loaded;
    }
  }
  void OnExtensionHostDestroyed(content::BrowserContext*, extensions::ExtensionHost* host) override {
    if (current == host) { current = nullptr; ++destroyed; }
  }
  void OnExtensionHostRegistryShutdown(extensions::ExtensionHostRegistry*) override {
    current = nullptr;
    observation_.Reset();
  }
  raw_ptr<extensions::ExtensionHost> current = nullptr;
  int loaded = 0;
  int destroyed = 0;
  bool api_callback = false;
 private:
  base::ScopedObservation<extensions::ExtensionHostRegistry, extensions::ExtensionHostRegistry::Observer> observation_{this};
};

bool IsMatrixTrace() {
  auto* command = base::CommandLine::ForCurrentProcess();
  return command->HasSwitch("ararat-cross-window-reverse-check") ||
         command->HasSwitch("ararat-cross-window-selection-check") ||
         command->HasSwitch("ararat-space-matrix-check");
}

bool IsPrivateWindowTrace() {
  auto* command = base::CommandLine::ForCurrentProcess();
  return command->GetSwitchValueASCII("ararat-check") == "private-window" ||
         command->GetSwitchValueASCII("ararat-screen") == "private-window";
}

bool IsCloseCheck() {
  return base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII(
             "ararat-check") == "close";
}

uint16_t g_suggest_fixture_port = 0;

bool IsProfileCheck() {
  auto* command = base::CommandLine::ForCurrentProcess();
  const auto check = command->GetSwitchValueASCII("ararat-check");
  return check == "profiles" || check == "passwords" || check == "ext-windows" || check == "incognito" || check == "download-close" || check == "downloads" || check == "errorpages" || check == "private-window" || check == "private-isolation" || check == "private-downloads" || check == "private-durability-seed" || check == "private-durability-verify" ||
         command->GetSwitchValueASCII("ararat-screen") == "profiles" || command->GetSwitchValueASCII("ararat-screen") == "downloads" || command->GetSwitchValueASCII("ararat-screen") == "errorpages" || command->GetSwitchValueASCII("ararat-screen") == "private-window";
}

void PinStartupPref(Profile* profile) {
  auto pref = SessionStartupPref::GetStartupPref(profile);
  if (pref.type != SessionStartupPref::DEFAULT) {
    pref.type = SessionStartupPref::DEFAULT;
    SessionStartupPref::SetStartupPref(profile, pref);
  }
}

struct HostedProfile : ProfileObserver {
  HostedProfile(Profile* profile, std::unique_ptr<ScopedProfileKeepAlive> keep_alive)
      : profile(profile), keep_alive(std::move(keep_alive)) {
    registrar.Init(profile->GetPrefs());
    registrar.Add(prefs::kRestoreOnStartup, base::BindRepeating(&PinStartupPref, base::Unretained(profile)));
    observation.Observe(profile);
    PinStartupPref(profile);
  }
  void OnProfileWillBeDestroyed(Profile* destroyed) override {
    if (base::CommandLine::ForCurrentProcess()->HasSwitch("ararat-check") ||
        base::CommandLine::ForCurrentProcess()->HasSwitch("ararat-screen"))
      std::fprintf(stderr, "ararat-trace: hosted-profile-will-be-destroyed name=%s\n",
                   destroyed->GetPath().BaseName().value().c_str());
    registrar.Reset();
    observation.Reset();
    profile = nullptr;
  }
  raw_ptr<Profile> profile;
  std::unique_ptr<ScopedProfileKeepAlive> keep_alive;
  PrefChangeRegistrar registrar;
  base::ScopedObservation<Profile, ProfileObserver> observation{this};
};

class SavedFaviconObservations : public history::HistoryServiceObserver {
 public:
  void Observe(history::HistoryService* service,
               const history::HistoryService::FaviconsChangedCallback& callback) {
    if (observations_.IsObservingSource(service)) {
      return;
    }
    observations_.AddObservation(service);
    subscriptions_.emplace(service, service->AddFaviconsChangedCallback(callback));
  }

  void HistoryServiceBeingDeleted(history::HistoryService* service) override {
    subscriptions_.erase(service);
    observations_.RemoveObservation(service);
  }

 private:
  base::ScopedMultiSourceObservation<history::HistoryService,
                                     history::HistoryServiceObserver>
      observations_{this};
  std::map<history::HistoryService*, base::CallbackListSubscription> subscriptions_;
};

void SaveArcFavicons(const base::FilePath& marker,
                     NSArray<NSString*>* page_urls,
                     void (^completion)(BOOL),
                     favicon_base::FaviconUsageDataList icons,
                     Profile* profile) {
  auto* service = profile && profile->IsRegularProfile() && !AraratProfileBlocked(profile->GetPath())
                      ? HistoryServiceFactory::GetForProfile(profile, ServiceAccessType::IMPLICIT_ACCESS)
                      : nullptr;
  if (!service) {
    completion(NO);
    return;
  }
  std::set<GURL> workspace_urls;
  for (NSString* value in page_urls) {
    GURL url(base::SysNSStringToUTF8(value));
    if (url.SchemeIsHTTPOrHTTPS()) {
      workspace_urls.insert(std::move(url));
    }
  }
  const auto path = profile->GetPath();
  service->ScheduleDBTaskForUI(base::BindOnce(
      [](const base::FilePath& marker, const std::set<GURL>& workspace_urls,
         const favicon_base::FaviconUsageDataList& icons,
         base::OnceCallback<void(BOOL)> done, history::HistoryBackend* backend,
         history::URLDatabase*) {
        const bool saved =
            backend->SetImportedFaviconsForWorkspace(icons, workspace_urls);
        std::move(done).Run(saved && (marker.empty() || base::WriteFile(marker, "")));
      },
      marker, std::move(workspace_urls), std::move(icons),
      base::BindPostTaskToCurrentDefault(base::BindOnce(^(BOOL saved) {
        completion(saved && !AraratProfileBlocked(path));
      }))));
}

struct ArcHistoryFiles {
  std::optional<history::URLRows> visits;
  std::optional<favicon_base::FaviconUsageDataList> icons;
};

void SaveArcHistory(ArcHistoryFiles files,
                    void (^completion)(ARArcHistoryImportStatus, ARArcHistoryImportCounts),
                    Profile* profile) {
  auto* service = profile && profile->IsRegularProfile() && !AraratProfileBlocked(profile->GetPath())
                      ? HistoryServiceFactory::GetForProfile(profile, ServiceAccessType::EXPLICIT_ACCESS)
                      : nullptr;
  if (!service) {
    completion(ARArcHistoryImportStatusStoreUnavailable, {});
    return;
  }
  const auto path = profile->GetPath();
  auto [done, dropped] = base::SplitOnceCallback(base::BindPostTaskToCurrentDefault(
      base::BindOnce(^(ARArcHistoryImportStatus status, ARArcHistoryImportCounts counts) {
        if (AraratProfileBlocked(path)) completion(ARArcHistoryImportStatusStoreUnavailable, {});
        else completion(status, counts);
      })));
  base::ScopedClosureRunner on_drop(base::BindOnce(
      std::move(dropped), ARArcHistoryImportStatusStoreUnavailable,
      ARArcHistoryImportCounts{}));
  service->ScheduleDBTaskForUI(base::BindOnce(
      [](ArcHistoryFiles files,
         base::OnceCallback<void(ARArcHistoryImportStatus, ARArcHistoryImportCounts)> done,
         base::ScopedClosureRunner on_drop, history::HistoryBackend* backend,
         history::URLDatabase* db) {
        if (!db) {
          return;
        }
        on_drop.ReplaceClosure({});
        // RunDBTask supplies its HistoryDatabase here. HistoryBackend::db() is test-only.
        auto& history_db = static_cast<history::HistoryDatabase&>(*db);
        auto result = ararat::AddArcHistoryVisits(*backend, history_db, *files.visits);
        if (files.icons && !result.page_urls.empty()) {
          for (auto& icon : *files.icons) {
            std::erase_if(icon.urls, [&](const GURL& url) {
              return !result.page_urls.contains(url);
            });
          }
          backend->SetImportedFaviconsForWorkspace(*files.icons, {});
        }
        const auto status = result.succeeded ? ARArcHistoryImportStatusImported
                                             : ARArcHistoryImportStatusStoreUnavailable;
        std::move(done).Run(status, {result.added, result.existing, result.expired});
      },
      std::move(files), std::move(done), std::move(on_drop)));
}

NSUInteger g_check_page_only_save_count = 0;

class SiteClearObserver : public content::BrowsingDataRemover::Observer {
 public:
  SiteClearObserver(content::BrowsingDataRemover* remover, void (^completion)(uint64_t))
      : completion_([completion copy]) { observation_.Observe(remover); }
  void OnBrowsingDataRemoverDone(uint64_t failed) override {
    observation_.Reset();
    completion_(failed);
    delete this;
  }
 private:
  void (^completion_)(uint64_t);
  base::ScopedObservation<content::BrowsingDataRemover, content::BrowsingDataRemover::Observer> observation_{this};
};

class HostNativeWidgetMac : public views::NativeWidgetMac {
 public:
  HostNativeWidgetMac(views::Widget* widget, AraratWindowHostCore* host)
      : NativeWidgetMac(widget), host_(host) {}

 protected:
  void OnWindowInitialized() override {
    if (auto* bridge = GetInProcessNSWindowBridge()) {
      auto* delegate = [[AraratCommandDispatcherDelegate alloc] init];
      delegate.host = (__bridge ARWindowHost*)host_->owner();
      bridge->SetCommandDispatcher(delegate, [[BrowserWindowCommandHandler alloc] init]);
    }
  }
  void ValidateUserInterfaceItem(int32_t command, remote_cocoa::mojom::ValidateUserInterfaceItemResult* result) override {
    auto* window = host_->window();
    auto* browser = window ? window->browser() : nullptr;
    if (host_->popup() && command == IDC_NEW_TAB) {
      ARWindowHost* owner = (__bridge ARWindowHost*)host_->owner();
      id<ARWindowHostDelegate> delegate = owner.delegate;
      result->enable = [delegate respondsToSelector:@selector(isLittleWindowForWindowHost:)] &&
                       [delegate isLittleWindowForWindowHost:owner];
      return;
    }
    if (host_->popup() && (command == IDC_FOCUS_LOCATION || command == IDC_FOCUS_SEARCH)) { result->enable = false; return; }
    if (!host_->popup() && !host_->closing() && !host_->closed() &&
        (command == IDC_NEW_TAB || command == IDC_FOCUS_LOCATION || command == IDC_FOCUS_SEARCH || command == IDC_OPTIONS)) { result->enable = true; return; }
    result->enable = browser && !browser->IsDeleteScheduled() ? chrome::IsCommandEnabled(browser, command) : host_->ValidateEmptyCommand(command);
  }
  bool WillExecuteCommand(int32_t command, ui::mojom::WindowOpenDisposition disposition, bool before) override {
    auto* window = host_->window();
    auto* browser = window ? window->browser() : nullptr;
    if (host_->closing() || host_->closed() || (browser && browser->IsDeleteScheduled())) return false;
    if (!before) return true;
    if (ui::GlobalAcceleratorListener::GetInstance() && ui::GlobalAcceleratorListener::GetInstance()->IsShortcutHandlingSuspended()) return false;
    if (!host_->popup() && (command == IDC_NEW_TAB || command == IDC_FOCUS_LOCATION || command == IDC_FOCUS_SEARCH || command == IDC_CLOSE_TAB || command == IDC_OPTIONS)) return true;
    if (!browser) return false;
    input::NativeWebKeyboardEvent event(blink::WebInputEvent::Type::kKeyDown, 0, base::TimeTicks());
    auto* controller = chrome::BrowserCommandController::From(browser);
    return controller && controller->IsReservedCommandOrKey(command, event);
  }
  bool ExecuteCommand(int32_t command, ui::mojom::WindowOpenDisposition disposition, bool before) override {
    if (!WillExecuteCommand(command, disposition, before)) return false;
    if (host_->DispatchWorkspaceCommand(command)) return true;
    auto* window = host_->window();
    auto* browser = window ? window->browser() : nullptr;
    if (!browser) return host_->ExecuteEmptyCommand(command);
    if (command == IDC_NEW_WINDOW && base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "incognito")
      std::fprintf(stderr, "ararat-trace: incognito-new-window dispatch popup=%d otr=%d\n", host_->popup(), browser->GetProfile()->IsOffTheRecord());
    if (host_->popup() && command == IDC_SAVE_PAGE &&
        base::CommandLine::ForCurrentProcess()->HasSwitch("ararat-page-only-menu-check")) ++g_check_page_only_save_count;
    chrome::ExecuteCommandWithDisposition(browser, command, disposition);
    return true;
  }
  void OnWindowFullscreenTransitionStart() override {
    host_->FullscreenTransitionStarting();
  }
  void OnWindowFullscreenTransitionComplete() override {
    host_->FullscreenStateChanged();
  }
  void PopulateCreateWindowParams(
      const views::Widget::InitParams& widget_params,
      remote_cocoa::mojom::CreateWindowParams* params) override {
    params->style_mask = NSWindowStyleMaskTitled | NSWindowStyleMaskClosable |
                         NSWindowStyleMaskMiniaturizable | NSWindowStyleMaskResizable |
                         NSWindowStyleMaskFullSizeContentView;
    params->titlebar_appears_transparent = true;
    params->window_title_hidden = true;
  }
 private:
  raw_ptr<AraratWindowHostCore> host_;
};

NSUInteger g_check_dialog_count = 0;
NSUInteger g_check_cancel_dialog = 1;
NSMutableArray<NSString*>* g_check_beforeunload_profiles;
NSMutableArray<NSDictionary*>* g_check_dialog_pages;
__weak ARWindowHost* g_check_dialog_host;
bool g_check_dialog_failed = false;
bool g_check_dialog_installed = false;
NSUInteger g_check_dialog_limit = 0;
struct CheckDocument {
  base::WeakPtr<content::WebContents> contents;
  content::WeakDocumentPtr document;
  uint64_t generation;
};
std::map<std::string, CheckDocument> g_check_beforeunload_lives;
uint64_t g_check_document_generation = 0;
uint64_t g_check_attempt_generation = 0;
struct CheckRequest {
  std::string live;
  uint64_t document_generation;
  uint64_t attempt_generation;
  bool cancel;
  bool claimed;
};
std::map<uint64_t, CheckRequest> g_check_requests;
uint64_t g_check_request_serial = 1;
uint64_t g_check_scripted_request = 0;
uint64_t g_check_ready_request = 0;
NSUInteger g_check_admitted_count = 0;
std::set<std::string> g_check_dialog_seen;
bool g_fullscreen_completion_called = false;
bool g_fullscreen_completion_without_browser = false;

class CheckChooserController : public permissions::ChooserController {
 public:
  CheckChooserController() : ChooserController(u"Ararat chooser fixture") {}
  std::u16string GetNoOptionsText() const override { return u"No devices"; }
  std::u16string GetOkButtonLabel() const override { return u"Connect"; }
  std::pair<std::u16string, std::u16string> GetThrobberLabelAndTooltip() const override { return {u"Searching", u"Searching"}; }
  size_t NumOptions() const override { return 0; }
  std::u16string GetOption(size_t) const override { return {}; }
  void Select(const std::vector<size_t>&) override {}
  void Cancel() override {}
  void Close() override {}
  void OpenHelpCenterUrl() const override {}
};

bool CheckRequestCurrent(const CheckRequest& request) {
  auto it = g_check_beforeunload_lives.find(request.live);
  if (it == g_check_beforeunload_lives.end() || !g_check_dialog_host ||
      request.attempt_generation != g_check_attempt_generation ||
      request.document_generation != it->second.generation) return false;
  auto* contents = it->second.contents.get();
  return contents && contents->GetPrimaryMainFrame() &&
         it->second.document.AsRenderFrameHostIfValid() == contents->GetPrimaryMainFrame();
}

class CheckDialog : public javascript_dialogs::AppModalDialogView {
 public:
  CheckDialog(std::unique_ptr<javascript_dialogs::AppModalDialogController> controller, bool expected,
              uint64_t request, bool cancel)
      : controller_(std::move(controller)), expected_(expected), cancel_(cancel), request_(request) {}
  void ShowAppModalDialog() override {
    if (IsCloseCheck()) std::fprintf(stderr, "ararat-trace: dialog-shown\n");
    ++g_check_dialog_count;
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(&CheckDialog::Respond, weak_factory_.GetWeakPtr()));
  }
  void ActivateAppModalDialog() override {}
  void CloseAppModalDialog() override {
    auto weak = weak_factory_.GetWeakPtr();
    controller_->OnClose();
    if (weak) delete this;
  }
  void AcceptAppModalDialog() override {
    Resolve(true, false);
  }
  void CancelAppModalDialog() override {
    Resolve(false, false);
  }
  bool IsShowing() const override { return true; }
 private:
  void Respond() {
    if (g_check_dialog_count <= 32) std::fprintf(stderr, "ararat-check-dialog: response pid=%d count=%lu expected=%d cancel=%d\n", getpid(), (unsigned long)g_check_dialog_count, expected_, cancel_);
    Resolve(!cancel_, true);
  }
  void Resolve(bool accept, bool scripted) {
    auto it = g_check_requests.find(request_);
    bool valid = expected_ && it != g_check_requests.end() && CheckRequestCurrent(it->second) &&
                 controller_->web_contents() == g_check_beforeunload_lives[it->second.live].contents.get() &&
                 accept == !it->second.cancel;
    if (!scripted || !valid) { g_check_dialog_failed = true; accept = false; }
    auto weak = weak_factory_.GetWeakPtr();
    const uint64_t request = request_;
    base::AutoReset<uint64_t> ready(&g_check_ready_request, 0);
    base::OnceClosure authorize;
    if (scripted && valid) authorize = base::BindOnce([](uint64_t token) { g_check_ready_request = token; }, request);
    if (accept) controller_->OnAccept(u"", false, std::move(authorize));
    else { chrome_browser_application_mac::CancelTerminate(); controller_->OnCancel(false, std::move(authorize)); }
    if (request && g_check_requests.erase(request)) g_check_dialog_failed = true;
    if (weak) delete this;
  }
  std::unique_ptr<javascript_dialogs::AppModalDialogController> controller_;
  bool expected_;
  bool cancel_ = true;
  uint64_t request_;
  base::WeakPtrFactory<CheckDialog> weak_factory_{this};
};

BrowserWindow* AraratCreateBrowserWindowForPendingHost(
    BrowserWindowInterface* browser);

AraratWindowHostCore* g_pending_window_host = nullptr;
std::string g_pending_profile;
class HostClientView : public views::ClientView {
 public:
  HostClientView(views::Widget* widget, views::View* contents,
                 AraratWindowHostCore* host)
      : views::ClientView(widget, contents), host_(host) {}
  views::CloseRequestResult OnWindowCloseRequested() override {
    if (IsCloseCheck()) std::fprintf(stderr, "ararat-trace: close-requested\n");
    if (host_->windows().empty()) return views::CloseRequestResult::kCanClose;
    host_->Close();
    return views::CloseRequestResult::kCannotClose;
  }
 private:
  raw_ptr<AraratWindowHostCore> host_;
};

class HostWidgetDelegate : public views::WidgetDelegate {
 public:
  explicit HostWidgetDelegate(AraratWindowHostCore* host) : host_(host) {}
  bool OnCloseRequested(views::Widget::ClosedReason) override {
    if (host_->windows().empty()) return true;
    host_->Close();
    return false;
  }
 private:
  raw_ptr<AraratWindowHostCore> host_;
};
std::set<BrowserWindowInterface*>& AraratWindows() {
  static base::NoDestructor<std::set<BrowserWindowInterface*>> windows;
  return *windows;
}

bool g_restore_omitted = true;
int g_restore_checked = 0;
bool g_restore_devtools_checked = false;

std::set<AraratWindowHostCore*>& AraratHosts() {
  static base::NoDestructor<std::set<AraratWindowHostCore*>> hosts;
  return *hosts;
}

void AraratSetPendingWindowHost(AraratWindowHostCore* host, const std::string& profile = {}) {
  g_pending_window_host = host;
  g_pending_profile = profile;
}

AraratWindowHostCore* AraratTakePendingWindowHost(const std::string& profile) {
  if (!g_pending_window_host || g_pending_profile != profile) return nullptr;
  AraratWindowHostCore* host = g_pending_window_host;
  AraratSetPendingWindowHost(nullptr);
  return host;
}

BrowserWindow* AraratCreateBrowserWindowForPendingHost(
    BrowserWindowInterface* browser) {
  AraratConfigurePrivateDownloads(browser->GetProfile());
  const auto incoming_name = browser->GetProfile()->GetPath().BaseName().value();
  AraratWindowHostCore* core = browser->GetProfile()->IsOffTheRecord() ||
                                       browser->GetType() != BrowserWindowInterface::TYPE_NORMAL
      ? nullptr : AraratTakePendingWindowHost(incoming_name);
  auto* command_line = base::CommandLine::ForCurrentProcess();
  if (command_line->GetSwitchValueASCII("ararat-check") == "profiles") {
    auto* state = BrowserInitState::From(browser);
    g_restore_omitted &= state && state->omit_from_session_restore() &&
                         !state->should_trigger_session_restore();
    ++g_restore_checked;
    if (browser->GetType() == BrowserWindowInterface::TYPE_DEVTOOLS)
      g_restore_devtools_checked = true;
  }
  bool checking = command_line->HasSwitch("ararat-check") ||
                  command_line->HasSwitch("ararat-screen");
  if (checking) std::fprintf(stderr, "ararat-trace: browser-factory type=%d pending=%d\n", browser->GetType(), core != nullptr);
  if (checking && g_pending_window_host && !core)
    std::fprintf(stderr, "ararat-trace: browser-factory pending-mismatch requested=%s incoming=%s otr=%d\n",
                 g_pending_profile.c_str(), incoming_name.c_str(), browser->GetProfile()->IsOffTheRecord());
  if (!core) {
    Profile* profile = browser->GetProfile();
    const bool otr = profile->IsOffTheRecord();
    auto type = browser->GetType();
    auto* state = BrowserInitState::From(browser);
    auto* registry = extensions::ExtensionRegistry::Get(profile);
    const bool extension_popup = type == BrowserWindowInterface::TYPE_APP_POPUP &&
        state && registry && registry->GetExtensionById(
            web_app::GetAppIdFromApplicationName(state->create_params().app_name),
            extensions::ExtensionRegistry::ENABLED);
    const auto name = profile->GetPath().BaseName().value();
    bool hosted = std::any_of(AraratHosts().begin(), AraratHosts().end(),
                              [&name, profile, type](AraratWindowHostCore* host) {
                                if (host->closed() || host->closing()) return false;
                                if (!host->popup()) return host->HasProfile(name);
                                auto* window = host->windowForProfile(name);
                                if (!window || host->devtools() || window->browser()->GetProfile() != profile)
                                  return false;
                                if (type == BrowserWindowInterface::TYPE_DEVTOOLS) return true;
                                ARWindowHost* owner = (__bridge ARWindowHost*)host->owner();
                                id<ARWindowHostDelegate> delegate = owner.delegate;
                                return type == BrowserWindowInterface::TYPE_POPUP &&
                                       [delegate respondsToSelector:@selector(isLittleWindowForWindowHost:)] &&
                                       [delegate isLittleWindowForWindowHost:owner];
                              });
    if (type != BrowserWindowInterface::TYPE_NORMAL &&
        type != BrowserWindowInterface::TYPE_POPUP &&
        type != BrowserWindowInterface::TYPE_DEVTOOLS && !extension_popup) {
      if (checking) std::fprintf(stderr, "ararat-trace: browser-factory fallback=type\n");
      return nullptr;
    }
    // Why not ask `hosted` for an OTR window: its profile name is its parent's, so every OTR
    // window and its regular namesake would match; the UI owns the private session and decides.
    if (!otr && !hosted) {
      if (checking) std::fprintf(stderr, "ararat-trace: browser-factory fallback=profile-mismatch\n");
      return nullptr;
    }
    if (!AraratHasHostCallback()) {
      if (checking) std::fprintf(stderr, "ararat-trace: browser-factory fallback=callback-null\n");
      return nullptr;
    }
    gfx::Rect bounds = state->create_params().initial_bounds;
    if (type == BrowserWindowInterface::TYPE_DEVTOOLS) {
      const auto* placement = profile->GetPrefs()->GetDict(prefs::kAppWindowPlacement).FindDict(DevToolsWindow::kDevToolsApp);
      if (placement) {
        int left = placement->FindInt("left").value_or(100);
        int top = placement->FindInt("top").value_or(100);
        int right = placement->FindInt("right").value_or(740);
        int bottom = placement->FindInt("bottom").value_or(740);
        bounds = gfx::Rect(left, top, std::max(0, right - left), std::max(0, bottom - top));
      }
    }
    AraratHostKind kind = AraratHostNormal;
    if (type == BrowserWindowInterface::TYPE_POPUP) kind = AraratHostPopup;
    if (type == BrowserWindowInterface::TYPE_DEVTOOLS) kind = AraratHostDevTools;
    if (extension_popup) kind = AraratHostExtensionPopup;
    void* owner = AraratRequestHost(kind, otr, profile, name, bounds);
    if (!owner) {
      if (checking) std::fprintf(stderr, "ararat-trace: browser-factory fallback=host-unavailable\n");
      return nullptr;
    }
    core = [(__bridge ARWindowHost*)owner hostCore];
    if (checking) std::fprintf(stderr, "ararat-trace: browser-factory host=%d\n", core != nullptr);
    if (!core || core->windowForProfile(name) || core->closed() || core->closing()) {
      if (checking) std::fprintf(stderr, "ararat-trace: browser-factory fallback=host-unusable\n");
      return nullptr;
    }
    if (otr) {
      // The private host is created before its Browser exists, so mark the domain and the
      // directory here: the UI's attach must not resolve the parent's regular profile.
      core->SetPrivateProfile(profile);
      core->SetProfileName(name);
    }
  }
  // A private core may only host the OTR Browser it was created for: a regular Browser that
  // slipped through (a pending host, a profile reload) must never attach to it.
  if (core->private_window() && browser->GetProfile() != core->private_profile()) {
    if (checking) std::fprintf(stderr, "ararat-trace: browser-factory fallback=private-domain\n");
    return nullptr;
  }
  if (core->closed() || core->closing() || core->windowForProfile(incoming_name)) {
    if (checking) std::fprintf(stderr, "ararat-trace: browser-factory fallback=pending-unusable\n");
    return nullptr;
  }
  auto* window = new AraratBrowserWindow(browser, core);
  AraratWindows().insert(browser);
  g_ararat_is_window = [](BrowserWindowInterface* candidate) {
    return AraratWindows().contains(candidate);
  };
  core->SetWindow(window);
  return window;
}

}  // namespace

bool AraratCheckDialogIntegrity() { return !g_check_dialog_failed && g_check_requests.empty(); }

bool AraratCheckRejectJavaScriptDialog() {
  auto* args = base::CommandLine::ForCurrentProcess();
  const auto check = args->GetSwitchValueASCII("ararat-check");
  if (args->HasSwitch("ararat-screen") || (check != "profiles" && check != "keyboard" && check != "today" && check != "quit-cancel" && check != "close")) return false;
  g_check_dialog_failed = true;
  static unsigned count = 0;
  if (count++ < 32) std::fprintf(stderr, "ararat-check-dialog: unexpected javascript pid=%d\n", getpid());
  return true;
}

bool AraratCheckRegisterBeforeUnload(const std::string& live, content::WebContents* contents) {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") == "profiledelete")
    return contents && contents->GetPrimaryMainFrame();
  if (!args->HasSwitch("ararat-screen") && args->HasSwitch("ararat-check")) {
    for (auto it = g_check_beforeunload_lives.begin(); it != g_check_beforeunload_lives.end();) {
      auto* current = it->second.contents.get();
      if (!current || !current->GetPrimaryMainFrame() || it->second.document.AsRenderFrameHostIfValid() != current->GetPrimaryMainFrame()) it = g_check_beforeunload_lives.erase(it);
      else ++it;
    }
    if (!g_check_dialog_installed || live.empty() || !contents || !contents->GetPrimaryMainFrame() ||
        (g_check_beforeunload_lives.size() >= 64 && !g_check_beforeunload_lives.contains(live))) {
      g_check_dialog_failed = true;
      return false;
    }
    g_check_beforeunload_lives.insert_or_assign(live, CheckDocument{contents->GetWeakPtr(), contents->GetPrimaryMainFrame()->GetWeakDocumentPtr(), ++g_check_document_generation});
  }
  return true;
}

void AraratCheckUnregisterBeforeUnload(const std::string& live, content::WebContents* contents) {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (!args->HasSwitch("ararat-screen") && args->HasSwitch("ararat-check")) {
    auto it = g_check_beforeunload_lives.find(live);
    if (it != g_check_beforeunload_lives.end() && it->second.contents.get() == contents) { g_check_beforeunload_lives.erase(it); ++g_check_document_generation; }
  }
}

void AraratCheckRevokeChangedDocument(const std::string& live, content::WebContents* contents) {
  auto it = g_check_beforeunload_lives.find(live);
  if (it != g_check_beforeunload_lives.end() && it->second.contents.get() == contents &&
      it->second.document.AsRenderFrameHostIfValid() != contents->GetPrimaryMainFrame()) { g_check_beforeunload_lives.erase(it); ++g_check_document_generation; }
}

uint64_t AraratCheckDocumentRevision() { return g_check_document_generation; }

// Uptime of the last NSWindowDidResignKeyNotification, or -1. AppController
// schedules its deferred -checkForAnyKeyWindows from that notification, so the
// age tells whether Chrome's own path was triggered around a deactivation.
static NSTimeInterval g_ararat_last_window_resign_key = -1;

// Why not rely on -[AppController checkForAnyKeyWindows]: on app deactivation
// it did not notify WINDOW_ID_NONE (VM, focusnone exit-2); its deferred check
// runs before AppKit clears the key window (unconfirmed). KeyWindowNotifier is
// process-wide and WindowsEventRouter deduplicates the focused window id, so
// notify once per process instead of once per host.
static void AraratInstallAppFocusNotifications() {
  static dispatch_once_t once;
  dispatch_once(&once, ^{
    [NSNotificationCenter.defaultCenter
        addObserverForName:NSWindowDidResignKeyNotification object:nil queue:nil
        usingBlock:^(NSNotification*) {
          g_ararat_last_window_resign_key = NSProcessInfo.processInfo.systemUptime;
        }];
    [NSNotificationCenter.defaultCenter
        addObserverForName:NSApplicationDidResignActiveNotification object:NSApp queue:nil
        usingBlock:^(NSNotification*) {
          const BOOL key_window_nil = NSApp.keyWindow == nil;
          const double resign_key_ms_ago = g_ararat_last_window_resign_key < 0
              ? -1
              : (NSProcessInfo.processInfo.systemUptime - g_ararat_last_window_resign_key) * 1000.0;
          if (IsProfileCheck()) {
            // Samples [NSApp keyWindow] one run-loop turn after resign-active,
            // i.e. after AppKit has settled. It is not the instant AppController
            // samples (its deferred check is scheduled from resign-key, before
            // this notification), so it says when the key window is cleared,
            // not what Chrome's check saw.
            [NSTimer scheduledTimerWithTimeInterval:0 repeats:NO block:^(NSTimer*) {
              std::fprintf(stderr,
                           "ararat-trace: focus resign-active key_window_nil=%d "
                           "resign_key_ms_ago=%.0f key_window_nil_next_turn=%d\n",
                           key_window_nil ? 1 : 0, resign_key_ms_ago, NSApp.keyWindow == nil ? 1 : 0);
            }];
          }
          // Hosts can outlive the BrowserProcess and its platform part during
          // teardown, so both are checked before the notifier is used.
          BrowserProcess* browser_process = g_browser_process;
          if (!browser_process || browser_process->IsShuttingDown()) return;
          if (BrowserProcessPlatformPart* platform_part = browser_process->platform_part())
            platform_part->key_window_notifier().NotifyNoKeyWindow();
        }];
  });
}

static ARWindowHost* AraratActiveHostFor(content::WebContents* source);
static void AraratInstallPeekRouting();
static void AraratWaitForDownloads(std::vector<base::WeakPtr<Profile>> profiles);
static NSString* g_opening_quit_command;
static NSString* g_attempted_quit_command;

void AraratInstallWindowFactory() {
  content::g_ararat_use_blank_tab = &search::IsWebUINewTabPageOrigin;
  AraratInstallPeekRouting();
  g_ararat_wait_for_downloads = &AraratWaitForDownloads;
  g_ararat_quit_url = [](base::OnceClosure quit) {
    if (!g_opening_quit_command) return quit;
    return base::BindOnce([](NSString* command, base::OnceClosure attempt) {
      base::AutoReset<NSString*> scope(&g_attempted_quit_command, command);
      std::move(attempt).Run();
    }, g_opening_quit_command, std::move(quit));
  };
  g_ararat_page_translation = [](content::WebContents* source, std::u16string& title) -> base::OnceClosure {
    ARWindowHost* host = AraratActiveHostFor(source);
    id<ARWindowHostDelegate> delegate = host.delegate;
    if (![delegate respondsToSelector:@selector(pageTranslationItemForWindowHost:)]) return {};
    NSMenuItem* item = [delegate pageTranslationItemForWindowHost:host];
    if (!item) return {};
    title = base::SysNSStringToUTF16(item.title);
    return base::BindOnce(^{ [NSApp sendAction:item.action to:item.target from:item]; });
  };
  g_ararat_show_storage_pressure = [](BrowserWindowInterface* browser) -> bool {
    for (auto* core : AraratHosts()) {
      if (!core->window() || core->window()->browser() != browser) continue;
      ARWindowHost* host = (__bridge ARWindowHost*)core->owner();
      id<ARWindowHostDelegate> delegate = host.delegate;
      return !host.isClosing && !host.isClosingAll && host.window.isVisible && !host.window.isMiniaturized &&
             [delegate respondsToSelector:@selector(windowHost:showToast:)] &&
             [delegate windowHost:host showToast:@"Low disk space. Free up space and try again."];
    }
    return false;
  };
  g_ararat_create_browser_window = &AraratCreateBrowserWindowForPendingHost;
  g_ararat_devtools_changed = [](content::WebContents* inspected, content::WebContents*) {
    for (auto* host : AraratHosts()) {
      for (const auto& [name, window] : host->windows()) {
        if (window->browser()->GetTabStripModel()->GetIndexOfWebContents(inspected) != TabStripModel::kNoTab) {
          host->DevToolsChanged(inspected);
          return;
        }
      }
    }
  };
  g_ararat_shown_browser = [](NSWindow* window, bool* recognized) -> BrowserWindowInterface* {
    for (auto* host : AraratHosts()) {
      if (host->GetNativeWindow().GetNativeNSWindow() != window) continue;
      *recognized = true;
      return host->window() ? host->window()->browser() : nullptr;
    }
    *recognized = false;
    return nullptr;
  };
  g_ararat_is_shown_browser = [](BrowserWindowInterface* browser) {
    auto* window = browser->GetWindow();
    bool recognized = false;
    return window && g_ararat_shown_browser(window->GetNativeWindow().GetNativeNSWindow(),
                                            &recognized) == browser;
  };
}

void AraratOpenOffTheRecordURLs(Profile* profile, NSArray* urls) {
  if (!profile || !profile->IsOffTheRecord() ||
      GetBrowserWindowCreationStatusForProfile(*profile) != BrowserWindowInterface::CreationStatus::kOk) return;
  auto* browser = CreateBrowserWindow(BrowserWindowCreateParams(profile, true));
  if (!browser) return;
  for (NSDictionary* entry in urls) {
    NSURL* url = entry[@"url"];
    if (!url) continue;
    NavigateParams params(browser, GURL(url.absoluteString.UTF8String), ui::PAGE_TRANSITION_AUTO_TOPLEVEL);
    params.disposition = ui::mojom::WindowOpenDisposition::kNewForegroundTab;
    if ([entry[@"untrusted"] boolValue]) params.initiator_origin = url::Origin();
    Navigate(&params);
  }
  browser->GetWindow()->Show();
}

// Based on Ardia's engine/ardiacore/src/ardia/core/ac_modal_dialog_host.mm (GPL-3.0).
class AraratModalDialogHost : public web_modal::WebContentsModalDialogHost,
                              public views::WidgetObserver {
 public:
  explicit AraratModalDialogHost(AraratWindowHostCore* host,
                                 content::WebContents* contents = nullptr)
      : host_(host), contents_(contents ? contents->GetWeakPtr() : nullptr) {
    host_->widget()->AddObserver(this);
  }
  ~AraratModalDialogHost() override {
    observers_.Notify(&web_modal::ModalDialogHostObserver::OnHostDestroying);
    if (observing_) host_->widget()->RemoveObserver(this);
  }
  gfx::NativeView GetHostView() const override {
    return host_->widget()->GetNativeView();
  }
  gfx::Point GetDialogPosition(const gfx::Size& size) override {
    const auto page = PageRect();
    int x = std::max(page.x() + (page.width() - size.width()) / 2, 0);
    x = std::min(x, std::max(0, host_->widget()->GetWindowBoundsInScreen().width() - size.width()));
    return gfx::Point(x, page.y());
  }
  bool ShouldActivateDialog() const override {
    if (base::CommandLine::ForCurrentProcess()->HasSwitch("ararat-check")) return false;
    auto* window = host_->window();
    return window && GetLastActiveBrowserWindowInterfaceWithAnyProfile() == window->browser();
  }
  gfx::Size GetMaximumDialogSize() override { return PageRect().size(); }
  bool ShouldHideDialogBeforeClosing() const override { return true; }
  void AddObserver(web_modal::ModalDialogHostObserver* observer) override {
    observers_.AddObserver(observer);
  }
  void RemoveObserver(web_modal::ModalDialogHostObserver* observer) override {
    observers_.RemoveObserver(observer);
  }
  void NotifyPositionRequiresUpdate() override {
    observers_.Notify(&web_modal::ModalDialogHostObserver::OnPositionRequiresUpdate);
  }
  void OnWidgetBoundsChanged(views::Widget*, const gfx::Rect&) override {
    NotifyPositionRequiresUpdate();
  }
  void OnWidgetDestroying(views::Widget* widget) override {
    widget->RemoveObserver(this);
    observing_ = false;
  }
  bool Matches(content::WebContents* contents) const {
    return contents_.get() == contents;
  }
  bool HasContents() const { return !!contents_; }
 private:
  gfx::Rect PageRect() const {
    if (!contents_) return host_->page_rect();
    NSRect rect = [(__bridge ARWindowHost*)host_->owner() modalPageRectForContents:contents_.get()];
    return gfx::Rect(static_cast<int>(NSMinX(rect)), static_cast<int>(NSMinY(rect)),
                     static_cast<int>(NSWidth(rect)), static_cast<int>(NSHeight(rect)));
  }
  raw_ptr<AraratWindowHostCore> host_;
  base::WeakPtr<content::WebContents> contents_;
  bool observing_ = true;
  base::ObserverList<web_modal::ModalDialogHostObserver> observers_;
};

AraratWindowHostCore::AraratWindowHostCore(gfx::NativeView app_content_view,
                                           void* owner)
    : owner_(owner) {
  AraratHosts().insert(this);
  delegate_ = std::make_unique<HostWidgetDelegate>(this);
  delegate_->SetClientViewFactory(base::BindOnce(
      [](AraratWindowHostCore* host, views::Widget* widget, views::View* contents)
          -> std::unique_ptr<views::ClientView> {
        return std::make_unique<HostClientView>(widget, contents, host);
      }, base::Unretained(this)));
  delegate_->SetCanResize(true);
  delegate_->SetCanMaximize(true);
  auto contents = std::make_unique<views::View>();
  contents->SetLayoutManager(std::make_unique<views::FillLayout>());
  auto* native_host =
      contents->AddChildView(std::make_unique<views::NativeViewHost>());
  extension_anchor_ = contents->AddChildView(std::make_unique<views::View>());
  extension_anchor_->SetProperty(views::kViewIgnoredByLayoutKey, true);
  extension_anchor_->SetCanProcessEventsWithinSubtree(false);
  if (AraratUsesSharedCompositor()) {
    native_host->SetMirrored(false);
    page_host_ = native_host->AddChildView(std::make_unique<views::NativeViewHost>());
  }
  delegate_->SetContentsView(std::move(contents));
  widget_ = std::make_unique<views::Widget>();
  views::Widget::InitParams params(
      views::Widget::InitParams::CLIENT_OWNS_WIDGET);
  params.delegate = delegate_.get();
  params.name = "AraratWindowHost";
  params.bounds = gfx::Rect(0, 0, 800, 600);
  params.remove_standard_frame = true;
  params.native_widget = new HostNativeWidgetMac(widget_.get(), this);
  widget_->Init(std::move(params));
  modal_dialog_host_ = std::make_unique<AraratModalDialogHost>(this);
  native_host->Attach(app_content_view);
  widget_->LayoutRootViewIfNecessary();
}

void AraratWindowHostCore::SetPrivateProfile(Profile* profile) {
  private_ = true;
  private_profile_ = profile;
  private_name_ = profile ? profile->GetPath().BaseName().value() : std::string();
}

web_modal::WebContentsModalDialogHost* AraratWindowHostCore::modal_dialog_host() const {
  return modal_dialog_host_.get();
}

web_modal::WebContentsModalDialogHost* AraratWindowHostCore::modal_dialog_host_for(
    content::WebContents* contents) {
  if (!contents) return modal_dialog_host();
  for (auto it = modal_dialog_hosts_.begin(); it != modal_dialog_hosts_.end();) {
    if (!it->second->HasContents()) it = modal_dialog_hosts_.erase(it);
    else ++it;
  }
  auto& host = modal_dialog_hosts_[contents];
  if (host && !host->Matches(contents)) host.reset();
  if (!host) host = std::make_unique<AraratModalDialogHost>(this, contents);
  return host.get();
}

AraratWindowHostCore::~AraratWindowHostCore() {
  AraratHosts().erase(this);
  ShowPendingPopups();
  CHECK(windows_.empty());
  if (g_pending_window_host == this) {
    AraratSetPendingWindowHost(nullptr);
  }
}

AraratBrowserWindow* AraratWindowHostCore::window() const {
  return windowForProfile(profile_name_);
}

AraratBrowserWindow* AraratWindowHostCore::windowForProfile(const std::string& name) const {
  auto it = windows_.find(name);
  return it == windows_.end() ? nullptr : it->second.get();
}

bool AraratWindowHostCore::HasProfile(const std::string& name) const {
  return [(__bridge ARWindowHost*)owner_ hasProfileDirectory:[NSString stringWithUTF8String:name.c_str()]];
}

gfx::NativeWindow AraratWindowHostCore::GetNativeWindow() const {
  return widget_->GetNativeWindow();
}

void AraratWindowHostCore::SetTitle(const std::u16string& title) {
  delegate_->SetTitle(title);
}

bool AraratWindowHostCore::UpdateWorkspaceTitle(BrowserWindowInterface* source) {
  return [(__bridge ARWindowHost*)owner_ refreshWorkspaceTitleFrom:source];
}

void AraratWindowHostCore::SetPageFullscreen(bool fullscreen) {
  ARWindowHost* owner = (__bridge ARWindowHost*)owner_;
  [owner.delegate windowHost:owner pageFullscreenChanged:fullscreen];
}

void AraratWindowHostCore::SetWindowFullscreen(bool fullscreen) {
  ARWindowHost* owner = (__bridge ARWindowHost*)owner_;
  [owner.delegate windowHost:owner windowFullscreenChanged:fullscreen];
}

bool AraratWindowHostCore::IsFullscreen() const {
  return base::CommandLine::ForCurrentProcess()->HasSwitch("ararat-check")
      ? check_fullscreen_ : widget_->IsFullscreen();
}

void AraratWindowHostCore::SetFullscreen(bool fullscreen, int64_t display_id) {
  FullscreenStateChanging();
  if (!base::CommandLine::ForCurrentProcess()->HasSwitch("ararat-check")) {
    widget_->SetFullscreen(fullscreen, display_id);
    return;
  }
  check_fullscreen_ = fullscreen;
  auto weak = weak_factory_.GetWeakPtr();
  FullscreenTransitionStarting();
  if (!weak) return;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
      FROM_HERE, base::BindOnce(&AraratWindowHostCore::FullscreenStateChanged,
                                weak));
}

void AraratWindowHostCore::FullscreenTransitionStarting() {
  fullscreen_transitioning_ = true;
  ++fullscreen_transition_generation_;
  auto weak = weak_factory_.GetWeakPtr();
  FullscreenStateChanging();
  SetWindowFullscreen(IsFullscreen());
  if (!weak || !window()) return;
  auto* manager = ExclusiveAccessManager::From(window()->browser());
  if (manager) SetPageFullscreen(manager->fullscreen_controller()->IsWindowFullscreenForTabOrPending());
}

void AraratWindowHostCore::FullscreenStateChanging() {
  if (fullscreen_transition_controller_ || !window()) return;
  auto* manager = ExclusiveAccessManager::From(window()->browser());
  if (manager) fullscreen_transition_controller_ = manager->fullscreen_controller()->GetWeakPtr();
}

void AraratWindowHostCore::FullscreenStateChanged() {
  const auto generation = fullscreen_transition_generation_;
  auto weak = weak_factory_.GetWeakPtr();
  SetWindowFullscreen(IsFullscreen());
  if (!weak) return;
  auto previous = fullscreen_transition_controller_;
  fullscreen_transition_controller_.reset();
  auto* manager = window() ? ExclusiveAccessManager::From(window()->browser()) : nullptr;
  auto current = manager ? manager->fullscreen_controller()->GetWeakPtr() : nullptr;
  if (previous) previous->WindowFullscreenStateChanged();
  if (!weak) return;
  if (current && current.get() != previous.get()) current->WindowFullscreenStateChanged();
  if (!weak) return;
  manager = window() ? ExclusiveAccessManager::From(window()->browser()) : nullptr;
  SetPageFullscreen(manager && manager->fullscreen_controller()->IsWindowFullscreenForTabOrPending());
  if (weak) SynchronizeFullscreenForCheck();
  if (weak && generation == fullscreen_transition_generation_) {
    fullscreen_transitioning_ = false;
    ShowPendingPopups();
  }
}

bool AraratWindowHostCore::DeferPopupShow() {
  if (!popup_ || widget()->IsVisible() || !window()) return false;
  auto* page = window()->browser()->GetTabStripModel()->GetActiveWebContents();
  if (!page) return false;
  auto* opener = page->GetFirstWebContentsInLiveOriginalOpenerChain();
  auto* source = [AraratActiveHostFor(opener) hostCore];
  if (!source || !source->IsFullscreenTransitioning() || source->IsFullscreen()) return false;
  auto& pending = source->pending_popups_;
  if (pending.empty() || pending.back().get() != this)
    pending.push_back(weak_factory_.GetWeakPtr());
  return true;
}

void AraratWindowHostCore::ShowPendingPopups() {
  for (auto& popup : std::exchange(pending_popups_, {})) {
    if (popup && !popup->closed() && !popup->closing() && popup->window() &&
        !popup->widget()->IsVisible())
      popup->window()->Show();
  }
}

void AraratWindowHostCore::SynchronizeFullscreenForCheck() {
  if (!base::CommandLine::ForCurrentProcess()->HasSwitch("ararat-check") || !window()) return;
  auto* strip = window()->browser()->GetTabStripModel();
  for (int i = 0; i < strip->count(); ++i) {
    auto* view = strip->GetWebContentsAt(i)->GetRenderWidgetHostView();
    if (view) view->GetRenderWidgetHost()->SynchronizeVisualProperties();
  }
}

void AraratWindowHostCore::AttachPage(gfx::NativeView view) {
  if (!page_host_ || page_host_->native_view() == view) return;
  page_host_->Detach();
  if (view) page_host_->Attach(view);
}

void AraratWindowHostCore::PositionPage(const gfx::Rect& rect) {
  page_rect_ = rect;
  NotifyModalPositions();
  if (page_host_) page_host_->SetBoundsRect(rect);
}

void AraratWindowHostCore::NotifyModalPositions() {
  modal_dialog_host_->NotifyPositionRequiresUpdate();
  for (const auto& [contents, host] : modal_dialog_hosts_)
    host->NotifyPositionRequiresUpdate();
  [(__bridge ARWindowHost*)owner_ refreshPageDialogDims];
}

void AraratWindowHostCore::SetExtensionAnchor(const gfx::Rect& bounds) {
  extension_anchor_->SetBoundsRect(bounds);
}

void AraratWindowHostCore::ShowBrowserProfile(BrowserWindowInterface* browser) {
  [(__bridge ARWindowHost*)owner_ showBrowserProfile:browser];
}

void AraratWindowHostCore::DevToolsChanged(content::WebContents* inspected) {
  [(__bridge ARWindowHost*)owner_ devToolsChanged:inspected];
}

void AraratWindowHostCore::Close() {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") == "profiles" && args->HasSwitch("ararat-cross-window-reverse-check")) {
    static unsigned count = 0;
    if (count++ < 64) std::fprintf(stderr, "ararat-teardown: host close windows=%zu closing=%d\n", windows_.size(), closing_);
  }
  if (!windows_.empty()) {
    if (closing_) return;
    closing_ = true;
    ++close_generation_;
    [(__bridge ARWindowHost*)owner_ beginClosing];
    ConfirmClose();
  } else {
    closed_ = true;
    widget_->Close();
  }
}

void AraratWindowHostCore::ConfirmClose() {
  auto* args = base::CommandLine::ForCurrentProcess();
  bool trace = args->GetSwitchValueASCII("ararat-check") == "profiles" && args->HasSwitch("ararat-cross-window-reverse-check");
  static unsigned count = 0;
  bool log = trace && count++ < 64;
  if (log) std::fprintf(stderr, "ararat-teardown: confirm close windows=%zu\n", windows_.size());
  for (const auto& [name, window] : windows_) {
    auto* controller = UnloadController::From(window->browser());
    if (controller->GetBrowserClosingStatus() == BrowserWindowInterface::ClosingStatus::kDeniedByPolicy) {
      if (log) std::fprintf(stderr, "ararat-teardown: close denied by policy\n");
      CloseConfirmed(false);
      return;
    }
    if (close_warnings_confirmed_.contains(name)) continue;
    auto weak = weak_factory_.GetWeakPtr();
    std::string profile_name = name;
    auto result = controller->MaybeWarnBeforeClosing(base::BindOnce(^(UnloadController::WarnBeforeClosingResult answer) {
      if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "download-close")
        std::fprintf(stderr, "ararat-trace: download-close warning callback answer=%d host=%d\n", static_cast<int>(answer), !!weak);
      if (log) std::fprintf(stderr, "ararat-teardown: warning callback deny=%d\n", answer == UnloadController::WarnBeforeClosingResult::kDoNotClose);
      if (!weak || !weak->closing()) return;
      if (answer == UnloadController::WarnBeforeClosingResult::kDoNotClose) {
        weak->CloseConfirmed(false);
        return;
      }
      weak->close_warnings_confirmed_.insert(profile_name);
      weak->ConfirmClose();
    }));
    if (log) std::fprintf(stderr, "ararat-teardown: warning return deny=%d\n", result == UnloadController::WarnBeforeClosingResult::kDoNotClose);
    if (result == UnloadController::WarnBeforeClosingResult::kDoNotClose) return;
    close_warnings_confirmed_.insert(name);
  }
  for (const auto& [name, window] : windows_) {
    auto* controller = UnloadController::From(window->browser());
    bool needs_beforeunload = controller->TabsNeedBeforeUnloadFired();
    if (log) std::fprintf(stderr, "ararat-teardown: beforeunload needed=%d\n", needs_beforeunload);
    if (needs_beforeunload) {
      [(__bridge ARWindowHost*)owner_ showBrowserProfileForClose:window->browser()];
      if (IsProfileCheck()) {
        NSString* shown = [(__bridge ARWindowHost*)owner_ profileDirectory];
        [g_check_beforeunload_profiles addObject:shown];
        std::fprintf(stderr, "ararat-trace: beforeunload profile=%s shown=%s\n", name.c_str(), shown.UTF8String);
      }
    }
    bool pending = controller->RunBeforeUnloadForShutdown(
            false, base::BindRepeating(&AraratWindowHostCore::CloseConfirmed,
                                       weak_factory_.GetWeakPtr()));
    if (log) std::fprintf(stderr, "ararat-teardown: beforeunload pending=%d\n", pending);
    if (pending) return;
  }
  ARWindowHost* host = (__bridge ARWindowHost*)owner_;
  // Why not hand a private window's tabs to a sibling: the workspace is shared already, and a
  // live OTR tab cannot move between browsers (moveTab rejects OTR); closing reports the empty
  // strip and the core removes the rows.
  if (!popup_ && !private_ && !host.isClosingAll && !close_handoff_complete_) {
    if (close_handoff_pending_) return;
    close_handoff_pending_ = true;
    auto weak = weak_factory_.GetWeakPtr();
    auto generation = close_generation_;
    [host prepareCloseHandoff:^(BOOL ready) {
      if (!weak || !weak->closing() || weak->close_generation_ != generation) return;
      weak->close_handoff_pending_ = false;
      if (!ready) { weak->CloseConfirmed(false); return; }
      weak->close_handoff_complete_ = true;
      weak->ConfirmClose();
    }];
    return;
  }
  if (windows_.empty()) { closed_ = true; widget_->Close(); return; }
  std::vector<AraratBrowserWindow*> windows;
  for (const auto& [name, window] : windows_) windows.push_back(window);
  for (auto* window : windows) {
    if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "download-close")
      std::fprintf(stderr, "ararat-trace: download-close requesting browser close\n");
    if (IsMatrixTrace()) std::fprintf(stderr, "ararat-trace: matrix request-close window=%s profile=%s browser=%p closing=%d\n", [[(__bridge ARWindowHost*)owner_ traceWindowID] UTF8String], window->browser()->GetProfile()->GetPath().BaseName().value().c_str(), static_cast<void*>(window->browser()), closing_);
    window->RequestClose();
  }
}

void AraratWindowHostCore::CloseConfirmed(bool proceed) {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") == "profiles" && args->HasSwitch("ararat-cross-window-reverse-check")) {
    static unsigned count = 0;
    if (count++ < 64) std::fprintf(stderr, "ararat-teardown: close confirmed proceed=%d closing=%d\n", proceed, closing_);
  }
  if (!closing_) return;
  if (proceed) { ConfirmClose(); return; }
  for (const auto& [name, window] : windows_)
    UnloadController::From(window->browser())->ResetBeforeUnloadForShutdown();
  OnCloseCancelled();
}

void AraratWindowHostCore::OnCloseCancelled() {
  if (!closing_) return;
  closing_ = false;
  ++close_generation_;
  close_handoff_pending_ = false;
  close_handoff_complete_ = false;
  close_warnings_confirmed_.clear();
  [(__bridge ARWindowHost*)owner_ closeCancelled];
}

void AraratWindowHostCore::SetPending(const std::string& profile) {
  AraratSetPendingWindowHost(this, profile);
}

void AraratWindowHostCore::ClearPending() {
  if (g_pending_window_host == this) AraratSetPendingWindowHost(nullptr);
}

void AraratWindowHostCore::SetWindow(AraratBrowserWindow* window) {
  [(__bridge ARWindowHost*)owner_ pinProfile:window->browser()->GetProfile()];
  windows_[window->browser()->GetProfile()->GetPath().BaseName().value()] = window;
  devtools_ = window->browser()->GetType() == BrowserWindowInterface::TYPE_DEVTOOLS;
  popup_ = devtools_ || window->browser()->GetType() == BrowserWindowInterface::TYPE_POPUP ||
           window->browser()->GetType() == BrowserWindowInterface::TYPE_APP_POPUP;
  if (window->browser()->GetProfile()->IsOffTheRecord()) SetPrivateProfile(window->browser()->GetProfile());
  if (devtools_) {
    NSWindow* native_window = GetNativeWindow().GetNativeNSWindow();
    native_window.titleVisibility = NSWindowTitleVisible;
  }
  __weak ARWindowHost* owner = (__bridge ARWindowHost*)owner_;
  BrowserWindowInterface* browser = window->browser();
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
      FROM_HERE, base::BindOnce(^{ [owner browserCreated:browser]; }));
}

void AraratWindowHostCore::SetShortcutWindow(AraratBrowserWindow* window, bool active) {
  if (shortcut_window_ == window) { SetShortcutActivation(active); return; }
  if (shortcut_window_ && shortcut_window_->extensions()) shortcut_window_->extensions()->SetShortcutActive(false);
  shortcut_registry_.reset();
  shortcut_window_ = nullptr;
  if (!window || popup_ || !widget_->GetFocusManager()) return;
  shortcut_window_ = window;
  shortcut_registry_ = std::make_unique<ExtensionKeybindingRegistryViews>(
      window->browser(), extensions::ExtensionKeybindingRegistry::ALL_EXTENSIONS, widget_->GetFocusManager());
  if (window->extensions()) window->extensions()->SetShortcutActive(true);
  SetShortcutActivation(active);
}

void AraratWindowHostCore::SetShortcutActivation(bool active) {
  if (shortcut_registry_) shortcut_registry_->OnHostActivationChanged(active);
}

bool AraratWindowHostCore::ShortcutActivationMatches(bool active) const {
  if (!shortcut_registry_ || !shortcut_window_) return !active;
  auto* global = extensions::ExtensionCommandsGlobalRegistry::Get(shortcut_window_->browser()->GetProfile());
  return global && (global->registry_for_active_window() == shortcut_registry_.get()) == active;
}

void AraratWindowHostCore::OnWindowDestroyed(BrowserWindowInterface* browser) {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "download-close")
    std::fprintf(stderr, "ararat-trace: download-close browser destroyed\n");
  if (popup_ && base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "popup")
    std::fprintf(stderr, "ararat-trace: popup browser destroyed\n");
  if (IsCloseCheck()) std::fprintf(stderr, "ararat-trace: browser-destroyed closing=%d\n", closing_);
  if (IsMatrixTrace()) std::fprintf(stderr, "ararat-trace: matrix browser-destroyed window=%s browser=%p closing=%d handoff_pending=%d\n", [[(__bridge ARWindowHost*)owner_ traceWindowID] UTF8String], static_cast<void*>(browser), closing_, close_handoff_pending_);
  AraratWindows().erase(browser);
  const auto name = browser->GetProfile()->GetPath().BaseName().value();
  windows_.erase(name);
  [(__bridge ARWindowHost*)owner_ browserDestroyed:browser];
  if ((closing_ || popup_ || (private_ && AraratProfileBlocked(browser->GetProfile()->GetPath()))) && windows_.empty() && !(closing_ && close_handoff_pending_)) {
    if (IsCloseCheck()) std::fprintf(stderr, "ararat-trace: widget-close\n");
    closed_ = true;
    widget_->Close();
  }
}

namespace {
const char kTabIdentityKey[] = "ararat.tab.identity";
struct TabIdentity : public base::SupportsUserData::Data {
  TabIdentity(NSString* live, NSString* item, uint64_t stamp) : live_id([live copy]), item_id([item copy]), admitted_at(stamp) {}
  __strong NSString* live_id;
  __strong NSString* item_id;
  uint64_t admitted_at;
  bool navigation_pending = false;
  std::unique_ptr<ararat::tab_history::Writer> history;
};

uint64_t g_epoch = 0;
uint64_t g_revision = 0;

class StripObserver : public TabStripModelObserver {
 public:
  StripObserver(TabStripModel* strip, ARWindowHost* host) : strip_(strip), host_(host) {
    strip_->AddObserver(this);
  }
  ~StripObserver() override {
    if (strip_) strip_->RemoveObserver(this);
  }
  void OnTabStripModelChanged(TabStripModel*, const TabStripModelChange&,
                              const TabStripSelectionChange&) override;
  void OnSplitTabChanged(const SplitTabChange& change) override;
  void OnTabCloseCancelled(const tabs::TabInterface* tab) override;
  void OnTabBlockedStateChanged(tabs::TabInterface*) override {
    [host_ refreshPageDialogDims];
  }
  void OnTabStripModelDestroyed(TabStripModel*) override { strip_ = nullptr; }

 private:
  raw_ptr<TabStripModel> strip_;
  __weak ARWindowHost* host_;
};
}  // namespace

@interface ARPendingMove : NSObject
@property(nonatomic, weak) ARWindowHost* source;
@property(nonatomic, copy) NSString* sourceId;
@property(nonatomic, copy) NSDictionary* entry;
@property(nonatomic) BOOL active;
@property(nonatomic) uint64_t epoch;
@property(nonatomic) void* profile;
@end
@implementation ARPendingMove
@end

namespace {
NSMutableDictionary<NSString*, ARPendingMove*>* PendingMoves() {
  static NSMutableDictionary<NSString*, ARPendingMove*>* moves = [NSMutableDictionary dictionary];
  return moves;
}
NSHashTable<ARWindowHost*>* ReportingHosts() {
  static NSHashTable<ARWindowHost*>* hosts = [NSHashTable weakObjectsHashTable];
  return hosts;
}
struct DetachedRecovery {
  std::unique_ptr<tabs::TabModel> tab;
  std::unique_ptr<ScopedProfileKeepAlive> keep_alive;
  raw_ptr<Profile> profile;
  __weak ARWindowHost* source;
  __weak ARWindowHost* destination;
  int attempts = 0;
};
std::map<std::string, std::unique_ptr<DetachedRecovery>>& DetachedRecoveries() {
  static base::NoDestructor<std::map<std::string, std::unique_ptr<DetachedRecovery>>> recoveries;
  return *recoveries;
}
bool HasPendingMoves(NSString* window) {
  for (ARPendingMove* move in PendingMoves().allValues)
    if (move.epoch == g_epoch && [move.sourceId isEqualToString:window]) return true;
  return false;
}
NSDictionary* OrphanMoveSnapshot(NSString* window) {
  NSMutableArray* tabs = [NSMutableArray array];
  id active = NSNull.null;
  for (ARPendingMove* move in PendingMoves().allValues) {
    if (move.epoch != g_epoch || ![move.sourceId isEqualToString:window]) continue;
    [tabs addObject:move.entry];
    if (move.active) active = move.entry[@"live_id"];
  }
  return @{ @"window": window, @"tabs": tabs, @"active": active };
}
}

@class ARPeek;

@interface ARWindowHost (TabState)
- (void)updateActive:(BOOL)active;
- (void)restorePresentedTabFocus;
- (void)stripChanged:(const TabStripModelChange&)change selection:(const TabStripSelectionChange&)selection strip:(TabStripModel*)strip;
- (void)normalizeChromeSplit:(split_tabs::SplitTabId)splitId;
- (NSDictionary*)stripSnapshot:(BOOL)consumeNavigation;
- (NSDictionary*)barrierSnapshot:(BOOL)consumeNavigation preserveActive:(BOOL)preserveActive;
- (BOOL)finishPendingMoves;
- (void)emitStrips:(NSArray*)strips cause:(id)cause;
- (void)deliverPrivateEpochTo:(ARWindowHost*)recipient offTheRecord:(BOOL)offTheRecord;
- (Profile*)workspaceDomain;
- (BOOL)recoverDetached:(NSString*)live;
- (void)prepareDetachedProfile:(NSString*)profile;
- (BOOL)canReportWorkspace;
- (BOOL)isPermanentlyClosed;
- (BOOL)moveTab:(ARTab*)tab commandId:(NSString*)commandId activate:(BOOL)activate handoff:(BOOL)handoff;
- (void)prepareCloseHandoff:(void (^)(BOOL))completion;
- (void)emitCause:(id)cause;
- (void)emitOpenFailure:(NSString*)commandId;
- (void)transactionWithCause:(id)cause setEmptyReported:(BOOL)setEmptyReported retainHost:(BOOL)retainHost;
- (void)syncTabs;
- (void)syncPeeks;
- (ARPeek*)peekForContents:(content::WebContents*)contents;
- (ARPeek*)presentedPeek;
- (void)clearPeekFindTarget:(content::WebContents*)contents;
- (BOOL)canOpenContextPeekFrom:(content::WebContents*)source url:(const GURL&)url;
- (web_modal::WebContentsModalDialogHost*)peekModalHostFor:(content::WebContents*)contents;
- (BOOL)promotePeek:(ARPeek*)peek item:(NSString*)item;
- (BOOL)openPeekFrom:(content::WebContents*)source
             params:(const content::OpenURLParams&)request
         activation:(ARPeekActivation)activation
            created:(std::unique_ptr<content::WebContents>*)created;
- (content::WebContents*)presentedActiveContents;
- (void)queueExtensionActionsChanged;
- (void)drainPendingOpens;
- (void)discardPendingOpens;
- (TabStripModel*)stripForTab:(ARTab*)tab;
- (void)ensureProfileBrowser:(NSString*)directory;
- (BOOL)privateOpenRefusedWithClose:(BOOL)close;
- (BOOL)checkRefuseOpenWithoutBrowser;
- (BOOL)checkRoutingDomain;
- (BOOL)openURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId external:(BOOL)external untrusted:(BOOL)untrusted profile:(NSString*)profile historyStamp:(uint64_t)stamp background:(BOOL)background;
- (void)profileLoaded:(BOOL)loaded;
- (void)historyLoaded:(std::optional<ararat::tab_history::Restore>)result command:(NSString*)command;
- (void)positionPage;
- (BOOL)dispatchWorkspaceCommand:(NSInteger)command keyEvent:(NSEvent*)event;
- (NSString*)findLiveId;
- (NSDictionary*)checkDialogPage:(content::WebContents*)contents;
@end

@interface ARPeek : NSObject <ARPeekAPI>
- (instancetype)initWithSource:(ARTab*)source
                           tab:(std::unique_ptr<tabs::TabModel>)tab
                          host:(ARWindowHost*)host;
- (content::WebContents*)contents;
- (content::WebContents*)source;
- (void)invalidate;
- (void)queueChange;
- (BOOL)takeFocusReverse:(BOOL)reverse;
- (void)showOpenAsTabHint;
- (void)finishClose:(BOOL)accepted;
- (void)closeFromPage;
- (BOOL)isClosingFromPage;
- (std::unique_ptr<tabs::TabModel>)takeTab;
@end

namespace {
BOOL FocusPageThroughTabTraversal(content::WebContents* contents, bool reverse) {
  if (!contents || !contents->GetRenderWidgetHostView()) return NO;
  contents->FocusThroughTabTraversal(reverse);
  contents->Focus();
  return YES;
}

class PeekContentsDelegate : public content::WebContentsDelegate,
                             public content::JavaScriptDialogManager {
 public:
  explicit PeekContentsDelegate(ARPeek* peek) : peek_(peek) {}

  bool TakeFocus(content::WebContents* source, bool reverse) override {
    ARPeek* peek = peek_;
    return peek.contents == source && [peek takeFocusReverse:reverse];
  }

  content::JavaScriptDialogManager* GetJavaScriptDialogManager(
      content::WebContents*) override {
    return this;
  }

  void RunJavaScriptDialog(content::WebContents*,
                           content::RenderFrameHost*,
                           content::JavaScriptDialogType type,
                           const std::u16string&,
                           const std::u16string&,
                           DialogClosedCallback callback,
                           bool* did_suppress_message) override {
    [peek_ showOpenAsTabHint];
    *did_suppress_message = false;
    std::move(callback).Run(type == content::JAVASCRIPT_DIALOG_TYPE_ALERT, {});
  }

  void RunBeforeUnloadDialog(content::WebContents*,
                             content::RenderFrameHost*,
                             bool,
                             DialogClosedCallback callback) override {
    std::move(callback).Run(true, {});
  }

  void CancelDialogs(content::WebContents*, bool) override {}

  void BeforeUnloadFired(content::WebContents*,
                         bool,
                         bool* fire_unload) override {
    *fire_unload = false;
  }

  void RunFileChooser(content::RenderFrameHost*,
                      scoped_refptr<content::FileSelectListener> listener,
                      const blink::mojom::FileChooserParams&) override {
    [peek_ showOpenAsTabHint];
    listener->FileSelectionCanceled();
  }

  void EnumerateDirectory(content::WebContents*,
                          scoped_refptr<content::FileSelectListener> listener,
                          const base::FilePath&) override {
    [peek_ showOpenAsTabHint];
    listener->FileSelectionCanceled();
  }

  bool ShouldBlockPagePrompt() override {
    [peek_ showOpenAsTabHint];
    return true;
  }

  void RequestMediaAccessPermission(
      content::WebContents*,
      const content::MediaStreamRequest&,
      content::MediaResponseCallback callback) override {
    [peek_ showOpenAsTabHint];
    std::move(callback).Run(
        blink::mojom::StreamDevicesSet(),
        blink::mojom::MediaStreamRequestResult::PERMISSION_DENIED, nullptr);
  }

  bool CheckMediaAccessPermission(content::RenderFrameHost*,
                                  const url::Origin&,
                                  blink::mojom::MediaStreamType) override {
    return false;
  }

  void ProcessSelectAudioOutput(
      const content::SelectAudioOutputRequest&,
      content::SelectAudioOutputCallback callback) override {
    [peek_ showOpenAsTabHint];
    std::move(callback).Run(
        base::unexpected(content::SelectAudioOutputError::kNoPermission));
  }

  bool CanEnterFullscreenModeForTab(content::RenderFrameHost*) override {
    return false;
  }

  bool IsContentsActive(content::WebContents* contents) override {
    return contents->GetVisibility() == content::Visibility::VISIBLE;
  }

  bool IsBackForwardCacheSupported(content::WebContents&) override {
    return true;
  }

  bool ShouldAllowRunningInsecureContent(content::WebContents* source,
                                         bool allowed_per_prefs,
                                         const url::Origin& origin,
                                         const GURL& resource_url) override {
    auto* browser = BrowserDelegate();
    return browser ? browser->ShouldAllowRunningInsecureContent(
                         source, allowed_per_prefs, origin, resource_url)
                   : allowed_per_prefs;
  }

  void CloseContents(content::WebContents*) override { [peek_ closeFromPage]; }

  content::KeyboardEventProcessingResult PreHandleKeyboardEvent(
      content::WebContents* source,
      const input::NativeWebKeyboardEvent& event) override {
    auto* browser = BrowserDelegate();
    return browser ? browser->PreHandleKeyboardEvent(source, event)
                   : content::KeyboardEventProcessingResult::NOT_HANDLED;
  }

  bool HandleKeyboardEvent(
      content::WebContents* source,
      const input::NativeWebKeyboardEvent& event) override {
    auto* browser = BrowserDelegate();
    return browser && browser->HandleKeyboardEvent(source, event);
  }

  content::WebContents* OpenURLFromTab(
      content::WebContents* source,
      const content::OpenURLParams& params,
      base::OnceCallback<void(content::NavigationHandle&)> callback) override {
    if (params.disposition != ui::mojom::WindowOpenDisposition::kCurrentTab) {
      auto* browser = BrowserDelegate();
      return browser
                 ? browser->OpenURLFromTab(source, params, std::move(callback))
                 : nullptr;
    }
    content::NavigationController::LoadURLParams load(params);
    auto navigation = source->GetController().LoadURLWithParams(load);
    if (navigation && callback)
      std::move(callback).Run(*navigation);
    return source;
  }

  std::optional<gfx::Rect> GetWindowBoundsInScreen() override {
    auto* browser = BrowserDelegate();
    return browser ? browser->GetWindowBoundsInScreen() : std::nullopt;
  }

  void WebContentsCreated(content::WebContents* source,
                          const content::GlobalRenderFrameHostId& opener,
                          const std::string& frame_name,
                          const GURL& target_url,
                          content::WebContents* created) override {
    if (auto* browser = BrowserDelegate()) {
      browser->WebContentsCreated(source, opener, frame_name, target_url,
                                  created);
    }
  }

  content::WebContents* AddNewContents(
      content::WebContents* source,
      std::unique_ptr<content::WebContents> contents,
      const GURL& target_url,
      ui::mojom::WindowOpenDisposition disposition,
      const blink::mojom::WindowFeatures& window_features,
      bool user_gesture,
      bool* was_blocked) override {
    auto* browser = BrowserDelegate();
    return browser ? browser->AddNewContents(
                         source, std::move(contents), target_url, disposition,
                         window_features, user_gesture, was_blocked)
                   : nullptr;
  }

 private:
  content::WebContentsDelegate* BrowserDelegate() const {
    ARPeek* peek = peek_;
    return peek.sourceValid ? peek.source->GetDelegate() : nullptr;
  }

  __weak ARPeek* peek_;
};

class PeekModalDelegate : public web_modal::WebContentsModalDialogManagerDelegate {
 public:
  explicit PeekModalDelegate(ARWindowHost* host) : host_(host) {}
  web_modal::WebContentsModalDialogHost* GetWebContentsModalDialogHost(
      content::WebContents* contents) override {
    return [host_ peekModalHostFor:contents];
  }
  bool IsWebContentsVisible(content::WebContents* contents) override {
    return contents->GetVisibility() == content::Visibility::VISIBLE;
  }

 private:
  __weak ARWindowHost* host_;
};

class PeekObserver : public content::WebContentsObserver {
 public:
  PeekObserver(content::WebContents* contents, ARPeek* peek)
      : content::WebContentsObserver(contents), peek_(peek) {}

  void LoadProgressChanged(double) override { [peek_ queueChange]; }
  void DidChangeVisibleSecurityState() override { [peek_ queueChange]; }
  void DidStartLoading() override { [peek_ queueChange]; }
  void DidStopLoading() override { [peek_ queueChange]; }
  void DidFirstVisuallyNonEmptyPaint() override { [peek_ queueChange]; }
  void TitleWasSet(content::NavigationEntry*) override { [peek_ queueChange]; }
  void DidFinishNavigation(content::NavigationHandle* navigation) override {
    if (navigation->IsInPrimaryMainFrame() && navigation->IsDownload() &&
        web_contents()->GetController().IsInitialNavigation()) {
      [peek_ closeFromPage];
    }
    [peek_ queueChange];
  }
  void PrimaryMainFrameRenderProcessGone(base::TerminationStatus) override {
    [peek_ queueChange];
  }
  void BeforeUnloadFired(bool proceed) override {
    [peek_ finishClose:proceed];
  }

 private:
  __weak ARPeek* peek_;
};
}  // namespace

@implementation ARPeek {
  __weak ARWindowHost* host_;
  __weak ARTab* source_tab_;
  content::WeakDocumentPtr document_;
  std::unique_ptr<tabs::TabModel> tab_;
  std::unique_ptr<PeekContentsDelegate> contents_delegate_;
  std::unique_ptr<PeekModalDelegate> modal_delegate_;
  std::unique_ptr<PeekObserver> observer_;
  NSString* live_id_;
  void (^close_completion_)(BOOL);
  BOOL state_queued_;
  BOOL shows_open_as_tab_hint_;
  BOOL presented_;
  BOOL closing_from_page_;
}

- (instancetype)initWithSource:(ARTab*)source
                           tab:(std::unique_ptr<tabs::TabModel>)tab
                          host:(ARWindowHost*)host {
  self = [super init];
  if (self) {
    host_ = host;
    source_tab_ = source;
    document_ = source.contents->GetPrimaryMainFrame()->GetWeakDocumentPtr();
    tab_ = std::move(tab);
    live_id_ = [@"peek-" stringByAppendingString:NSUUID.UUID.UUIDString];
    contents_delegate_ = std::make_unique<PeekContentsDelegate>(self);
    self.contents->SetDelegate(contents_delegate_.get());
    observer_ = std::make_unique<PeekObserver>(self.contents, self);
    modal_delegate_ = std::make_unique<PeekModalDelegate>(host);
    if (auto* manager = web_modal::WebContentsModalDialogManager::FromWebContents(self.contents))
      manager->SetDelegate(modal_delegate_.get());
  }
  return self;
}

- (content::WebContents*)contents {
  return tab_ ? tab_->GetContents() : nullptr;
}

- (content::WebContents*)source { return source_tab_.contents; }

- (NSString*)security {
  auto* contents = self.contents;
  if (!contents || contents->GetVisibleURL() != contents->GetLastCommittedURL())
    return @"none";
  return AraratSecurityLevel(contents);
}

- (double)loadProgress {
  auto* contents = self.contents;
  return contents && contents->IsLoading() ? contents->GetLoadProgress() : 0;
}

- (BOOL)sourceValid {
  ARWindowHost* host = host_;
  ARTab* tab = source_tab_;
  auto* source = tab.contents;
  auto* contents = self.contents;
  return host && tab && contents && source && [host stripForTab:tab] &&
      source->GetBrowserContext() == contents->GetBrowserContext() &&
      document_.AsRenderFrameHostIfValid() == source->GetPrimaryMainFrame();
}

- (NSString*)liveId { return live_id_; }
- (NSString*)title {
  return self.contents ? base::SysUTF16ToNSString(self.contents->GetTitle()) : @"";
}
- (NSString*)url {
  return self.contents ? base::SysUTF8ToNSString(self.contents->GetVisibleURL().spec()) : @"";
}
- (NSView*)view {
  return self.contents ? self.contents->GetNativeView().GetNativeNSView() : nil;
}
- (BOOL)canGoBack { return self.contents && self.contents->GetController().CanGoBack(); }
- (BOOL)canGoForward { return self.contents && self.contents->GetController().CanGoForward(); }
- (BOOL)failed { return self.contents && self.contents->IsCrashed(); }
- (NSDictionary*)checkMouseInputRouter { return AraratCheckMouseInputRouter(self.contents); }
- (NSDictionary*)checkPrintPreviewInputRouter {
  const auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-screen") != "peek" && args->GetSwitchValueASCII("ararat-check") != "peek")
    return AraratCheckMouseInputRouter(nullptr);
  auto* controller = printing::PrintPreviewDialogController::GetInstance();
  auto* contents = self.contents;
  return AraratCheckMouseInputRouter(controller && contents ? controller->GetPrintPreviewForContents(contents) : nullptr);
}
- (BOOL)readyForFocus { return self.contents && self.contents->CompletedFirstVisuallyNonEmptyPaint(); }
- (BOOL)hasModalDialog {
  auto* contents = self.contents;
  if (!contents) return NO;
  auto* manager = web_modal::WebContentsModalDialogManager::FromWebContents(contents);
  return (manager && manager->IsDialogActive()) ||
      tabs::TabDialogManager::From(tab_.get())->IsBlockingInput();
}

- (BOOL)showsOpenAsTabHint { return shows_open_as_tab_hint_; }

- (void)showOpenAsTabHint {
  if (shows_open_as_tab_hint_) return;
  shows_open_as_tab_hint_ = YES;
  [self queueChange];
}

- (void)goBack { if (self.canGoBack) self.contents->GetController().GoBack(); }
- (void)goForward { if (self.canGoForward) self.contents->GetController().GoForward(); }
- (void)reload { if (self.contents) self.contents->GetController().Reload(content::ReloadType::NORMAL, true); }
- (void)focus { if (presented_ && self.contents) self.contents->Focus(); }

- (BOOL)canTraverseFocus {
  ARWindowHost* host = host_;
  return presented_ && !closing_from_page_ && !close_completion_ && !host.isClosing &&
      !host.isClosingAll && host.window.isKeyWindow && self.view.window == host.window &&
      !self.view.isHiddenOrHasHiddenAncestor && [host presentedPeek] == self && !self.hasModalDialog;
}

- (BOOL)takeFocusReverse:(BOOL)reverse {
  ARWindowHost* host = host_;
  NSResponder* responder = host.window.firstResponder;
  return [self canTraverseFocus] && [responder isKindOfClass:NSView.class] &&
      [(NSView*)responder isDescendantOf:self.view] &&
      [host.delegate respondsToSelector:@selector(windowHost:takeFocusFromPeek:reverse:)] &&
      [host.delegate windowHost:host takeFocusFromPeek:self reverse:reverse];
}

- (BOOL)focusPageReverse:(BOOL)reverse {
  return [self canTraverseFocus] && FocusPageThroughTabTraversal(self.contents, reverse);
}

- (void)restoreSourceFocus {
  ARWindowHost* host = host_;
  auto* source = self.source;
  if (source && document_.AsRenderFrameHostIfValid() == source->GetPrimaryMainFrame() &&
      source == [host presentedActiveContents]) source->RestoreFocus();
}

- (void)setPresented:(BOOL)presented {
  auto* contents = self.contents;
  if (!contents || presented == presented_) return;
  presented_ = presented;
  if (presented) {
    if (self.sourceValid) self.source->StoreFocus();
    contents->WasShown();
  } else {
    contents->WasHidden();
    [host_ clearPeekFindTarget:contents];
  }
}

- (void)queueChange {
  if (state_queued_) return;
  state_queued_ = YES;
  __weak ARPeek* weak = self;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
    ARPeek* peek = weak;
    if (!peek) return;
    peek->state_queued_ = NO;
    [peek->host_ syncPeeks];
  }));
}

- (void)requestClose:(void (^)(BOOL))completion {
  if (!self.sourceValid || close_completion_ || closing_from_page_) {
    completion(NO);
    return;
  }
  close_completion_ = [completion copy];
  if (self.contents->NeedToFireBeforeUnload())
    self.contents->DispatchBeforeUnload(/*auto_cancel=*/false);
  else
    [self finishClose:YES];
}

- (BOOL)isClosingFromPage { return closing_from_page_; }

- (void)closeFromPage {
  if (closing_from_page_) return;
  closing_from_page_ = YES;
  __weak ARPeek* weak = self;
  // The delegate and navigation observers still have the WebContents on the stack.
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
    ARPeek* peek = weak;
    if (!peek || !peek.contents) return;
    ARWindowHost* host = peek->host_;
    NSView* view = peek.view;
    NSWindow* window = view.window;
    NSResponder* responder = window.firstResponder;
    const BOOL restore = window.isKeyWindow && [responder isKindOfClass:NSView.class] &&
        [(NSView*)responder isDescendantOf:view];
    [peek invalidate];
    [host syncPeeks];
    if (restore) [peek restoreSourceFocus];
  }));
}

- (void)finishClose:(BOOL)accepted {
  if (!close_completion_) return;
  void (^completion)(BOOL) = close_completion_;
  close_completion_ = nil;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
      FROM_HERE, base::BindOnce(^{ completion(accepted); }));
}

- (BOOL)promoteToItem:(NSString*)item {
  return [host_ promotePeek:self item:item];
}

- (std::unique_ptr<tabs::TabModel>)takeTab {
  [self.view removeFromSuperview];
  if (self.contents) {
    self.contents->SetDelegate(nullptr);
    [host_ clearPeekFindTarget:self.contents];
    if (auto* manager = web_modal::WebContentsModalDialogManager::FromWebContents(self.contents))
      manager->SetDelegate(nullptr);
  }
  observer_.reset();
  modal_delegate_.reset();
  contents_delegate_.reset();
  presented_ = NO;
  return std::move(tab_);
}

- (void)invalidate {
  if (tab_) tabs::TabDialogManager::From(tab_.get())->CloseDialog();
  [self takeTab];
  [self finishClose:NO];
}

- (void)dealloc { [self invalidate]; }
@end

namespace {
void RetryDetached(NSString* live) {
  auto& recoveries = DetachedRecoveries();
  auto it = recoveries.find(base::SysNSStringToUTF8(live));
  if (it == recoveries.end()) return;
  ARWindowHost* destination = it->second->destination;
  ARWindowHost* source = it->second->source;
  if ((destination && [destination recoverDetached:live]) || (source && [source recoverDetached:live])) return;
  for (ARWindowHost* host in ReportingHosts()) if ([host recoverDetached:live]) return;
  if (++it->second->attempts >= 300) {
    if (it->second->attempts == 300) std::fprintf(stderr, "ararat: detached transfer recovery exhausted for %s\n", live.UTF8String);
    return;
  }
  NSString* profile = [NSString stringWithUTF8String:it->second->profile->GetPath().BaseName().value().c_str()];
  if (destination) [destination prepareDetachedProfile:profile];
  else if (source) [source prepareDetachedProfile:profile];
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostDelayedTask(
      FROM_HERE, base::BindOnce(^{ RetryDetached(live); }), base::Milliseconds(100));
}

void ExpirePendingMove(NSString* live, ARPendingMove* move) {
  if (PendingMoves()[live] != move || move.epoch != g_epoch) return;
  ARWindowHost* source = move.source;
  if (source && [source isPermanentlyClosed]) source = nil;
  if (DetachedRecoveries().contains(base::SysNSStringToUTF8(live)) || (source && ![source canReportWorkspace])) {
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostDelayedTask(
        FROM_HERE, base::BindOnce(^{ ExpirePendingMove(live, move); }), base::Seconds(1));
    return;
  }
  [PendingMoves() removeObjectForKey:live];
  if (source) [source emitCause:@"Engine"];
  else for (ARWindowHost* candidate in ReportingHosts())
    if ([candidate canReportWorkspace] && [candidate workspaceDomain] == move.profile) {
      [candidate emitStrips:@[OrphanMoveSnapshot(move.sourceId)] cause:@"Engine"];
      break;
    }
}
}

std::string AraratLiveIdForContents(content::WebContents* contents) {
  auto* identity = contents ? static_cast<TabIdentity*>(contents->GetUserData(kTabIdentityKey)) : nullptr;
  return identity && identity->live_id ? base::SysNSStringToUTF8(identity->live_id) : std::string();
}

void AraratClearDetachedTransfers() {
  [PendingMoves() removeAllObjects];
  DetachedRecoveries().clear();
}

bool AraratCheckRecoveryBarrier() {
  NSString* live = @"ararat-check-recovery-barrier";
  if (!g_epoch || PendingMoves()[live] || DetachedRecoveries().contains(base::SysNSStringToUTF8(live))) return false;
  ARPendingMove* move = [ARPendingMove new];
  move.sourceId = @"ararat-check-recovery-window";
  move.epoch = g_epoch;
  move.entry = @{ @"off_the_record": @NO, @"live_id": live };
  PendingMoves()[live] = move;
  DetachedRecoveries()[base::SysNSStringToUTF8(live)] = std::make_unique<DetachedRecovery>();
  ExpirePendingMove(live, move);
  bool retained = PendingMoves()[live] == move;
  [PendingMoves() removeObjectForKey:live];
  DetachedRecoveries().erase(base::SysNSStringToUTF8(live));
  return retained;
}

uint64_t AraratCheckBeginBeforeUnload(content::WebContents* contents, content::RenderFrameHost* frame, bool guest) {
  auto* args = base::CommandLine::ForCurrentProcess();
  const auto check = args->GetSwitchValueASCII("ararat-check");
  if (args->HasSwitch("ararat-screen") || (check != "profiles" && check != "keyboard" && check != "today" && check != "quit-cancel" && check != "close")) return 0;
  ARWindowHost* host = g_check_dialog_host;
  NSDictionary* page = host && contents ? [host checkDialogPage:contents] : nil;
  NSString* value = page[@"live"];
  std::string live = value.length ? base::SysNSStringToUTF8(value) : std::string();
  auto it = g_check_beforeunload_lives.find(live);
  bool valid = g_check_dialog_installed && host && !guest && contents && frame &&
      frame == contents->GetPrimaryMainFrame() && [page[@"item"] length] &&
      it != g_check_beforeunload_lives.end() && it->second.contents.get() == contents &&
      it->second.document.AsRenderFrameHostIfValid() == frame &&
      g_check_admitted_count < g_check_dialog_limit && !g_check_dialog_seen.contains(live) &&
      g_check_requests.size() < 64 && g_check_request_serial != UINT64_MAX;
  if (!valid) { g_check_dialog_failed = true; return 1; }
  ++g_check_admitted_count;
  g_check_dialog_seen.insert(live);
  uint64_t token = ++g_check_request_serial;
  g_check_requests.emplace(token, CheckRequest{live, it->second.generation, g_check_attempt_generation,
                                                g_check_admitted_count == g_check_cancel_dialog || (check == "today" && g_check_admitted_count == 2), false});
  return token;
}

bool AraratCheckFinishBeforeUnload(uint64_t token, bool success) {
  auto it = g_check_requests.find(token);
  bool valid = it != g_check_requests.end() && g_check_scripted_request == token &&
               CheckRequestCurrent(it->second) && success == !it->second.cancel;
  g_check_scripted_request = 0;
  if (!valid) g_check_dialog_failed = true;
  if (it != g_check_requests.end()) g_check_requests.erase(it);
  return valid && success;
}

uint64_t AraratCheckEnterBeforeUnloadManager(uint64_t token) {
  uint64_t previous = g_check_scripted_request;
  g_check_scripted_request = g_check_ready_request == token ? token : 0;
  g_check_ready_request = 0;
  return previous;
}

void AraratCheckLeaveBeforeUnloadManager(uint64_t previous) {
  g_check_scripted_request = previous;
}

void AraratWindowHostCore::ShowCommandBar(bool search) {
  [(__bridge ARWindowHost*)owner_ dispatchWorkspaceCommand:search ? IDC_FOCUS_SEARCH : IDC_FOCUS_LOCATION
                                                 keyEvent:nil];
}

bool AraratWindowHostCore::DispatchWorkspaceCommand(int command) {
  ARWindowHost* host = (__bridge ARWindowHost*)owner_;
  NSEvent* event = g_workspace_key_dispatch && g_workspace_key_dispatch->host == host
                       ? g_workspace_key_dispatch->event : nil;
  return [host dispatchWorkspaceCommand:command keyEvent:event];
}

bool AraratWindowHostCore::ValidateEmptyCommand(int command) {
  if (!popup_ && (command == IDC_NEW_TAB || command == IDC_FOCUS_LOCATION || command == IDC_FOCUS_SEARCH)) return true;
  NSMenuItem* item = [[NSMenuItem alloc] init];
  item.tag = command;
  item.action = @selector(commandDispatch:);
  return [(id)NSApp.delegate validateUserInterfaceItem:item];
}

bool AraratWindowHostCore::ExecuteEmptyCommand(int command) {
  NSMenuItem* item = [[NSMenuItem alloc] init];
  item.tag = command;
  item.action = @selector(commandDispatch:);
  [(id)NSApp.delegate commandDispatch:item];
  return true;
}

void AraratWindowHostCore::UpdateFindBar(BrowserWindowInterface* browser, const std::u16string& text,
                                         unsigned int start, unsigned int end, int matches, int ordinal, int request_id, bool final_update,
                                         bool visible, bool focus) {
  if (!window() || window()->browser() != browser || closing() || closed()) return;
  ARWindowHost* owner = (__bridge ARWindowHost*)owner_;
  NSString* value = base::SysUTF16ToNSString(text);
  NSString* live = [owner findLiveId] ?: @"";
  [owner.delegate windowHost:owner updateFindBar:@{ @"text": value, @"start": @(start), @"end": @(end),
      @"matches": @(matches), @"ordinal": @(ordinal), @"request_id": @(request_id), @"final_update": @(final_update), @"visible": @(visible), @"focus": @(focus),
      @"live": live, @"profile": owner.profileDirectory }];
}

bool AraratWindowHostCore::FindBarHasFocus(BrowserWindowInterface* browser) const {
  ARWindowHost* owner = (__bridge ARWindowHost*)owner_;
  return window() && window()->browser() == browser && [owner.delegate findBarHasFocusForWindowHost:owner];
}

@interface ARPagePositionView : NSView
@property(nonatomic, weak) ARWindowHost* host;
@end

@implementation ARPagePositionView
@synthesize host = _host;
- (NSView*)hitTest:(NSPoint)point { return nil; }
- (void)setFrameSize:(NSSize)size {
  [super setFrameSize:size];
  [self.host positionPage];
}
- (void)setFrameOrigin:(NSPoint)origin {
  [super setFrameOrigin:origin];
  [self.host positionPage];
}
- (void)viewDidMoveToWindow {
  [super viewDidMoveToWindow];
  [self.host positionPage];
}
@end

@interface ARDevToolsClipView : NSView
@property(nonatomic) NSRect pageRect;
@end

@implementation ARDevToolsClipView
- (NSView*)hitTest:(NSPoint)point {
  if (NSPointInRect([self convertPoint:point fromView:self.superview], self.pageRect)) return nil;
  return [super hitTest:point];
}
@end

void StripObserver::OnTabStripModelChanged(TabStripModel*,
                                            const TabStripModelChange& change,
                                            const TabStripSelectionChange& selection) {
  [host_ stripChanged:change selection:selection strip:strip_];
}

void StripObserver::OnTabCloseCancelled(const tabs::TabInterface* tab) {
  [host_ tabCloseCancelled:tab->GetContents()];
}

void StripObserver::OnSplitTabChanged(const SplitTabChange& change) {
  if (change.type != SplitTabChange::Type::kAdded) return;
  __weak ARWindowHost* host = host_;
  auto split_id = change.split_id;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
      FROM_HERE, base::BindOnce(^{ [host normalizeChromeSplit:split_id]; }));
}

__attribute__((visibility("default"))) id<ARWindowHostAPI>
AraratWindowHostCreate(NSView* contentView, NSString* windowId) {
  AraratInstallAppFocusNotifications();
  return [[ARWindowHost alloc] initWithContentView:contentView windowId:windowId];
}

BOOL AraratSearchSuggestionsEnabled() {
  return g_browser_process->local_state()->GetBoolean(prefs::kSearchSuggestEnabled);
}

void AraratSetSearchSuggestionsEnabled(BOOL enabled) {
  g_browser_process->local_state()->SetBoolean(prefs::kSearchSuggestEnabled, enabled);
}

@implementation ARWindowHost {
  std::unique_ptr<AraratWindowHostCore> core_;
  std::unique_ptr<AraratDownloads> downloads_;
  ARSiteState* site_state_;
  BOOL password_offer_update_queued_;
  ARCapture* capture_;
  BOOL media_update_queued_;
  BOOL extension_update_queued_;
  std::map<BrowserWindowInterface*, std::unique_ptr<StripObserver>> strip_observers_;
  std::map<std::string, std::unique_ptr<HostedProfile>> profile_keep_alives_;
  std::set<std::string> shown_profiles_;
  BrowserWindowInterface* browser_;
  base::OneShotTimer suggest_timer_;
  std::unique_ptr<network::SimpleURLLoader> suggest_loader_;
  PrefChangeRegistrar suggest_pref_observer_;
  base::CallbackListSubscription search_loaded_subscription_;
  base::CancelableTaskTracker history_queries_;
  base::CancelableTaskTracker favicon_queries_;
  SavedFaviconObservations saved_favicon_observations_;
  BOOL workspace_page_hidden_;
  BOOL workspace_remote_;
  base::WeakPtr<content::WebContents> focus_contents_;
  base::WeakPtr<content::WebContents> pip_selected_;
  BOOL restore_tab_focus_;
  NSMutableDictionary<NSValue*, ARTab*>* tabs_;
  NSHashTable<ARPeek*>* peeks_;
  base::WeakPtr<content::WebContents> peek_preferences_contents_;
  NSSet<NSString*>* dimmed_dialog_tabs_;
  NSDictionary<NSString*, NSValue*>* split_frames_;
  NSMutableDictionary<NSString*, NSView*>* split_clips_;
  BOOL split_frozen_;
  ARTabSyncCounts check_tab_sync_counts_;
  NSMutableDictionary<NSValue*, NSString*>* pending_closes_;
  NSMutableArray<NSDictionary*>* pending_opens_;
  NSString* window_id_;
  NSMutableDictionary<NSString*, NSDictionary*>* matrix_states_;
  NSString* command_id_;
  NSString* opening_item_;
  NSString* foreground_open_item_;
  uint64_t opening_stamp_;
  BOOL draining_opens_;
  BOOL loading_profile_;
  BOOL loading_history_;
  std::map<std::string, std::optional<ararat::tab_history::Restore>> history_results_;
  std::map<std::string, uint64_t> history_epochs_;
  BOOL emitted_change_;
  BOOL empty_reported_;
  // U26f: this private host has sent its store a rev 0 snapshot (M2/M3).
  BOOL private_epoch_sent_;
  NSString* profile_before_unload_;
  NSDictionary<NSString*, NSValue*>* split_before_unload_;
  BOOL frozen_before_unload_;
  BOOL remote_before_unload_;
  BOOL hidden_before_unload_;
  BOOL closing_all_;
  BOOL browsers_only_confirmed_;
  BOOL closing_window_;
  BOOL handoff_ready_;
  BOOL switching_for_close_;
  NSUInteger check_close_cancelled_;
  BOOL cookie_started_;
  BOOL cookie_set_;
  BOOL cookie_done_;
  BOOL cookie_isolated_;
  NSMutableArray<NSNumber*>* check_closing_events_;
  base::CallbackListSubscription closing_all_subscription_;
  base::CallbackListSubscription browsers_only_subscription_;
  ARPagePositionView* page_position_view_;
  NSView* devtools_view_;
  ARDevToolsClipView* devtools_clip_;
  NSUInteger devtools_hook_count_;
  id became_key_observer_;
  id resigned_key_observer_;
  id app_became_active_observer_;
  std::unique_ptr<ExtensionPopupCheck> extension_popup_check_;
  NSString* extension_popup_storage_;
  base::OnceClosure check_chooser_close_;
  __weak NSWindow* check_anchor_bubble_;
  NSMutableDictionary<NSString*, id>* check_site_clear_results_;
}

- (BOOL)dispatchPageCommand:(NSInteger)command {
  ARPeek* peek = [self presentedPeek];
  NSView* view = peek.view;
  NSResponder* responder = view.window.firstResponder;
  if (![responder isKindOfClass:NSView.class] ||
      (responder != view && ![(NSView*)responder isDescendantOf:view]))
    peek = nil;

  switch (command) {
    case IDC_FIND:
    case IDC_FIND_NEXT:
    case IDC_FIND_PREVIOUS:
      if (auto* find = FindBarController::From(browser_)) {
        auto* target = peek ? peek.contents : [self presentedActiveContents];
        if (target && find->web_contents() != target) find->ChangeWebContents(target);
        if (peek) {
          find->Show(command != IDC_FIND, command != IDC_FIND_PREVIOUS);
          return YES;
        }
      }
      return NO;
  }
  if (!peek) return NO;
  switch (command) {
    case IDC_BACK: [peek goBack]; return YES;
    case IDC_FORWARD: [peek goForward]; return YES;
    case IDC_RELOAD: [peek reload]; return YES;
    case IDC_RELOAD_BYPASSING_CACHE:
      peek.contents->GetController().Reload(content::ReloadType::BYPASSING_CACHE, true);
      return YES;
  }
  return NO;
}

- (BOOL)dispatchWorkspaceCommand:(NSInteger)command keyEvent:(NSEvent*)event {
  if (core_->popup() && command != IDC_NEW_TAB) return command == IDC_FOCUS_LOCATION || command == IDC_FOCUS_SEARCH;
  if (command == IDC_CLOSE_WINDOW && !core_->private_window()) {
    if (!closing_all_) [self.window performClose:nil];
    return YES;
  }
  if (core_->closing() || core_->closed() || closing_all_ || closing_window_) return core_->popup();
  NSString* name = WorkspaceKeyCommandName(command);
  if (name && event.type == NSEventTypeKeyDown && !MatchesWorkspaceKeyCommand(name, event)) return YES;
  if ([self dispatchPageCommand:command]) return YES;
  if (command == IDC_NEW_TAB) name = @"new_tab";
  else if (command == IDC_FOCUS_LOCATION) name = @"edit_url";
  else if (command == IDC_FOCUS_SEARCH) name = @"search";
  else if (command == IDC_CLOSE_TAB) name = @"close_tab";
  else if (command == IDC_OPTIONS) name = @"settings";
  if (!name) return NO;
  [self.delegate windowHost:self performWorkspaceCommand:name];
  return YES;
}

- (BOOL)checkPaneKeyEquivalent:(NSEvent*)event route:(ARPaneKeyCheckRoute)route {
  NSWindow<CommandDispatchingWindow>* window = (NSWindow<CommandDispatchingWindow>*)self.window;
  id<CommandDispatcherDelegate> delegate = window.commandDispatcher.delegate;
  switch (route) {
    case ARPaneKeyCheckRoutePre:
      return [delegate prePerformKeyEquivalent:event window:window] ==
             ui::PerformKeyEquivalentResult::kHandled;
    case ARPaneKeyCheckRoutePost:
      return [delegate postPerformKeyEquivalent:event window:window isRedispatch:YES] ==
             ui::PerformKeyEquivalentResult::kHandled;
    case ARPaneKeyCheckRouteRedispatch: {
      // A nested postPerformKeyEquivalent: would mask a missing event in the outer redispatch.
      __block BOOL reached = NO;
      id monitor = [NSEvent addLocalMonitorForEventsMatchingMask:NSEventMaskKeyDown handler:^NSEvent*(NSEvent* key) {
        if (key != event) return key;
        reached = self->core_->DispatchWorkspaceCommand(IDC_SELECT_NEXT_TAB);
        return nil;
      }];
      AraratRedispatchKeyboardEvent(core_.get(), input::NativeWebKeyboardEvent(gfx::NativeEvent(event)));
      [NSEvent removeMonitor:monitor];
      return reached;
    }
  }
  return NO;
}

- (NSDictionary<NSString*, id>*)siteState { return [site_state_ snapshot]; }
- (BOOL)changeSitePermission:(NSDictionary<NSString*, id>*)request { return [site_state_ change:request]; }
- (void)closeSiteControls { [site_state_ close]; }
- (void)captureFullPageForDocument:(NSString*)document completion:(void (^)(NSData*, NSString*))completion {
  auto* contents = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  if (!contents) { PostCaptureError(completion, @"tabGone"); return; }
  if (!document || ![[site_state_ document] isEqual:document]) { PostCaptureError(completion, @"navigated"); return; }
  __weak ARWindowHost* host = self;
  auto expected = contents->GetWeakPtr();
  [capture_ fullPage:contents completion:^(NSData* png, NSString* error) {
    ARWindowHost* strong = host;
    if (!strong || !expected) { completion(nil, @"tabGone"); return; }
    if (!strong->browser_ || strong->browser_->GetTabStripModel()->GetActiveWebContents() != expected.get() ||
        ![[strong->site_state_ document] isEqual:document]) { completion(nil, @"navigated"); return; }
    completion(png, error);
  }];
}
- (void)captureRegion:(NSRect)rect document:(NSString*)document completion:(void (^)(NSData*, NSString*))completion {
  auto* contents = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  if (!contents) { PostCaptureError(completion, @"tabGone"); return; }
  if (!document || ![[site_state_ document] isEqual:document]) { PostCaptureError(completion, @"navigated"); return; }
  __weak ARWindowHost* host = self;
  auto expected = contents->GetWeakPtr();
  [capture_ region:rect contents:contents completion:^(NSData* png, NSString* error) {
    ARWindowHost* strong = host;
    if (!strong || !expected) { completion(nil, @"tabGone"); return; }
    if (!strong->browser_ || strong->browser_->GetTabStripModel()->GetActiveWebContents() != expected.get() ||
        ![[strong->site_state_ document] isEqual:document]) { completion(nil, @"navigated"); return; }
    completion(png, error);
  }];
}

- (NSArray<NSDictionary<NSString*, id>*>*)extensionActions {
  return [self extensionActionsWithIconSize:20];
}

- (NSArray<NSDictionary<NSString*, id>*>*)extensionActionsWithIconSize:(NSUInteger)size {
  auto* window = core_->window();
  auto* container = window ? window->extensions() : nullptr;
  auto* model = container ? container->toolbar_model() : nullptr;
  if (!model || !browser_ || size == 0 || size > 128) return @[];
  auto* profile = browser_->GetProfile();
  auto* contents = container->GetActiveWebContents();
  auto* manager = extensions::ExtensionActionManager::Get(profile);
  std::vector<std::string> ids = model->pinned_action_ids();
  for (const auto& id : model->action_ids()) if (!model->IsActionPinned(id)) ids.push_back(id);
  NSMutableArray* result = [NSMutableArray array];
  for (const auto& id : ids) {
    auto found = container->actions().find(id);
    if (found == container->actions().end()) continue;
    auto* action = found->second.get();
    const auto* extension = action->GetExtension();
    if (!extension) continue;
    auto image = action->GetIcon(contents, gfx::Size(static_cast<int>(size), static_cast<int>(size)))
                     .Rasterize(core_->widget()->GetColorProvider());
    NSImage* icon = gfx::Image(image).ToNSImage();
    NSString* name = base::SysUTF16ToNSString(action->GetActionName());
    NSString* tooltip = base::SysUTF16ToNSString(action->GetTooltip(contents));
    auto* state = manager ? manager->GetExtensionAction(*extension) : nullptr;
    const int tab_id = contents ? sessions::SessionTabHelper::IdForTab(contents).id() : -1;
    NSString* badge = state ? base::SysUTF8ToNSString(state->GetDisplayBadgeText(tab_id)) : @"";
    [result addObject:@{ @"id": [NSString stringWithUTF8String:id.c_str()],
                         @"name": name, @"icon": icon ?: [NSImage new], @"tooltip": tooltip,
                         @"enabled": @(contents && action->IsEnabled(contents)),
                         @"pinned": @(model->IsActionPinned(id)),
                         @"pinMutable": @(!profile->IsOffTheRecord() && !model->IsActionForcePinned(id)),
                         @"removable": @(CanRemoveExtension(profile, extension)),
                         @"badgeText": badge,
                         @"focusedTabId": @(tab_id),
                         @"badgeBackgroundColor": @(state ? state->GetBadgeBackgroundColor(tab_id) : 0),
                         @"badgeTextColor": @(state ? state->GetBadgeTextColor(tab_id) : 0) }];
  }
  return result;
}

- (NSString*)setExtensionPinned:(NSString*)identifier pinned:(BOOL)pinned {
  if (!browser_ || !identifier.length) return @"unknown";
  if (browser_->GetProfile()->IsOffTheRecord()) return @"incognito";
  auto* window = core_->window();
  auto* container = window ? window->extensions() : nullptr;
  auto* model = container ? container->toolbar_model() : nullptr;
  std::string id = base::SysNSStringToUTF8(identifier);
  auto* action = container ? static_cast<ExtensionActionViewModel*>(container->GetActionForId(id)) : nullptr;
  if (!model || !model->HasAction(id) || !action || !action->GetExtension()) return @"unknown";
  if (model->IsActionForcePinned(id)) return @"forced";
  if (model->IsActionPinned(id) == static_cast<bool>(pinned)) return @"unchanged";
  model->SetActionVisibility(id, pinned);
  return @"done";
}

- (NSString*)extensionManagementURL:(NSString*)identifier {
  if (!browser_ || browser_->IsDeleteScheduled() || core_->closing() || core_->closed() ||
      closing_all_ || closing_window_ || !identifier.length) return nil;
  auto* window = core_->window();
  auto* container = window ? window->extensions() : nullptr;
  const std::string id = base::SysNSStringToUTF8(identifier);
  auto* action = container ? container->GetActionForId(id) : nullptr;
  auto* extension = action ? static_cast<ExtensionActionViewModel*>(action)->GetExtension() : nullptr;
  auto* registry = extensions::ExtensionRegistry::Get(browser_->GetProfile());
  if (!extension || !registry || registry->enabled_extensions().GetByID(id) != extension ||
      extensions::Manifest::IsComponentLocation(extension->location())) return nil;
  return base::SysUTF8ToNSString("chrome://extensions/?id=" + id);
}

- (void)removeExtension:(NSString*)identifier completion:(void (^)(NSString*, NSString*))completion {
  if (!browser_ || browser_->IsDeleteScheduled() || core_->closing() || core_->closed() ||
      closing_all_ || closing_window_ || !identifier.length) { PostExtensionRemoval(completion, @"unknown", @""); return; }
  auto* profile = browser_->GetProfile();
  auto* window = core_->window();
  auto* container = window ? window->extensions() : nullptr;
  auto* action = container ? container->GetActionForId(base::SysNSStringToUTF8(identifier)) : nullptr;
  auto* model = action ? static_cast<ExtensionActionViewModel*>(action) : nullptr;
  const extensions::Extension* extension = model ? model->GetExtension() : nullptr;
  if (!extension) { PostExtensionRemoval(completion, @"unknown", @""); return; }
  if (!CanRemoveExtension(profile, extension)) { PostExtensionRemoval(completion, @"forced", @""); return; }
  ExtensionUninstallRequest::Start(profile, core_->GetNativeWindow(), extension, completion);
}

- (void)setExtensionAnchor:(NSRect)rect {
  NSView* root = self.window.contentView;
  if (!root.isFlipped) rect.origin.y = NSHeight(root.bounds) - NSMaxY(rect);
  core_->SetExtensionAnchor(gfx::Rect(NSMinX(rect), NSMinY(rect), NSWidth(rect), NSHeight(rect)));
}

- (void)runExtensionAction:(NSString*)identifier {
  auto* window = core_->window();
  auto* container = window ? window->extensions() : nullptr;
  auto* action = container ? container->GetActionForId(identifier.UTF8String) : nullptr;
  if (action) action->ExecuteUserAction(ToolbarActionViewModel::InvocationSource::kMenuEntry);
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "ext-actions" ||
      base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") == "ext-actions" ||
      base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") == "extensions") {
    auto* popup = ExtensionPopup::last_popup_for_testing();
    std::fprintf(stderr, "ararat-trace: ext-action id=%s found=%d popup=%d visible=%d\n",
                 identifier.UTF8String, action != nullptr, popup != nullptr,
                 popup && popup->GetWidget() ? popup->GetWidget()->IsVisible() : 0);
    NSLog(@"ararat-trace: ext-action container actions=%@", [self extensionActions]);
  }
}

// The action popup is an ExtensionPopup (a views bubble), not a Browser, so it never reaches
// the create_host callback the Runtime's `popups` list is built from. This seam names it.
- (NSDictionary<NSString*, id>*)checkExtensionActionPopup {
  auto* flags = base::CommandLine::ForCurrentProcess();
  const auto check = flags->GetSwitchValueASCII("ararat-check");
  const auto screen = flags->GetSwitchValueASCII("ararat-screen");
  if (check != "ext-actions" && screen != "ext-actions" && screen != "extensions") return @{};
  auto* popup = ExtensionPopup::last_popup_for_testing();
  bool visible = popup && popup->GetWidget() && popup->GetWidget()->IsVisible();
  NSWindow* window = visible ? popup->GetWidget()->GetNativeWindow().GetNativeNSWindow() : nil;
  return @{ @"shown": @(visible),
            @"class": window ? NSStringFromClass([window class]) : @"",
            @"window": window ?: (id)NSNull.null };
}

- (void)checkDismissExtensionActionPopup {
  auto* flags = base::CommandLine::ForCurrentProcess();
  const auto check = flags->GetSwitchValueASCII("ararat-check");
  const auto screen = flags->GetSwitchValueASCII("ararat-screen");
  if (check != "ext-actions" && screen != "ext-actions" && screen != "extensions") return;
  auto* window = core_->window();
  auto* container = window ? window->extensions() : nullptr;
  if (container) container->HideActivePopup();
}

- (BOOL)checkIsExtensionAppPopup {
  auto* args = base::CommandLine::ForCurrentProcess();
  return (args->GetSwitchValueASCII("ararat-check") == "ext-windows-popup" ||
      (args->GetSwitchValueASCII("ararat-screen") == "extensions" && args->HasSwitch("ararat-page-only-menu-check"))) &&
      browser_ && browser_->GetType() == BrowserWindowInterface::TYPE_APP_POPUP;
}

- (void)checkExtensionAction:(NSInteger)command {
  auto* flags = base::CommandLine::ForCurrentProcess();
  if (flags->GetSwitchValueASCII("ararat-check") != "ext-popup" && flags->GetSwitchValueASCII("ararat-check") != "keyboard" && flags->GetSwitchValueASCII("ararat-screen") != "extensions" && flags->GetSwitchValueASCII("ararat-screen") != "keyboard") return;
  auto* window = core_->window();
  auto* container = window ? window->extensions() : nullptr;
  if (!container || !browser_) return;
  const std::string id = "kmgaadhbnkendcanjninlfmfgehagggl";
  auto* action = container->GetActionForId(id);
  if (!action) return;
  if (command == 0 || command == 5) {
    extension_popup_check_ = std::make_unique<ExtensionPopupCheck>(browser_->GetProfile());
    if (command == 0) action->ExecuteUserAction(ToolbarActionViewModel::InvocationSource::kMenuEntry);
  } else if (command == 1) {
    container->HideActivePopup();
  } else if (command == 2) {
    action->ExecuteUserAction(ToolbarActionViewModel::InvocationSource::kMenuEntry);
  } else if (command == 3 && extension_popup_check_ && extension_popup_check_->current) {
    extension_popup_check_->current->host_contents()->GetPrimaryMainFrame()->ExecuteJavaScriptForTests(
        u"window.close()", base::NullCallback(), content::ISOLATED_WORLD_ID_GLOBAL);
  } else if (command == 4 && extension_popup_check_) {
    __weak ARWindowHost* host = self;
    container->ShowToolbarActionPopupForAPICall(id, base::BindOnce(^(extensions::ExtensionHost* popup) {
      ARWindowHost* strong = host;
      if (strong && strong->extension_popup_check_) strong->extension_popup_check_->api_callback = popup != nullptr;
    }));
  }
}

- (NSDictionary<NSString*, id>*)checkExtensionActionState {
  auto* flags = base::CommandLine::ForCurrentProcess();
  if (flags->GetSwitchValueASCII("ararat-check") != "ext-popup" && flags->GetSwitchValueASCII("ararat-check") != "keyboard" && flags->GetSwitchValueASCII("ararat-screen") != "extensions" && flags->GetSwitchValueASCII("ararat-screen") != "keyboard") return @{};
  auto* check = extension_popup_check_.get();
  if (!check) return @{};
  auto* popup = ExtensionPopup::last_popup_for_testing();
  auto* contents = check->current ? check->current->host_contents() : nullptr;
  if (contents && !extension_popup_storage_) {
    __weak ARWindowHost* host = self;
    contents->GetPrimaryMainFrame()->ExecuteJavaScriptForTests(
        u"document.body.dataset.stored || ''", base::BindOnce(^(base::Value result) {
          ARWindowHost* strong = host;
          if (strong && result.is_string() && !result.GetString().empty())
            strong->extension_popup_storage_ = [NSString stringWithUTF8String:result.GetString().c_str()];
        }), content::ISOLATED_WORLD_ID_GLOBAL);
  }
  NSWindow* popup_window = popup && popup->GetWidget() ? popup->GetWidget()->GetNativeWindow().GetNativeNSWindow() : nil;
  return @{ @"loaded": @(check->loaded), @"destroyed": @(check->destroyed),
            @"title": contents ? (base::SysUTF16ToNSString(contents->GetTitle()) ?: @"") : @"",
            @"storage": extension_popup_storage_ ?: @"",
            @"anchor": @(popup && popup->anchor_widget() == core_->widget()),
            @"api_callback": @(check->api_callback), @"window": popup_window ?: (id)NSNull.null };
}

- (AraratWindowHostCore*)hostCore { return core_.get(); }

- (void)refreshPageDialogDims {
  id<ARWindowHostDelegate> delegate = self.delegate;
  if (![delegate respondsToSelector:@selector(windowHost:pageDialogDim:container:frame:visible:)]) return;
  NSView* card = page_position_view_.superview;
  NSView* root = core_->GetNativeWindow().GetNativeNSWindow().contentView;
  NSMutableSet<NSString*>* visible = [NSMutableSet set];
  if (card && root && card.window == root.window) {
    for (ARTab* tab in tabs_.objectEnumerator) {
      auto* contents = tab.contents;
      if (!contents || contents->GetVisibility() == content::Visibility::HIDDEN) continue;
      auto* manager = web_modal::WebContentsModalDialogManager::FromWebContents(contents);
      if (!manager || !manager->IsDialogActive()) continue;
      NSRect rect = [self modalPageRectForContents:contents];
      if (!root.isFlipped) rect.origin.y = NSHeight(root.bounds) - NSMaxY(rect);
      rect = [page_position_view_ convertRect:rect fromView:root];
      [delegate windowHost:self pageDialogDim:tab.liveId container:page_position_view_ frame:rect visible:YES];
      [visible addObject:tab.liveId];
    }
  }
  for (NSString* identifier in dimmed_dialog_tabs_) {
    if (![visible containsObject:identifier])
      [delegate windowHost:self pageDialogDim:identifier container:nil frame:NSZeroRect visible:NO];
  }
  dimmed_dialog_tabs_ = visible;
}

@synthesize delegate = _delegate;

- (instancetype)initWithContentView:(NSView*)content_view windowId:(NSString*)windowId {
  DCHECK([NSThread isMainThread]);
  self = [super init];
  if (self) {
    core_ =
        std::make_unique<AraratWindowHostCore>(gfx::NativeView(content_view),
                                               (__bridge void*)self);
    tabs_ = [NSMutableDictionary dictionary];
    pending_closes_ = [NSMutableDictionary dictionary];
    pending_opens_ = [NSMutableArray array];
    auto* command_line = base::CommandLine::ForCurrentProcess();
    std::string check = command_line->GetSwitchValueASCII("ararat-check");
    if (check == "quit" || check == "quit-cancel" || check == "close" || check == "devtools" ||
        command_line->HasSwitch("ararat-screen"))
      check_closing_events_ = [NSMutableArray array];
    window_id_ = [windowId copy];
    [ReportingHosts() addObject:self];
    __weak ARWindowHost* host = self;
    capture_ = [ARCapture new];
    site_state_ = [[ARSiteState alloc] initWithChanged:^{
      ARWindowHost* strong = host;
      if ([strong.delegate respondsToSelector:@selector(siteStateChangedForWindowHost:)])
        [strong.delegate siteStateChangedForWindowHost:strong];
    }];
    became_key_observer_ = [NSNotificationCenter.defaultCenter
        addObserverForName:NSWindowDidBecomeKeyNotification object:self.window queue:nil
        usingBlock:^(NSNotification*) {
          [host updateActive:YES];
          [host restorePresentedTabFocus];
        }];
    resigned_key_observer_ = [NSNotificationCenter.defaultCenter
        addObserverForName:NSWindowDidResignKeyNotification object:self.window queue:nil
        usingBlock:^(NSNotification*) { [host updateActive:NO]; }];
    app_became_active_observer_ = [NSNotificationCenter.defaultCenter
        addObserverForName:NSApplicationDidBecomeActiveNotification object:NSApp queue:nil
        usingBlock:^(NSNotification*) { [host restorePresentedTabFocus]; }];
    closing_all_subscription_ = chrome::AddClosingAllBrowsersCallback(
        base::BindRepeating(^(bool closing) {
          ARWindowHost* strong_host = host;
          if (!strong_host) return;
          [strong_host->check_closing_events_ addObject:@(closing)];
          BOOL was_closing = strong_host->closing_all_;
          strong_host->closing_all_ = closing;
          if (closing && !was_closing) {
            strong_host->favicon_queries_.TryCancelAll();
            if (strong_host.delegate)
              [strong_host.delegate windowHostWillBeginClosing:strong_host];
          }
          if (!closing && was_closing) {
            strong_host->browsers_only_confirmed_ = NO;
            if (strong_host->closing_window_)
              strong_host->core_->OnCloseCancelled();
            else {
              if (strong_host.delegate) [strong_host.delegate windowHostClosingAllCancelled:strong_host];
              [strong_host emitCause:@"Engine"];
            }
          }
        }));
    browsers_only_subscription_ = chrome::AddAraratBrowsersOnlyConfirmedCallback(
        base::BindRepeating(^{
          ARWindowHost* strong_host = host;
          if (!strong_host || !strong_host->closing_all_) return;
          strong_host->browsers_only_confirmed_ = YES;
          [strong_host finishBrowsersOnlyCloseIfEmpty];
        }));
  }
  return self;
}

- (void)dealloc {
  for (ARPeek* peek in peeks_) [peek invalidate];
  downloads_.reset();
  [ReportingHosts() removeObject:self];
  if (became_key_observer_) [NSNotificationCenter.defaultCenter removeObserver:became_key_observer_];
  if (resigned_key_observer_) [NSNotificationCenter.defaultCenter removeObserver:resigned_key_observer_];
  if (app_became_active_observer_)
    [NSNotificationCenter.defaultCenter removeObserver:app_became_active_observer_];
}

- (void)updateActive:(BOOL)active {
  core_->SetShortcutActivation(active);
  if (IsProfileCheck()) std::fprintf(stderr, "ararat-trace: profile-activation name=%s active=%d browser=%d\n", core_->profile_name().c_str(), active, browser_ != nullptr);
  // Why not reject all closing hosts: beforeunload may switch profiles and cancel.
  if (!browser_ || browser_->IsDeleteScheduled() || browser_->GetType() != BrowserWindowInterface::TYPE_NORMAL) return;
  auto* manager = BrowserActiveStateManager::From(browser_);
  if (!manager) return;
  if (active) manager->DidBecomeActive();
  else manager->DidBecomeInactive();
}

- (void)activateBrowser {
  if (auto* window = core_->window()) window->Activate();
}

- (void)showBrowserProfile:(BrowserWindowInterface*)browser {
  const auto name = browser->GetProfile()->GetPath().BaseName().value();
  if (closing_all_) {
    if (name != core_->profile_name())
      [self.delegate windowHost:self showProfile:[NSString stringWithUTF8String:name.c_str()]];
    [self setClosePresentationProfile:[NSString stringWithUTF8String:name.c_str()]];
    return;
  }
  if (name != core_->profile_name())
    [self.delegate windowHost:self showProfile:[NSString stringWithUTF8String:name.c_str()]];
}

- (void)showBrowserProfileForClose:(BrowserWindowInterface*)browser {
  [self showBrowserProfile:browser];
  const auto name = browser->GetProfile()->GetPath().BaseName().value();
  [self setClosePresentationProfile:[NSString stringWithUTF8String:name.c_str()]];
}

- (void)setDelegate:(id<ARWindowHostDelegate>)delegate {
  DCHECK([NSThread isMainThread]);
  _delegate = delegate;
  // Why not reuse this process-wide snapshot for a private store: pass 3 must send that store its own rev 0 snapshot.
  if (delegate && !g_epoch) {
    AraratClearDetachedTransfers();
    base::Time started = base::Process::Current().CreationTime();
    if (started.is_null()) started = base::Time::Now();
    g_epoch = started.InMillisecondsSinceUnixEpoch();
    g_revision = 0;
    if (IsPrivateWindowTrace()) std::fprintf(stderr, "ararat-trace: private-epoch initial window=%s epoch=%llu private=%d\n", window_id_.UTF8String, static_cast<unsigned long long>(g_epoch), [self isPrivateWindow]);
    [delegate windowHost:self didReceiveTransaction:@{
      @"epoch": @(g_epoch), @"rev": @0, @"cause": @"Engine", @"off_the_record": @([self isPrivateWindow]), @"strips": @[]
    }];
  }
}

- (NSWindow*)window {
  DCHECK([NSThread isMainThread]);
  return core_->GetNativeWindow().GetNativeNSWindow();
}

- (void)close {
  DCHECK([NSThread isMainThread]);
  // Why not release here: a cancelled close must keep the keep-alive.
  if (core_->windows().empty()) {
    [self discardPendingOpens];
    profile_keep_alives_.clear();
  }
  core_->Close();
}

- (void)beginClosing {
  closing_window_ = YES;
  favicon_queries_.TryCancelAll();
  if (self.delegate) [self.delegate windowHostWillBeginClosing:self];
}

- (void)installCheckDialogFactory {
  auto* args = base::CommandLine::ForCurrentProcess();
  const auto check = args->GetSwitchValueASCII("ararat-check");
  if (args->HasSwitch("ararat-screen") ||
      (check != "profiles" && check != "keyboard" && check != "today" && check != "quit-cancel" && check != "close")) return;
  g_check_dialog_count = 0;
  g_check_cancel_dialog = 1;
  g_check_dialog_limit = 0;
  g_check_admitted_count = 0;
  g_check_dialog_seen.clear();
  ++g_check_attempt_generation;
  g_check_dialog_pages = [NSMutableArray array];
  g_check_dialog_host = self;
  g_check_dialog_installed = true;
  std::fprintf(stderr, "ararat-check-dialog: install pid=%d check=%s\n", getpid(), check.c_str());
  javascript_dialogs::AppModalDialogManager::GetInstance()->SetNativeDialogFactory(
      base::BindRepeating([](std::unique_ptr<javascript_dialogs::AppModalDialogController> controller)
          -> javascript_dialogs::AppModalDialogView* {
        auto* contents = controller->web_contents();
        ARWindowHost* host = g_check_dialog_host;
        NSDictionary* page = host && contents ? [host checkDialogPage:contents] : nil;
        NSString* live = page[@"live"];
        std::string live_id = live.length ? base::SysNSStringToUTF8(live) : std::string();
        auto registered = g_check_beforeunload_lives.find(live_id);
        bool owned = contents && contents->GetPrimaryMainFrame() && [page[@"item"] length] && registered != g_check_beforeunload_lives.end() &&
                     registered->second.contents.get() == contents &&
                     registered->second.document.AsRenderFrameHostIfValid() == contents->GetPrimaryMainFrame();
        auto request = std::find_if(g_check_requests.begin(), g_check_requests.end(), [&](const auto& entry) {
          return !entry.second.claimed && entry.second.live == live_id && CheckRequestCurrent(entry.second);
        });
        bool expected = controller->is_before_unload_dialog() && owned && request != g_check_requests.end();
        if (!expected) g_check_dialog_failed = true;
        uint64_t token = expected ? request->first : 0;
        bool cancel = !expected || request->second.cancel;
        if (expected) request->second.claimed = true;
        if (g_check_dialog_count < 32) std::fprintf(stderr, "ararat-check-dialog: request pid=%d beforeunload=%d owned=%d count=%lu limit=%lu expected=%d\n", getpid(), controller->is_before_unload_dialog(), owned, (unsigned long)g_check_dialog_count, (unsigned long)g_check_dialog_limit, expected);
        if (expected && contents->GetDelegate()) contents->GetDelegate()->ActivateContents(contents);
        if (expected && host && contents) [g_check_dialog_pages addObject:[host checkDialogPage:contents]];
        return new CheckDialog(std::move(controller), expected, token, cancel);
      }));
}

- (void)expectCheckDialogs:(NSUInteger)limit {
  if (!g_check_dialog_installed) { g_check_dialog_failed = true; return; }
  g_check_dialog_seen.clear();
  g_check_admitted_count = g_check_dialog_count;
  ++g_check_attempt_generation;
  g_check_dialog_limit = limit;
}

- (BOOL)checkDialogIntegrity { return !g_check_dialog_failed && g_check_requests.empty(); }

- (NSDictionary*)checkDialogPage:(content::WebContents*)contents {
  ARTab* tab = tabs_[[NSValue valueWithPointer:contents]];
  NSDictionary* presentation = [self checkPagePresentation:tab.liveId ?: @""];
  return @{ @"profile": self.profileDirectory ?: @"", @"live": tab.liveId ?: @"", @"item": tab.itemId ?: @"",
            @"active": @(contents && contents == [self presentedActiveContents]),
            @"presented": presentation[@"presented"] ?: @NO, @"attachment": presentation };
}

- (NSDictionary<NSString*, id>*)checkPagePresentation:(NSString*)liveId {
  auto* active = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  ARTab* tab = active ? tabs_[[NSValue valueWithPointer:active]] : nil;
  NSView* view = active ? active->GetNativeView().GetNativeNSView() : nil;
  NSView* card = page_position_view_.superview;
  NSWindow* window = core_->GetNativeWindow().GetNativeNSWindow();
  auto* pageHost = core_->page_host();
  BOOL shared = AraratUsesSharedCompositor() && !core_->devtools();
  BOOL target = view && tab && [tab.liveId isEqualToString:liveId] &&
      (!shared || (pageHost && pageHost->native_view() == active->GetNativeView()));
  BOOL host = shared ? (pageHost && pageHost->GetWidget() == core_->widget() && pageHost->GetVisible())
                     : (view && card && [view isDescendantOf:card]);
  BOOL windowMatch = view && card && window && view.window == window && card.window == window;
  BOOL visible = view && !view.isHiddenOrHasHiddenAncestor;
  NSRect pageRect = view.window ? [view convertRect:view.bounds toView:nil] : NSZeroRect;
  NSView* root = window.contentView;
  gfx::Rect expected = core_->page_rect();
  NSRect expectedRoot = NSMakeRect(expected.x(), expected.y(), expected.width(), expected.height());
  if (root && !root.isFlipped) expectedRoot.origin.y = NSHeight(root.bounds) - NSMaxY(expectedRoot);
  NSRect expectedWindow = root ? [root convertRect:expectedRoot toView:nil] : NSZeroRect;
  BOOL actualBounds = !NSIsEmptyRect(pageRect) && !NSIsEmptyRect(expectedWindow) &&
      std::abs(NSMinX(pageRect) - NSMinX(expectedWindow)) <= 2 && std::abs(NSMinY(pageRect) - NSMinY(expectedWindow)) <= 2 &&
      std::abs(NSWidth(pageRect) - NSWidth(expectedWindow)) <= 2 && std::abs(NSHeight(pageRect) - NSHeight(expectedWindow)) <= 2;
  BOOL bounds = shared ? (pageHost && !expected.IsEmpty() && pageHost->bounds() == expected && actualBounds)
                       : (view && card && !NSIsEmptyRect(view.bounds));
  NSPoint point = NSMakePoint(NSMidX(pageRect), NSMidY(pageRect));
  NSView* hit = root.superview ? [root hitTest:[root.superview convertPoint:point fromView:nil]] : nil;
  BOOL pageHit = view && hit && [hit isDescendantOf:view];
  return @{ @"compositor": shared ? @"c2" : @"c1", @"rtl": @(base::i18n::IsRTL()), @"live": tab.liveId ?: @"", @"target": @(target), @"host": @(host),
            @"window": @(windowMatch), @"visible": @(visible), @"bounds": @(bounds),
            @"page_hit": @(pageHit), @"page_frame": NSStringFromRect(pageRect), @"expected_frame": NSStringFromRect(expectedWindow),
            @"presented": @(target && host && visible && (!shared || (windowMatch && bounds))) };
}

- (NSUInteger)checkDialogCount { return g_check_dialog_count; }
- (BOOL)checkDialogHostForContents:(content::WebContents*)contents {
  auto* manager = web_modal::WebContentsModalDialogManager::FromWebContents(contents);
  return manager && manager->delegate() &&
      manager->delegate()->GetWebContentsModalDialogHost(contents) == core_->modal_dialog_host_for(contents);
}
- (void)configureProfileCloseCheck:(NSUInteger)cancelDialog {
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if (check != "profiles" && check != "quit-cancel") return;
  [self installCheckDialogFactory];
  g_check_cancel_dialog = cancelDialog;
  g_check_dialog_limit = cancelDialog ? cancelDialog : self.tabs.count;
  g_check_beforeunload_profiles = [NSMutableArray array];
}
- (NSDictionary<NSString*, id>*)checkProfileCloseState {
  return @{ @"dialogs": @(g_check_dialog_count), @"close_cancelled": @(check_close_cancelled_),
            @"closing": @(core_->closing()), @"closed": @(core_->closed()),
            @"browsers": @(core_->windows().size()), @"beforeunload_profiles": g_check_beforeunload_profiles ?: @[],
            @"dialog_pages": [g_check_dialog_pages copy] ?: @[] };
}
- (NSArray<NSNumber*>*)checkClosingEvents { return [check_closing_events_ copy] ?: @[]; }
- (BOOL)checkTryingToQuit { return browser_shutdown::IsTryingToQuit(); }
- (NSUInteger)checkStockBrowsers { return AraratStockBrowserCount(); }

- (NSDictionary<NSString*, id>*)checkPictureInPictureWindow {
  auto* manager = PictureInPictureWindowManager::GetInstance();
  auto* opener = manager->GetWebContents();
  if (!opener) return @{};
  ARTab* tab = tabs_[[NSValue valueWithPointer:opener]];
  if (!tab) return @{};
  auto* child = manager->GetChildWebContents();
  NSWindow* childWindow = child ? child->GetNativeView().GetNativeNSView().window : nil;
  for (NSWindow* window in NSApp.windows) {
    auto* widget = views::Widget::GetWidgetForNativeWindow(gfx::NativeWindow(window));
    if (!widget || widget->IsClosed() || !window.isVisible) continue;
    if (child ? window != childWindow : widget->GetName() != "AraratVideoOverlayWindow") continue;
    auto* nonClient = widget->non_client_view();
    auto* frame = nonClient ? nonClient->frame_view() : nullptr;
    NSMutableArray* controls = [NSMutableArray array];
    std::vector<views::View*> pending = {widget->GetRootView()};
    while (!pending.empty()) {
      views::View* view = pending.back();
      pending.pop_back();
      if (!view->GetVisible()) continue;
      for (views::View* subview : view->children()) pending.push_back(subview);
      auto* button = views::Button::AsButton(view);
      if (!button || !button->IsDrawn() || button->size().IsEmpty()) continue;
      const gfx::Rect r = button->GetBoundsInScreen();
      [controls addObject:@{ @"name": base::SysUTF16ToNSString(button->GetViewAccessibility().GetCachedName()),
                             @"enabled": @(button->GetEnabled()),
                             @"x": @(r.x()), @"y": @(r.y()), @"width": @(r.width()), @"height": @(r.height()) }];
    }
    return @{ @"opener": tab.liveId, @"document": @(child != nullptr),
              @"window_number": @(window.windowNumber), @"widget": base::SysUTF8ToNSString(widget->GetName()),
              @"frame": frame ? base::SysUTF8ToNSString(std::string(frame->GetClassName())) : @"",
              @"controls": controls };
  }
  return @{};
}
- (NSUInteger)checkBrowserViews {
  NSUInteger count = 0;
  for (const auto& [name, window] : core_->windows()) {
    auto* browser = window->browser();
    if (browser && BrowserWindow::FromBrowser(browser)->AsBrowserView()) ++count;
  }
  return count;
}

- (NSDictionary<NSString*, id>*)checkFullscreenState {
  auto* command = base::CommandLine::ForCurrentProcess();
  if (!core_->window() || (command->GetSwitchValueASCII("ararat-check") != "fullscreen" &&
                          command->GetSwitchValueASCII("ararat-screen") != "window-drag" &&
                          command->GetSwitchValueASCII("ararat-screen") != "fullscreen" &&
                          command->GetSwitchValueASCII("ararat-check") != "keyboard" &&
                          command->GetSwitchValueASCII("ararat-screen") != "keyboard")) return @{};
  auto* manager = ExclusiveAccessManager::From(core_->window()->browser());
  if (!manager) return @{};
  auto* controller = manager->fullscreen_controller();
  auto* contents = core_->window()->browser()->GetTabStripModel()->GetActiveWebContents();
  auto* view = contents ? contents->GetRenderWidgetHostView() : nullptr;
  return @{ @"window": @(core_->IsFullscreen()), @"tab": @(controller->IsTabFullscreen()),
            @"transitioning": @(core_->IsFullscreenTransitioning()),
            @"tab_or_pending": @(controller->IsWindowFullscreenForTabOrPending()),
            @"browser": @(controller->IsFullscreenForBrowser()),
            @"bubble_created": @(core_->window()->HasExclusiveAccessBubbleForCheck()),
            @"bubble_visible": @(core_->window()->IsExclusiveAccessBubbleVisibleForCheck()),
            @"completion_without_browser": @(g_fullscreen_completion_without_browser),
            @"view_focused": @(view && view->HasFocus()) };
}

- (void)checkFullscreenAction:(NSInteger)action {
  auto* command = base::CommandLine::ForCurrentProcess();
  if (!core_->window() || (command->GetSwitchValueASCII("ararat-check") != "fullscreen" &&
                          command->GetSwitchValueASCII("ararat-screen") != "fullscreen" &&
                          command->GetSwitchValueASCII("ararat-check") != "keyboard" &&
                          command->GetSwitchValueASCII("ararat-screen") != "keyboard")) return;
  auto* manager = ExclusiveAccessManager::From(core_->window()->browser());
  if (!manager) return;
  if (action == 0) {
    input::NativeWebKeyboardEvent event(blink::WebInputEvent::Type::kRawKeyDown, 0, base::TimeTicks::Now());
    event.windows_key_code = ui::VKEY_ESCAPE;
    manager->HandleUserKeyEvent(event);
    input::NativeWebKeyboardEvent up(blink::WebInputEvent::Type::kKeyUp, 0, base::TimeTicks::Now());
    up.windows_key_code = ui::VKEY_ESCAPE;
    if (core_->window() && ExclusiveAccessManager::From(core_->window()->browser()) == manager)
      manager->HandleUserKeyEvent(up);
  } else if (action == 1) {
    manager->fullscreen_controller()->ToggleBrowserFullscreenMode(true);
  } else if (action == 2 && command->GetSwitchValueASCII("ararat-check") == "fullscreen") {
    core_->SetFullscreen(false, display::kInvalidDisplayId);
  } else if (action == 3 && command->GetSwitchValueASCII("ararat-check") == "fullscreen") {
    auto* strip = core_->window()->browser()->GetTabStripModel();
    if (strip->count() >= 2) strip->ActivateTabAt(strip->active_index() == 0 ? 1 : 0);
  } else if (action == 4 && command->GetSwitchValueASCII("ararat-check") == "fullscreen") {
    auto* strip = core_->window()->browser()->GetTabStripModel();
    if (strip->count() >= 2) strip->CloseWebContentsAt(strip->active_index(), TabCloseTypes::CLOSE_CREATE_HISTORICAL_TAB);
  } else if (action == 5 && command->GetSwitchValueASCII("ararat-check") == "fullscreen") {
    auto* controller = manager->fullscreen_controller();
    controller->ToggleBrowserFullscreenMode(true);
    g_fullscreen_completion_called = false;
    controller->RunOrDeferUntilTransitionIsComplete(base::BindOnce([] { g_fullscreen_completion_called = true; }));
    const bool deferred = !g_fullscreen_completion_called;
    [self setProfileDirectory:@"Fullscreen Check"];
    const bool missing = core_->window() == nullptr;
    core_->FullscreenStateChanged();
    g_fullscreen_completion_without_browser = deferred && missing && g_fullscreen_completion_called;
  }
}
- (void)checkOpenDevTools {
  if ((!IsDevToolsCheck() && base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "popup") || !browser_) return;
  auto* active = browser_->GetTabStripModel()->GetActiveWebContents();
  if (active) DevToolsWindow::OpenDevToolsWindow(active, DevToolsToggleAction::Show(), DevToolsOpenedByAction::kUnknown);
}
- (void)checkCloseDevTools {
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if ((check != "devtools" && check != "popup") || !browser_) return;
  auto* active = browser_->GetTabStripModel()->GetActiveWebContents();
  auto* window = active ? DevToolsWindow::GetInstanceForInspectedWebContents(active) : nullptr;
  if (!window) return;
  if (window->IsDocked()) DevToolsWindow::ToggleDevToolsWindow(browser_, DevToolsToggleAction::Toggle());
  else if (auto* contents = window->GetDevToolsWebContents().get()) contents->Close();
}
- (NSDictionary<NSString*, id>*)checkDevToolsState {
  if (!IsDevToolsCheck()) return @{};
  auto* active = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  auto* window = active ? DevToolsWindow::GetInstanceForInspectedWebContents(active) : nullptr;
  NSView* card = page_position_view_.superview;
  NSView* page = active ? active->GetNativeView().GetNativeNSView() : nil;
  NSRect cardRect = card ? [card convertRect:card.bounds toView:nil] : NSZeroRect;
  NSRect pageRect = page && page.window ? [page convertRect:page.bounds toView:nil] : NSZeroRect;
  NSRect devtoolsRect = devtools_view_.window ? [devtools_view_ convertRect:devtools_view_.bounds toView:nil] : NSZeroRect;
  DevToolsContentsResizingStrategy strategy;
  if (active) DevToolsWindow::GetInTabWebContents(active, &strategy);
  gfx::Rect devtoolsBounds, pageBounds;
  if (card) ApplyDevToolsContentsResizingStrategy(strategy, gfx::Rect(static_cast<int>(NSWidth(card.bounds)), static_cast<int>(NSHeight(card.bounds))), &devtoolsBounds, &pageBounds);
  NSRect expected = card ? NSMakeRect(pageBounds.x(), card.isFlipped ? pageBounds.y() : NSHeight(card.bounds) - pageBounds.bottom(), pageBounds.width(), pageBounds.height()) : NSZeroRect;
  NSRect expectedWindow = card ? [card convertRect:expected toView:nil] : NSZeroRect;
  NSView* pageBranch = page;
  NSView* devtoolsBranch = devtools_view_;
  while (pageBranch && ![devtoolsBranch isDescendantOf:pageBranch.superview]) pageBranch = pageBranch.superview;
  while (devtoolsBranch && devtoolsBranch.superview != pageBranch.superview) devtoolsBranch = devtoolsBranch.superview;
  NSArray<NSView*>* siblings = pageBranch.superview.subviews;
  NSUInteger pageIndex = [siblings indexOfObjectIdenticalTo:pageBranch];
  NSUInteger devtoolsIndex = [siblings indexOfObjectIdenticalTo:devtoolsBranch];
  BOOL above = pageIndex != NSNotFound && devtoolsIndex != NSNotFound && pageIndex > devtoolsIndex;
  NSView* root = core_->GetNativeWindow().GetNativeNSWindow().contentView;
  NSPoint pagePoint = NSMakePoint(NSMidX(pageRect), NSMidY(pageRect));
  NSPoint toolsPoint = NSMakePoint((NSMaxX(pageRect) + NSMaxX(cardRect)) / 2, NSMidY(cardRect));
  NSView* pageHit = [root hitTest:[root.superview convertPoint:pagePoint fromView:nil]];
  NSView* toolsHit = [root hitTest:[root.superview convertPoint:toolsPoint fromView:nil]];
  NSMutableDictionary<NSString*, id>* result = [@{ @"docked": @(window && window->IsDocked()), @"hook_count": @(devtools_hook_count_),
            @"card_frame": NSStringFromRect(cardRect), @"page_frame": NSStringFromRect(pageRect),
            @"devtools_frame": NSStringFromRect(devtoolsRect), @"strategy_page_frame": NSStringFromRect(expectedWindow),
            @"devtools_attached": @(devtools_view_ && card && [devtools_view_ isDescendantOf:card]), @"page_above": @(above),
            @"page_hit": @(page && [pageHit isDescendantOf:page]),
            @"devtools_hit": @(devtools_view_ && [toolsHit isDescendantOf:devtools_view_]) } mutableCopy];
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "keyboard" ||
      base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") == "keyboard") {
    auto* modal = active ? web_modal::WebContentsModalDialogManager::FromWebContents(active) : nullptr;
    auto* permission_manager = active ? permissions::PermissionRequestManager::FromWebContents(active) : nullptr;
    NSString* kind = @"none";
    if (modal && modal->IsDialogActive()) {
      kind = @"unknown";
      if (permission_manager && permission_manager->GetCurrentPrompt() && permission_manager->Requests().size() == 1 &&
          permission_manager->Requests()[0]->request_type() == permissions::RequestType::kRegisterProtocolHandler)
        kind = @"register_protocol_handler_permission";
    }
    result[@"find_dialog_kind"] = kind;
  }
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") == "devtools") {
    NSMutableArray<NSString*>* chain = [NSMutableArray array];
    for (NSView* view = toolsHit; view; view = view.superview) [chain addObject:NSStringFromClass(view.class)];
    NSView* clipHit = devtools_clip_ ? [devtools_clip_ hitTest:[devtools_clip_.superview convertPoint:toolsPoint fromView:nil]] : nil;
    NSView* directHit = devtools_view_ ? [devtools_view_ hitTest:[devtools_view_.superview convertPoint:toolsPoint fromView:nil]] : nil;
    result[@"tools_point"] = NSStringFromPoint(toolsPoint);
    result[@"tools_hit_chain"] = chain;
    result[@"clip_hit_class"] = clipHit ? NSStringFromClass(clipHit.class) : @"";
    result[@"direct_hit_class"] = directHit ? NSStringFromClass(directHit.class) : @"";
    result[@"clip_frame"] = NSStringFromRect(devtools_clip_.frame);
    result[@"clip_bounds"] = NSStringFromRect(devtools_clip_.bounds);
    result[@"clip_page_rect"] = NSStringFromRect(devtools_clip_.pageRect);
    result[@"clip_hidden"] = @(devtools_clip_.isHiddenOrHasHiddenAncestor);
    result[@"tools_hidden"] = @(devtools_view_.isHiddenOrHasHiddenAncestor);
    result[@"tools_bounds"] = NSStringFromRect(devtools_view_.bounds);
    result[@"tools_superview"] = devtools_view_.superview ? NSStringFromClass(devtools_view_.superview.class) : @"";
  }
  return result;
}
- (NSDictionary<NSString*, id>*)checkDevToolsTabState:(NSString*)liveId {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "devtools") return @{};
  for (ARTab* tab in tabs_.allValues) {
    if (![tab.liveId isEqualToString:liveId]) continue;
    auto* devtools = DevToolsWindow::GetInTabWebContents(tab.contents, nullptr);
    NSView* view = devtools ? devtools->GetNativeView().GetNativeNSView() : nil;
    return @{ @"exists": @(devtools != nullptr), @"hidden": @(devtools && devtools->GetVisibility() == content::Visibility::HIDDEN),
              @"in_card": @(view && page_position_view_.superview && [view isDescendantOf:page_position_view_.superview]) };
  }
  return @{};
}
- (BOOL)checkSetDevToolsDocked:(BOOL)docked {
  if (!IsDevToolsCheck() || !browser_) return NO;
  auto* active = browser_->GetTabStripModel()->GetActiveWebContents();
  auto* window = active ? DevToolsWindow::GetInstanceForInspectedWebContents(active) : nullptr;
  auto* bindings = window ? DevToolsUIBindings::ForWebContents(window->GetDevToolsWebContents()) : nullptr;
  if (!bindings) return NO;
  static_cast<DevToolsEmbedderMessageDispatcher::Delegate*>(bindings)->SetIsDocked(
      base::BindOnce([](const base::Value*) {}), docked);
  return YES;
}
- (NSUInteger)checkDevToolsHostCount {
  if (!IsDevToolsCheck() && base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "popup") return 0;
  NSUInteger count = 0;
  for (auto* host : AraratHosts()) if (host->devtools() && !host->closed()) ++count;
  return count;
}
- (BOOL)checkFocusDevTools {
  if (!IsDevToolsCheck() || !browser_) return NO;
  auto* active = browser_->GetTabStripModel()->GetActiveWebContents();
  auto* tools = active ? DevToolsWindow::GetInTabWebContents(active, nullptr) : nullptr;
  if (!tools) return NO;
  tools->Focus();
  NSView* view = tools->GetNativeView().GetNativeNSView();
  NSResponder* responder = view.window.firstResponder;
  return [responder isKindOfClass:NSView.class] && [(NSView*)responder isDescendantOf:view];
}
- (void)checkDevToolsFrontend:(void (^)(NSString*))completion {
  if (!IsDevToolsCheck() || !browser_) { completion(@""); return; }
  auto* active = browser_->GetTabStripModel()->GetActiveWebContents();
  auto* tools = active ? DevToolsWindow::GetInTabWebContents(active, nullptr) : nullptr;
  if (!tools) { completion(@""); return; }
  tools->GetPrimaryMainFrame()->ExecuteJavaScript(
      uR"JS((() => { const all = root => Array.from(root.querySelectorAll('*')).flatMap(e => [e, ...(e.shadowRoot ? all(e.shadowRoot) : [])]); const nodes = all(document); const visible = e => !!(e && e.getClientRects().length && getComputedStyle(e).visibility !== 'hidden'); if (!window.__araratFindProbe) window.__araratFindProbe = {ready:false}; const probe = window.__araratFindProbe; const main = globalThis.Main?.Main?.instanceForTest; if (main && !probe.waiting) { probe.waiting = true; main.readyForTest().then(() => { probe.ready = true; }); } return JSON.stringify({drawer: nodes.some(e => e.classList.contains('drawer-tabbed-pane') && visible(e)), search: nodes.some(e => e.id === 'search-input-field' && visible(e)), ready: probe.ready}); })())JS",
      base::BindOnce(^(base::Value result) {
        completion(result.is_string() ? [NSString stringWithUTF8String:result.GetString().c_str()] : @"");
      }));
}
- (void)checkNewTabPage:(void (^)(BOOL, BOOL))completion {
  auto* flags = base::CommandLine::ForCurrentProcess();
  auto* page = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  if (!page || page->GetLastCommittedURL() != chrome::ChromeUINewTabPageURLAsGURL() ||
      (flags->GetSwitchValueASCII("ararat-check") != "urlfield" &&
       flags->GetSwitchValueASCII("ararat-screen") != "urlfield")) {
    completion(NO, NO);
    return;
  }
  page->GetPrimaryMainFrame()->ExecuteJavaScript(
      u"document.documentElement.getAttribute('lazy-loaded') === 'true' ? "
      u"!!document.querySelector('ntp-app').shadowRoot.querySelector('ntp-customize-buttons') : null",
      base::BindOnce(^(base::Value value) {
        completion(value.is_bool(), value.is_bool() && value.GetBool());
      }));
}

- (BOOL)checkStoragePressure {
  auto* flags = base::CommandLine::ForCurrentProcess();
  if (flags->GetSwitchValueASCII("ararat-check") != "toasts" &&
      flags->GetSwitchValueASCII("ararat-screen") != "toasts") return NO;
  StorageNotificationServiceImpl service;
  auto key = blink::StorageKey::CreateFirstParty(url::Origin::Create(GURL("https://storage.invalid")));
  {
    base::AutoReset unavailable(&g_ararat_show_storage_pressure, nullptr);
    service.MaybeShowStoragePressureNotification(key);
    if (!service.GetLastSentAtForTesting().is_null()) return NO;
  }
  service.MaybeShowStoragePressureNotification(key);
  service.MaybeShowStoragePressureNotification(key);
  return !service.GetLastSentAtForTesting().is_null();
}

- (BOOL)checkAutoSignInToast {
  if (!browser_ || base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "copy-menu")
    return NO;
  auto* active = browser_->GetTabStripModel()->GetActiveWebContents();
  auto* controller = ToastController::MaybeGetForWebContents(active);
  if (!controller) return NO;
  auto* passwords = ManagePasswordsUIController::FromWebContents(active);
  if (!passwords) return NO;
  auto count = [](const char* name) {
    auto* histogram = base::StatisticsRecorder::FindHistogram(name);
    return histogram ? histogram->SnapshotSamples()->TotalCount() : 0;
  };
  const auto triggered = count("Toast.TriggeredToShow");
  const auto failed = count("Toast.FailedToShow");
  std::vector<std::unique_ptr<password_manager::PasswordForm>> forms;
  auto& form = forms.emplace_back(std::make_unique<password_manager::PasswordForm>());
  form->url = active->GetLastCommittedURL();
  form->username_value = u"Ararat";
  passwords->OnAutoSignin(std::move(forms), active->GetPrimaryMainFrame()->GetLastCommittedOrigin());
  return !controller->IsShowingToast() && !controller->GetToastCloseTimerForTesting()->IsRunning() &&
         triggered == count("Toast.TriggeredToShow") && failed == count("Toast.FailedToShow");
}

- (BOOL)checkCopyCommand:(NSString*)command menu:(NSMenu*)menu {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "copy-menu" ||
      ![menu.delegate isKindOfClass:MenuControllerCocoa.class]) return NO;
  NSNumber* identifier = @{@"image": @(IDC_CONTENT_CONTEXT_COPYIMAGE),
                           @"link": @(IDC_CONTENT_CONTEXT_COPYLINKLOCATION),
                           @"frame": @(IDC_CONTENT_CONTEXT_COPYVIDEOFRAME),
                           @"highlight": @(IDC_CONTENT_CONTEXT_COPYLINKTOTEXT)}[command];
  ui::MenuModel* model = [(MenuControllerCocoa*)menu.delegate model];
  size_t index;
  if (!identifier || !model ||
      !ui::MenuModel::GetModelAndIndexForCommandId(identifier.intValue, &model, &index) ||
      !model->IsVisibleAt(index) || !model->IsEnabledAt(index)) return NO;
  model->ActivatedAt(index, 0);
  return YES;
}

- (BOOL)checkInspectElement {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "devtools" || !browser_) return NO;
  auto* active = browser_->GetTabStripModel()->GetActiveWebContents();
  if (!active || !active->GetPrimaryMainFrame()) return NO;
  content::ContextMenuParams params;
  params.page_url = active->GetLastCommittedURL();
  params.frame_url = params.page_url;
  // The Mac menu displays UI; this check only exercises its command path.
  class CheckContextMenu : public RenderViewContextMenu {
   public:
    using RenderViewContextMenu::RenderViewContextMenu;
    void Show() override {}
  };
  CheckContextMenu menu(*active->GetPrimaryMainFrame(), params, false, false);
  if (!menu.IsCommandIdEnabled(IDC_CONTENT_CONTEXT_INSPECTELEMENT)) return NO;
  menu.ExecuteCommand(IDC_CONTENT_CONTEXT_INSPECTELEMENT, 0);
  return YES;
}
- (NSDictionary<NSString*, NSNumber*>*)checkPasswordGates {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") !=
          "passwords" ||
      !browser_)
    return @{};
  auto* contents = browser_->GetTabStripModel()->GetActiveWebContents();
  auto* client = contents ? ChromePasswordManagerClient::FromWebContents(contents) : nullptr;
  if (!client)
    return @{};
  const auto origin = url::Origin::Create(GURL("https://ararat-check.test/"));
  return @{
    @"enabled": @(client->IsAraratPasswordManagerEnabled()),
    @"fill": @(client->IsFillingEnabled(origin)),
    @"save": @(client->IsSavingAndFillingEnabled(origin)),
  };
}
- (void)checkNavigate:(NSString*)url disposition:(NSString*)disposition {
  auto* command = base::CommandLine::ForCurrentProcess();
  NSString* screen = [NSString stringWithUTF8String:command->GetSwitchValueASCII("ararat-screen").c_str()];
  BOOL allowed = command->HasSwitch("ararat-check") ||
      [screen isEqualToString:@"prompts"] || [screen isEqualToString:@"fullscreen"] ||
      [screen isEqualToString:@"keyboard"] || [screen isEqualToString:@"commandbar"] ||
      [screen isEqualToString:@"tab-switcher"] ||
      [screen isEqualToString:@"sidebar-rows"] || [screen isEqualToString:@"folder-empty"] ||
      [screen isEqualToString:@"today"] || [screen isEqualToString:@"space-name"] ||
      [screen isEqualToString:@"downloads"] || [screen isEqualToString:@"toasts"] ||
      [screen isEqualToString:@"split-focus"] || [screen isEqualToString:@"split-commands"] ||
      [screen isEqualToString:@"header"] ||
      [screen isEqualToString:@"urlfield"] ||
      [screen isEqualToString:@"site-controls"] || [screen isEqualToString:@"ext-actions"] ||
      [screen isEqualToString:@"errorpages"] || [screen isEqualToString:@"dialogs"] ||
      [screen isEqualToString:@"little-window"] || [screen isEqualToString:@"folder-upload"] ||
      [screen isEqualToString:@"password-prompt"] || [screen isEqualToString:@"translation"] ||
      [screen isEqualToString:@"pip"] ||
      (([screen isEqualToString:@"profiles"] || [screen isEqualToString:@"links"] || [screen isEqualToString:@"extensions"]) &&
       command->HasSwitch("ararat-page-only-menu-check"));
  // A check that navigates after its last native tab closed has no browser to receive the
  // tab, so the step would read as a silent no-op: name the condition in the trace.
  BOOL sidebar_navigate = command->GetSwitchValueASCII("ararat-check") == "sidebar-rows" ||
      [screen isEqualToString:@"sidebar-rows"];
  if (!browser_ || !allowed) {
    if (sidebar_navigate) {
      std::fprintf(stderr, "ararat-trace: check-navigate skipped browser=%d gate=%d url=%s\n",
                   browser_ ? 1 : 0, allowed ? 1 : 0, url.UTF8String);
    }
    return;
  }
  NavigateParams params(browser_, GURL(url.UTF8String), ui::PAGE_TRANSITION_LINK);
  if ([screen isEqualToString:@"dialogs"]) {
    HttpsUpgradesInterceptor::SetHttpPortForTesting(
        params.url.host() == "ararat-http.example.com" ? params.url.IntPort() : 0);
  }
  params.source_contents = browser_->GetTabStripModel()->GetActiveWebContents();
  if ([disposition isEqualToString:@"current"]) params.disposition = ui::mojom::WindowOpenDisposition::kCurrentTab;
  else if ([disposition isEqualToString:@"foreground"]) params.disposition = ui::mojom::WindowOpenDisposition::kNewForegroundTab;
  else if ([disposition isEqualToString:@"background"]) params.disposition = ui::mojom::WindowOpenDisposition::kNewBackgroundTab;
  else if ([screen isEqualToString:@"password-prompt"] && [disposition isEqualToString:@"private"])
    params.disposition = ui::mojom::WindowOpenDisposition::kOffTheRecord;
  else if ([disposition isEqualToString:@"split"]) params.disposition = ui::mojom::WindowOpenDisposition::kNewSplitView;
  else if ([disposition isEqualToString:@"window"]) params.disposition = ui::mojom::WindowOpenDisposition::kNewWindow;
  else if ([disposition isEqualToString:@"popup"]) params.disposition = ui::mojom::WindowOpenDisposition::kNewPopup;
  else return;
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "menu")
    std::fprintf(stderr, "ararat-trace: menu navigate begin\n");
  base::AutoReset<const GURL*> request(&content::g_ararat_requested_tab_url, &params.url);
  Navigate(&params);
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "menu")
    std::fprintf(stderr, "ararat-trace: menu navigate end\n");
}
- (NSDictionary<NSString*, NSNumber*>*)checkWebStoreRegistry:(NSString*)identifier {
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if ((check != "webstore-fixture" && check != "webstore-live") || !browser_) return @{};
  auto* registry = extensions::ExtensionRegistry::Get(browser_->GetProfile());
  const auto* installed = registry->GetInstalledExtension(identifier.UTF8String);
  auto* prefs = extensions::ExtensionPrefs::Get(browser_->GetProfile());
  return @{@"installed": @(installed != nullptr),
           @"from_store": @(installed && installed->from_webstore()),
           @"automatic_updates_disabled": @(!extensions::ExtensionUpdater::Get(browser_->GetProfile())->enabled()),
           @"corrupted": @(installed && prefs->HasDisableReason(
               installed->id(), extensions::disable_reason::DISABLE_CORRUPTED)),
           @"enabled": @(registry->enabled_extensions().Contains(identifier.UTF8String))};
}

- (void)checkCloseWebStoreTab {
  auto* command = base::CommandLine::ForCurrentProcess();
  if (!browser_ || command->GetSwitchValueASCII("ararat-check") != "webstore-fixture" ||
      command->GetSwitchValueASCII("ararat-webstore-case") != "close") return;
  auto* strip = browser_->GetTabStripModel();
  auto* tab = strip->GetActiveWebContents();
  if (tab && tab->GetLastCommittedURL() == GURL(command->GetSwitchValueASCII("apps-gallery-url")))
    strip->CloseWebContentsAt(strip->active_index(), TabCloseTypes::CLOSE_NONE);
}

- (void)checkReadWebStoreWorker:(NSString*)identifier {
  const auto* command = base::CommandLine::ForCurrentProcess();
  if (!browser_ || command->GetSwitchValueASCII("ararat-check") != "webstore-fixture" ||
      command->GetSwitchValueASCII("ararat-webstore-case") != "corrupt") return;
  auto* registry = extensions::ExtensionRegistry::Get(browser_->GetProfile());
  const auto* extension = registry->GetInstalledExtension(identifier.UTF8String);
  if (!extension || !extensions::BackgroundInfo::IsServiceWorkerBased(extension)) return;
  const auto& url = extensions::BackgroundInfo::GetBackgroundServiceWorkerScriptURL(extension);
  [self checkNavigate:base::SysUTF8ToNSString(url.spec()) disposition:@"current"];
}

- (void)checkWebStoreFixtureProof:(NSString*)identifier completion:(void (^)(BOOL))completion {
  const auto* command = base::CommandLine::ForCurrentProcess();
  if (command->GetSwitchValueASCII("ararat-check") != "webstore-fixture") {
    completion(NO);
    return;
  }
  auto path = command->GetSwitchValuePath("user-data-dir").DirName().Append("extension.crx");
  base::ThreadPool::PostTaskAndReplyWithResult(
      FROM_HERE, {base::MayBlock()},
      base::BindOnce([](const base::FilePath& path, const std::string& expected_id) {
        std::string crx_id;
        return crx_file::Verify(path, crx_file::VerifierFormat::CRX3_WITH_PUBLISHER_PROOF,
                                {}, {}, nullptr, &crx_id, nullptr) ==
                   crx_file::VerifierResult::OK_FULL && crx_id == expected_id;
      }, std::move(path), base::SysNSStringToUTF8(identifier)),
      base::BindOnce(^(bool valid) { completion(valid); }));
}

- (void)checkCreateDeferredBrowsers {
  if (!browser_ || base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "deferred") return;
  Profile* profile = browser_->GetProfile();
  auto* devtools = CreateBrowserWindow(BrowserWindowCreateParams::CreateForDevTools(profile));
  if (devtools) devtools->GetWindow()->Close();
  CreateBrowserWindow(BrowserWindowCreateParams::CreateForAppPopup(
      "ararat-check", false, gfx::Rect(0, 0, 400, 300), profile, true));
}
- (void)checkCreateRestoreBrowser {
  if (!browser_ || base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "profiles") return;
  auto* browser = CreateBrowserWindow(BrowserWindowCreateParams::CreateForDevTools(browser_->GetProfile()));
  if (browser) browser->GetWindow()->Close();
}
- (void)checkMenuCommand:(BOOL)newWindow {
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if (check != "menu" && check != "empty" && check != "keyboard" && base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") != "keyboard") return;
  NSMenuItem* item = [[NSMenuItem alloc] init];
  item.tag = newWindow ? IDC_NEW_WINDOW : IDC_NEW_TAB;
  const bool tracing = check == "empty";
  if (tracing) std::fprintf(stderr, "ararat-trace: empty-new-tab dispatch browser=%p tabs_before=%d\n",
                            static_cast<void*>(browser_), browser_ ? browser_->GetTabStripModel()->count() : -1);
  if (check == "menu") std::fprintf(stderr, "ararat-trace: menu-command dispatch tag=%ld target=window\n", static_cast<long>(item.tag));
  [(NSWindow<CommandDispatchingWindow>*)self.window commandDispatch:item];
  if (check == "menu") std::fprintf(stderr, "ararat-trace: menu-command returned tag=%ld target=window\n", static_cast<long>(item.tag));
  if (tracing) std::fprintf(stderr, "ararat-trace: empty-new-tab returned browser=%p tabs_after=%d\n",
                            static_cast<void*>(browser_), browser_ ? browser_->GetTabStripModel()->count() : -1);
}

- (BOOL)isPrivateWindow {
  return core_->private_window() || (browser_ && browser_->GetProfile()->IsOffTheRecord());
}

- (void)updateDownloads {
  downloads_.reset();
  if (browser_) {
    __weak ARWindowHost* weakHost = self;
    downloads_ = std::make_unique<AraratDownloads>(browser_->GetProfile(), ^(NSArray* items, NSString* identifier, BrowserWindowInterface* origin) {
      ARWindowHost* host = weakHost;
      BOOL flight = NO;
      if (identifier && host) {
        bool shown = false;
        for (AraratWindowHostCore* candidate : AraratHosts()) {
          if (origin && candidate->window() && candidate->window()->browser() == origin && !candidate->popup() && !candidate->closed()) { shown = true; break; }
        }
        flight = shown ? host->browser_ == origin : host.window.isKeyWindow;
      }
      if ([host.delegate respondsToSelector:@selector(windowHost:downloadsChanged:newDownload:flight:)])
        [host.delegate windowHost:host downloadsChanged:items newDownload:identifier flight:flight];
    });
  }
  if ([self.delegate respondsToSelector:@selector(windowHost:downloadsChanged:newDownload:flight:)])
    [self.delegate windowHost:self downloadsChanged:[self downloads] newDownload:nil flight:NO];
}

- (NSArray*)downloads { return downloads_ ? downloads_->Snapshot() : @[]; }
- (BOOL)performDownloadAction:(NSString*)action identifier:(NSString*)identifier {
  return downloads_ && downloads_->Perform(identifier, action);
}

- (int)checkInProgressDownloadCount {
  if (!browser_) return 0;
  auto* service = DownloadCoreServiceFactory::GetForBrowserContext(browser_->GetProfile());
  return service ? service->BlockingShutdownCount() : 0;
}

- (BOOL)prepareCheckDownload {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (!browser_ || !browser_->GetProfile()->IsOffTheRecord() ||
      (args->GetSwitchValueASCII("ararat-check") != "download-close" &&
       args->GetSwitchValueASCII("ararat-check") != "errorpages" &&
       args->GetSwitchValueASCII("ararat-screen") != "errorpages" &&
       args->GetSwitchValueASCII("ararat-check") != "private-downloads")) return NO;
  Profile* profile = browser_->GetProfile();
  auto* service = DownloadCoreServiceFactory::GetForBrowserContext(profile);
  if (!service || !service->GetDownloadManagerDelegate()) return NO;
  const base::FilePath directory = profile->GetPath().AppendASCII("ararat-download-check")
      .AppendASCII(NSUUID.UUID.UUIDString.UTF8String);
  {
    base::ScopedAllowBlockingForTesting allow_blocking;
    if (!base::CreateDirectory(directory)) return NO;
  }
  PrefService* prefs = profile->GetPrefs();
  prefs->SetFilePath(prefs::kDownloadDefaultDirectory, directory);
  prefs->SetBoolean(prefs::kPromptForDownload, false);
  return !prefs->GetBoolean(prefs::kPromptForDownload) &&
         prefs->GetFilePath(prefs::kDownloadDefaultDirectory) == directory;
}

- (NSString*)prepareDownloadsCheckDirectory:(NSString*)name {
  auto* args = base::CommandLine::ForCurrentProcess();
  const auto check = args->GetSwitchValueASCII("ararat-check");
  const auto screen = args->GetSwitchValueASCII("ararat-screen");
  if (!browser_ || browser_->GetProfile()->IsOffTheRecord() ||
      (check != "downloads" && check != "private-downloads" &&
       check != "download-close" && check != "peek" &&
       screen != "downloads" && screen != "peek") ||
      (![name isEqualToString:@"standard"] && ![name isEqualToString:@"custom"] && ![name isEqualToString:@"regular-close"])) return @"";
  Profile* profile = browser_->GetProfile();
  auto* service = DownloadCoreServiceFactory::GetForBrowserContext(profile);
  if (!service || !service->GetDownloadManagerDelegate()) return @"";
  const base::FilePath directory = profile->GetPath().AppendASCII("ararat-downloads-check").AppendASCII(name.UTF8String);
  {
    base::ScopedAllowBlockingForTesting allow_blocking;
    if (!base::CreateDirectory(directory)) return @"";
  }
  profile->GetPrefs()->SetFilePath(prefs::kDownloadDefaultDirectory, directory);
  profile->GetPrefs()->SetBoolean(prefs::kPromptForDownload, false);
  auto* prefs = DownloadPrefs::FromBrowserContext(profile);
  if (!prefs || prefs->DownloadPath() != directory || profile->GetPrefs()->GetBoolean(prefs::kPromptForDownload)) return @"";
  return base::SysUTF8ToNSString(directory.value());
}

- (NSDictionary*)downloadsCheckSettings {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (!browser_ || (args->GetSwitchValueASCII("ararat-check") != "downloads" && args->GetSwitchValueASCII("ararat-screen") != "downloads" && args->GetSwitchValueASCII("ararat-check") != "private-downloads" && args->GetSwitchValueASCII("ararat-screen") != "settings-general")) return @{};
  Profile* profile = browser_->GetProfile();
  auto* prefs = DownloadPrefs::FromBrowserContext(profile);
  return prefs ? @{ @"directory": base::SysUTF8ToNSString(prefs->DownloadPath().value()),
                    @"restoreSessionData": @(g_ararat_restore_session_data && g_ararat_restore_session_data()),
                    @"prompt": @(profile->GetPrefs()->GetBoolean(prefs::kPromptForDownload)),
                    @"private": @(profile->IsOffTheRecord()) } : @{};
}

- (void)cancelSearchSuggestions {
  suggest_timer_.Stop();
  suggest_loader_.reset();
}

- (BOOL)checkUseSearchSuggestionFixture:(uint16_t)port {
  auto* args = base::CommandLine::ForCurrentProcess();
  const auto check = args->GetSwitchValueASCII("ararat-check");
  const auto screen = args->GetSwitchValueASCII("ararat-screen");
  if ((check != "search-suggestions" && check != "commandbar" && check != "keyboard" && check != "profiledelete" &&
       screen != "commandbar" && screen != "keyboard") ||
      !port || !browser_ || [self isPrivateWindow]) {
    return NO;
  }
  auto* service = TemplateURLServiceFactory::GetForProfile(browser_->GetProfile());
  if (!service) return NO;
  if (!service->loaded()) {
    service->Load();
    return NO;
  }
  const std::string base = "http://127.0.0.1:" + std::to_string(port);
  TemplateURLData data;
  data.SetShortName(u"Search suggestion fixture");
  data.SetKeyword(u"suggest-fixture");
  data.SetURL(base + "/search?q={searchTerms}");
  data.suggestions_url = base + "/suggest?q={searchTerms}";
  auto* provider = service->Add(std::make_unique<TemplateURL>(data));
  if (!provider) return NO;
  service->SetUserSelectedDefaultSearchProvider(provider);
  g_suggest_fixture_port = port;
  return YES;
}

- (Profile*)profileForSearch {
  if (core_->closing() || core_->closed() || closing_all_ || closing_window_ ||
      AraratProfileBlocked(base::FilePath(core_->profile_name()))) {
    return nullptr;
  }
  if (browser_ && !browser_->IsDeleteScheduled()) return browser_->GetProfile();
  if ([self isPrivateWindow]) return nullptr;
  auto it = profile_keep_alives_.find(core_->profile_name());
  return it != profile_keep_alives_.end() ? it->second->profile.get() : nullptr;
}

- (void)resolveSearchURL:(NSString*)text completion:(void (^)(NSString* _Nullable))completion {
  search_loaded_subscription_ = {};
  Profile* profile = [self profileForSearch];
  auto* service = profile ? TemplateURLServiceFactory::GetForProfile(profile) : nullptr;
  if (!service || !text.length) {
    completion(nil);
    return;
  }
  __weak ARWindowHost* weakSelf = self;
  auto resolve = base::BindOnce(^{
    ARWindowHost* host = weakSelf;
    if (!host || [host profileForSearch] != profile) {
      completion(nil);
      return;
    }
    const auto* provider = service->GetDefaultSearchProvider();
    if (!provider || !provider->url_ref().SupportsReplacement(service->search_terms_data())) {
      completion(nil);
      return;
    }
    const GURL url = service->GenerateSearchURLForDefaultSearchProvider(base::SysNSStringToUTF16(text));
    completion(url.is_valid() && url.SchemeIsHTTPOrHTTPS() ? base::SysUTF8ToNSString(url.spec()) : nil);
  });
  if (service->loaded()) {
    std::move(resolve).Run();
    return;
  }
  // Post cancellation to avoid reentering the host while the subscription is being destroyed.
  auto cancel = base::ScopedClosureRunner(base::BindPostTaskToCurrentDefault(
      base::BindOnce(^{ completion(nil); })));
  search_loaded_subscription_ = service->RegisterOnLoadedCallback(base::BindOnce(
      [](base::ScopedClosureRunner cancel, base::OnceClosure resolve) {
        (void)cancel.Release();
        std::move(resolve).Run();
      },
      std::move(cancel), std::move(resolve)));
  service->Load();
}

- (Profile*)profileForSearchSuggestions {
  return [self isPrivateWindow] ? nullptr : [self profileForSearch];
}

- (void)querySearchSuggestions:(NSString*)text completion:(void (^)(NSArray<NSDictionary<NSString*, NSString*>*>*))completion {
  [self cancelSearchSuggestions];
  if (!AraratSearchSuggestionsEnabled() || !text.length || text.length > 2048) return;
  Profile* profile = [self profileForSearchSuggestions];
  if (!profile) return;
  ChromeAutocompleteSchemeClassifier classifier(profile);
  std::u16string query = base::SysNSStringToUTF16(text);
  query = base::TrimWhitespace(query, base::TRIM_ALL);
  // Chromium may classify a partial address or relative file path as a query.
  if (query.empty() || query.find_first_of(u"/\\@:") != std::u16string::npos ||
      std::ranges::any_of(query, [](char16_t c) { return c < 0x20 || c == 0x7f; })) {
    return;
  }
  constexpr auto page = metrics::OmniboxEventProto::OTHER;
  AutocompleteInput input(query, page, classifier);
  const auto dot = query.rfind(u'.');
  const auto last_space = query.find_last_of(base::kWhitespaceUTF16);
  if (input.type() == metrics::OmniboxInputType::URL ||
      (dot != std::u16string::npos &&
       (last_space == std::u16string::npos ||
        (dot > last_space && dot + 1 < query.size())))) {
    return;
  }

  if (!suggest_pref_observer_.prefs()) {
    suggest_pref_observer_.Init(g_browser_process->local_state());
    __weak ARWindowHost* weakSelf = self;
    suggest_pref_observer_.Add(prefs::kSearchSuggestEnabled, base::BindRepeating(^{
      [weakSelf cancelSearchSuggestions];
    }));
  }
  __weak ARWindowHost* weakSelf = self;
  suggest_timer_.Start(FROM_HERE, base::Milliseconds(250), base::BindOnce(^{
    ARWindowHost* host = weakSelf;
    if (!host || [host profileForSearchSuggestions] != profile ||
        !AraratSearchSuggestionsEnabled()) {
      return;
    }
    auto* service = TemplateURLServiceFactory::GetForProfile(profile);
    const auto* provider = service ? service->GetDefaultSearchProvider() : nullptr;
    if (!provider || provider->suggestions_url().empty() ||
        provider->suggestions_url() == provider->url()) {
      return;
    }
    const auto& terms = service->search_terms_data();
    if (!provider->suggestions_url_ref().SupportsReplacement(terms) ||
        !provider->url_ref().SupportsReplacement(terms)) {
      return;
    }
    const GURL endpoint = RemoteSuggestionsService::EndpointUrl(
        *provider, TemplateURLRef::SearchTermsArgs(query), terms);
    auto* args = base::CommandLine::ForCurrentProcess();
    const bool checking = args->HasSwitch("ararat-check") || args->HasSwitch("ararat-screen") ||
                          args->HasSwitch("ararat-measure");
    const bool fixture = checking && g_suggest_fixture_port &&
                         endpoint.SchemeIs("http") && endpoint.host() == "127.0.0.1" &&
                         endpoint.EffectiveIntPort() == g_suggest_fixture_port;
    if (!endpoint.is_valid() || endpoint.has_username() || endpoint.has_password() ||
        (checking ? !fixture : !endpoint.SchemeIs("https"))) {
      return;
    }

    auto request = std::make_unique<network::ResourceRequest>();
    request->url = endpoint;
    request->load_flags = net::LOAD_DISABLE_CACHE;
    request->credentials_mode = network::mojom::CredentialsMode::kOmit;
    request->redirect_mode = network::mojom::RedirectMode::kError;
    constexpr auto traffic = net::DefineNetworkTrafficAnnotation("ararat_command_bar_suggest", R"(
      semantics {
        sender: "Ararat command bar"
        description: "Provides query suggestions from the default search engine."
        trigger: "A pause after typing in a regular command bar."
        data: "The typed search text."
        destination: WEBSITE
      }
      policy {
        cookies_allowed: NO
        setting: "Settings > General > Show search suggestions (enabled by default)."
        policy_exception_justification: "Controls only the Ararat command bar."
      })");
    host->suggest_loader_ = network::SimpleURLLoader::Create(std::move(request), traffic);
    host->suggest_loader_->SetTimeoutDuration(base::Seconds(5));
    const GURL search_template = provider->GenerateSearchURL(terms);
    auto factory = profile->GetDefaultStoragePartition()->GetURLLoaderFactoryForBrowserProcess();
    host->suggest_loader_->DownloadToString(factory.get(), base::BindOnce(^(
        std::optional<std::string> body) {
      ARWindowHost* current = weakSelf;
      if (!current) return;
      auto loader = std::move(current->suggest_loader_);
      if (!body || [current profileForSearchSuggestions] != profile ||
          !AraratSearchSuggestionsEnabled()) {
        return;
      }
      auto* active_service = TemplateURLServiceFactory::GetForProfile(profile);
      const auto* active_provider = active_service ? active_service->GetDefaultSearchProvider() : nullptr;
      if (!active_provider) return;
      const auto& active_terms = active_service->search_terms_data();
      if (search_template != active_provider->GenerateSearchURL(active_terms) ||
          endpoint != RemoteSuggestionsService::EndpointUrl(
              *active_provider, TemplateURLRef::SearchTermsArgs(query), active_terms)) {
        return;
      }
      auto data = SearchSuggestionParser::DeserializeJsonData(
          SearchSuggestionParser::ExtractJsonData(loader.get(), std::move(body)));
      if (!data) return;
      ChromeAutocompleteSchemeClassifier active_classifier(profile);
      SearchSuggestionParser::Results results;
      SearchSuggestionParser::ParseSuggestResultsOptions options;
      options.search_engine_type = active_provider->GetEngineType(active_terms);
      if (!SearchSuggestionParser::ParseSuggestResults(*data, input, active_classifier,
              -1, false, options, &results)) {
        return;
      }
      NSMutableArray* rows = [NSMutableArray array];
      std::set<std::u16string> seen{query};
      for (const auto& result : results.suggest_results) {
        const auto& suggestion = result.suggestion();
        if (!seen.insert(suggestion).second) continue;
        const GURL url(active_provider->url_ref().ReplaceSearchTerms(
            TemplateURLRef::SearchTermsArgs(suggestion), active_terms));
        if (!url.is_valid() || !url.SchemeIsHTTPOrHTTPS()) continue;
        [rows addObject:@{@"title": base::SysUTF16ToNSString(suggestion),
                          @"url": base::SysUTF8ToNSString(url.spec())}];
        if (rows.count == 3) break;
      }
      completion(rows);
    }), 64 * 1024);
  }));
}

- (void)queryHistory:(NSString*)text completion:(void (^)(NSArray<NSDictionary<NSString*, id>*>*))completion {
  history_queries_.TryCancelAll();
  if (!browser_ || browser_->IsDeleteScheduled() || [self isPrivateWindow] || !text.length ||
      AraratProfileBlocked(browser_->GetProfile()->GetPath())) {
    auto* args = base::CommandLine::ForCurrentProcess();
    if (!browser_ && (args->GetSwitchValueASCII("ararat-check") == "commandbar" || args->GetSwitchValueASCII("ararat-screen") == "commandbar"))
      std::fprintf(stderr, "ararat-trace: history query skipped, no browser\n");
    completion(@[]); return;
  }
  auto* service = HistoryServiceFactory::GetForProfile(browser_->GetProfile(), ServiceAccessType::IMPLICIT_ACCESS);
  if (!service) { completion(@[]); return; }
  history::QueryOptions options;
  options.max_count = 50;
  const auto path = browser_->GetProfile()->GetPath();
  service->QueryHistory(base::SysNSStringToUTF16(text), options,
    base::BindOnce(^(history::QueryResults results) {
      if (AraratProfileBlocked(path)) { completion(@[]); return; }
      NSMutableArray* rows = [NSMutableArray array];
      for (const auto& row : results) {
        [rows addObject:@{ @"title": base::SysUTF16ToNSString(row.title()) ?: @"",
                           @"url": base::SysUTF8ToNSString(row.url().spec()),
                           @"lastVisit": @(std::max<int64_t>(0, row.last_visit().InMillisecondsSinceUnixEpoch())) }];
      }
      completion(rows);
    }), &history_queries_);
}

- (void)forceReload {
  if (browser_ && !browser_->IsDeleteScheduled() && ![self dispatchPageCommand:IDC_RELOAD_BYPASSING_CACHE])
    chrome::ExecuteCommand(browser_, IDC_RELOAD_BYPASSING_CACHE);
}

- (void)checkKeyboardCommand:(NSString*)command {
  auto* args = base::CommandLine::ForCurrentProcess();
  if ((args->GetSwitchValueASCII("ararat-check") == "download-close" || args->GetSwitchValueASCII("ararat-check") == "errorpages" || args->GetSwitchValueASCII("ararat-screen") == "errorpages") && [command isEqualToString:@"accept-download-close"]) {
    NSWindow* parent = self.window;
    NSWindow* sheet = parent.attachedSheet;
    auto trace_window = [](const char* role, NSWindow* window) {
      NSString* name = window ? NSStringFromClass(window.class) : @"nil";
      NSString* parent_name = window.parentWindow ? NSStringFromClass(window.parentWindow.class) : @"nil";
      NSString* sheet_parent_name = window.sheetParent ? NSStringFromClass(window.sheetParent.class) : @"nil";
      std::fprintf(stderr, "ararat-trace: download-close window role=%s class=%s parent=%s sheet_parent=%s children=%lu sheets=%lu\n",
                   role, name.UTF8String, parent_name.UTF8String, sheet_parent_name.UTF8String,
                   static_cast<unsigned long>(window.childWindows.count), static_cast<unsigned long>(window.sheets.count));
    };
    trace_window("host", parent);
    trace_window("sheet", sheet);
    for (NSWindow* child in parent.childWindows) trace_window("host-child", child);
    for (NSWindow* child in parent.sheets) trace_window("host-sheet", child);
    for (NSWindow* child in sheet.childWindows) trace_window("sheet-child", child);
    for (NSWindow* child in sheet.sheets) trace_window("sheet-sheet", child);
    auto* widget = sheet ? views::Widget::GetWidgetForNativeWindow(gfx::NativeWindow(sheet)) : nullptr;
    auto* delegate = widget ? widget->widget_delegate() : nullptr;
    auto* dialog = delegate ? views::AsViewClass<DownloadInProgressDialogView>(delegate->GetContentsView()) : nullptr;
    std::fprintf(stderr, "ararat-trace: download-close sheet=%d widget=%d dialog=%d\n", sheet != nil, widget != nullptr, dialog != nullptr);
    if (dialog) {
      std::fprintf(stderr, "ararat-trace: download-close accepting dialog\n");
      dialog->AcceptDialog();
    }
    return;
  }
  if (args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard" && args->GetSwitchValueASCII("ararat-check") != "empty" && args->GetSwitchValueASCII("ararat-check") != "incognito" && args->GetSwitchValueASCII("ararat-check") != "private-window" && args->GetSwitchValueASCII("ararat-screen") != "private-window" && args->GetSwitchValueASCII("ararat-check") != "popup" && args->GetSwitchValueASCII("ararat-check") != "ext-windows-popup" && args->GetSwitchValueASCII("ararat-check") != "history-purge") return;
  NSDictionary<NSString*, NSNumber*>* commands = @{
    @"new": @(IDC_NEW_TAB), @"location": @(IDC_FOCUS_LOCATION), @"search": @(IDC_FOCUS_SEARCH),
    @"find": @(IDC_FIND), @"next": @(IDC_FIND_NEXT), @"previous": @(IDC_FIND_PREVIOUS),
    @"reload": @(IDC_RELOAD), @"back": @(IDC_BACK), @"devtools": @(IDC_DEV_TOOLS),
    @"duplicate": @(IDC_DUPLICATE_TAB), @"close": @(IDC_CLOSE_TAB), @"settings": @(IDC_OPTIONS),
    @"window": @(IDC_NEW_WINDOW), @"incognito": @(IDC_NEW_INCOGNITO_WINDOW)
  };
  NSNumber* tag = commands[command];
  if (!tag) return;
  NSMenuItem* item = [[NSMenuItem alloc] init];
  item.tag = tag.integerValue;
  [(NSWindow<CommandDispatchingWindow>*)self.window commandDispatch:item];
}

- (void)checkSetFindPasteboard:(NSString*)text {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard") return;
  [[FindPasteboard sharedInstance] setFindText:text];
}

- (BOOL)checkCloseFindEnabled {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard") return NO;
  return browser_ && chrome::IsCommandEnabled(browser_, IDC_CLOSE_FIND_OR_STOP);
}

- (NSUInteger)checkPageOnlySaveCount { return g_check_page_only_save_count; }

- (BOOL)checkReplaceActiveForKeyboard {
  auto* args = base::CommandLine::ForCurrentProcess();
  if ((args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard") || !browser_) return NO;
  auto* strip = browser_->GetTabStripModel();
  auto* contents = strip->GetActiveWebContents();
  if (!contents) return NO;
  auto replacement = contents->Clone();
  if (!replacement) return NO;
  auto old = strip->DiscardWebContents(contents, std::move(replacement));
  return old != nullptr;
}

- (BOOL)checkKeyboardAccelerator:(BOOL)action {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard") return NO;
  auto* manager = core_->widget()->GetFocusManager();
  if (!manager) return NO;
  return manager->ProcessAccelerator(ui::Accelerator(action ? ui::VKEY_I : ui::VKEY_U, ui::EF_ALT_DOWN | ui::EF_SHIFT_DOWN));
}

- (BOOL)checkKeyboardDevTools {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard") return NO;
  auto* contents = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  return contents && DevToolsWindow::GetInTabWebContents(contents, nullptr);
}

- (BOOL)checkReassignInactiveAction {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard") return NO;
  auto* window = core_->windowForProfile("Profile 1");
  if (!window || window == core_->window()) return NO;
  auto* service = extensions::CommandService::Get(window->browser()->GetProfile());
  if (!service) return NO;
  service->UpdateKeybindingPrefs("kmgaadhbnkendcanjninlfmfgehagggl", "_execute_action", "Alt+Shift+O");
  return YES;
}

- (BOOL)checkReassignProbeCommand:(BOOL)collision {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-screen") != "keyboard" || !browser_) return NO;
  auto* service = extensions::CommandService::Get(browser_->GetProfile());
  if (!service) return NO;
  service->UpdateKeybindingPrefs("kmgaadhbnkendcanjninlfmfgehagggl", "probe-command",
                                 collision ? "Command+L" : "Alt+Shift+U");
  return YES;
}

- (BOOL)checkReassignedAction {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard") return NO;
  auto* manager = core_->widget()->GetFocusManager();
  return manager && manager->ProcessAccelerator(ui::Accelerator(ui::VKEY_O, ui::EF_ALT_DOWN | ui::EF_SHIFT_DOWN));
}

- (BOOL)checkShortcutActivation {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard") return NO;
  return core_->ShortcutActivationMatches(self.window.isKeyWindow);
}

- (BOOL)checkViewlessBubbleAnchor {
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if ((check != "permissions" && check != "keyboard") || !browser_) return NO;
  return bubble_anchor_util::GetPageInfoAnchorConfiguration(browser_).anchor.IsNull();
}

- (NSDictionary<NSString*, id>*)checkViewlessBubbleAnchorGeometry {
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if ((check != "permissions" && check != "keyboard") || !browser_ || !browser_->GetWindow()) return @{};
  const bool rtl = base::i18n::IsRTL();
  auto* browser = browser_;
  auto verify = [browser, rtl]() {
    const gfx::Rect bounds = browser->GetWindow()->GetBounds();
    const gfx::Rect anchor = bubble_anchor_util::GetPageInfoAnchorRect(browser);
    const int expected_x = rtl ? bounds.right() - bubble_anchor_util::kNoToolbarLeftOffset
                               : bounds.x() + bubble_anchor_util::kNoToolbarLeftOffset;
    return !bounds.IsEmpty() && anchor.origin() == gfx::Point(expected_x, bounds.y());
  };
  const BOOL initial = verify();
  const NSRect original = self.window.frame;
  NSRect moved = original;
  moved.origin.x = -9000;
  moved.origin.y = -1000;
  [self.window setFrame:moved display:NO];
  const gfx::Rect shifted = browser_->GetWindow()->GetBounds();
  const BOOL negative = shifted.x() < 0 && verify();
  [self.window setFrame:original display:NO];
  const BOOL missing = bubble_anchor_util::GetPageInfoAnchorRect(nullptr).IsEmpty() &&
      bubble_anchor_util::GetPageInfoAnchorConfiguration(nullptr).anchor.IsNull();
  return @{ @"initial": @(initial), @"negative_origin": @(negative), @"missing_host": @(missing), @"rtl": @(rtl) };
}

- (void)checkShowViewlessBubble:(NSInteger)kind {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") != "keyboard" || !browser_) return;
  auto* contents = browser_->GetTabStripModel()->GetActiveWebContents();
  if (!contents || !contents->GetPrimaryMainFrame()) return;
  check_anchor_bubble_ = nil;
  if (kind == 0) {
    NSSet<NSWindow*>* before = [NSSet setWithArray:NSApp.windows];
    check_chooser_close_ = chrome::ShowDeviceChooserDialog(contents->GetPrimaryMainFrame(), std::make_unique<CheckChooserController>());
    for (NSWindow* window in NSApp.windows) {
      if (![before containsObject:window]) { check_anchor_bubble_ = window; break; }
    }
  } else if (kind == 1) {
    using Manager = FileSystemAccessPermissionRequestManager;
    std::vector<Manager::FileRequestData> files;
    files.emplace_back(content::PathInfo(base::FilePath("/tmp/ararat-anchor-fixture")),
                       content::FileSystemAccessPermissionContext::HandleType::kFile, Manager::Access::kRead);
    Manager::RequestData request(Manager::RequestType::kRestorePermissions, url::Origin::Create(contents->GetLastCommittedURL()), files);
    auto* bubble = FileSystemAccessRestorePermissionBubbleView::CreateAndShow(
        request, base::BindOnce([](permissions::PermissionAction) {}), contents);
    if (bubble && bubble->GetWidget()) check_anchor_bubble_ = bubble->GetWidget()->GetNativeWindow().GetNativeNSWindow();
  }
}

- (NSDictionary<NSString*, id>*)checkViewlessBubbleState {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") != "keyboard" || !browser_) return @{};
  const gfx::Rect anchor = bubble_anchor_util::GetPageInfoAnchorRect(browser_);
  NSWindow* bubble = check_anchor_bubble_;
  return @{ @"visible": @(bubble && bubble.isVisible), @"frame": NSStringFromRect(bubble ? bubble.frame : NSZeroRect),
            @"host_frame": NSStringFromRect(self.window.frame), @"anchor_x": @(anchor.x()), @"anchor_y": @(anchor.y()),
            @"rtl": @(base::i18n::IsRTL()) };
}

- (void)checkCloseViewlessBubble {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") != "keyboard") return;
  if (check_chooser_close_) std::move(check_chooser_close_).Run();
  else [check_anchor_bubble_ performClose:nil];
  check_anchor_bubble_ = nil;
}
- (BOOL)checkFocusSearch {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "menu" || !browser_) return NO;
  const int before = browser_->GetTabStripModel()->count();
  NSMenuItem* item = [[NSMenuItem alloc] init];
  item.tag = IDC_FOCUS_SEARCH;
  std::fprintf(stderr, "ararat-trace: menu-command dispatch tag=%ld target=window tabs_before=%d\n", static_cast<long>(item.tag), before);
  [(NSWindow<CommandDispatchingWindow>*)self.window commandDispatch:item];
  const int after = browser_->GetTabStripModel()->count();
  std::fprintf(stderr, "ararat-trace: menu-command returned tag=%ld target=window tabs_after=%d\n", static_cast<long>(item.tag), after);
  return before == after;
}

- (void)checkCloseAllTabs {
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if (browser_ && (check == "menu" || check == "empty"))
    browser_->GetTabStripModel()->CloseAllTabs();
}
- (void)checkEnsureEmptyBrowser {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") == "empty")
    [self ensureProfileBrowser:self.profileDirectory];
}
- (NSDictionary<NSString*, id>*)checkEmptySessionRestore {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "empty" ||
      !core_->windows().empty()) return @{};
  auto it = profile_keep_alives_.find(core_->profile_name());
  if (it == profile_keep_alives_.end() || !it->second->profile) return @{};
  Profile* profile = it->second->profile;
  SessionService* service = SessionServiceFactory::GetForProfile(profile);
  if (!service) return @{ @"service_available": @NO };
  const bool eligible = service->ShouldRestore(nullptr);
  const NSUInteger browsers_before = AraratBrowserCount();
  const NSUInteger stock_before = AraratStockBrowserCount();
  auto pref = SessionStartupPref::GetStartupPref(profile);
  pref.urls = {GURL("https://ararat-check.test/first"), GURL("https://ararat-check.test/second")};
  SessionStartupPref::SetStartupPref(profile, pref);
  profile->GetPrefs()->SetInteger(prefs::kRestoreOnStartup, SessionStartupPref::kPrefValueLast);
  const auto after = SessionStartupPref::GetStartupPref(profile);
  const bool is_default = after.type == SessionStartupPref::DEFAULT;
  const bool urls_preserved = after.urls == pref.urls;
  const bool restored = service->RestoreIfNecessary(StartupTabs(), false);
  std::fprintf(stderr, "ararat-trace: empty-restore eligible=%d default=%d restored=%d\n", eligible, is_default, restored);
  return @{ @"service_available": @YES, @"restore_eligible": @(eligible), @"startup_default": @(is_default),
            @"startup_urls_preserved": @(urls_preserved),
            @"restore_requested": @(restored), @"browsers_before": @(browsers_before),
            @"browsers_after": @(AraratBrowserCount()), @"stock_before": @(stock_before),
            @"stock_after": @(AraratStockBrowserCount()) };
}
- (NSDictionary<NSString*, id>*)checkEmptyMenuValidation {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "empty" ||
      !browser_ || browser_->GetTabStripModel()->count() != 0 || !NSApp.mainMenu) return @{};
  NSMutableArray<NSMenu*>* menus = [NSMutableArray arrayWithObject:NSApp.mainMenu];
  NSMutableArray<NSNumber*>* enabled = [NSMutableArray array];
  NSUInteger count = 0;
  while (menus.count) {
    NSMenu* menu = menus.lastObject;
    [menus removeLastObject];
    for (NSMenuItem* item in menu.itemArray) {
      if (item.submenu) [menus addObject:item.submenu];
      if (item.action == @selector(commandDispatch:) || item.action == @selector(commandDispatchUsingKeyModifiers:)) {
        if ([self.window validateUserInterfaceItem:item]) [enabled addObject:@(item.tag)];
        ++count;
      }
    }
  }
  std::fprintf(stderr, "ararat-trace: empty-menu-validated count=%lu\n", static_cast<unsigned long>(count));
  return @{ @"validated": @(count), @"enabled_command_ids": enabled };
}
- (void)checkOpenURLs {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "menu") return;
  [NSApp.delegate application:NSApp openURLs:@[
      [NSURL URLWithString:@"https://example.test/ararat-one"],
      [NSURL URLWithString:@"https://example.test/ararat-two"]]];
}
- (NSString*)checkOpenLinkNewWindowTitle {
  if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") != "links") return @"";
  return l10n_util::GetNSStringWithFixup(IDS_CONTENT_CONTEXT_OPENLINKNEWWINDOW);
}
- (NSDictionary<NSString*, id>*)checkProfileState {
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if (!IsProfileCheck() && check != "popup" && check != "ext-windows-popup" && check != "profiledelete") return @{};
  NSMutableArray* browsers = [NSMutableArray array];
  for (const auto& [name, window] : core_->windows()) {
    NSMutableArray* tabs = [NSMutableArray array];
    auto* strip = window->browser()->GetTabStripModel();
    for (int i = 0; i < strip->count(); ++i) {
      auto* contents = strip->GetWebContentsAt(i);
      ARTab* tab = tabs_[[NSValue valueWithPointer:contents]];
      if (tab) [tabs addObject:@{ @"id": tab.liveId, @"title": tab.title, @"url": tab.url }];
    }
    [browsers addObject:@{ @"profile": [NSString stringWithUTF8String:name.c_str()],
      @"browser_pointer": [NSString stringWithFormat:@"%p", static_cast<void*>(window->browser())],
      @"profile_pointer": [NSString stringWithFormat:@"%p", window->browser()->GetProfile()],
      @"off_the_record": @(window->browser()->GetProfile()->IsOffTheRecord()),
      @"visible": @(window->IsVisible()), @"active": @(window->IsActive()),
      @"minimized": @(window->IsMinimized()), @"tabs": tabs }];
  }
  Profile* last = ProfileManager::GetLastUsedProfileIfLoaded();
  Profile* app_last = [(id)NSApp.delegate lastProfileIfLoaded];
  NSMutableArray* loaded = [NSMutableArray array];
  for (Profile* profile : g_browser_process->profile_manager()->GetLoadedProfiles()) {
    const auto name = profile->GetPath().BaseName().value();
    [loaded addObject:[NSString stringWithUTF8String:name.c_str()]];
  }
  NSString* last_name = last ? [NSString stringWithUTF8String:last->GetPath().BaseName().value().c_str()] : @"";
  NSString* app_name = app_last ? [NSString stringWithUTF8String:app_last->GetPath().BaseName().value().c_str()] : @"";
  return @{ @"shown": self.profileDirectory, @"browsers": browsers,
            @"loaded": @(loaded.count), @"loaded_profiles": loaded,
            @"chrome_last": last_name, @"app_last": app_name,
            @"restore_omitted": @(g_restore_omitted && g_restore_checked > 0 && g_restore_devtools_checked),
            @"restore_checked": @(g_restore_checked), @"restore_devtools_checked": @(g_restore_devtools_checked),
            @"devtools_destroyed": @(AraratCheckDevToolsDestroyed()),
            @"stock_browsers": @(AraratStockBrowserCount()) };
}

- (void)checkCookieIsolation {
  if (!IsProfileCheck() || cookie_started_) return;
  auto* manager = g_browser_process->profile_manager();
  Profile* first = manager->GetProfileByPath(manager->user_data_dir().AppendASCII("Default"));
  Profile* second = manager->GetProfileByPath(manager->user_data_dir().AppendASCII("Profile 1"));
  if (!first || !second) return;
  const GURL url("https://ararat-check.test/");
  auto cookie = net::CanonicalCookie::CreateForTesting(url, "isolation=default; Secure", base::Time::Now(), net::CookieSourceType::kHTTP);
  if (!cookie) return;
  cookie_started_ = YES;
  __weak ARWindowHost* host = self;
  first->GetDefaultStoragePartition()->GetCookieManagerForBrowserProcess()->SetCanonicalCookie(
      *cookie, url, net::CookieOptions::MakeAllInclusive(),
      base::BindOnce(^(net::CookieAccessResult result) {
        ARWindowHost* strong = host;
        if (!strong) return;
        strong->cookie_set_ = result.status.IsInclude();
        auto* manager = g_browser_process->profile_manager();
        Profile* named = manager->GetProfileByPath(manager->user_data_dir().AppendASCII("Profile 1"));
        if (!named) { strong->cookie_done_ = YES; return; }
        named->GetDefaultStoragePartition()->GetCookieManagerForBrowserProcess()->GetCookieList(
            GURL("https://ararat-check.test/"), net::CookieOptions::MakeAllInclusive(),
            net::CookiePartitionKeyCollection(),
            base::BindOnce(^(const net::CookieAccessResultList& cookies, const net::CookieAccessResultList&) {
              ARWindowHost* current = host;
              if (!current) return;
              current->cookie_isolated_ = cookies.empty();
              current->cookie_done_ = YES;
            }));
      }));
}

- (NSDictionary<NSString*, id>*)checkCookieState {
  return @{ @"started": @(cookie_started_), @"set": @(cookie_set_),
            @"done": @(cookie_done_), @"isolated": @(cookie_isolated_) };
}

- (void)checkCloseTabsForProfile:(NSString*)profile {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (!IsProfileCheck() && args->GetSwitchValueASCII("ararat-check") != "keyboard" && args->GetSwitchValueASCII("ararat-screen") != "keyboard") return;
  auto* window = core_->windowForProfile(profile.UTF8String);
  if (window) window->browser()->GetTabStripModel()->CloseAllTabs();
}

- (void)checkActivateShownProfile {
  if (!IsProfileCheck() || !base::CommandLine::ForCurrentProcess()->HasSwitch("ararat-check")) return;
  for (const auto& [name, window] : core_->windows()) {
    if (window != core_->window() && !window->browser()->IsDeleteScheduled()) {
      if (auto* manager = BrowserActiveStateManager::From(window->browser())) manager->DidBecomeInactive();
    }
  }
  [self updateActive:YES];
  [(id)NSApp.delegate windowDidBecomeMain:[NSNotification notificationWithName:NSWindowDidBecomeMainNotification object:self.window]];
}

- (void)checkCreateIncognito {
  const auto screen = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen");
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if ((IsProfileCheck() || check == "search-suggestions" || check == "profiledelete" ||
       (check == "webstore-fixture" &&
        base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-webstore-case") == "private") ||
       screen == "tab-switcher" || screen == "translation" || screen == "pip") && browser_)
    chrome::NewIncognitoWindow(browser_->GetProfile());
}

// U26f: deterministic tab/window creation for checks, without the key-window command dispatch.
- (void)checkNewTab {
  auto* args = base::CommandLine::ForCurrentProcess();
  const auto check = args->GetSwitchValueASCII("ararat-check");
  const auto screen = args->GetSwitchValueASCII("ararat-screen");
  if (check != "incognito" && check != "private-window" && check != "private-isolation" && screen != "private-window") return;
  if (browser_) chrome::AddTabAt(browser_, GURL(), -1, true);
}

- (void)checkNewWindow {
  auto* args = base::CommandLine::ForCurrentProcess();
  const auto check = args->GetSwitchValueASCII("ararat-check");
  const auto screen = args->GetSwitchValueASCII("ararat-screen");
  if (check != "download-close" && check != "incognito" && check != "private-window" && check != "private-isolation" && screen != "private-window") return;
  if (browser_) chrome::NewWindow(browser_);
}

- (void)checkNewIncognitoWindow {
  auto* args = base::CommandLine::ForCurrentProcess();
  const auto check = args->GetSwitchValueASCII("ararat-check");
  const auto screen = args->GetSwitchValueASCII("ararat-screen");
  if (check != "popup" && check != "incognito" && check != "private-window" && check != "atc-routing" && screen != "private-window") return;
  if (browser_) chrome::NewIncognitoWindow(browser_->GetProfile());
}

// The save-panel step of the page-only extra, without the key-window command dispatch.
- (void)checkSavePage {
  const auto screen = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen");
  if (screen != "profiles" && screen != "links" && screen != "extensions") return;
  if (browser_) chrome::SavePage(browser_);
}

- (void)checkNavigateOffTheRecord {
  if (!IsProfileCheck() || !browser_) return;
  NavigateParams params(browser_, GURL("data:text/html,<title>ararat-otr-navigation</title>"), ui::PAGE_TRANSITION_LINK);
  params.disposition = ui::mojom::WindowOpenDisposition::kOffTheRecord;
  Navigate(&params);
}

- (void)closeCancelled {
  if (IsProfileCheck()) ++check_close_cancelled_;
  closing_window_ = NO;
  handoff_ready_ = NO;
  if (!closing_all_) {
    if (self.delegate) [self.delegate windowHostClosingAllCancelled:self];
    [self emitCause:@"Engine"];
  }
}

- (void)makePending {
  DCHECK([NSThread isMainThread]);
  core_->SetPending(core_->profile_name());
}

- (void)pinProfile:(Profile*)profile {
  if (!profile || profile->IsOffTheRecord()) return;
  const auto name = profile->GetPath().BaseName().value();
  if (!profile_keep_alives_.contains(name)) {
    // Reloading the profile in openURL: instead would build a new Profile
    // object and re-run its final init; kBrowserWindow has the same scope the
    // Browser's own keep-alive has, but outlives it: the host is the window.
    auto keep_alive = ScopedProfileKeepAlive::TryAcquire(
        profile, ProfileKeepAliveOrigin::kBrowserWindow);
    if (keep_alive) profile_keep_alives_[name] = std::make_unique<HostedProfile>(profile, std::move(keep_alive));
    else {
      PinStartupPref(profile);
      if (IsProfileCheck()) std::fprintf(stderr, "ararat-trace: profile-keepalive-failed name=%s\n", name.c_str());
    }
  }
}

- (void)browserCreated:(BrowserWindowInterface*)browser {
  if (strip_observers_.contains(browser) || core_->closing() || core_->closed()) return;
  [self pinProfile:browser->GetProfile()];
  strip_observers_[browser] = std::make_unique<StripObserver>(browser->GetTabStripModel(), self);
  if (core_->window() && core_->window()->browser() == browser) {
    browser_ = browser;
    [self updateDownloads];
    core_->SetShortcutWindow(core_->window(), self.window.isKeyWindow);
    if (self.window.isKeyWindow) [self updateActive:YES];
    if (self.window.isMainWindow)
      [(id)NSApp.delegate windowDidBecomeMain:[NSNotification notificationWithName:NSWindowDidBecomeMainNotification object:self.window]];
  }
  [self syncTabs];
  // Why not rely on the insert: a Chrome-routed Browser was populated before
  // this posted call attached the observer.
  if (![self finishPendingMoves] && !command_id_) [self emitCause:@"Chrome"];
  for (const auto& [live, recovery] : DetachedRecoveries()) {
    if (recovery->attempts < 300 || recovery->profile.get() != browser->GetProfile()) continue;
    NSString* identifier = [NSString stringWithUTF8String:live.c_str()];
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(^{ RetryDetached(identifier); }));
  }
}

- (void)finishBrowsersOnlyCloseIfEmpty {
  if (!browsers_only_confirmed_ || !core_->windows().empty() || core_->popup() ||
      core_->private_window() || core_->devtools() || self.isClosing) return;
  browsers_only_confirmed_ = NO;
  [self.delegate windowHostBrowsersOnlyClosed:self];
}

- (void)browserDestroyed:(BrowserWindowInterface*)browser {
  if (strip_observers_.erase(browser)) {
    if (browser_ == browser) { browser_ = nullptr; [self updateDownloads]; }
    [self syncTabs];
    if (core_->closing() || core_->closed()) {
      if (core_->windows().empty()) profile_keep_alives_.clear();
      if (pending_opens_.count) {
        if (!closing_all_) closing_window_ = NO;
        [self discardPendingOpens];
        if (!closing_all_) closing_window_ = YES;
      }
    }
    if (closing_window_ && !closing_all_) {
      closing_window_ = NO;
      [self transactionWithCause:@"Engine" setEmptyReported:YES retainHost:YES];
      closing_window_ = YES;
    } else if (!empty_reported_ && !HasPendingMoves(window_id_)) {
      [self emitCause:@"Chrome"];
    }
    empty_reported_ = NO;
  }
  [self finishBrowsersOnlyCloseIfEmpty];
  if (pending_opens_.count) {
    __weak ARWindowHost* host = self;
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(^{ [host drainPendingOpens]; }));
  }
}

- (NSArray<ARTab*>*)tabs {
  DCHECK([NSThread isMainThread]);
  NSMutableArray<ARTab*>* result = [NSMutableArray array];
  for (const auto& [name, window] : core_->windows()) {
    TabStripModel* strip = window->browser()->GetTabStripModel();
    for (int i = 0; i < strip->count(); ++i) {
      ARTab* tab = tabs_[[NSValue valueWithPointer:strip->GetWebContentsAt(i)]];
      if (tab) [result addObject:tab];
    }
  }
  return result;
}

- (NSDictionary<NSString*, id>*)navigationTarget {
  if (!g_epoch || core_->popup() || workspace_page_hidden_ || workspace_remote_ || core_->closing() || core_->closed() || closing_all_ || closing_window_ || !browser_ || browser_->IsDeleteScheduled()) return nil;
  auto* contents = browser_->GetTabStripModel()->GetActiveWebContents();
  ARTab* tab = contents ? tabs_[[NSValue valueWithPointer:contents]] : nil;
  NSString* item = tab.itemId;
  if (!tab || !item) return nil;
  return @{ @"epoch": @(g_epoch), @"live": tab.liveId, @"item": item,
            @"profile": self.profileDirectory, @"url": tab.url };
}

- (BOOL)hasActiveTab {
  if (!core_->popup() && (workspace_page_hidden_ || workspace_remote_)) return NO;
  auto* window = core_->window();
  auto* browser = window ? window->browser() : nullptr;
  return browser && !browser->IsDeleteScheduled() && browser->GetTabStripModel()->GetActiveWebContents();
}

- (void)setWorkspacePageHidden:(BOOL)hidden {
  if (workspace_page_hidden_ == hidden) return;
  workspace_page_hidden_ = hidden;
  [self syncTabs];
}

- (void)refreshWorkspaceWindowTitle {
  [self refreshWorkspaceTitleFrom:nullptr];
}

- (void)setWorkspaceRemote:(BOOL)remote {
  if (workspace_remote_ == remote) return;
  workspace_remote_ = remote;
  [self syncTabs];
}

- (BOOL)setSplitFrames:(NSDictionary<NSString*, NSValue*>*)frames frozen:(BOOL)frozen {
  if (frames.count && AraratUsesSharedCompositor() && !core_->devtools()) return NO;
  NSView* card = [self.delegate pageCardForWindowHost:self];
  if (!card) return NO;
  if (!frames.count && !split_frames_.count && !frozen && !split_frozen_ &&
      !split_clips_.count && page_position_view_.superview == card) {
    // The card can move within the window even when the split layout stays empty.
    [self positionPage];
    return YES;
  }
  if (!split_clips_) split_clips_ = [NSMutableDictionary dictionary];
  if (frozen) {
    for (ARTab* tab in self.tabs) {
      NSValue* target = tab.itemId ? frames[tab.itemId] : nil;
      NSView* view = tab.view;
      if (!target || !view || !card) continue;
      NSView* clip = split_clips_[tab.itemId];
      if (!clip && view.superview == card) {
        NSRect original = view.frame;
        clip = [[NSView alloc] initWithFrame:target.rectValue];
        clip.wantsLayer = YES;
        clip.autoresizesSubviews = NO;
        clip.layer.masksToBounds = YES;
        [card addSubview:clip positioned:NSWindowBelow relativeTo:page_position_view_];
        [view removeFromSuperview];
        [clip addSubview:view];
        [view setFrameOrigin:[card convertPoint:original.origin toView:clip]];
        split_clips_[tab.itemId] = clip;
      } else if (clip) {
        NSRect original = [card convertRect:view.frame fromView:clip];
        clip.frame = target.rectValue;
        [view setFrameOrigin:[card convertPoint:original.origin toView:clip]];
      }
    }
  } else {
    for (NSView* clip in split_clips_.allValues) {
      for (NSView* view in [clip.subviews copy]) {
        NSRect frame = [card convertRect:view.frame fromView:clip];
        [view removeFromSuperview];
        [card addSubview:view positioned:NSWindowBelow relativeTo:page_position_view_];
        [view setFrameOrigin:frame.origin];
      }
      [clip removeFromSuperview];
    }
    [split_clips_ removeAllObjects];
  }
  split_frozen_ = frozen;
  split_frames_ = [frames copy];
  [self syncTabs];
  core_->NotifyModalPositions();
  return YES;
}

- (void)prepareDetachedProfile:(NSString*)profile {
  if (!core_->popup() && !core_->closing() && !core_->closed() && !closing_all_ && !closing_window_)
    [self ensureProfileBrowser:profile];
}

- (void)prepareTransferProfile:(NSString*)profile {
  [self prepareDetachedProfile:profile];
}

- (void)prepareCloseHandoff:(void (^)(BOOL))completion {
  handoff_ready_ = YES;
  id<ARWindowHostDelegate> delegate = self.delegate;
  if ([delegate respondsToSelector:@selector(windowHost:prepareCloseHandoff:)])
    [delegate windowHost:self prepareCloseHandoff:completion];
  else completion(YES);
}

- (BOOL)recoverDetached:(NSString*)live {
  auto& recoveries = DetachedRecoveries();
  auto it = recoveries.find(base::SysNSStringToUTF8(live));
  if (it == recoveries.end() || core_->popup() || core_->closing() || core_->closed() || closing_all_ || closing_window_) return NO;
  auto* profile = it->second->profile.get();
  auto* window = core_->windowForProfile(profile->GetPath().BaseName().value());
  auto* browser = window ? window->browser() : nullptr;
  if (!browser || browser->IsDeleteScheduled() || browser->GetProfile() != profile) return NO;
  auto detached = std::move(it->second->tab);
  auto keep_alive = std::move(it->second->keep_alive);
  recoveries.erase(it);
  auto* strip = browser->GetTabStripModel();
  strip->InsertDetachedTabAt(strip->count(), std::move(detached), AddTabTypes::ADD_NONE);
  return YES;
}

- (BOOL)transferTab:(id<ARTabAPI>)value commandId:(NSString*)commandId {
  if (!commandId.length) return NO;
  return [self moveTab:(ARTab*)value commandId:commandId activate:YES handoff:NO];
}

- (BOOL)handoffTab:(id<ARTabAPI>)value activate:(BOOL)activate {
  return [self moveTab:(ARTab*)value commandId:nil activate:activate handoff:YES];
}

// U27h: the Little Window is a popup Browser in the shown profile, so it takes Chrome's
// page-only window path (no toolbar, no sidebar) and our create_host callback supplies its bar.
- (BOOL)openLittleWindow:(NSString*)url profile:(NSString*)profile frame:(NSRect)frame external:(BOOL)external untrusted:(BOOL)untrusted {
  if (!g_epoch || !url.length || !profile.length || AraratProfileBlocked(base::FilePath(base::SysNSStringToUTF8(profile))) ||
      core_->popup() || core_->closing() ||
      core_->closed() || closing_all_ || closing_window_) return NO;
  auto* window = core_->windowForProfile(profile.UTF8String);
  auto* browser = window ? window->browser() : nullptr;
  if (!browser || browser->IsDeleteScheduled()) {
    // The profile's Browser may not be in this host yet (a profile switch's Little Window).
    // Loading it must not change which profile this window shows: ensureProfileBrowser adds a
    // Browser beside the shown one, the way moveTab: does, and the caller retries.
    [self ensureProfileBrowser:profile];
    return NO;
  }
  if (browser->GetProfile()->IsOffTheRecord()) return NO;
  GURL parsed(url.UTF8String);
  if (!parsed.is_valid()) return NO;
  NavigateParams params(browser, parsed, external ? ui::PAGE_TRANSITION_AUTO_TOPLEVEL : ui::PAGE_TRANSITION_TYPED);
  params.disposition = ui::mojom::WindowOpenDisposition::kNewPopup;
  params.user_gesture = true;
  if (untrusted) params.initiator_origin = url::Origin();
  if (external) {
    params.web_app_navigation_data.emplace();
    params.web_app_navigation_data->SetNavigationCapturingForceOff(true);
  }
  // The frame arrives in AppKit screen coordinates (origin bottom left); the window factory
  // reads a top-left origin, which PopupHost converts back.
  NSArray<NSScreen*>* screens = [NSScreen screens];
  CGFloat screen_top = screens.count ? screens[0].frame.size.height : 0;
  const BOOL has_frame = frame.size.width > 0 && frame.size.height > 0;
  blink::mojom::WindowFeatures features;
  features.bounds = gfx::Rect(static_cast<int>(frame.origin.x),
                              static_cast<int>(screen_top - frame.origin.y - frame.size.height),
                              static_cast<int>(frame.size.width),
                              static_cast<int>(frame.size.height));
  features.has_x = has_frame;
  features.has_y = has_frame;
  features.has_width = has_frame;
  features.has_height = has_frame;
  features.is_popup = true;
  params.window_features = std::move(features);
  Navigate(&params);
  return YES;
}

- (BOOL)checkMoveTab:(id<ARTabAPI>)value toHost:(id<ARWindowHostAPI>)destination {
  if ((base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "transfer-ext" &&
       base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") != "dialogs" &&
       base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "private-window" &&
       base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") != "private-window" &&
       base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check") != "private-isolation") ||
      ![value isKindOfClass:ARTab.class] || ![destination isKindOfClass:ARWindowHost.class]) return NO;
  ARTab* tab = (ARTab*)value;
  ARWindowHost* targetHost = (ARWindowHost*)destination;
  auto* strip = [self stripForTab:tab];
  if (!strip || !tab.contents || !strip->profile()) return NO;
  auto* profile = strip->profile();
  // Same domain only (S1): private <-> regular and two different OTR profiles are refused.
  if (profile->IsOffTheRecord()) {
    if (!targetHost->core_->private_window() || targetHost->core_->private_profile() != profile) return NO;
  } else if (targetHost->core_->private_window()) {
    return NO;
  }
  auto* sourceWindow = core_->windowForProfile(profile->GetPath().BaseName().value());
  auto* targetWindow = targetHost->core_->windowForProfile(profile->GetPath().BaseName().value());
  auto* sourceBrowser = sourceWindow ? sourceWindow->browser() : nullptr;
  auto* targetBrowser = targetWindow ? targetWindow->browser() : nullptr;
  if (!sourceBrowser || !targetBrowser || sourceBrowser->IsDeleteScheduled() || targetBrowser->IsDeleteScheduled() ||
      sourceBrowser->GetProfile() != targetBrowser->GetProfile()) return NO;
  int index = strip->GetIndexOfWebContents(tab.contents);
  auto* list = TabListInterface::From(sourceBrowser);
  if (index == TabStripModel::kNoTab || !list) return NO;
  auto* model = strip->GetTabAtIndex(index);
  if (!model) return NO;
  auto* contents = tab.contents;
  const bool dialogs = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") == "dialogs";
  auto* targetStrip = targetBrowser->GetTabStripModel();
  if (dialogs) std::fprintf(stderr, "ararat-trace: dialogs transfer before source_active=%d target_count=%d target_current=%d visibility=%d\n",
                            strip->GetActiveWebContents() == contents, targetStrip->count(),
                            targetHost->browser_ == targetBrowser, static_cast<int>(contents->GetVisibility()));
  list->MoveTabToWindow(model->GetHandle(), targetBrowser->GetSessionID(), targetBrowser->GetTabStripModel()->count());
  if (dialogs) {
    int movedIndex = targetStrip->GetIndexOfWebContents(contents);
    if (movedIndex == TabStripModel::kNoTab) return NO;
    std::fprintf(stderr, "ararat-trace: dialogs transfer inserted active=%d visibility=%d\n",
                 targetStrip->GetActiveWebContents() == contents, static_cast<int>(contents->GetVisibility()));
    targetStrip->ActivateTabAt(movedIndex);
    auto* widget = AraratCheckPermissionWidget(contents);
    auto* modal = web_modal::WebContentsModalDialogManager::FromWebContents(contents);
    auto* delegate = modal ? modal->delegate() : nullptr;
    auto* dialogHost = delegate ? delegate->GetWebContentsModalDialogHost(contents) : nullptr;
    auto* permission = permissions::PermissionRequestManager::FromWebContents(contents);
    NSWindow* dialogWindow = widget ? widget->GetNativeWindow().GetNativeNSWindow() : nil;
    NSWindow* targetWindow = targetHost->core_->GetNativeWindow().GetNativeNSWindow();
    auto* nativeHost = widget ? views::NativeWidgetMacNSWindowHost::GetFromNativeWindow(widget->GetNativeWindow()) : nullptr;
    auto* targetNativeHost = views::NativeWidgetMacNSWindowHost::GetFromNativeWindow(targetHost->core_->GetNativeWindow());
    std::fprintf(stderr, "ararat-trace: dialogs transfer activated contents=%p active=%d visibility=%d widget_visible=%d modal_active=%d delegate=%p dialog_host=%p target_host=%d pending=%d in_progress=%d prompt=%d\n",
                 static_cast<void*>(contents),
                 targetStrip->GetActiveWebContents() == contents, static_cast<int>(contents->GetVisibility()),
                 widget && widget->IsVisible(), modal && modal->IsDialogActive(), static_cast<void*>(delegate),
                 static_cast<void*>(dialogHost), dialogHost && dialogHost == targetHost->core_->modal_dialog_host_for(contents),
                 permission && permission->has_pending_requests(), permission && permission->IsRequestInProgress(),
                 permission && permission->GetCurrentPrompt());
    std::fprintf(stderr, "ararat-trace: dialogs transfer parent sheet=%ld parent=%ld target=%ld target_visible=%d native_parent_matches=%d\n",
                 (long)dialogWindow.windowNumber, dialogWindow.parentWindow ? (long)dialogWindow.parentWindow.windowNumber : -1L,
                 (long)targetWindow.windowNumber, targetWindow.isVisible,
                 nativeHost && nativeHost->parent() == targetNativeHost);
  }
  return YES;
}

- (BOOL)moveTab:(ARTab*)tab commandId:(NSString*)commandId activate:(BOOL)activate handoff:(BOOL)handoff {
  if (!g_epoch || ![tab isKindOfClass:ARTab.class] || core_->popup() || core_->closing() || core_->closed() || closing_all_ || closing_window_) return NO;
  ARWindowHost* source = tab.ownerHost;
  // A page-only popup is a valid source only for the Little Window's Open in (U27h): its tab
  // moves out with its contents and the popup closes when its last tab leaves.
  if (!source || source == self || (source->core_->popup() && !handoff) || source->core_->closed() ||
      (source->core_->closing() && !(handoff && source->handoff_ready_))) return NO;
  auto* source_strip = [source stripForTab:tab];
  auto* contents = tab.contents;
  if (!source_strip || !contents) return NO;
  auto* profile = source_strip->profile();
  if (!profile) return NO;
  // U26f/S1: a private tab may move only into another host of the same OTR Profile*; a regular
  // tab may not enter a private host.
  if (profile->IsOffTheRecord()) {
    if (!core_->private_window() || core_->private_profile() != profile) return NO;
  } else if (core_->private_window()) {
    return NO;
  }
  const auto name = profile->GetPath().BaseName().value();
  auto* window = core_->windowForProfile(name);
  auto* target = window ? window->browser() : nullptr;
  if (!target) { [self ensureProfileBrowser:[NSString stringWithUTF8String:name.c_str()]]; return NO; }
  if (target->IsDeleteScheduled() || target->GetProfile() != profile) return NO;
  // Chromium has no keep-alive for an OTR profile; its Browser (the target) holds it.
  std::unique_ptr<ScopedProfileKeepAlive> keep_alive;
  if (!profile->IsOffTheRecord()) {
    keep_alive = ScopedProfileKeepAlive::TryAcquire(profile, ProfileKeepAliveOrigin::kBrowserWindow);
    if (!keep_alive) return NO;
  }
  int source_index = source_strip->GetIndexOfWebContents(contents);
  if (source_index == TabStripModel::kNoTab) return NO;
  bool was_active = source_strip->GetActiveWebContents() == contents;
  NSString* live = [tab.liveId copy];
  auto detached = source_strip->DetachTabAtForInsertion(source_index);
  if (!detached) return NO;
  window = core_->windowForProfile(name);
  target = window ? window->browser() : nullptr;
  if (target && !target->IsDeleteScheduled() && target->GetProfile() == profile && !core_->closing() && !core_->closed()) {
    if (!strip_observers_.contains(target)) [self browserCreated:target];
    command_id_ = commandId;
    emitted_change_ = NO;
    auto* target_strip = target->GetTabStripModel();
    target_strip->InsertDetachedTabAt(target_strip->count(), std::move(detached), activate ? AddTabTypes::ADD_ACTIVE : AddTabTypes::ADD_NONE);
    if (!emitted_change_) { [self syncTabs]; [self finishPendingMoves]; }
    command_id_ = nil;
    return YES;
  }
  auto* source_window = source->core_->windowForProfile(name);
  auto* source_browser = source_window ? source_window->browser() : nullptr;
  if (source_browser && !source_browser->IsDeleteScheduled() && source_browser->GetProfile() == profile && !source->core_->closing() && !source->core_->closed()) {
    auto* rollback = source_browser->GetTabStripModel();
    rollback->InsertDetachedTabAt(std::min(source_index, rollback->count()), std::move(detached), was_active ? AddTabTypes::ADD_ACTIVE : AddTabTypes::ADD_NONE);
  } else {
    auto recovery = std::make_unique<DetachedRecovery>();
    recovery->tab = std::move(detached);
    recovery->keep_alive = std::move(keep_alive);
    recovery->profile = profile; recovery->source = source; recovery->destination = self;
    DetachedRecoveries()[base::SysNSStringToUTF8(live)] = std::move(recovery);
    RetryDetached(live);
  }
  return NO;
}

- (NSString*)findLiveId {
  if (!core_->popup() && (workspace_page_hidden_ || workspace_remote_)) return nil;
  auto* controller = FindBarController::From(browser_);
  auto* contents = controller ? controller->web_contents() : nullptr;
  if (ARPeek* peek = [self peekForContents:contents]) return peek.liveId;
  return contents ? tabs_[[NSValue valueWithPointer:contents]].liveId : nil;
}

- (void)findAction:(NSString*)action text:(NSString*)text selection:(NSRange)selection liveId:(NSString*)liveId profile:(NSString*)profile {
  if (core_->closing() || core_->closed() || closing_all_ || !browser_ || browser_->IsDeleteScheduled()) return;
  if (!liveId.length || ![[self findLiveId] isEqualToString:liveId] || ![self.profileDirectory isEqualToString:profile]) return;
  auto* controller = FindBarController::From(browser_);
  auto* contents = controller ? controller->web_contents() : nullptr;
  if (!contents) return;
  auto* helper = find_in_page::FindTabHelper::FromWebContents(contents);
  if (!helper) return;
  if ([action isEqualToString:@"close"]) {
    controller->EndFindSession(find_in_page::SelectionAction::kKeep, find_in_page::ResultAction::kKeep);
    return;
  }
  auto value = base::SysNSStringToUTF16(text ?: @"");
  if ([action isEqualToString:@"change"]) {
    controller->OnUserChangedFindText(value);
    size_t start = std::min(static_cast<size_t>(selection.location), value.size());
    size_t length = std::min(static_cast<size_t>(selection.length), value.size() - start);
    controller->find_bar()->SetFindTextAndSelectedRange(value, gfx::Range(start, start + length));
    helper->StartFinding(value, true, false, true);
  } else if ([action isEqualToString:@"next"] || [action isEqualToString:@"previous"]) {
    helper->StartFinding(value, [action isEqualToString:@"next"], false, true);
  }
}

- (BOOL)focusLittleWindowPageReverse:(BOOL)reverse {
  if (self.isClosing || self.isClosingAll || !core_->popup() ||
      ![self.delegate respondsToSelector:@selector(isLittleWindowForWindowHost:)] ||
      ![self.delegate isLittleWindowForWindowHost:self]) return NO;
  return FocusPageThroughTabTraversal([self presentedActiveContents], reverse);
}

- (BOOL)navigateLittleWindow:(NSString*)url {
  if (!url || !g_epoch || !core_->popup() || core_->devtools() || core_->closing() || core_->closed() ||
      closing_all_ || closing_window_ || !browser_ || browser_->IsDeleteScheduled() ||
      ![self.delegate respondsToSelector:@selector(isLittleWindowForWindowHost:)] ||
      ![self.delegate isLittleWindowForWindowHost:self]) return NO;
  GURL parsed_url(url.UTF8String);
  auto* contents = browser_->GetTabStripModel()->GetActiveWebContents();
  if (!parsed_url.is_valid() || !contents) return NO;
  ARTab* tab = tabs_[[NSValue valueWithPointer:contents]];
  if (!tab || tab.itemId) return NO;
  base::AutoReset<const GURL*> request(&content::g_ararat_requested_tab_url, &parsed_url);
  content::NavigationController::LoadURLParams params(parsed_url);
  params.transition_type = static_cast<ui::PageTransition>(ui::PAGE_TRANSITION_TYPED | ui::PAGE_TRANSITION_FROM_ADDRESS_BAR);
  return contents->GetController().LoadURLWithParamsForResult(params).has_value();
}

- (BOOL)navigateURL:(NSString*)url target:(NSDictionary<NSString*, id>*)target {
  if (!url || !g_epoch || core_->popup() || core_->closing() || core_->closed() || closing_all_ || closing_window_ ||
      ![target[@"epoch"] isKindOfClass:NSNumber.class] || [target[@"epoch"] unsignedLongLongValue] != g_epoch ||
      ![target[@"live"] isKindOfClass:NSString.class] || ![target[@"item"] isKindOfClass:NSString.class] ||
      ![target[@"profile"] isKindOfClass:NSString.class] || ![self.profileDirectory isEqualToString:target[@"profile"]]) return NO;
  GURL parsed_url(url.UTF8String);
  if (!parsed_url.is_valid()) return NO;
  auto* window = core_->windowForProfile([target[@"profile"] UTF8String]);
  if (!window || !window->browser() || window->browser()->IsDeleteScheduled()) return NO;
  auto* strip = window->browser()->GetTabStripModel();
  for (int i = 0; i < strip->count(); ++i) {
    auto* contents = strip->GetWebContentsAt(i);
    ARTab* tab = tabs_[[NSValue valueWithPointer:contents]];
    if ([tab.liveId isEqualToString:target[@"live"]] && [tab.itemId isEqualToString:target[@"item"]]) {
      base::AutoReset<const GURL*> request(&content::g_ararat_requested_tab_url, &parsed_url);
      content::NavigationController::LoadURLParams params(parsed_url);
      params.transition_type = static_cast<ui::PageTransition>(ui::PAGE_TRANSITION_TYPED | ui::PAGE_TRANSITION_FROM_ADDRESS_BAR);
      return contents->GetController().LoadURLWithParamsForResult(params).has_value();
    }
  }
  return NO;
}

- (void)duplicateSessionStorage:(NSString*)source destination:(NSString*)destination profile:(NSString*)profile
                           url:(NSString*)url stamp:(uint64_t)stamp {
  if ([self isPrivateWindow]) return;
  ararat::tab_history::TabHistory::Get().Duplicate(base::SysNSStringToUTF8(profile), base::SysNSStringToUTF8(source),
      base::SysNSStringToUTF8(destination), base::SysNSStringToUTF8(url), stamp);
}

- (BOOL)openURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId {
  return [self openURL:url commandId:commandId itemId:itemId external:NO untrusted:NO profile:self.profileDirectory historyStamp:0 background:NO];
}

- (BOOL)openExternalURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId untrusted:(BOOL)untrusted {
  return [self openURL:url commandId:commandId itemId:itemId external:YES untrusted:untrusted profile:self.profileDirectory historyStamp:0 background:NO];
}

- (BOOL)openURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId profile:(NSString*)profile external:(BOOL)external untrusted:(BOOL)untrusted historyStamp:(uint64_t)stamp {
  base::FilePath name(profile.UTF8String);
  if (name.empty() || name.IsAbsolute() || name.ReferencesParent() || name.BaseName() != name || name.value() == ".") return NO;
  return [self openURL:url commandId:commandId itemId:itemId external:external untrusted:untrusted profile:profile historyStamp:stamp background:NO];
}

- (BOOL)openBackgroundURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId profile:(NSString*)profile historyStamp:(uint64_t)stamp {
  base::FilePath name(profile.UTF8String);
  if (name.empty() || name.IsAbsolute() || name.ReferencesParent() || name.BaseName() != name || name.value() == ".") return NO;
  return [self openURL:url commandId:commandId itemId:itemId external:NO untrusted:NO profile:profile historyStamp:stamp background:YES];
}

// U26f/M1: one refusal for every open path. The check seam calls it with close=NO so the test
// can prove the refusal without tearing the window down.
- (BOOL)privateOpenRefusedWithClose:(BOOL)close {
  if (!core_->private_window() || browser_) return NO;
  DCHECK(core_->private_profile());
  std::fprintf(stderr, "ararat: private host refused an open without its OTR Browser\n");
  if (close) {
    __weak ARWindowHost* host = self;
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(^{ [host close]; }));
  }
  return YES;
}

- (BOOL)checkRefuseOpenWithoutBrowser {
  auto* flags = base::CommandLine::ForCurrentProcess();
  const auto check = flags->GetSwitchValueASCII("ararat-check");
  const auto screen = flags->GetSwitchValueASCII("ararat-screen");
  if (check != "private-window" && screen != "private-window") return NO;
  if (!core_->private_window()) return NO;
  BrowserWindowInterface* saved = browser_;
  browser_ = nullptr;
  BOOL refused = [self privateOpenRefusedWithClose:NO];
  browser_ = saved;
  return refused;
}

- (BOOL)checkRoutingDomain {
  auto* flags = base::CommandLine::ForCurrentProcess();
  const auto check = flags->GetSwitchValueASCII("ararat-check");
  const auto screen = flags->GetSwitchValueASCII("ararat-screen");
  if (check != "private-window" && screen != "private-window") return NO;
  if (core_->private_window()) {
    return core_->private_profile() != nullptr && [self workspaceDomain] == core_->private_profile();
  }
  // Every regular profile feeds the one root store, so a profile switch or a destroyed Browser
  // cannot change the routing domain (M4).
  return [self workspaceDomain] == nullptr;
}

- (BOOL)openURL:(NSString*)url commandId:(NSString*)commandId itemId:(NSString*)itemId external:(BOOL)external untrusted:(BOOL)untrusted profile:(NSString*)profileDirectory historyStamp:(uint64_t)stamp background:(BOOL)background {
  DCHECK([NSThread isMainThread]);
  if (core_->closing() || core_->closed() || closing_all_ || !g_epoch ||
      !url || !commandId || !itemId) return NO;
  // Why not let a browser-less private host resolve a directory: Chromium destroys the primary
  // OTR profile with its last Browser, and the path "Default" is the regular profile. Refuse and
  // close instead (design: the window closes with its last tab).
  if ([self privateOpenRefusedWithClose:YES]) return NO;
  GURL parsed_url(url.UTF8String);
  if (!parsed_url.is_valid()) return NO;
  const std::string profile_name_value(base::SysNSStringToUTF8(profileDirectory));
  if (AraratProfileBlocked(base::FilePath(profile_name_value))) return NO;
  auto* existing_window = core_->windowForProfile(profile_name_value);
  BrowserWindowInterface* closing_browser = existing_window ? existing_window->browser() : nullptr;
  if ((!draining_opens_ && (pending_opens_.count || loading_history_)) ||
      (closing_browser && closing_browser->IsDeleteScheduled())) {
    [pending_opens_ addObject:@{ @"url": [url copy], @"command": [commandId copy], @"item": [itemId copy], @"external": @(external), @"untrusted": @(untrusted), @"profile": profileDirectory, @"stamp": @(stamp), @"background": @(background) }];
    return YES;
  }
  const std::string command_key = base::SysNSStringToUTF8(commandId);
  BOOL new_browser = !existing_window;
  base::FilePath profile_name(profile_name_value);
  ProfileManager* manager = g_browser_process->profile_manager();
  Profile* profile = new_browser ? manager->GetProfileByPath(manager->user_data_dir().Append(profile_name)) : nullptr;
  if (new_browser && !profile) {
    NSDictionary* open = @{ @"url": [url copy], @"command": [commandId copy], @"item": [itemId copy], @"external": @(external), @"untrusted": @(untrusted), @"profile": profileDirectory, @"stamp": @(stamp), @"background": @(background) };
    if (draining_opens_) [pending_opens_ insertObject:open atIndex:0];
    else [pending_opens_ addObject:open];
    if (!loading_profile_) {
      loading_profile_ = YES;
      __weak ARWindowHost* host = self;
      if (IsProfileCheck()) std::fprintf(stderr, "ararat-trace: profile-load name=%s\n", profile_name.value().c_str());
      if (IsCloseCheck()) std::fprintf(stderr, "ararat-trace: profile-load\n");
      manager->CreateProfileAsync(manager->user_data_dir().Append(profile_name),
          base::BindOnce(^(Profile* loaded) { [host profileLoaded:loaded != nullptr]; }));
    }
    return YES;
  }
  if (!external && !core_->private_window() && stamp && !history_results_.contains(command_key)) {
    [pending_opens_ insertObject:@{ @"url": [url copy], @"command": [commandId copy], @"item": [itemId copy], @"external": @(external), @"untrusted": @(untrusted), @"profile": profileDirectory, @"stamp": @(stamp), @"background": @(background) } atIndex:0];
    loading_history_ = YES;
    history_epochs_[command_key] = ararat::tab_history::TabHistory::Get().Epoch(profile_name_value);
    __weak ARWindowHost* host = self;
    NSString* command = [commandId copy];
    ararat::tab_history::TabHistory::Get().Read(profile_name_value, base::SysNSStringToUTF8(itemId),
        base::SysNSStringToUTF8(url), base::BindOnce(^(std::optional<ararat::tab_history::Restore> result) {
          [host historyLoaded:std::move(result) command:command];
        }));
    return YES;
  }
  // Why not use opening_item_: syncTabs consumes it before the observer captures the strip.
  base::AutoReset<NSString*> foreground_open(&foreground_open_item_, background ? nil : itemId);
  command_id_ = commandId;
  opening_item_ = itemId;
  opening_stamp_ = stamp;
  emitted_change_ = NO;
  if (new_browser) {
    if (GetBrowserWindowCreationStatusForProfile(*profile) != BrowserWindowInterface::CreationStatus::kOk) {
      if (IsCloseCheck()) std::fprintf(stderr, "ararat-trace: browser-create-denied\n");
      command_id_ = nil; opening_item_ = nil; opening_stamp_ = 0;
      history_results_.erase(command_key); history_epochs_.erase(command_key);
      [self emitOpenFailure:commandId];
      return YES;
    }
    core_->SetPending(profile_name_value);
    BrowserWindowInterface* browser = CreateBrowserWindow(BrowserWindowCreateParams(profile, true));
    if (!browser || !core_->windowForProfile(profile_name_value)) {
      if (IsCloseCheck()) std::fprintf(stderr, "ararat-trace: browser-create-failed\n");
      core_->ClearPending();
      command_id_ = nil; opening_item_ = nil; opening_stamp_ = 0;
      history_results_.erase(command_key); history_epochs_.erase(command_key);
      [self emitOpenFailure:commandId];
      return YES;
    }
    [self browserCreated:browser];
  } else if (!strip_observers_.contains(closing_browser)) {
    NSString* item = opening_item_;
    uint64_t saved_stamp = opening_stamp_;
    opening_item_ = nil;
    opening_stamp_ = 0;
    [self browserCreated:closing_browser];
    opening_item_ = item;
    opening_stamp_ = saved_stamp;
  }
  auto* target_window = core_->windowForProfile(profile_name_value);
  BrowserWindowInterface* target = target_window ? target_window->browser() : nullptr;
  if (!target || target->IsDeleteScheduled()) {
    command_id_ = nil; opening_item_ = nil; opening_stamp_ = 0;
    history_results_.erase(command_key); history_epochs_.erase(command_key);
    [self emitOpenFailure:commandId];
    return YES;
  }
  content::WebContents* contents = nullptr;
  base::AutoReset<NSString*> quit_command(&g_opening_quit_command,
      parsed_url == GURL(chrome::kChromeUIQuitURL) ? commandId : nil);
  if (external) {
    NavigateParams params(target, parsed_url, ui::PAGE_TRANSITION_AUTO_TOPLEVEL);
    params.disposition = ui::mojom::WindowOpenDisposition::kNewForegroundTab;
    if (untrusted) params.initiator_origin = url::Origin();
    params.web_app_navigation_data.emplace();
    params.web_app_navigation_data->SetNavigationCapturingForceOff(true);
    Navigate(&params);
    contents = params.navigated_or_inserted_contents;
  } else {
    base::AutoReset<const GURL*> request(&content::g_ararat_requested_tab_url, &parsed_url);
    auto found = history_results_.find(command_key);
    if (found != history_results_.end() &&
        !ararat::tab_history::TabHistory::Get().Allows(profile_name_value, history_epochs_[command_key]))
      found->second.reset();
    if (found != history_results_.end() && found->second) {
      auto& history = *found->second;
      ararat::DropUserAgentOverrides(history.entries, target->GetProfile());
      auto storage = ararat::tab_history::TabHistory::Get().Areas(profile_name_value).Acquire(
          target->GetProfile(), base::SysNSStringToUTF8(itemId), history);
      contents = chrome::AddRestoredTab(target, history.entries, target->GetTabStripModel()->count(),
          history.selected, std::string(), std::nullopt, !background, false, base::TimeTicks::Now(),
          base::Time::Now(), storage.get(), sessions::SerializedUserAgentOverride(), {}, true, std::nullopt);
    } else {
      contents = chrome::AddAndReturnTabAt(target, parsed_url, -1, !background);
    }
  }
  history_results_.erase(command_key);
  history_epochs_.erase(command_key);
  [self syncTabs];
  ARTab* tab = tabs_[[NSValue valueWithPointer:contents]];
  if (!emitted_change_) {
    if (tab) [self emitCause:@{ @"Command": commandId }];
    else [self emitOpenFailure:commandId];
  }
  command_id_ = nil;
  opening_item_ = nil;
  opening_stamp_ = 0;
  return YES;
}

- (void)drainPendingOpens {
  if (core_->closed()) { [self discardPendingOpens]; return; }
  draining_opens_ = YES;
  while (pending_opens_.count && !core_->closed()) {
    NSDictionary* open = pending_opens_.firstObject;
    auto* pending_window = core_->windowForProfile([open[@"profile"] UTF8String]);
    if (loading_profile_ || loading_history_ || (pending_window && pending_window->browser()->IsDeleteScheduled())) break;
    [pending_opens_ removeObjectAtIndex:0];
    id<ARWindowHostDelegate> delegate = self.delegate;
    if (!delegate || AraratProfileBlocked(base::FilePath(base::SysNSStringToUTF8(open[@"profile"]))) ||
        ([delegate respondsToSelector:@selector(windowHost:shouldOpenCommand:itemId:)] &&
        ![delegate windowHost:self shouldOpenCommand:open[@"command"] itemId:open[@"item"]])) {
      history_results_.erase(base::SysNSStringToUTF8(open[@"command"]));
      history_epochs_.erase(base::SysNSStringToUTF8(open[@"command"]));
      [self emitOpenFailure:open[@"command"]];
      continue;
    }
    [self openURL:open[@"url"] commandId:open[@"command"] itemId:open[@"item"] external:[open[@"external"] boolValue] untrusted:[open[@"untrusted"] boolValue] profile:open[@"profile"] historyStamp:[open[@"stamp"] unsignedLongLongValue] background:[open[@"background"] boolValue]];
  }
  draining_opens_ = NO;
  if (core_->closed()) [self discardPendingOpens];
}

- (BOOL)cancelPendingOpen:(NSString*)commandId {
  for (NSUInteger index = 0; index < pending_opens_.count; ++index) {
    if ([pending_opens_[index][@"command"] isEqualToString:commandId]) {
      history_results_.erase(base::SysNSStringToUTF8(commandId));
      history_epochs_.erase(base::SysNSStringToUTF8(commandId));
      [pending_opens_ removeObjectAtIndex:index];
      return YES;
    }
  }
  return NO;
}

- (void)historyLoaded:(std::optional<ararat::tab_history::Restore>)result command:(NSString*)command {
  loading_history_ = NO;
  for (NSDictionary* open in pending_opens_) {
    if ([open[@"command"] isEqualToString:command]) {
      history_results_[base::SysNSStringToUTF8(command)] = std::move(result);
      break;
    }
  }
  [self drainPendingOpens];
}

- (void)profileLoaded:(BOOL)loaded {
  loading_profile_ = NO;
  if (IsCloseCheck()) std::fprintf(stderr, "ararat-trace: profile-loaded=%d\n", loaded);
  if (IsProfileCheck()) std::fprintf(stderr, "ararat-trace: profile-loaded success=%d pending=%lu\n", loaded, (unsigned long)pending_opens_.count);
  if (loaded && !core_->closed()) [self drainPendingOpens];
  else [self discardPendingOpens];
}

- (void)discardPendingOpens {
  for (NSDictionary* open in pending_opens_) {
    [self emitOpenFailure:open[@"command"]];
  }
  [pending_opens_ removeAllObjects];
  history_results_.clear();
  history_epochs_.clear();
}

- (void)activateTab:(ARTab*)tab commandId:(NSString*)commandId {
  if (!g_epoch || !tab.contents || !commandId) return;
  TabStripModel* strip = [self stripForTab:tab];
  if (!strip) return;
  int index = strip->GetIndexOfWebContents(tab.contents);
  if (index == TabStripModel::kNoTab) return;
  command_id_ = commandId;
  emitted_change_ = NO;
  strip->ActivateTabAt(index);
  if (tab.contents->IsCrashed()) tab.contents->GetController().Reload(content::ReloadType::NORMAL, true);
  if (!emitted_change_) [self emitCause:@{ @"Command": commandId }];
  command_id_ = nil;
}

- (void)discardProfileTab:(NSString*)liveId {
  auto recovery = DetachedRecoveries().extract(base::SysNSStringToUTF8(liveId));
  if (!recovery.empty()) {
    [PendingMoves() removeObjectForKey:liveId];
    recovery.mapped()->tab.reset();
    return;
  }
  for (ARTab* tab in tabs_.allValues) {
    if (![tab.liveId isEqualToString:liveId] || !tab.contents) continue;
    auto* strip = [self stripForTab:tab];
    if (!strip) return;
    int index = strip->GetIndexOfWebContents(tab.contents);
    if (index != TabStripModel::kNoTab) strip->DetachAndDeleteWebContentsAt(index);
    return;
  }
}

- (BOOL)hasPendingCloseBeforeUnload {
  for (NSValue* key in pending_closes_) {
    if (tabs_[key].waitingForCloseBeforeUnload) return YES;
  }
  return NO;
}

- (void)closeTab:(ARTab*)tab commandId:(NSString*)commandId {
  if (!g_epoch || !tab.contents || !commandId) return;
  TabStripModel* strip = [self stripForTab:tab];
  if (!strip) return;
  if (strip->GetIndexOfWebContents(tab.contents) == TabStripModel::kNoTab) return;
  command_id_ = commandId;
  pending_closes_[[NSValue valueWithPointer:tab.contents]] = commandId;
  tab.waitingForCloseBeforeUnload = tab.contents->NeedToFireBeforeUnload();
  strip->CloseWebContents(tab.contents, TabCloseTypes::CLOSE_CREATE_HISTORICAL_TAB);
  command_id_ = nil;
}

- (TabStripModel*)stripForTab:(ARTab*)tab {
  for (const auto& [name, window] : core_->windows()) {
    auto* strip = window->browser()->GetTabStripModel();
    if (strip->GetIndexOfWebContents(tab.contents) != TabStripModel::kNoTab) return strip;
  }
  return nullptr;
}

- (void)setItemId:(NSString*)itemId forTab:(ARTab*)tab {
  if (!g_epoch || !tab.contents) return;
  auto* identity = static_cast<TabIdentity*>(tab.contents->GetUserData(kTabIdentityKey));
  if (identity) {
    if (identity->history && [identity->item_id isEqualToString:itemId]) return;
    identity->item_id = [itemId copy];
    identity->history = itemId ? ararat::tab_history::TabHistory::Get().Bind(tab.contents, base::SysNSStringToUTF8(itemId), 0) : nullptr;
  }
}

- (NSString*)itemIdForTab:(ARTab*)tab {
  if (!tab.contents) return nil;
  auto* identity = static_cast<TabIdentity*>(tab.contents->GetUserData(kTabIdentityKey));
  return identity ? identity->item_id : nil;
}

- (void)checkFlushHistoryForTab:(ARTab*)tab completion:(void (^)(BOOL))completion {
  auto* identity = tab.contents ? static_cast<TabIdentity*>(tab.contents->GetUserData(kTabIdentityKey)) : nullptr;
  if (!identity || !identity->history) { completion(NO); return; }
  identity->history->Save(base::BindOnce(^(bool ok) { completion(ok); }));
}

- (BOOL)isActiveTab:(ARTab*)tab {
  return browser_ && browser_->GetTabStripModel()->GetActiveWebContents() == tab.contents;
}

- (BOOL)isVisibleSplitTab:(ARTab*)tab {
  if (workspace_page_hidden_ || workspace_remote_ || AraratUsesSharedCompositor() || !tab.itemId || !split_frames_[tab.itemId]) return NO;
  NSView* view = tab.contents ? tab.contents->GetNativeView().GetNativeNSView() : nil;
  NSView* card = [self.delegate pageCardForWindowHost:self];
  return view && (view.superview == card || view.superview == split_clips_[tab.itemId]);
}

- (void)focusSplitTab:(ARTab*)tab {
  if (core_->closing() || core_->closed() || !tab.itemId || !split_frames_[tab.itemId]) return;
  auto* strip = [self stripForTab:tab];
  if (!strip || strip->GetActiveWebContents() == tab.contents) return;
  int index = strip->GetIndexOfWebContents(tab.contents);
  if (index != TabStripModel::kNoTab) strip->ActivateTabAt(index);
}

- (void)recordNewTabPage:(ARTab*)tab {
  auto* contents = tab.contents;
  if (!contents || !search::IsWebUINewTabPageOrigin(contents->GetLastCommittedURL())) return;
  static os_log_t log = os_log_create("net.iodine2.ararat", "lifecycle");
  os_log(log, "new_tab_page chrome=%{public}d row=%{public}d active=%{public}d split=%{public}d popup=%{public}d private=%{public}d",
         [tab.liveId hasPrefix:@"chrome-"], tab.itemId != nil, contents == [self presentedActiveContents],
         split_frames_.count != 0, core_->popup(), core_->private_window());
}

- (void)noteNavigationForTab:(ARTab*)tab {
  [self recordNewTabPage:tab];
  if (auto* contents = tab.contents) {
    if (auto* identity = static_cast<TabIdentity*>(contents->GetUserData(kTabIdentityKey))) identity->navigation_pending = true;
  }
  [self syncPeeks];
}

- (BOOL)takePendingNavigationForTab:(ARTab*)tab {
  if (auto* contents = tab.contents) {
    if (auto* identity = static_cast<TabIdentity*>(contents->GetUserData(kTabIdentityKey))) {
      bool pending = identity->navigation_pending;
      identity->navigation_pending = false;
      return pending;
    }
  }
  return NO;
}

- (void)tabCloseCancelled:(content::WebContents*)contents {
  if (!contents) return;
  NSValue* key = [NSValue valueWithPointer:contents];
  NSString* command = pending_closes_[key];
  [pending_closes_ removeObjectForKey:key];
  auto* identity = static_cast<TabIdentity*>(contents->GetUserData(kTabIdentityKey));
  NSString* item = identity ? identity->item_id : nil;
  if (command && item.length && [self.delegate respondsToSelector:@selector(tabCloseCancelled:commandId:)])
    [self.delegate tabCloseCancelled:item commandId:command];
}

- (void)normalizeChromeSplit:(split_tabs::SplitTabId)splitId {
  if (core_->closing() || core_->closed()) return;
  for (const auto& [name, window] : core_->windows()) {
    auto* browser = window->browser();
    if (!browser || browser->IsDeleteScheduled()) continue;
    auto* strip = browser->GetTabStripModel();
    if (strip->ContainsSplit(splitId)) {
      strip->RemoveSplit(splitId);
      return;
    }
  }
}

- (void)stripChanged:(const TabStripModelChange&)change selection:(const TabStripSelectionChange&)selection strip:(TabStripModel*)strip {
  NSString* cause_command = command_id_;
  NSUInteger moving = 0;
  if (change.type() == TabStripModelChange::kReplaced) {
    const auto* replaced = change.GetReplace();
    content::WebContents* old_contents = replaced->old_contents;
    content::WebContents* new_contents = replaced->new_contents;
    NSValue* old_key = [NSValue valueWithPointer:old_contents];
    ARTab* tab = tabs_[old_key];
    auto data = old_contents->TakeUserData(kTabIdentityKey);
    if (data) {
      auto* identity = static_cast<TabIdentity*>(data.get());
      if (identity->history) identity->history->ReplaceContents(new_contents);
      new_contents->SetUserData(kTabIdentityKey, std::move(data));
    }
    if (tab) {
      [tabs_ removeObjectForKey:old_key];
      [tab replaceContents:new_contents];
      tabs_[[NSValue valueWithPointer:new_contents]] = tab;
    }
  }
  if (change.type() == TabStripModelChange::kRemoved) {
    const auto* removed = change.GetRemove();
    for (const auto& entry : removed->contents) {
      NSValue* key = [NSValue valueWithPointer:entry.contents.get()];
      if (entry.remove_reason == TabRemovedReason::kInsertedIntoOtherTabStrip && entry.contents && strip) {
        auto* identity = static_cast<TabIdentity*>(entry.contents->GetUserData(kTabIdentityKey));
        if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") == "dialogs" &&
            identity && [identity->item_id isEqualToString:@"close-split-b"]) {
          std::fprintf(stderr, "ararat-trace: dialogs transfer detach visibility=%d\n",
                       static_cast<int>(entry.contents->GetVisibility()));
        }
        entry.contents->WasHidden();
        if (identity && identity->live_id) {
          ARTab* tab = tabs_[key];
          const GURL& url = entry.contents->GetLastCommittedURL();
          NSString* profile = [NSString stringWithUTF8String:strip->profile()->GetPath().BaseName().value().c_str()];
          ARPendingMove* move = [ARPendingMove new];
          move.source = self; move.sourceId = window_id_; move.epoch = g_epoch;
          move.profile = strip->profile()->IsOffTheRecord() ? strip->profile() : nullptr;
          move.active = selection.old_contents.get() == entry.contents.get();
          move.entry = @{ @"off_the_record": @(strip->profile()->IsOffTheRecord()), @"profile": profile, @"live_id": identity->live_id,
                          @"item": identity->item_id ?: (id)NSNull.null, @"opener": NSNull.null,
                          @"navigated": @NO, @"crashed": @(tab.crashed),
                          @"url": url.is_valid() ? (id)[NSString stringWithUTF8String:url.spec().c_str()] : (id)NSNull.null,
                          @"title": url.is_valid() && tab ? (id)tab.title : (id)NSNull.null };
          NSString* live = identity->live_id;
          PendingMoves()[live] = move;
          ++moving;
          base::SingleThreadTaskRunner::GetCurrentDefault()->PostDelayedTask(
              FROM_HERE, base::BindOnce(^{ ExpirePendingMove(live, move); }), base::Seconds(30));
        }
      }
      NSString* pending = pending_closes_[key];
      if (pending) cause_command = pending;
      [pending_closes_ removeObjectForKey:key];
    }
  }
  [self syncTabs];
  emitted_change_ = YES;
  if (change.type() == TabStripModelChange::kInserted && [self finishPendingMoves]) return;
  if (change.type() == TabStripModelChange::kRemoved && moving && moving == change.GetRemove()->contents.size() && !cause_command) return;
  BOOL close_selection = !cause_command && change.type() == TabStripModelChange::kSelectionOnly &&
      (core_->closing() || closing_all_ || closing_window_);
  [self emitCause:cause_command ? @{ @"Command": cause_command } : (close_selection ? @"Engine" : @"Chrome")];
  // U26f/design: a private window closes with its last tab (Chrome's incognito behaviour). The
  // empty strip above is queued first, so the core removes the row before the window goes.
  if (core_->private_window() && [self tabs].count == 0) {
    __weak ARWindowHost* host = self;
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
      ARWindowHost* strong = host;
      if (strong && strong->core_->private_window() && [strong tabs].count == 0 &&
          !strong->core_->closing() && !strong->core_->closed()) {
        [strong close];
      }
    }));
  }
}

- (NSString*)traceWindowID { return window_id_; }

- (void)traceTabEvent:(NSString*)field tab:(ARTab*)tab {
  if (!IsMatrixTrace()) return;
  auto* contents = tab.contents;
  std::fprintf(stderr, "ararat-trace: matrix tab-event window=%s field=%s rev=%llu live=%s item=%s closing=%d all=%d window_closing=%d in_strip=%d loading=%d audible=%d muted=%d forward=%d\n",
      window_id_.UTF8String, field.UTF8String, static_cast<unsigned long long>(g_revision), tab.liveId.UTF8String ?: "-", tab.itemId.UTF8String ?: "-", core_->closing(), closing_all_, closing_window_, contents && [self stripForTab:tab] != nullptr, contents && contents->ShouldShowLoadingUI(), contents && contents->IsCurrentlyAudible(), contents && contents->IsAudioMuted(), contents && contents->GetController().CanGoForward());
}

- (void)tabMetadataChanged:(NSString*)field tab:(ARTab*)tab {
  [self traceTabEvent:field tab:tab];
  if (core_->closing() || core_->closed() || closing_window_ || closing_all_) return;
  // U26e: a navigation can change an action's badge or icon.
  auto* window = core_->window();
  if (window && window->extensions()) window->extensions()->QueueChanged();
  __weak ARWindowHost* host = self;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
      FROM_HERE, base::BindOnce(^{ [host emitCause:@"Engine"]; }));
}

- (void)queueMediaSessionsChanged {
  if (media_update_queued_) return;
  media_update_queued_ = YES;
  __weak ARWindowHost* host = self;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
    ARWindowHost* strong = host;
    if (!strong) return;
    strong->media_update_queued_ = NO;
    if ([strong.delegate respondsToSelector:@selector(mediaSessionsChangedForWindowHost:)])
      [strong.delegate mediaSessionsChangedForWindowHost:strong];
  }));
}

- (void)queueExtensionActionsChanged {
  if (extension_update_queued_) return;
  extension_update_queued_ = YES;
  __weak ARWindowHost* host = self;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
    ARWindowHost* strong = host;
    if (!strong) return;
    strong->extension_update_queued_ = NO;
    if ([strong.delegate respondsToSelector:@selector(extensionActionsChangedForWindowHost:)])
      [strong.delegate extensionActionsChangedForWindowHost:strong];
  }));
}

- (void)queuePasswordOfferChanged {
  if (password_offer_update_queued_) return;
  password_offer_update_queued_ = YES;
  __weak ARWindowHost* host = self;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
    ARWindowHost* strong = host;
    if (!strong) return;
    strong->password_offer_update_queued_ = NO;
    if ([strong.delegate respondsToSelector:@selector(siteStateChangedForWindowHost:)])
      [strong.delegate siteStateChangedForWindowHost:strong];
  }));
}

- (void)devToolsChanged:(content::WebContents*)inspected {
  ++devtools_hook_count_;
  [self syncTabs];
}

- (content::WebContents*)presentedActiveContents {
  content::WebContents* active = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  if (!core_->popup() && (workspace_page_hidden_ || workspace_remote_)) return nullptr;
  if (active && split_frames_.count) {
    auto* identity = static_cast<TabIdentity*>(active->GetUserData(kTabIdentityKey));
    if (!identity || !identity->item_id || !split_frames_[identity->item_id]) return nullptr;
  }
  return active;
}

- (NSString*)openLittleLink:(const content::OpenURLParams&)original
                     source:(content::WebContents*)source item:(NSString*)item {
  if (!browser_ || browser_->GetProfile() != source->GetBrowserContext() ||
      self.isClosing || self.isClosingAll || browser_->IsDeleteScheduled() ||
      (item == nil) != core_->popup()) return nil;
  auto weak_source = source->GetWeakPtr();
  NavigateParams params(browser_, original.url, original.transition);
  params.FillNavigateParamsFromOpenURLParams(original);
  params.web_app_navigation_data.emplace();
  params.web_app_navigation_data->SetNavigationCapturingForceOff(true);
  params.disposition = item ? ui::mojom::WindowOpenDisposition::kNewForegroundTab : ui::mojom::WindowOpenDisposition::kNewPopup;
  params.window_action = NavigateParams::WindowAction::kShowWindow;
  chrome::ConfigureTabGroupForNavigation(&params);
  base::AutoReset<NSString*> opening(&opening_item_, item);
  Navigate(&params);
  auto* contents = params.navigated_or_inserted_contents.get();
  if (!contents) return nil;
  if (weak_source)
    blocked_content::PopupTracker::CreateForWebContents(contents, weak_source.get(), original.disposition)
        ->set_is_trusted(true);
  if (!item) return nil;
  [self syncTabs];
  ARTab* tab = tabs_[[NSValue valueWithPointer:contents]];
  return [tab.itemId isEqualToString:item] ? tab.liveId : nil;
}

- (BOOL)openPeekFrom:(content::WebContents*)source
             params:(const content::OpenURLParams&)request
         activation:(ARPeekActivation)activation
            created:(std::unique_ptr<content::WebContents>*)created {
  if (!source || !source->GetDelegate() ||
      source != [self presentedActiveContents] ||
      core_->closing() || core_->closed() || closing_window_ || closing_all_ ||
      core_->devtools() || request.post_data || !request.url.SchemeIsHTTPOrHTTPS() ||
      (request.url.has_ref() && request.url.EqualsIgnoringRef(source->GetLastCommittedURL())))
    return NO;

  content::NavigationController::LoadURLParams load(request);
  load.frame_tree_node_id = content::FrameTreeNodeId();
  if (core_->popup()) {
    if (activation != ARPeekActivationShiftClick ||
        ![self.delegate respondsToSelector:@selector(isLittleWindowForWindowHost:)] ||
        ![self.delegate isLittleWindowForWindowHost:self])
      return NO;
    return source->GetController().LoadURLWithParamsForResult(load).has_value();
  }

  id<ARWindowHostDelegate> delegate = self.delegate;
  if (![delegate respondsToSelector:@selector(windowHost:routePeekFromTab:activation:crossSite:destination:)] ||
      ![delegate respondsToSelector:@selector(windowHost:retainPeek:source:)])
    return NO;
  ARTab* source_tab = tabs_[[NSValue valueWithPointer:source]];
  if (!source_tab.itemId) return NO;
  const bool cross_site = !net::registry_controlled_domains::SameDomainOrHost(
      source->GetLastCommittedURL(), request.url,
      net::registry_controlled_domains::INCLUDE_PRIVATE_REGISTRIES);
  const auto route = [delegate windowHost:self routePeekFromTab:source_tab
                               activation:activation crossSite:cross_site
                              destination:base::SysUTF8ToNSString(request.url.spec())];
  if (route == ARPeekRoutingUnhandled) return NO;
  if (route == ARPeekRoutingForegroundTab) {
    if (created) return NO;
    content::OpenURLParams foreground(request);
    foreground.disposition = ui::mojom::WindowOpenDisposition::kNewForegroundTab;
    return source->GetDelegate()->OpenURLFromTab(source, foreground, {}) != nullptr;
  }
  if (browser_->GetProfile()->IsOffTheRecord() != (route == ARPeekRoutingPrivateBrowsing))
    return NO;
  for (ARPeek* peek in peeks_) {
    if (peek.source == source && peek.sourceValid) return !created;
  }

  auto* strip = browser_->GetTabStripModel();
  std::unique_ptr<content::WebContents> contents;
  if (created) {
    if (!*created || (*created)->GetBrowserContext() != source->GetBrowserContext()) return NO;
    contents = std::move(*created);
  } else {
    content::WebContents::CreateParams create(source->GetBrowserContext());
    create.initially_hidden = true;
    contents = content::WebContents::Create(create);
  }
  auto tab = std::make_unique<tabs::TabModel>(std::move(contents), strip);
  auto* preview_contents = tab->GetContents();
  ARPeek* peek = [[ARPeek alloc] initWithSource:source_tab tab:std::move(tab) host:self];
  if (![delegate windowHost:self retainPeek:peek source:source_tab]) {
    if (created) {
      *created = tabs::TabModel::DestroyAndTakeWebContents([peek takeTab]);
    }
    return NO;
  }
  if (!peeks_) peeks_ = [NSHashTable weakObjectsHashTable];
  [peeks_ addObject:peek];
  if (!created) preview_contents->GetController().LoadURLWithParams(load);
  return YES;
}

- (BOOL)promotePeek:(ARPeek*)peek item:(NSString*)item {
  if (!g_epoch || !item.length || !peek.sourceValid || peek.isClosingFromPage ||
      peek.source != [self presentedActiveContents] || !browser_ ||
      browser_->IsDeleteScheduled() || core_->closing() || core_->closed() ||
      closing_window_ || closing_all_)
    return NO;
  auto* contents = peek.contents;
  auto* strip = browser_->GetTabStripModel();
  if (contents->GetBrowserContext() != browser_->GetProfile() ||
      contents->GetUserData(kTabIdentityKey))
    return NO;
  auto data = std::make_unique<TabIdentity>(peek.liveId, item, 0);
  data->history = ararat::tab_history::TabHistory::Get().Bind(
      contents, base::SysNSStringToUTF8(item), 0);
  contents->SetUserData(kTabIdentityKey, std::move(data));
  auto promoted = contents->GetWeakPtr();
  strip->InsertDetachedTabAt(strip->count(), [peek takeTab], AddTabTypes::ADD_ACTIVE);
  if (promoted) promoted->NotifyNavigationStateChanged(content::INVALIDATE_TYPE_ALL);
  return YES;
}

- (void)refreshPeekPreferences {
  auto* source = [self presentedActiveContents];
  if (core_->devtools() || core_->closing() || core_->closed()) source = nullptr;
  id<ARWindowHostDelegate> delegate = self.delegate;
  const auto apply = [](content::WebContents* contents, bool shift, bool automatic) {
    auto* preferences = contents->GetMutableRendererPrefs();
    if (preferences->ararat_shift_click == shift &&
        preferences->ararat_automatic_peek == automatic) return;
    preferences->ararat_shift_click = shift;
    preferences->ararat_automatic_peek = automatic;
    contents->SyncRendererPrefs();
  };
  if (auto* previous = peek_preferences_contents_.get(); previous && previous != source) {
    // A transferred tab now takes its preferences from the destination host.
    ARTab* tab = tabs_[[NSValue valueWithPointer:previous]];
    if (tab && [self stripForTab:tab]) apply(previous, false, false);
    peek_preferences_contents_.reset();
  }
  if (!source) return;
  peek_preferences_contents_ = source->GetWeakPtr();
  ARTab* tab = tabs_[[NSValue valueWithPointer:source]];
  const bool shift = core_->popup()
      ? [delegate respondsToSelector:@selector(isLittleWindowForWindowHost:)] &&
          [delegate isLittleWindowForWindowHost:self]
      : tab.itemId && [delegate respondsToSelector:@selector(shiftClickPeekEnabledForWindowHost:)] &&
          [delegate shiftClickPeekEnabledForWindowHost:self];
  const bool automatic = !core_->popup() && tab.itemId &&
      [delegate respondsToSelector:@selector(windowHost:allowsAutomaticPeekFromTab:)] &&
      [delegate windowHost:self allowsAutomaticPeekFromTab:tab];
  apply(source, shift, automatic);
}

- (void)syncPeeks {
  if (!peeks_.count) return;
  for (ARPeek* peek in peeks_.allObjects) {
    if (!peek.sourceValid) {
      [peek invalidate];
      [peeks_ removeObject:peek];
    }
  }
  id<ARWindowHostDelegate> delegate = self.delegate;
  if ([delegate respondsToSelector:@selector(peekStateChangedForWindowHost:)])
    [delegate peekStateChangedForWindowHost:self];
}

- (ARPeek*)peekForContents:(content::WebContents*)contents {
  if (!contents) return nil;
  for (ARPeek* peek in peeks_) {
    if (peek.contents == contents) return peek;
  }
  return nil;
}

- (ARPeek*)presentedPeek {
  auto* source = [self presentedActiveContents];
  if (!source) return nil;
  for (ARPeek* peek in peeks_) {
    if (peek.source == source && peek.sourceValid &&
        peek.contents->GetVisibility() == content::Visibility::VISIBLE)
      return peek;
  }
  return nil;
}

- (void)clearPeekFindTarget:(content::WebContents*)contents {
  auto* find = browser_ ? FindBarController::From(browser_) : nullptr;
  if (find && find->web_contents() == contents)
    find->ChangeWebContents([self presentedActiveContents]);
}

- (BOOL)canOpenContextPeekFrom:(content::WebContents*)source url:(const GURL&)url {
  return source && source == [self presentedActiveContents] && !core_->popup() &&
      !core_->devtools() && !core_->closing() && !core_->closed() && !closing_window_ &&
      !closing_all_ && tabs_[[NSValue valueWithPointer:source]].itemId &&
      [self.delegate respondsToSelector:@selector(windowHost:retainPeek:source:)] &&
      url.SchemeIsHTTPOrHTTPS() &&
      !(url.has_ref() && url.EqualsIgnoringRef(source->GetLastCommittedURL()));
}

- (web_modal::WebContentsModalDialogHost*)peekModalHostFor:(content::WebContents*)contents {
  return core_->modal_dialog_host_for(contents);
}

- (void)restorePresentedTabFocus {
  if (!restore_tab_focus_ || core_->closing() || core_->closed() ||
      closing_all_ || closing_window_ || !browser_ ||
      browser_->GetTabStripModel()->closing_all()) return;
  auto* contents = focus_contents_.get();
  if (!contents || contents != [self presentedActiveContents] ||
      contents->GetVisibility() != content::Visibility::VISIBLE) return;

  NSWindow* window = self.window;
  NSView* view = contents->GetNativeView().GetNativeNSView();
  if (!IsActiveForTabFocus(window) || !window.isVisible || view.window != window) return;

  NSResponder* responder = window.firstResponder;
  if ([self presentedPeek] || window.attachedSheet || [responder isKindOfClass:NSTextView.class] ||
      [responder isKindOfClass:NSTextField.class]) {
    restore_tab_focus_ = false;
    return;
  }

  auto* focus = ChromeWebContentsViewFocusHelper::FromWebContents(contents);
  // RequestFocus on an inactive Views widget can steal key from the command panel.
  if (!window.isKeyWindow && focus && focus->GetStoredFocus()) return;
  restore_tab_focus_ = false;
  if (!focus || !focus->RestoreFocus()) contents->Focus();
}

- (BOOL)refreshWorkspaceTitleFrom:(BrowserWindowInterface*)source {
  id<ARWindowHostDelegate> delegate = self.delegate;
  if (core_->popup() || ![delegate respondsToSelector:@selector(windowHost:windowTitleForPresentedPage:)]) return NO;
  if (source && source != browser_) return YES;
  const auto* metadata = [self presentedActiveContents] ? WindowMetadataController::From(browser_) : nullptr;
  NSString* pageTitle = metadata ? base::SysUTF16ToNSString(metadata->GetWindowTitleForCurrentTab(true)) : nil;
  NSString* title = [delegate windowHost:self windowTitleForPresentedPage:pageTitle];
  if (title) core_->SetTitle(base::SysNSStringToUTF16(title));
  return YES;
}

- (ARTabSyncCounts)checkTabSyncCounts { return check_tab_sync_counts_; }

- (void)recordVisibilityTransitionForCheck { ++check_tab_sync_counts_.visibilityTransitions; }

- (void)syncTabs {
  if (AraratCountsTabSyncForCheck()) ++check_tab_sync_counts_.syncTabsCalls;
  content::WebContents* active = [self presentedActiveContents];
  [self refreshWorkspaceWindowTitle];
  [site_state_ setContents:active];
  [capture_ selectContents:active];
  auto* extension_window = core_->window();
  auto* extension_container = extension_window ? extension_window->extensions() : nullptr;
  if (extension_container) {
    __weak ARWindowHost* host = self;
    extension_container->SetChangedCallback(base::BindRepeating(^{
      [host queueExtensionActionsChanged];
    }));
    // U26e: the action snapshot (badge text/colour per tab, popup anchor, invocation) must
    // follow the focused tab, not the contents the window was built with.
    extension_container->SetWebContents(active);
  }
  [self queueMediaSessionsChanged];
  [self queueExtensionActionsChanged];
  NSView* card = [self.delegate pageCardForWindowHost:self];
  const bool shared = AraratUsesSharedCompositor() && !core_->devtools();
  auto will_present = [&](content::WebContents* contents, NSString* item) {
    return card && (contents == active ||
        (!shared && !workspace_page_hidden_ && item && split_frames_[item]));
  };
  id<ARWindowHostDelegate> delegate = self.delegate;
  if ([delegate respondsToSelector:@selector(windowHost:captureSwitcherThumbnailsForTabs:)]) {
    NSMutableArray<id<ARTabAPI>>* outgoing = [NSMutableArray array];
    for (const auto& [name, window] : core_->windows()) {
      TabStripModel* strip = window->browser()->GetTabStripModel();
      for (int i = 0; i < strip->count(); ++i) {
        auto* contents = strip->GetWebContentsAt(i);
        if (contents->GetVisibility() != content::Visibility::VISIBLE) continue;
        ARTab* tab = tabs_[[NSValue valueWithPointer:contents]];
        if (tab && !will_present(contents, tab.itemId)) [outgoing addObject:tab];
      }
    }
    if (outgoing.count) [delegate windowHost:self captureSwitcherThumbnailsForTabs:outgoing];
  }
  content::WebContents* active_devtools = active ? DevToolsWindow::GetInTabWebContents(active, nullptr) : nullptr;
  NSView* desired_devtools = active_devtools && card ? active_devtools->GetNativeView().GetNativeNSView() : nil;
  if (devtools_view_ != desired_devtools) {
    [devtools_view_ removeFromSuperview];
    devtools_view_ = desired_devtools;
  }
  {
    if (page_position_view_.superview != card) {
      [page_position_view_ removeFromSuperview];
      page_position_view_ = nil;
      if (card) {
        page_position_view_ = [[ARPagePositionView alloc] initWithFrame:card.bounds];
        page_position_view_.host = self;
        page_position_view_.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
        [card addSubview:page_position_view_];
      }
    }
    if (shared) core_->AttachPage(active && card ? active->GetNativeView() : gfx::NativeView());
  }
  if (shared) {
    if (!devtools_view_ || !card) {
      [devtools_clip_ removeFromSuperview];
      devtools_clip_ = nil;
    } else {
      if (!devtools_clip_) {
        devtools_clip_ = [[ARDevToolsClipView alloc] initWithFrame:card.bounds];
        devtools_clip_.wantsLayer = YES;
        devtools_clip_.autoresizingMask = NSViewWidthSizable | NSViewHeightSizable;
      }
      if (devtools_clip_.superview != card)
        [card addSubview:devtools_clip_ positioned:NSWindowBelow relativeTo:nil];
      if (devtools_view_.superview != devtools_clip_) [devtools_clip_ addSubview:devtools_view_];
    }
  } else if (devtools_view_ && devtools_view_.superview != card) {
    [card addSubview:devtools_view_ positioned:NSWindowBelow relativeTo:nil];
  }
  const bool sync_pip = card && !split_frozen_ &&
      (active || workspace_page_hidden_ || workspace_remote_);
  const bool allow_pip_departure = ![self isClosing] && !closing_window_ && !closing_all_ &&
      !switching_for_close_ && !profile_before_unload_;
  base::WeakPtr<content::WebContents> pip_departure;
  const bool pip_trace = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") == "pip";
  if (pip_trace && !sync_pip && pip_selected_)
    std::fprintf(stderr, "ararat-trace: pip-sync skipped card=%d split_frozen=%d active=%d hidden=%d remote=%d\n",
                 card != nil, split_frozen_, active != nullptr, workspace_page_hidden_, workspace_remote_);
  NSMutableSet<NSValue*>* present = [NSMutableSet set];
  for (const auto& [name, window] : core_->windows()) {
   TabStripModel* strip = window->browser()->GetTabStripModel();
   for (int i = 0; i < strip->count(); ++i) {
    content::WebContents* contents = strip->GetWebContentsAt(i);
    NSValue* key = [NSValue valueWithPointer:contents];
    [present addObject:key];
    auto* identity = static_cast<TabIdentity*>(contents->GetUserData(kTabIdentityKey));
    if (!identity) {
      NSString* live = opening_item_ && command_id_ ? command_id_ : [@"chrome-" stringByAppendingString:NSUUID.UUID.UUIDString];
      auto data = std::make_unique<TabIdentity>(live, opening_item_, opening_stamp_);
      if (opening_item_) data->history = ararat::tab_history::TabHistory::Get().Bind(contents, base::SysNSStringToUTF8(opening_item_), opening_stamp_);
      identity = data.get();
      contents->SetUserData(kTabIdentityKey, std::move(data));
      opening_item_ = nil;
      opening_stamp_ = 0;
    }
    const bool new_tab = !tabs_[key];
    if (new_tab) tabs_[key] = [[ARTab alloc] initWithContents:contents liveId:identity->live_id host:self];
    const bool presenting = will_present(contents, identity->item_id);
    if (sync_pip) {
      auto* helper = AutoPictureInPictureTabHelper::FromWebContents(contents);
      const bool departing = allow_pip_departure && !new_tab && contents == pip_selected_.get();
      const bool departed = helper && helper->SetAraratPaneVisibility(presenting, departing);
      if (departed) pip_departure = contents->GetWeakPtr();
      if (pip_trace && contents == pip_selected_.get())
        std::fprintf(stderr, "ararat-trace: pip-sync live=%s helper=%d presenting=%d departing=%d departed=%d audible=%d\n",
                     identity->live_id.UTF8String ?: "-", helper != nullptr, presenting, departing, departed,
                     contents->IsCurrentlyAudible());
    }
    const bool newly_presented = new_tab || contents->GetVisibility() == content::Visibility::HIDDEN;
    NSView* view = contents->GetNativeView().GetNativeNSView();
    content::WebContents* devtools = DevToolsWindow::GetInTabWebContents(contents, nullptr);
    if (devtools) {
      if (contents == active && card) devtools->WasShown();
      else devtools->WasHidden();
    }
    if (shared) {
      if (presenting) contents->WasShown();
      else contents->WasHidden();
    } else if (presenting) {
      if (!split_frames_.count) for (NSView* child in [card.subviews copy]) if (child != view && child != page_position_view_ && child != devtools_view_) [child removeFromSuperview];
      if (!split_frozen_ && view.superview != card) [card addSubview:view];
      if (view.isHidden) view.hidden = NO;
      if (!split_frozen_ && contents != active && identity->item_id) if (NSValue* frame = split_frames_[identity->item_id]) {
        if (!NSEqualRects(view.frame, frame.rectValue)) view.frame = frame.rectValue;
      }
      contents->WasShown();
    } else {
      if (view.superview == card) [view removeFromSuperview];
      contents->WasHidden();
    }
    if (presenting && newly_presented) {
      [self recordNewTabPage:tabs_[key]];
      [tabs_[key] reserveSwitcherThumbnail];
    }
    if (base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") == "dialogs") {
      auto* permission = permissions::PermissionRequestManager::FromWebContents(contents);
      if ([identity->item_id isEqualToString:@"close-split-b"] || (permission && permission->IsRequestInProgress())) {
      auto* widget = AraratCheckPermissionWidget(contents);
      std::fprintf(stderr, "ararat-trace: dialogs sync item=%s contents=%p active=%d strip_active=%d card=%d hidden=%d remote=%d split_count=%lu in_split=%d visibility=%d widget_visible=%d pending=%d prompt=%d\n",
                   identity->item_id ? identity->item_id.UTF8String : "nil", static_cast<void*>(contents),
                   contents == active, strip->GetActiveWebContents() == contents, card != nil,
                   workspace_page_hidden_, workspace_remote_, (unsigned long)split_frames_.count,
                   identity->item_id && split_frames_[identity->item_id] != nil,
                   static_cast<int>(contents->GetVisibility()), widget && widget->IsVisible(),
                   permission && permission->has_pending_requests(), permission && permission->GetCurrentPrompt());
      }
    }
   }
  }
  if (sync_pip)
    pip_selected_ = active ? active->GetWeakPtr() : base::WeakPtr<content::WebContents>();
  if (pip_departure) {
    if (pip_trace) std::fprintf(stderr, "ararat-trace: pip-departure signaled\n");
    AutoPictureInPictureTabHelper::FromWebContents(pip_departure.get())->OnAraratPaneDeparture();
  }
  for (NSValue* key in [tabs_.allKeys copy]) {
    if (![present containsObject:key]) {
      [tabs_[key] invalidate];
      [tabs_ removeObjectForKey:key];
    }
  }
  if (card && page_position_view_.superview == card && card.subviews.lastObject != page_position_view_)
    [card addSubview:page_position_view_ positioned:NSWindowAbove relativeTo:nil];
  [self positionPage];
  [self refreshPeekPreferences];
  [self syncPeeks];
  if (!card || split_frozen_) [self refreshPageDialogDims];
  active = [self presentedActiveContents];
  auto* previous = focus_contents_.get();
  if (active != previous) {
    const bool same_split = active && card && previous && split_frames_.count &&
        [self isVisibleSplitTab:tabs_[[NSValue valueWithPointer:previous]]];
    focus_contents_ =
        active ? active->GetWeakPtr() : base::WeakPtr<content::WebContents>();
    restore_tab_focus_ = active && !same_split;
    // Chromium hands off focus within a split independently of tab focus restoration.
    NSWindow* window = self.window;
    if (same_split && IsActiveForTabFocus(window) && window.isVisible) {
      auto* view = previous->GetRenderWidgetHostView();
      if (view && view->GetNativeView().GetNativeNSView() == window.firstResponder)
        active->Focus();
    }
  }
  [self restorePresentedTabFocus];
}

- (void)positionPage {
  if (split_frozen_) return;
  NSView* card = page_position_view_.superview;
  NSView* root = core_->GetNativeWindow().GetNativeNSWindow().contentView;
  if (!card || !root || card.window != root.window) return;
  content::WebContents* active = [self presentedActiveContents];
  DevToolsContentsResizingStrategy strategy;
  content::WebContents* devtools = active ? DevToolsWindow::GetInTabWebContents(active, &strategy) : nullptr;
  NSRect pane = card.bounds;
  if (active) {
    auto* identity = static_cast<TabIdentity*>(active->GetUserData(kTabIdentityKey));
    if (identity && identity->item_id && split_frames_[identity->item_id]) pane = [split_frames_[identity->item_id] rectValue];
  }
  gfx::Rect devtools_bounds, page_bounds;
  ApplyDevToolsContentsResizingStrategy(strategy, gfx::Rect(static_cast<int>(NSWidth(pane)), static_cast<int>(NSHeight(pane))), &devtools_bounds, &page_bounds);
  NSRect page = NSMakeRect(NSMinX(pane) + page_bounds.x(), NSMinY(pane) + NSHeight(pane) - page_bounds.bottom(), page_bounds.width(), page_bounds.height());
  if (card.isFlipped) page.origin.y = NSMinY(pane) + page_bounds.y();
  [self.delegate windowHost:self findPageRectChanged:page];
  if (devtools && devtools_view_) {
    if (devtools_clip_) devtools_clip_.frame = pane;
    devtools_view_.frame = devtools_clip_ ? devtools_clip_.bounds : pane;
    if (devtools_clip_) {
      NSRect hole = NSIntersectionRect(devtools_clip_.bounds, [devtools_clip_ convertRect:page fromView:card]);
      devtools_clip_.pageRect = hole;
      CGMutablePathRef path = CGPathCreateMutable();
      CGPathAddRect(path, nullptr, NSRectToCGRect(devtools_clip_.bounds));
      if (!NSIsEmptyRect(hole)) CGPathAddRect(path, nullptr, NSRectToCGRect(hole));
      CAShapeLayer* mask = [CAShapeLayer layer];
      mask.frame = devtools_clip_.bounds;
      mask.fillRule = kCAFillRuleEvenOdd;
      mask.path = path;
      CGPathRelease(path);
      [CATransaction begin];
      [CATransaction setDisableActions:YES];
      devtools_clip_.layer.mask = mask;
      [CATransaction commit];
    }
  }
  if (active && (!AraratUsesSharedCompositor() || core_->devtools())) {
    NSView* view = active->GetNativeView().GetNativeNSView();
    if (!NSEqualRects(view.frame, page)) view.frame = page;
  }
  NSRect rect = [card convertRect:page toView:root];
  if (!root.isFlipped) rect.origin.y = NSHeight(root.bounds) - NSMaxY(rect);
  core_->PositionPage(gfx::Rect(static_cast<int>(NSMinX(rect)),
                                static_cast<int>(NSMinY(rect)),
                                static_cast<int>(NSWidth(rect)),
                                static_cast<int>(NSHeight(rect))));
}

- (NSRect)modalPageRectForContents:(content::WebContents*)contents {
  NSView* card = page_position_view_.superview;
  NSView* root = core_->GetNativeWindow().GetNativeNSWindow().contentView;
  NSView* preview = [self peekForContents:contents].view;
  if (preview.window && preview.window == root.window) {
    NSRect rect = [root convertRect:preview.bounds fromView:preview];
    if (!root.isFlipped) rect.origin.y = NSHeight(root.bounds) - NSMaxY(rect);
    return rect;
  }
  auto* identity = contents ? static_cast<TabIdentity*>(contents->GetUserData(kTabIdentityKey)) : nullptr;
  NSValue* frame = identity && identity->item_id ? split_frames_[identity->item_id] : nil;
  content::WebContents* active = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  if ((contents != active || split_frozen_) && card && root && frame && card.window == root.window) {
    NSRect rect = [card convertRect:frame.rectValue toView:root];
    if (!root.isFlipped) rect.origin.y = NSHeight(root.bounds) - NSMaxY(rect);
    return rect;
  }
  const auto& rect = core_->page_rect();
  return NSMakeRect(rect.x(), rect.y(), rect.width(), rect.height());
}

- (BOOL)ownsMediaTab:(ARTab*)tab {
  return browser_ && !core_->closing() && !core_->closed() && !closing_window_ && !closing_all_ &&
      tab.contents && tab.contents->GetBrowserContext() == browser_->GetProfile();
}

- (NSArray<NSDictionary<NSString*, id>*>*)mediaSessions {
  NSMutableArray* result = [NSMutableArray array];
  for (ARTab* tab in [self tabs]) {
    if (![self ownsMediaTab:tab]) continue;
    NSMutableDictionary* session = [[tab mediaSessionSnapshot] mutableCopy];
    if (!session) continue;
    session[@"live"] = tab.liveId;
    session[@"item"] = tab.itemId;
    session[@"visible"] = @(tab.contents == [self presentedActiveContents] || [self isVisibleSplitTab:tab]);
    [result addObject:session];
  }
  return result;
}

- (BOOL)performMediaAction:(ARTabMediaAction)action liveId:(NSString*)liveId generation:(uint64_t)generation {
  for (ARTab* tab in [self tabs])
    if ([tab.liveId isEqualToString:liveId] && [self ownsMediaTab:tab])
      return [tab performMediaAction:action generation:generation];
  return NO;
}

- (void)setTabMuted:(BOOL)muted itemId:(NSString*)itemId {
  for (ARTab* tab in [self tabs]) {
    if ([tab.itemId isEqualToString:itemId]) { [tab setMuted:muted]; return; }
  }
}

- (NSDictionary*)stripSnapshot:(BOOL)consumeNavigation {
  NSMutableArray* entries = [NSMutableArray array];
  NSString* active_id = nil;
  content::WebContents* active = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  if (!core_->popup() && (workspace_remote_ ||
      (workspace_page_hidden_ && browser_ != g_ararat_empty_menu_browser))) active = nullptr;
  for (ARTab* tab in [self tabs]) {
    auto* identity = static_cast<TabIdentity*>(tab.contents->GetUserData(kTabIdentityKey));
    TabStripModel* strip = nullptr;
    NSString* profile = nil;
    for (const auto& [name, window] : core_->windows()) {
      auto* candidate = window->browser()->GetTabStripModel();
      if (candidate->GetIndexOfWebContents(tab.contents) != TabStripModel::kNoTab) {
        strip = candidate;
        profile = [NSString stringWithUTF8String:name.c_str()];
        break;
      }
    }
    if (!strip) continue;
    auto* opener = strip->GetOpenerOfTabAt(strip->GetIndexOfWebContents(tab.contents));
    auto* opener_identity = opener ? static_cast<TabIdentity*>(opener->GetContents()->GetUserData(kTabIdentityKey)) : nullptr;
    const GURL& committed = tab.contents->GetLastCommittedURL();
    NSString* url = committed.is_valid() ? [NSString stringWithUTF8String:committed.spec().c_str()] : nil;
    if (IsMatrixTrace()) {
      if (!matrix_states_) matrix_states_ = [NSMutableDictionary dictionary];
      NSDictionary* state = @{ @"loading": @(tab.contents->ShouldShowLoadingUI()), @"audible": @(tab.contents->IsCurrentlyAudible()), @"muted": @(tab.contents->IsAudioMuted()), @"canGoForward": @(tab.contents->GetController().CanGoForward()) };
      NSDictionary* old = matrix_states_[tab.liveId];
      for (NSString* field in state) if (old && ![old[field] isEqual:state[field]])
        std::fprintf(stderr, "ararat-trace: matrix strip-field window=%s live=%s field=%s old=%d new=%d rev=%llu closing=%d\n", window_id_.UTF8String, tab.liveId.UTF8String, field.UTF8String, [old[field] boolValue], [state[field] boolValue], static_cast<unsigned long long>(g_revision), core_->closing());
      matrix_states_[tab.liveId] = state;
    }
    [entries addObject:@{ @"off_the_record": @(strip->profile()->IsOffTheRecord()), @"profile": profile, @"live_id": tab.liveId, @"item": identity->item_id ? (id)identity->item_id : (id)NSNull.null,
                          @"opener": opener_identity ? (id)opener_identity->live_id : (id)NSNull.null,
                          @"navigated": @(consumeNavigation && [tab takePendingNavigation]),
                          @"crashed": @(tab.crashed),
                          @"loading": @(tab.contents->ShouldShowLoadingUI()),
                          @"audible": @(tab.contents->IsCurrentlyAudible()),
                          @"muted": @(tab.contents->IsAudioMuted()),
                          @"canGoBack": @(tab.contents->GetController().CanGoBack()),
                          @"canGoForward": @(tab.contents->GetController().CanGoForward()),
                          @"url": url ?: (id)NSNull.null,
                          @"title": committed.is_valid() ? (id)tab.title : (id)NSNull.null }];
    if (tab.contents == active) active_id = tab.liveId;
  }
  return @{ @"window": window_id_, @"tabs": entries, @"active": active_id ? (id)active_id : (id)NSNull.null };
}

- (NSDictionary*)barrierSnapshot:(BOOL)consumeNavigation preserveActive:(BOOL)preserveActive {
  NSDictionary* snapshot = [self stripSnapshot:consumeNavigation];
  NSMutableArray* tabs = [snapshot[@"tabs"] mutableCopy];
  id active = snapshot[@"active"];
  for (ARPendingMove* move in PendingMoves().allValues) {
    if (move.epoch != g_epoch || ![move.sourceId isEqualToString:window_id_]) continue;
    NSString* live = move.entry[@"live_id"];
    if ([tabs indexOfObjectPassingTest:^BOOL(NSDictionary* entry, NSUInteger, BOOL*) { return [entry[@"live_id"] isEqualToString:live]; }] == NSNotFound)
      [tabs addObject:move.entry];
    if (preserveActive && move.active) active = live;
  }
  return @{ @"window": window_id_, @"tabs": tabs, @"active": active };
}

- (Profile*)workspaceDomain {
  // Why not the shown Browser's profile: every regular profile feeds the one root store, so
  // only a private window has a domain. The pointer is compared, never dereferenced (Chromium
  // may destroy the OTR profile before a queued task runs).
  return core_->private_window() ? core_->private_profile() : nullptr;
}

// Why not a process-wide set of OTR profiles: its lifetime would differ from the Swift store's
// (a popup or devtools keeps the profile alive after the last full window released the store).
// A per-recipient flag is safe because a repeated rev 0 in the same epoch is a no-op in the
// core (rev <= last_rev), and every new store arrives with a new private host.
- (void)deliverPrivateEpochTo:(ARWindowHost*)recipient offTheRecord:(BOOL)offTheRecord {
  if (IsPrivateWindowTrace()) std::fprintf(stderr, "ararat-trace: private-epoch attempt source=%s recipient=%s epoch=%llu private=%d delegate=%d popup=%d sent=%d\n", window_id_.UTF8String, recipient ? recipient->window_id_.UTF8String : "nil", static_cast<unsigned long long>(g_epoch), offTheRecord, recipient && recipient.delegate != nil, recipient && recipient->core_->popup(), recipient && recipient->private_epoch_sent_);
  if (!offTheRecord || !g_epoch || !recipient || !recipient.delegate ||
      recipient->core_->popup() || recipient->private_epoch_sent_) return;
  recipient->private_epoch_sent_ = YES;
  if (IsPrivateWindowTrace()) std::fprintf(stderr, "ararat-trace: private-epoch delivered window=%s epoch=%llu rev=0\n", recipient->window_id_.UTF8String, static_cast<unsigned long long>(g_epoch));
  [recipient.delegate windowHost:recipient didReceiveTransaction:@{
    @"epoch": @(g_epoch), @"rev": @0, @"cause": @"Engine", @"off_the_record": @YES, @"strips": @[]
  }];
}

- (void)emitStrips:(NSArray*)strips cause:(id)cause {
  if (!g_epoch) return;
  uint64_t epoch = g_epoch;
  ARWindowHost* retained = self;
  Profile* domain = [self workspaceDomain];
  BOOL off_the_record = domain != nullptr;
  DCHECK(!off_the_record || domain);
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
    if (epoch != g_epoch) return;
    // Why not any canReportWorkspace host: a private strip must reach a private store and a
    // regular strip a regular one. Regular hosts all share domain nullptr, so a profile switch
    // or a destroyed Browser between the post and this task cannot drop a regular transaction.
    ARWindowHost* recipient = [retained canReportWorkspace] && [retained workspaceDomain] == domain ? retained : nil;
    if (!recipient) for (ARWindowHost* host in ReportingHosts())
      if ([host canReportWorkspace] && [host workspaceDomain] == domain) { recipient = host; break; }
    if (!recipient.delegate) return;
    [recipient deliverPrivateEpochTo:recipient offTheRecord:off_the_record];
    NSDictionary* transaction = @{ @"epoch": @(epoch), @"rev": @(++g_revision), @"cause": cause, @"off_the_record": @(off_the_record), @"strips": strips };
    if (IsMatrixTrace()) for (NSDictionary* strip in strips) std::fprintf(stderr, "ararat-trace: matrix transaction window=%s rev=%llu cause=%s tabs=%lu closing=%d path=move\n", [strip[@"window"] UTF8String], static_cast<unsigned long long>(g_revision), [[cause description] UTF8String], (unsigned long)[strip[@"tabs"] count], retained->core_->closing());
    [recipient.delegate windowHost:recipient didReceiveTransaction:transaction];
  }));
}

- (BOOL)canReportWorkspace {
  return self.delegate && !core_->popup() && !core_->closed() && !core_->closing() && !closing_all_ && !closing_window_;
}

- (BOOL)isPermanentlyClosed { return core_->closed(); }

- (BOOL)finishPendingMoves {
  NSMutableDictionary<NSString*, ARPendingMove*>* sources = [NSMutableDictionary dictionary];
  BOOL matched = NO;
  for (ARTab* tab in [self tabs]) {
    ARPendingMove* move = PendingMoves()[tab.liveId];
    if (!move) continue;
    if (move.epoch != g_epoch) { [PendingMoves() removeObjectForKey:tab.liveId]; continue; }
    matched = YES;
    sources[move.sourceId] = move;
    [PendingMoves() removeObjectForKey:tab.liveId];
  }
  if (!matched) return NO;
  NSMutableArray* strips = [NSMutableArray array];
  for (NSString* sourceId in [[sources allKeys] sortedArrayUsingSelector:@selector(compare:)]) {
    if ([sourceId isEqualToString:window_id_]) continue;
    ARWindowHost* source = sources[sourceId].source;
    [strips addObject:source ? [source barrierSnapshot:YES preserveActive:YES] : OrphanMoveSnapshot(sourceId)];
  }
  [strips addObject:[self barrierSnapshot:YES preserveActive:YES]];
  [self emitStrips:strips cause:command_id_ ? @{ @"Command": command_id_ } : @"Chrome"];
  return YES;
}

- (void)emitCause:(id)cause {
  [self transactionWithCause:cause setEmptyReported:YES retainHost:NO];
}

// Why not set empty_reported_: a discard must not suppress the empty strip of
// a Browser destroyed with tabs.
- (void)emitOpenFailure:(NSString*)commandId {
  [self transactionWithCause:@{ @"Command": commandId } setEmptyReported:NO retainHost:NO];
}

- (void)transactionWithCause:(id)cause setEmptyReported:(BOOL)setEmptyReported retainHost:(BOOL)retainHost {
  if (!g_epoch || closing_all_ || closing_window_) return;
  NSArray* strips = @[ [self barrierSnapshot:[cause isKindOfClass:NSString.class] preserveActive:[cause isKindOfClass:NSString.class]] ];
  BOOL command_cause = [cause isKindOfClass:NSDictionary.class];
  NSString* cause_command = command_cause ? cause[@"Command"] : nil;
  BOOL matching_command = command_id_ && [cause_command isEqualToString:command_id_];
  BOOL hidden_open = workspace_page_hidden_ && !workspace_remote_ && foreground_open_item_ && matching_command;
  const auto* flags = base::CommandLine::ForCurrentProcess();
  bool trace = (foreground_open_item_ || command_cause) &&
      (flags->GetSwitchValueASCII("ararat-check") == "organize" ||
       flags->GetSwitchValueASCII("ararat-screen") == "organize");
  if (hidden_open || trace) {
    auto* contents = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
    auto* identity = contents ? static_cast<TabIdentity*>(contents->GetUserData(kTabIdentityKey)) : nullptr;
    BOOL matching_live = identity && [identity->live_id isEqualToString:command_id_];
    BOOL matching_item = identity && [identity->item_id isEqualToString:foreground_open_item_];
    if (trace) std::fprintf(stderr, "ararat-trace: private-selection window=%s open-completion cause_command=%s command=%s hidden=%d remote=%d foreground_open=%d opening_item=%d command_cause=%d command_match=%d active_contents=%d active_identity=%d live_match=%d item_match=%d override=%d\n",
                            window_id_.UTF8String, cause_command ? cause_command.UTF8String : "nil",
                            command_id_ ? command_id_.UTF8String : "nil", workspace_page_hidden_, workspace_remote_,
                            foreground_open_item_ != nil, opening_item_ != nil, command_cause, matching_command,
                            contents != nullptr, identity != nullptr, matching_live, matching_item,
                            hidden_open && matching_live && matching_item);
    if (hidden_open && matching_live && matching_item) {
      // Why not unmask stripSnapshot: later hidden-page reports must still withhold their active tab.
      NSMutableDictionary* strip = [strips.firstObject mutableCopy];
      strip[@"active"] = identity->live_id;
      strips = @[strip];
    }
  }
  if (setEmptyReported)
    empty_reported_ = [self tabs].count == 0;
  // The flag is computed before the post: the private Profile* may be destroyed by the time the
  // task runs, and no task may dereference it.
  BOOL off_the_record = [self workspaceDomain] != nullptr;
  __weak ARWindowHost* host = self;
  ARWindowHost* retained_host = retainHost ? self : nil;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
      FROM_HERE, base::BindOnce(^{
        ARWindowHost* strong_host = retained_host ?: host;
        if (retainHost && IsCloseCheck()) std::fprintf(stderr, "ararat-trace: empty-strip-delivered=%d\n", strong_host.delegate != nil);
        id<ARWindowHostDelegate> delegate = strong_host.delegate;
        if (!strong_host || !delegate) return;
        [strong_host deliverPrivateEpochTo:strong_host offTheRecord:off_the_record];
        NSDictionary* transaction = @{ @"epoch": @(g_epoch), @"rev": @(++g_revision), @"cause": cause, @"off_the_record": @(off_the_record), @"strips": strips };
        if (IsMatrixTrace()) for (NSDictionary* strip in strips) std::fprintf(stderr, "ararat-trace: matrix transaction window=%s rev=%llu cause=%s tabs=%lu closing=%d path=ordinary\n", [strip[@"window"] UTF8String], static_cast<unsigned long long>(g_revision), [[cause description] UTF8String], (unsigned long)[strip[@"tabs"] count], strong_host->core_->closing());
        [delegate windowHost:strong_host didReceiveTransaction:transaction];
      }));
}

- (BOOL)hasBrowser {
  return core_->window() != nullptr;
}

- (NSString*)activeItemId {
  if (!browser_) return nil;
  auto* contents = browser_->GetTabStripModel()->GetActiveWebContents();
  if (!contents) return nil;
  auto* identity = static_cast<TabIdentity*>(contents->GetUserData(kTabIdentityKey));
  return identity ? identity->item_id : nil;
}

- (NSString*)currentSiteDomain {
  if (![self activeItemId]) return nil;
  auto* contents = browser_->GetTabStripModel()->GetActiveWebContents();
  const GURL& url = contents->GetLastCommittedURL();
  if (!url.SchemeIsHTTPOrHTTPS() || url.host().empty()) return nil;
  std::string domain = net::registry_controlled_domains::GetDomainAndRegistry(
      url, net::registry_controlled_domains::INCLUDE_PRIVATE_REGISTRIES);
  return base::SysUTF8ToNSString(domain.empty() ? url.host() : domain);
}

- (NSString*)favoriteIconText:(NSString*)url {
  auto text = favicon::GetFallbackIconText(GURL(base::SysNSStringToUTF8(url)));
  return text.empty() ? nil : base::SysUTF16ToNSString(text);
}

- (BOOL)faviconForPageURL:(NSString*)url
        profileDirectory:(NSString*)directory
               completion:(void (^)(NSImage* _Nullable))completion {
  DCHECK([NSThread isMainThread]);
  if ([self isClosing] || closing_window_ || closing_all_ || [self isPrivateWindow]) return NO;
  // Why not complete with nil before the profile is ready: the sidebar would cache a miss.
  auto* window = core_->windowForProfile(base::SysNSStringToUTF8(directory));
  if (!window || window->browser()->IsDeleteScheduled()) return NO;
  Profile* profile = window->browser()->GetProfile();
  if (!profile || profile->IsOffTheRecord()) return NO;
  const auto path = profile->GetPath();
  if (AraratProfileBlocked(path)) return NO;
  auto* service = FaviconServiceFactory::GetForProfile(profile, ServiceAccessType::IMPLICIT_ACCESS);
  if (!service) return NO;
  const GURL page_url(base::SysNSStringToUTF8(url));
  if (!page_url.is_valid()) {
    completion(nil);
    return YES;
  }
  auto* history = HistoryServiceFactory::GetForProfile(profile, ServiceAccessType::IMPLICIT_ACCESS);
  if (history) {
    __weak ARWindowHost* weak_host = self;
    saved_favicon_observations_.Observe(history, base::BindRepeating(^(
        const std::set<GURL>& page_urls, const GURL&) {
      ARWindowHost* host = weak_host;
      id<ARWindowHostDelegate> delegate = host.delegate;
      if (page_urls.empty() || AraratProfileBlocked(path) ||
          ![delegate respondsToSelector:@selector(windowHost:savedFaviconsChangedForProfile:changedHosts:)]) {
        return;
      }
      NSMutableSet<NSString*>* hosts = [NSMutableSet set];
      for (const GURL& changed_url : page_urls) {
        if (changed_url.has_host()) {
          [hosts addObject:base::SysUTF8ToNSString(changed_url.HostNoBracketsPiece())];
        }
      }
      if (hosts.count) {
        [delegate windowHost:host savedFaviconsChangedForProfile:directory changedHosts:hosts];
      }
    }));
  }
  return service->GetRawFaviconForPageURL(
             page_url, {favicon_base::IconType::kFavicon},
             /*desired_size_in_pixel=*/0, /*fallback_to_host=*/true,
             base::BindOnce(^(const favicon_base::FaviconRawBitmapResult& result) {
               if (!result.is_valid() || AraratProfileBlocked(path)) {
                 completion(nil);
                 return;
               }
               NSData* png = [NSData dataWithBytes:result.bitmap_data->front()
                                           length:result.bitmap_data->size()];
               completion([[NSImage alloc] initWithData:png]);
             }),
             &favicon_queries_) != base::CancelableTaskTracker::kBadTaskId;
}

- (void)importArcHistoryFrom:(NSString*)arcDirectory
             profileDirectory:(NSString*)directory
                 createProfile:(BOOL)createProfile
                   completion:(void (^)(ARArcHistoryImportStatus, ARArcHistoryImportCounts))completion {
  DCHECK([NSThread isMainThread]);
  auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
  const base::FilePath name(base::SysNSStringToUTF8(directory));
  const base::FilePath arc(base::SysNSStringToUTF8(arcDirectory));
  if (!manager || [self isPrivateWindow] || [self isClosing] || closing_all_ ||
      AraratProfileBlocked(name) || name.empty() || name.IsAbsolute() || name.ReferencesParent() ||
      name.BaseName() != name || name.value() == "." || !arc.IsAbsolute() ||
      arc.ReferencesParent()) {
    completion(ARArcHistoryImportStatusStoreUnavailable, {});
    return;
  }
  const auto source = arc.AppendASCII("User Data").Append(name);
  const auto target = manager->user_data_dir().Append(name);
  if (!base::ThreadPool::PostTaskAndReplyWithResult(
          FROM_HERE, {base::MayBlock(), base::TaskPriority::USER_VISIBLE},
          base::BindOnce([](const base::FilePath& source) {
            auto visits = ararat::ReadArcHistory(source.AppendASCII("History"));
            auto icons = visits && !visits->empty()
                             ? ararat::ReadArcFavicons(source.AppendASCII("Favicons"))
                             : std::nullopt;
            return ArcHistoryFiles{std::move(visits), std::move(icons)};
          }, source),
          base::BindOnce(^(ArcHistoryFiles files) {
            auto* profiles = g_browser_process ? g_browser_process->profile_manager() : nullptr;
            if (!files.visits) {
              completion(ARArcHistoryImportStatusUnreadable, {});
              return;
            }
            if (!profiles || AraratProfileBlocked(target) || browser_shutdown::IsTryingToQuit()) {
              completion(ARArcHistoryImportStatusStoreUnavailable, {});
              return;
            }
            auto save = base::BindOnce(&SaveArcHistory, std::move(files), completion);
            if (auto* profile = profiles->GetProfileByPath(target)) {
              std::move(save).Run(profile);
            } else if (createProfile) {
              profiles->CreateProfileAsync(target, std::move(save));
            } else {
              profiles->LoadProfileByPath(target, /*incognito=*/false, std::move(save));
            }
          }))) {
    completion(ARArcHistoryImportStatusStoreUnavailable, {});
  }
}

- (void)importArcFaviconsFrom:(NSString*)arcDirectory
             profileDirectory:(NSString*)directory
                     pageURLs:(NSArray<NSString*>*)pageURLs
                     backfill:(BOOL)backfill
                   completion:(void (^)(BOOL))completion {
  DCHECK([NSThread isMainThread]);
  auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
  base::FilePath name(base::SysNSStringToUTF8(directory));
  base::FilePath arc(base::SysNSStringToUTF8(arcDirectory));
  if (!manager || [self isPrivateWindow] || [self isClosing] || closing_all_ ||
      AraratProfileBlocked(name) || name.empty() || name.IsAbsolute() || name.ReferencesParent() ||
      name.BaseName() != name || name.value() == "." || !arc.IsAbsolute() ||
      arc.ReferencesParent()) {
    completion(NO);
    return;
  }
  const auto source = arc.AppendASCII("User Data").Append(name).AppendASCII("Favicons");
  const auto target = manager->user_data_dir().Append(name);
  const auto marker = target.AppendASCII("Ararat Arc Favicons Imported");
  if (!base::ThreadPool::PostTaskAndReplyWithResult(
          FROM_HERE, {base::MayBlock(), base::TaskPriority::USER_VISIBLE},
          base::BindOnce(
              [](const base::FilePath& source, const base::FilePath& marker,
                 bool backfill) -> std::optional<favicon_base::FaviconUsageDataList> {
                if ((backfill && base::PathExists(marker)) || !base::PathExists(source)) {
                  return std::nullopt;
                }
                return ararat::ReadArcFavicons(source);
              },
              source, marker, backfill),
          base::BindOnce(^(std::optional<favicon_base::FaviconUsageDataList> icons) {
            auto* profiles = g_browser_process ? g_browser_process->profile_manager() : nullptr;
            if (!icons || !profiles || AraratProfileBlocked(target) || browser_shutdown::IsTryingToQuit()) {
              completion(NO);
              return;
            }
            auto import = base::BindOnce(&SaveArcFavicons, marker, pageURLs,
                                         completion, std::move(*icons));
            if (auto* profile = profiles->GetProfileByPath(target)) {
              std::move(import).Run(profile);
            } else if (pageURLs.count == 0) {
              profiles->LoadProfileByPath(target, /*incognito=*/false, std::move(import));
            } else {
              profiles->CreateProfileAsync(target, std::move(import));
            }
          }))) {
    completion(NO);
  }
}

- (void)checkFaviconHistoryRowsForPageURLs:(NSArray<NSString*>*)urls
                         profileDirectory:(NSString*)directory
                               completion:(void (^)(NSInteger))completion {
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") != "onboarding" ||
      !args->HasSwitch("ararat-arc-favicons") || [self isPrivateWindow]) {
    completion(-1);
    return;
  }
  auto* window = core_->windowForProfile(base::SysNSStringToUTF8(directory));
  auto* service = window && !window->browser()->IsDeleteScheduled()
                      ? HistoryServiceFactory::GetForProfile(window->browser()->GetProfile(),
                                                            ServiceAccessType::IMPLICIT_ACCESS)
                      : nullptr;
  if (!service) {
    completion(-1);
    return;
  }
  std::vector<GURL> pages;
  for (NSString* url in urls) {
    pages.emplace_back(base::SysNSStringToUTF8(url));
  }
  service->ScheduleDBTaskForUI(base::BindOnce(
      [](const std::vector<GURL>& pages, base::OnceCallback<void(NSInteger)> done,
         history::HistoryBackend*, history::URLDatabase* db) {
        NSInteger rows = 0;
        if (db) {
          for (const GURL& page : pages) {
            if (db->GetRowForURL(page, nullptr)) {
              ++rows;
            }
          }
        }
        std::move(done).Run(db ? rows : -1);
      },
      std::move(pages), base::BindPostTaskToCurrentDefault(base::BindOnce(completion))));
}

- (double)checkZoomLevel {
  auto* contents = browser_ ? browser_->GetTabStripModel()->GetActiveWebContents() : nullptr;
  return contents ? content::HostZoomMap::GetZoomLevel(contents) : 0;
}

- (NSDictionary<NSString*, id>*)checkSiteClearResults {
  return [check_site_clear_results_ copy] ?: @{};
}

- (BOOL)runCommand:(NSString*)command {
  const bool forward = [command isEqualToString:@"little_forward"];
  if (forward || [command isEqualToString:@"little_back"]) {
    if (!g_epoch || !core_->popup() || core_->devtools() || core_->closing() || core_->closed() ||
        closing_all_ || closing_window_ || !browser_ || browser_->IsDeleteScheduled() ||
        ![self.delegate respondsToSelector:@selector(isLittleWindowForWindowHost:)] ||
        ![self.delegate isLittleWindowForWindowHost:self]) return NO;
    auto* contents = browser_->GetTabStripModel()->GetActiveWebContents();
    if (!contents || [self activeItemId]) return NO;
    auto& history = contents->GetController();
    if (forward ? !history.CanGoForward() : !history.CanGoBack()) return NO;
    if (forward) history.GoForward();
    else history.GoBack();
    return YES;
  }
  if (!browser_ || browser_->IsDeleteScheduled() || ![self activeItemId] ||
      workspace_page_hidden_ || workspace_remote_ || core_->closing() || core_->closed()) return NO;
  NSDictionary<NSString*, NSNumber*>* commands = @{
    @"back": @(IDC_BACK), @"forward": @(IDC_FORWARD), @"reload": @(IDC_RELOAD),
    @"stop": @(IDC_STOP), @"force_reload": @(IDC_RELOAD_BYPASSING_CACHE),
    @"zoom_in": @(IDC_ZOOM_PLUS), @"zoom_out": @(IDC_ZOOM_MINUS),
    @"print": @(IDC_PRINT), @"find": @(IDC_FIND)
  };
  if (NSNumber* value = commands[command])
    return [self dispatchPageCommand:value.intValue] || chrome::ExecuteCommand(browser_, value.intValue);
  BOOL cookies = [command isEqualToString:@"clear_cookies_site"];
  if (!cookies && ![command isEqualToString:@"clear_cache_site"]) return NO;
  auto* contents = browser_->GetTabStripModel()->GetActiveWebContents();
  const GURL& url = contents->GetLastCommittedURL();
  NSString* domain = [self currentSiteDomain];
  if (!domain) return NO;
  auto filter = content::BrowsingDataFilterBuilder::Create(content::BrowsingDataFilterBuilder::Mode::kDelete);
  if (cookies) filter->AddRegisterableDomain(base::SysNSStringToUTF8(domain));
  else filter->AddOrigin(url::Origin::Create(url));
  auto* remover = browser_->GetProfile()->GetBrowsingDataRemover();
  auto mask = cookies ? content::BrowsingDataRemover::DATA_TYPE_COOKIES : content::BrowsingDataRemover::DATA_TYPE_CACHE;
  auto* args = base::CommandLine::ForCurrentProcess();
  if (args->GetSwitchValueASCII("ararat-check") == "header" || args->GetSwitchValueASCII("ararat-screen") == "header") {
    if (!check_site_clear_results_) check_site_clear_results_ = [NSMutableDictionary dictionary];
    check_site_clear_results_[command] = NSNull.null;
    __weak ARWindowHost* weakHost = self;
    NSString* name = [command copy];
    auto* observer = new SiteClearObserver(remover, ^(uint64_t failed) {
      ARWindowHost* host = weakHost;
      if (host) host->check_site_clear_results_[name] = @(failed);
    });
    remover->RemoveWithFilterAndReply(base::Time(), base::Time::Max(), mask,
        content::BrowsingDataRemover::ORIGIN_TYPE_UNPROTECTED_WEB, std::move(filter), observer);
  } else {
    remover->RemoveWithFilter(base::Time(), base::Time::Max(), mask,
        content::BrowsingDataRemover::ORIGIN_TYPE_UNPROTECTED_WEB, std::move(filter));
  }
  return YES;
}

- (BOOL)isClosing {
  return core_->closing() || core_->closed();
}

- (BOOL)setProfileDirectory:(NSString*)directory {
  if (!directory || (!switching_for_close_ && AraratProfileBlocked(base::FilePath(base::SysNSStringToUTF8(directory)))) || (core_->closing() && !switching_for_close_) || core_->closed()) return NO;
  base::FilePath name(directory.UTF8String);
  if (name.empty() || name.IsAbsolute() || name.ReferencesParent() || name.BaseName() != name || name.value() == ".") return NO;
  if (core_->private_window()) {
    // One OTR Browser per private window: the directory can only be its own, and switching is
    // not a private window's operation (design: a private window sees its workspace only). The
    // cached name avoids dereferencing a profile Chromium may already have destroyed.
    if (!core_->private_directory().empty() && core_->private_directory() != name.value()) return NO;
    core_->SetProfileName(name.value());
    browser_ = core_->window() ? core_->window()->browser() : nullptr;
    [self updateDownloads];
    return YES;
  }
  if (core_->profile_name() == name.value()) {
    if (self.delegate && shown_profiles_.insert(name.value()).second) [self ensureProfileBrowser:directory];
    return YES;
  }
  if (IsProfileCheck()) std::fprintf(stderr, "ararat-trace: show-profile old=%s new=%s exists=%d\n", core_->profile_name().c_str(), name.value().c_str(), core_->windowForProfile(name.value()) != nullptr);
  if (core_->window()) {
    auto* old_browser = core_->window()->browser();
    auto* manager = ExclusiveAccessManager::From(old_browser);
    auto* contents = old_browser->GetTabStripModel()->GetActiveWebContents();
    if (manager && contents) manager->OnTabDeactivated(contents);
  }
  if (self.window.isKeyWindow) [self updateActive:NO];
  core_->SetProfileName(name.value());
  browser_ = core_->window() ? core_->window()->browser() : nullptr;
  [self updateDownloads];
  core_->SetShortcutWindow(core_->window(), self.window.isKeyWindow);
  auto* find = browser_ ? FindBarController::From(browser_) : nullptr;
  if (find && find->HasFindBar()) find->find_bar()->UpdateFindBarForChangedWebContents();
  else [self.delegate windowHost:self updateFindBar:@{ @"visible": @NO }];
  if (self.window.isKeyWindow) [self updateActive:YES];
  [self syncTabs];
  if (self.window.isMainWindow)
    [(id)NSApp.delegate windowDidBecomeMain:[NSNotification notificationWithName:NSWindowDidBecomeMainNotification object:self.window]];
  [self emitCause:@"Engine"];
  if (self.delegate) {
    shown_profiles_.insert(name.value());
    [self ensureProfileBrowser:directory];
  }
  return YES;
}

- (BOOL)setClosePresentationProfile:(NSString*)directory {
  if (!closing_all_ && !closing_window_ && !core_->closing()) return NO;
  switching_for_close_ = YES;
  [self setSplitFrames:@{} frozen:NO];
  [self setWorkspaceRemote:NO];
  [self setWorkspacePageHidden:NO];
  BOOL result = [self setProfileDirectory:directory];
  switching_for_close_ = NO;
  return result;
}

- (void)ensureProfileBrowser:(NSString*)directory {
  // Why not create a regular Browser for a private window: its only Browser is the OTR one the
  // factory already made; resolving its parent's directory must never load the regular profile.
  if (core_->private_window()) {
    DCHECK(core_->private_profile());
    std::fprintf(stderr, "ararat: private host refused to load a profile Browser\n");
    return;
  }
  if (!self.delegate || core_->closing() || core_->closed() || core_->windowForProfile(directory.UTF8String) || AraratProfileBlocked(base::FilePath(base::SysNSStringToUTF8(directory)))) return;
  NSString* requested = [directory copy];
  __weak ARWindowHost* host = self;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
    ARWindowHost* strong = host;
    if (!strong || strong->core_->closed() || strong->core_->closing() || strong->core_->windowForProfile(requested.UTF8String) || AraratProfileBlocked(base::FilePath(base::SysNSStringToUTF8(requested)))) return;
    ProfileManager* manager = g_browser_process->profile_manager();
    base::FilePath path = manager->user_data_dir().Append(base::FilePath(requested.UTF8String));
    if (IsProfileCheck()) std::fprintf(stderr, "ararat-trace: ensure-profile name=%s\n", requested.UTF8String);
    manager->CreateProfileAsync(path, base::BindOnce(^(Profile* profile) {
      ARWindowHost* current = host;
      if (IsProfileCheck()) std::fprintf(stderr, "ararat-trace: ensure-profile-loaded success=%d host=%d\n", profile != nullptr, current != nil);
      if (!current || !profile || AraratProfileBlocked(profile->GetPath()) || current->core_->closed() || current->core_->closing()) return;
      [current pinProfile:profile];
      const auto name = profile->GetPath().BaseName().value();
      if (current->core_->windowForProfile(name) ||
          GetBrowserWindowCreationStatusForProfile(*profile) != BrowserWindowInterface::CreationStatus::kOk) return;
      current->core_->SetPending(name);
      BrowserWindowInterface* browser = CreateBrowserWindow(BrowserWindowCreateParams(profile, true));
      if (IsProfileCheck()) std::fprintf(stderr, "ararat-trace: ensure-browser-created name=%s success=%d\n", name.c_str(), browser != nullptr);
      if (!browser || !current->core_->windowForProfile(name)) {
        current->core_->ClearPending();
        return;
      }
      [current browserCreated:browser];
    }));
  }));
}

- (void)showForDeletionCheck:(NSString*)directory {
  if (core_->popup()) return;
  if (!profile_before_unload_) {
    profile_before_unload_ = [self profileDirectory];
    split_before_unload_ = split_frames_;
    frozen_before_unload_ = split_frozen_;
    remote_before_unload_ = workspace_remote_;
    hidden_before_unload_ = workspace_page_hidden_;
  }
  switching_for_close_ = YES;
  [self setSplitFrames:@{} frozen:NO];
  [self setWorkspaceRemote:NO];
  [self setWorkspacePageHidden:NO];
  [self setProfileDirectory:directory];
  switching_for_close_ = NO;
}

- (void)restoreAfterDeletionCheck {
  if (!profile_before_unload_) return;
  if ([self setProfileDirectory:profile_before_unload_]) {
    [self setSplitFrames:split_before_unload_ ?: @{} frozen:frozen_before_unload_];
    [self setWorkspaceRemote:remote_before_unload_];
    [self setWorkspacePageHidden:hidden_before_unload_];
  }
  profile_before_unload_ = nil;
  split_before_unload_ = nil;
}

- (void)releaseDirectory:(NSString*)directory fallback:(NSString*)fallback {
  [self restoreAfterDeletionCheck];
  if (!core_->popup() && !core_->private_window() && [[self profileDirectory] isEqual:directory])
    [self setProfileDirectory:fallback];
  profile_keep_alives_.erase(base::SysNSStringToUTF8(directory));
  if (core_->private_window() && !core_->closed() && !core_->closing() &&
      core_->private_directory() == directory.UTF8String && !core_->window()) core_->Close();
}

- (NSString*)profileDirectory { return [NSString stringWithUTF8String:core_->profile_name().c_str()]; }
- (BOOL)hasProfileDirectory:(NSString*)directory {
  const std::string name(directory.UTF8String);
  return core_->profile_name() == name || core_->windowForProfile(name) || profile_keep_alives_.contains(name);
}
- (BOOL)hasBrowserForProfile:(NSString*)directory {
  return core_->windowForProfile(directory.UTF8String) != nullptr;
}
- (BOOL)isClosingAll { return closing_all_; }

@end

static ARTab* QuitCommandTab(NSString* command) {
  if (!command) return nil;
  for (ARWindowHost* host in ReportingHosts().allObjects) {
    if (![host canReportWorkspace]) continue;
    for (ARTab* tab in host.tabs) {
      if (![tab.liveId isEqualToString:command]) continue;
      auto* contents = tab.contents;
      const GURL& url = contents->GetVisibleURL();
      if ((url.is_empty() && contents->GetController().IsInitialNavigation()) ||
          url == url::kAboutBlankURL || url == chrome::ChromeUINewTabURLAsGURL() ||
          search::IsInstantNTP(contents)) return tab;
      if (contents->GetLastCommittedURL().is_valid()) {
        [host noteNavigationForTab:tab];
        [host emitCause:@"Engine"];
      }
      return nil;
    }
  }
  return nil;
}

static void DiscardQuitTab(ARTab* tab) {
  ARWindowHost* host = tab.ownerHost;
  if ([host canReportWorkspace] && [host.delegate respondsToSelector:@selector(windowHost:discardQuitTab:)])
    [host.delegate windowHost:host discardQuitTab:tab];
}

static ARWindowHost* WaitHost(BrowserWindowInterface* browser) {
  if (!browser || browser->IsDeleteScheduled()) return nil;
  auto name = browser->GetProfile()->GetPath().BaseName().value();
  for (ARWindowHost* host in ReportingHosts().allObjects) {
    auto* window = host.hostCore->windowForProfile(name);
    if (window && window->browser() == browser && [host canReportWorkspace]) return host;
  }
  return nil;
}

static void ShowWaitDownloads(Profile* profile, ARTab* quit, bool retry) {
  auto* browsers = ProfileBrowserCollection::GetForProfile(profile);
  auto* last = browsers->GetLastActiveBrowser();
  auto* first = quit ? browsers->FindBrowserWithTab(quit.contents) : last;
  bool found = false;
  ARWindowHost* target = nil;
  auto visit = [&](BrowserWindowInterface* browser) {
    if (browser->GetProfile() != profile || browser->IsDeleteScheduled()) return true;
    auto params = GetSingletonTabNavigateParams(browser, GURL(chrome::kChromeUIDownloadsURL));
    int index = GetIndexOfExistingTabMatchingURL(browser, params);
    if (index < 0) return true;
    ARWindowHost* host = WaitHost(browser);
    if (!host) return true;
    found = true;
    auto* contents = browser->GetTabStripModel()->GetWebContentsAt(index);
    for (ARTab* tab in host.tabs) {
      if (tab.contents != contents || ![host.delegate respondsToSelector:@selector(windowHost:revealTab:)] ||
          ![host.delegate windowHost:host revealTab:tab]) continue;
      chrome::ShowDownloads(browser);
      target = host;
      return false;
    }
    return true;
  };
  if (!first || visit(first)) {
    browsers->ForEach([&](BrowserWindowInterface* browser) {
      return browser == first || visit(browser);
    }, BrowserCollection::Order::kActivation);
  }
  if (target) {
    DiscardQuitTab(quit);
    if ([target canReportWorkspace]) {
      if (target.window.miniaturized) [target.window deminiaturize:nil];
      [target.window makeKeyAndOrderFront:nil];
    }
  } else if (found && !retry) {
    auto weak = profile->GetWeakPtr();
    NSString* command = quit.liveId;
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
      if (!weak || browser_shutdown::IsTryingToQuit()) return;
      ShowWaitDownloads(weak.get(), QuitCommandTab(command), true);
    }));
  } else if (found) {
    NSLog(@"ararat: could not select the existing Downloads tab after quit cancellation");
    DiscardQuitTab(quit);
  } else if (quit.contents && [quit.ownerHost canReportWorkspace]) {
    content::NavigationController::LoadURLParams params{GURL(chrome::kChromeUIDownloadsURL)};
    params.transition_type = ui::PAGE_TRANSITION_AUTO_BOOKMARK;
    quit.contents->GetController().LoadURLWithParams(params);
  } else if (WaitHost(last)) {
    chrome::ShowDownloads(last);
  }
}

static void AraratWaitForDownloads(std::vector<base::WeakPtr<Profile>> profiles) {
  NSString* command = g_attempted_quit_command;
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(FROM_HERE, base::BindOnce(^{
    if (browser_shutdown::IsTryingToQuit()) return;
    ARTab* quit = QuitCommandTab(command);
    for (const auto& profile : profiles) {
      if (!profile) continue;
      bool source = quit.contents && quit.contents->GetBrowserContext() == profile.get();
      ShowWaitDownloads(profile.get(), source ? quit : nil, false);
      if (source) quit = nil;
    }
    DiscardQuitTab(quit);
  }));
}

static ARWindowHost* AraratActiveHostFor(content::WebContents* source) {
  if (!source) return nil;
  for (auto* core : AraratHosts()) {
    auto* window = core->window();
    if (window && window->browser()->GetTabStripModel()->GetActiveWebContents() == source)
      return (__bridge ARWindowHost*)core->owner();
  }
  return nil;
}

static void AraratInstallPeekRouting() {
  content::g_ararat_is_little_window = [](content::WebContents* source) -> bool {
    ARWindowHost* host = AraratActiveHostFor(source);
    return host && !host.isPrivateWindow && !host.isClosing && !host.isClosingAll &&
        source->GetPrimaryMainFrame()->GetLastCommittedOrigin().scheme() != "chrome-extension" &&
        [host.delegate respondsToSelector:@selector(isLittleWindowForWindowHost:)] &&
        [host.delegate isLittleWindowForWindowHost:host];
  };
  g_ararat_take_little_window_focus = [](content::WebContents* source, bool reverse) -> bool {
    ARWindowHost* host = AraratActiveHostFor(source);
    if (![host.delegate respondsToSelector:@selector(windowHost:takeLittleWindowFocus:)] ||
        host.isClosing || host.isClosingAll || !host.window.isKeyWindow) return false;
    NSResponder* responder = host.window.firstResponder;
    NSView* page = source->GetNativeView().GetNativeNSView();
    return [responder isKindOfClass:NSView.class] && [(NSView*)responder isDescendantOf:page] &&
        [host.delegate windowHost:host takeLittleWindowFocus:reverse];
  };
  g_ararat_open_command_link = [](content::WebContents* source, const content::OpenURLParams& request) {
    if (!content::g_ararat_is_little_window(source)) return false;
    ARWindowHost* host = AraratActiveHostFor(source);
    auto* frame = content::RenderFrameHost::FromID(request.source_render_process_id, request.source_render_frame_id);
    if (!frame || !frame->IsActive() || content::WebContents::FromRenderFrameHost(frame) != source ||
        frame->GetLastCommittedOrigin().scheme() == "chrome-extension" ||
        ![host.delegate respondsToSelector:@selector(windowHost:openLittleLink:navigate:)]) return false;
    auto document = frame->GetWeakDocumentPtr();
    auto weak_source = source->GetWeakPtr();
    content::OpenURLParams original(request);
    [host.delegate windowHost:host openLittleLink:base::SysUTF8ToNSString(request.url.spec())
                     navigate:^NSString*(id<ARWindowHostAPI> destination, NSString* item) {
      auto* current = document.AsRenderFrameHostIfValid();
      if (!current || !current->IsActive() || !weak_source ||
          AraratActiveHostFor(weak_source.get()) != host) return nil;
      return [(ARWindowHost*)destination openLittleLink:original source:weak_source.get() item:item];
    }];
    return true;
  };
  content::g_ararat_open_link_peek = [](content::WebContents* source,
                                       const content::OpenURLParams& params) -> bool {
    const auto activation = params.disposition == ui::mojom::WindowOpenDisposition::kNewWindow
        ? ARPeekActivationShiftClick
        : params.started_from_context_menu ? ARPeekActivationContextMenu : ARPeekActivationPrimaryClick;
    return [AraratActiveHostFor(source) openPeekFrom:source params:params
                                        activation:activation created:nullptr];
  };
  g_ararat_adopt_link_peek = [](content::WebContents* source, const GURL& url,
                                std::unique_ptr<content::WebContents>& created) -> bool {
    auto params = content::OpenURLParams::CreateBrowserInitiated(
        url, ui::mojom::WindowOpenDisposition::kNewForegroundTab, ui::PAGE_TRANSITION_LINK);
    return [AraratActiveHostFor(source) openPeekFrom:source params:params
                                        activation:ARPeekActivationPrimaryClick created:&created];
  };
  g_ararat_can_open_link_peek = [](content::WebContents* source, const GURL& url) -> bool {
    return [AraratActiveHostFor(source) canOpenContextPeekFrom:source url:url];
  };
}

void AraratShowProfileForUnload(BrowserWindowInterface* browser) {
  const auto name = browser->GetProfile()->GetPath().BaseName().value();
  for (auto* core : AraratHosts()) {
    auto* window = core->windowForProfile(name);
    if (window && window->browser() == browser) {
      ARWindowHost* host = (__bridge ARWindowHost*)core->owner();
      [host showForDeletionCheck:base::SysUTF8ToNSString(name)];
      [host.window makeKeyAndOrderFront:nil];
      break;
    }
  }
}

void AraratRestoreProfilePresentation() {
  for (ARWindowHost* host in ReportingHosts().allObjects) [host restoreAfterDeletionCheck];
}

void AraratReleaseProfileHosts(NSString* directory, NSString* fallback) {
  for (ARWindowHost* host in ReportingHosts().allObjects) [host releaseDirectory:directory fallback:fallback];
}

void AraratRefreshMediaSessions() {
  for (ARWindowHost* host in ReportingHosts().allObjects) [host queueMediaSessionsChanged];
}

void AraratRevealPictureInPictureTab(content::WebContents* opener) {
  for (ARWindowHost* host in ReportingHosts().allObjects) {
    for (ARTab* tab in host.tabs) {
      if (tab.contents != opener) continue;
      if ([host.delegate respondsToSelector:@selector(windowHost:revealTab:)] &&
          [host.delegate windowHost:host revealTab:tab])
        [tab focus];
      return;
    }
  }
}
