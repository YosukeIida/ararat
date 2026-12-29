#ifndef ARARAT_ARARAT_HOOKS_H_
#define ARARAT_ARARAT_HOOKS_H_

// Every hook is a g_ararat_* function pointer: defined in the Chrome file
// that owns the behaviour, declared here for our layer to set. Unset means
// stock, so the Chrome file reads the pointer before every call. Hook sites
// live only in .cc/.mm files.

#ifdef __cplusplus

#include <memory>
#include <string>
#include <vector>
#include "base/functional/callback.h"
#include "base/memory/weak_ptr.h"
#include "components/permissions/permission_prompt.h"

namespace content { class WebContents; }
namespace content { class NavigationThrottleRegistry; }
namespace content { class RenderFrameHost; }
namespace mojo { template <typename ContextType> class BinderMapWithContext; }
class GURL;
namespace content { extern const GURL* g_ararat_requested_tab_url; }
namespace content { extern bool (*g_ararat_use_blank_tab)(const GURL&); }
extern base::OnceClosure (*g_ararat_quit_url)(base::OnceClosure);
namespace content { struct OpenURLParams; }
extern bool (*g_ararat_take_little_window_focus)(content::WebContents*, bool);
extern bool (*g_ararat_open_command_link)(content::WebContents*, const content::OpenURLParams&);
extern bool (*g_ararat_adopt_link_peek)(content::WebContents*, const GURL&,
                                      std::unique_ptr<content::WebContents>&);
extern base::OnceClosure (*g_ararat_page_translation)(content::WebContents*, std::u16string&);
extern bool (*g_ararat_can_open_link_peek)(content::WebContents*, const GURL&);
extern void (*g_ararat_add_passwords_navigation_throttle)(
    content::NavigationThrottleRegistry&);
extern void (*g_ararat_attach_web_contents_observers)(content::WebContents*);
extern void (*g_ararat_populate_frame_binders)(
    mojo::BinderMapWithContext<content::RenderFrameHost*>*);
extern bool (*g_ararat_password_prompt)(content::WebContents*, bool show,
                                       bool user_action);
extern void (*g_ararat_password_offer)(content::WebContents*, bool submitted);
extern void (*g_ararat_add_check_navigation_throttle)(
    content::NavigationThrottleRegistry&);
namespace history { class HistoryService; }
namespace base { class CommandLine; class FilePath; }
class Profile;
extern bool (*g_ararat_command_line_urls)(const base::CommandLine&, const base::FilePath&, Profile*);
extern void (*g_ararat_history_deleting)(history::HistoryService*);
extern void (*g_ararat_devtools_changed)(content::WebContents*,
                                         content::WebContents*);
extern std::unique_ptr<permissions::PermissionPrompt> (*g_ararat_create_permission_prompt)(
    content::WebContents*, permissions::PermissionPrompt::Delegate*);

#ifdef __OBJC__
@class NSMenu;
@class NSURL;
@class NSArray<ObjectType>;
@class NSWindow;
class BrowserWindowInterface;
extern bool (*g_ararat_quit_confirmation)(bool powering_off, bool shortcut,
                                           bool is_repeat, void (^continue_quit)(void));
extern bool (*g_ararat_reopen)(bool has_visible_windows);
extern void (*g_ararat_wait_for_downloads)(std::vector<base::WeakPtr<Profile>>);
extern NSMenu* (*g_ararat_dock_menu)();
extern void (*g_ararat_open_urls)(NSArray* urls, Profile* profile);
extern BrowserWindowInterface* (*g_ararat_shown_browser)(NSWindow*, bool*);
#endif

class BrowserWindowInterface;
class BrowserWindow;
extern BrowserWindow* (*g_ararat_create_browser_window)(
    BrowserWindowInterface*);
extern bool (*g_ararat_show_storage_pressure)(BrowserWindowInterface*);
extern bool (*g_ararat_is_window)(BrowserWindowInterface*);
extern bool (*g_ararat_is_shown_browser)(BrowserWindowInterface*);
extern BrowserWindowInterface* g_ararat_empty_menu_browser;

// chrome/browser/chrome_content_browser_client.cc hands the browser main parts
// it created to this hook, and our layer adds its own extra parts through it.
// Unset means stock.
class ChromeBrowserMainParts;
extern "C" void (*g_ararat_add_browser_main_extra_parts)(
    ChromeBrowserMainParts* parts);

enum class AraratSafeStorageStartup { kSkip, kRequire, kSimulateDenial };
extern AraratSafeStorageStartup (*g_ararat_safe_storage_startup)();
extern bool (*g_ararat_restore_session_data)();

#endif

#endif  // ARARAT_ARARAT_HOOKS_H_
