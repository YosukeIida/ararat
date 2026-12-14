// U27x: Settings › Extensions' engine side. The pane lists one regular profile's extensions from
// Chromium's ExtensionRegistry (what chrome://extensions shows there), enables and disables them
// through the ExtensionRegistrar, writes the profile's user site access through
// ScriptingPermissionsModifier, pins an action in the profile's ToolbarActionsModel, shows
// Chromium's re-enable prompt for an extension disabled by a permissions increase, removes one
// through Chromium's registrar after the Settings confirmation, and follows registry changes in
// any profile.
//
// The functions are exported C entry points (AraratHostAPI.h) rather than ARWindowHostAPI methods
// because the pane acts on a profile, not on one window's Browser (X1, X2, X5).

#import <AppKit/AppKit.h>
#include "ararat/core/ararat_profile_access.h"

#include <algorithm>
#include <cstdio>
#include <map>
#include <memory>
#include <set>
#include <string>
#include <utility>
#include <vector>

#include "ararat/core/ararat_update_hooks.h"
#include "ararat/core/public/AraratHostAPI.h"

#include "base/auto_reset.h"
#include "base/command_line.h"
#include "base/containers/flat_set.h"
#include "base/files/file_path.h"
#include "base/functional/bind.h"
#include "base/functional/callback_helpers.h"
#include "base/json/json_reader.h"
#include "base/json/json_writer.h"
#include "base/memory/raw_ptr.h"
#include "base/memory/ref_counted.h"
#include "base/no_destructor.h"
#include "base/scoped_multi_source_observation.h"
#include "base/scoped_observation.h"
#include "base/strings/string_util.h"
#include "base/strings/sys_string_conversions.h"
#include "base/task/bind_post_task.h"
#include "base/task/single_thread_task_runner.h"
#include "base/values.h"
#include "base/version.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/extensions/extension_install_prompt.h"
#include "chrome/browser/extensions/extension_install_prompt_show_params.h"
#include "chrome/browser/extensions/extension_management.h"
#include "chrome/browser/extensions/shared_module_service_factory.h"
#include "chrome/browser/extensions/webstore_install_with_prompt.h"
#include "chrome/browser/profiles/keep_alive/profile_keep_alive_types.h"
#include "chrome/browser/profiles/keep_alive/scoped_profile_keep_alive.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/profile_attributes_storage.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/browser/profiles/profile_manager_observer.h"
#include "chrome/browser/search_engines/template_url_prepopulate_data_resolver_factory.h"
#include "chrome/browser/search_engines/template_url_service_factory.h"
#include "chrome/browser/ui/toolbar/toolbar_actions_model.h"
#include "chrome/browser/ui/views/extensions/extension_install_dialog_view.h"
#include "chrome/common/pref_names.h"
#include "chrome/common/chrome_constants.h"
#include "components/constrained_window/constrained_window_views.h"
#include "components/crx_file/id_util.h"
#include "components/prefs/pref_service.h"
#include "components/remote_cocoa/app_shim/native_widget_ns_window_bridge.h"
#include "components/search_engines/template_url.h"
#include "components/search_engines/template_url_prepopulate_data_resolver.h"
#include "components/search_engines/template_url_service.h"
#include "components/update_client/crx_update_item.h"
#include "components/update_client/update_client_errors.h"
#include "extensions/browser/disable_reason.h"
#include "extensions/browser/extension_action_manager.h"
#include "extensions/browser/extension_prefs.h"
#include "extensions/browser/extension_registrar.h"
#include "extensions/browser/extension_registry.h"
#include "extensions/browser/extension_registry_observer.h"
#include "extensions/browser/extension_system.h"
#include "extensions/browser/management_policy.h"
#include "extensions/browser/permissions/scripting_permissions_modifier.h"
#include "extensions/browser/permissions_manager.h"
#include "extensions/browser/shared_module_service.h"
#include "extensions/browser/ui_util.h"
#include "extensions/browser/uninstall_reason.h"
#include "extensions/browser/unpacked_installer.h"
#include "extensions/browser/updater/update_service.h"
#include "extensions/common/extension.h"
#include "extensions/common/extension_urls.h"
#include "extensions/common/icons/extension_icon_set.h"
#include "extensions/common/manifest.h"
#include "extensions/common/manifest_handlers/icons_handler.h"
#include "extensions/common/manifest_handlers/manifest_url_handlers.h"
#include "extensions/common/permissions/permission_set.h"
#include "services/network/public/cpp/resource_request.h"
#include "ui/gfx/native_ui_types.h"
#include "ui/native_window_tracker/native_window_tracker.h"
#include "ui/views/view.h"
#include "ui/views/widget/widget.h"
#include "ui/views/window/dialog_delegate.h"

namespace {

bool IsCheckRun() {
  auto* command = base::CommandLine::ForCurrentProcess();
  return command->HasSwitch("ararat-check") || command->HasSwitch("ararat-screen");
}

void ObserveWebStoreUpdatePost(const network::ResourceRequest& request,
                               const std::string& post_data) {
  const GURL& url = request.url;
  const bool fixture = url.SchemeIs("http") && url.host() == "127.0.0.1" &&
                       url.path() == "/extension.crx";
  const bool live = url.SchemeIs("https") &&
                    url.host() == "update.googleapis.com" &&
                    url.path() == "/service/update2/json";
  if (!fixture && !live) return;

  const auto body = base::JSONReader::ReadDict(post_data, base::JSON_PARSE_RFC);
  const auto* envelope = body ? body->FindDict("request") : nullptr;
  const auto* apps = envelope ? envelope->FindList("apps") : nullptr;
  if (!apps) return;
  for (const auto& value : *apps) {
    const auto* app = value.GetIfDict();
    if (!app || !app->FindDict("updatecheck")) continue;
    const auto* id = app->FindString("appid");
    if (!id || *id != "aapbdbdomjkkjkaonfhkkikfgjllcleb") continue;
    base::ListValue request_fields;
    for (const auto [key, field] : *envelope) request_fields.Append(key);
    base::ListValue app_fields;
    for (const auto [key, field] : *app) app_fields.Append(key);
    base::DictValue summary;
    summary.Set("endpoint", fixture ? "loopback" : "https://update.googleapis.com/service/update2/json");
    summary.Set("credentials_omitted",
                request.credentials_mode == network::mojom::CredentialsMode::kOmit);
    summary.Set("request_fields", std::move(request_fields));
    summary.Set("app_fields", std::move(app_fields));
    if (auto json = base::WriteJson(summary))
      std::fprintf(stderr, "ararat-webstore-update %s\n", json->c_str());
    return;
  }
}

bool IsRegularProfile(Profile* profile) {
  return profile && profile->IsRegularProfile() && !AraratProfileBlocked(profile->GetPath());
}

std::vector<Profile*> RegularProfiles() {
  std::vector<Profile*> profiles;
  auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
  if (!manager) return profiles;
  for (Profile* profile : manager->GetLoadedProfiles()) {
    if (IsRegularProfile(profile)) profiles.push_back(profile);
  }
  return profiles;
}

// The profile directory as a child of the user-data dir, or an empty path when the value is not a
// plain directory name.
base::FilePath PathForDirectory(NSString* directory, ProfileManager* manager) {
  if (!manager || ![directory isKindOfClass:NSString.class] || directory.length == 0)
    return base::FilePath();
  base::FilePath name(base::SysNSStringToUTF8(directory));
  if (name.empty() || name.IsAbsolute() || name.ReferencesParent() || name.BaseName() != name ||
      AraratProfileBlocked(name))
    return base::FilePath();
  return manager->user_data_dir().Append(name);
}

// Writes act on a loaded profile only: an unloaded one answers "unknown", and the list's loading
// reply keeps the pane from offering a write before the profile is there.
Profile* LoadedProfileForDirectory(NSString* directory) {
  auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
  base::FilePath path = PathForDirectory(directory, manager);
  if (path.empty()) return nullptr;
  Profile* profile = manager->GetProfileByPath(path);
  return IsRegularProfile(profile) ? profile : nullptr;
}

NSDictionary<NSString*, id>* SearchEngineRow(const TemplateURLData& engine,
                                             BOOL selected) {
  return @{
    @"id": base::SysUTF8ToNSString(engine.sync_guid),
    @"name": base::SysUTF16ToNSString(engine.short_name()),
    @"selected": @(selected),
  };
}

NSArray<NSDictionary<NSString*, id>*>* SearchEngines(TemplateURLService* service) {
  NSMutableArray<NSDictionary<NSString*, id>*>* result = [NSMutableArray array];
  if (const auto* current = service->GetDefaultSearchProvider())
    [result addObject:SearchEngineRow(current->data(), YES)];
  for (const TemplateURL* engine : service->GetTemplateURLs()) {
    if (service->CanMakeDefault(engine))
      [result addObject:SearchEngineRow(engine->data(), NO)];
  }
  return result;
}

NSArray<NSDictionary<NSString*, id>*>* NewProfileSearchEngines() {
  // Use Chromium's regional built-ins because a new profile has no search settings yet.
  const auto profiles = RegularProfiles();
  NSMutableArray<NSDictionary<NSString*, id>*>* result = [NSMutableArray array];
  if (!profiles.empty()) {
    auto* resolver = TemplateURLPrepopulateData::ResolverFactory::GetForProfile(profiles.front());
    for (const auto& engine : resolver->GetPrepopulatedEngines()) {
      // Only built-ins have sync GUIDs shared across profiles.
      if (engine->prepopulate_id > 0 && engine->prepopulate_id <= 1000)
        [result addObject:SearchEngineRow(*engine, NO)];
    }
  }
  return result;
}

base::FilePath RegularProfilePath(NSString* directory, ProfileManager* manager) {
  const auto path = PathForDirectory(directory, manager);
  const auto basename = path.BaseName();
  if (basename.value() == FILE_PATH_LITERAL(".") ||
      basename.value() == chrome::kGuestProfileDir ||
      basename.value() == chrome::kSystemProfileDir)
    return {};
  return path;
}

void WithLoadedSearchService(Profile* profile,
                             void (^completion)(TemplateURLService*)) {
  auto* service =
      IsRegularProfile(profile) ? TemplateURLServiceFactory::GetForProfile(profile) : nullptr;
  if (!service || service->loaded()) {
    completion(service);
    return;
  }
  auto subscription = std::make_shared<base::CallbackListSubscription>();
  auto cancel = base::ScopedClosureRunner(base::BindPostTaskToCurrentDefault(
      base::BindOnce(^{ completion(nullptr); })));
  auto weak_service = service->AsWeakPtr();
  const auto path = profile->GetPath();
  *subscription = service->RegisterOnLoadedCallback(base::BindOnce(
      [](std::shared_ptr<base::CallbackListSubscription>, base::ScopedClosureRunner cancel,
         base::OnceClosure reply) {
        (void)cancel.Release();
        std::move(reply).Run();
      },
      subscription, std::move(cancel), base::BindPostTaskToCurrentDefault(base::BindOnce(^{
        completion(AraratProfileBlocked(path) ? nullptr : static_cast<TemplateURLService*>(weak_service.get()));
      }))));
  service->Load();
}

base::flat_set<std::string>& LoadingProfiles() {
  static base::NoDestructor<base::flat_set<std::string>> loading;
  return *loading;
}

// The icon Chromium's settings page shows. Small and read once per row on the UI thread, so the
// synchronous path is the one the pane pays for (an async load would make a row appear without
// its icon and then replace it).
NSImage* IconFor(const extensions::Extension& extension) {
  extensions::ExtensionResource resource = extensions::IconsInfo::GetIconResource(
      &extension, 32, ExtensionIconSet::Match::kBigger);
  if (resource.empty()) return nil;
  base::FilePath path = resource.GetFilePath();
  if (path.empty()) return nil;
  return [[NSImage alloc] initWithContentsOfFile:base::SysUTF8ToNSString(path.value())];
}

NSString* ExtensionDisplayName(const extensions::Extension& extension) {
  return base::SysUTF16ToNSString(
      extensions::ui_util::GetFixupExtensionNameForUIDisplay(extension.name()));
}

bool IsWebStoreExtension(const extensions::Extension& extension) {
  return extension.from_webstore() &&
         !extensions::Manifest::IsUnpackedLocation(extension.location()) &&
         extensions::ManifestURL::GetUpdateURL(&extension) ==
             extension_urls::GetDefaultWebstoreUpdateUrl();
}

NSData* CachedExtensionIcon(const extensions::Extension& extension) {
  __attribute__((objc_precise_lifetime)) NSImage* icon = IconFor(extension);
  CGImageRef image = [icon CGImageForProposedRect:nullptr context:nil hints:nil];
  return image ? [[[NSBitmapImageRep alloc] initWithCGImage:image]
      representationUsingType:NSBitmapImageFileTypePNG properties:@{}] : nil;
}

// X2's summary, in the developer_private vocabulary: "all", "specific", "click", or "none" for an
// extension that requests no host permission at all (it has no site access to change). Disabled
// extensions read "Off" in the app, not here.
NSString* SiteAccessFor(Profile* profile, const extensions::Extension& extension) {
  auto* permissions = extensions::PermissionsManager::Get(profile);
  auto* prefs = extensions::ExtensionPrefs::Get(profile);
  if (!permissions || !prefs) return @"all";
  if (!permissions->CanAffectExtension(extension)) return @"none";
  if (!permissions->HasWithheldHostPermissions(extension)) return @"all";
  std::unique_ptr<const extensions::PermissionSet> granted =
      prefs->GetRuntimeGrantedPermissions(extension.id());
  if (!granted || granted->effective_hosts().is_empty()) return @"click";
  constexpr bool kIncludeApiPermissions = false;
  if (granted->ShouldWarnAllHosts(kIncludeApiPermissions)) return @"all";
  return @"specific";
}

// The pane removes what Chrome's own toolbar menu removes: a component or a policy-held
// extension is not the user's to remove.
bool CanRemove(Profile* profile, const extensions::Extension* extension) {
  if (!profile || !extension || extensions::Manifest::IsComponentLocation(extension->location()))
    return false;
  auto* system = extensions::ExtensionSystem::Get(profile);
  auto* policy = system ? system->management_policy() : nullptr;
  return policy && policy->UserMayModifySettings(extension, nullptr) &&
         !policy->MustRemainInstalled(extension, nullptr);
}

// Chrome's own page's rule for whether the enable toggle is offered (item_util.ts:61-87): the user
// may modify the extension, it is not blocklisted, it has no dependents, and none of the reasons
// that pin the state is present. A policy-installed or blocked extension therefore shows no
// switch, as in Chrome.
bool CanDisable(Profile* profile, const extensions::Extension& extension) {
  auto* registry = extensions::ExtensionRegistry::Get(profile);
  auto* system = extensions::ExtensionSystem::Get(profile);
  auto* policy = system ? system->management_policy() : nullptr;
  auto* prefs = extensions::ExtensionPrefs::Get(profile);
  if (!registry || !policy || !prefs) return false;
  if (registry->blocklisted_extensions().Contains(extension.id())) return false;
  if (!policy->UserMayModifySettings(&extension, nullptr)) return false;
  // A shared module another extension imports cannot be switched (Chrome's dependentExtensions).
  if (extension.is_shared_module()) {
    auto* modules = extensions::SharedModuleServiceFactory::GetForBrowserContext(profile);
    if (auto dependents = modules ? modules->GetDependentExtensions(&extension) : nullptr) {
      if (!dependents->empty()) return false;
    }
  }
  for (const auto reason :
       {extensions::disable_reason::DISABLE_CORRUPTED,
        extensions::disable_reason::DISABLE_NOT_VERIFIED,
        extensions::disable_reason::DISABLE_UPDATE_REQUIRED_BY_POLICY,
        extensions::disable_reason::DISABLE_PUBLISHED_IN_STORE_REQUIRED_BY_POLICY,
        extensions::disable_reason::DISABLE_BLOCKED_BY_POLICY,
        extensions::disable_reason::DISABLE_UNSUPPORTED_DEVELOPER_EXTENSION,
        extensions::disable_reason::DISABLE_UNSUPPORTED_MANIFEST_VERSION}) {
    if (prefs->HasDisableReason(extension.id(), reason)) return false;
  }
  return true;
}

// The pane's own change signal: one observer for every regular profile's registry, and one for its
// ToolbarActionsModel. The toolbar observer re-lists when an action is added or removed or the pins
// change, so a pin made from the URL field reaches the pane. Site access writes notify directly
// because they fire no registry event. A profile loaded on demand reaches the pane through
// OnProfileAdded.
class ExtensionWatcher;
using WebStoreExtensionsHandler = void (^)(NSString*, NSArray<NSDictionary<NSString*, id>*>*);

class ToolbarWatcher : public ToolbarActionsModel::Observer {
 public:
  ToolbarWatcher(ToolbarActionsModel* model, ExtensionWatcher* owner);
  ~ToolbarWatcher() override;

  // ToolbarActionsModel::Observer:
  void OnToolbarActionAdded(const ToolbarActionsModel::ActionId& action_id) override;
  void OnToolbarActionRemoved(const ToolbarActionsModel::ActionId& action_id) override;
  void OnToolbarActionUpdated(const ToolbarActionsModel::ActionId& action_id) override;
  void OnToolbarModelInitialized() override;
  void OnToolbarPinnedActionsChanged() override;
  void OnToolbarActionsModelShutdown() override;

 private:
  raw_ptr<ToolbarActionsModel> model_;
  raw_ptr<ExtensionWatcher> owner_;
};

class ExtensionWatcher : public extensions::ExtensionRegistryObserver,
                         public ProfileManagerObserver {
 public:
  static ExtensionWatcher& Get() {
    static base::NoDestructor<ExtensionWatcher> watcher;
    return *watcher;
  }

  void Start() {
    if (profiles_.IsObserving()) return;
    auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
    if (!manager) return;
    profiles_.Observe(manager);
    for (Profile* profile : RegularProfiles()) Watch(profile);
  }

  void SetHandler(void (^handler)(void)) { handler_ = [handler copy]; }

  void SetWebStoreHandler(WebStoreExtensionsHandler handler) {
    web_store_handler_ = [handler copy];
    for (Profile* profile : RegularProfiles()) SyncInstalledExtensions(profile);
  }

  void NotifyChanged() {
    if (!handler_) return;
    void (^handler)(void) = handler_;
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(^{ handler(); }));
  }

  // A ToolbarWatcher that saw its model shut down hands itself over here: the model is gone, so the
  // watcher must not remove itself from it, and erasing the entry deletes the watcher.
  void ForgetToolbar(ToolbarWatcher* watcher) {
    for (auto it = toolbars_.begin(); it != toolbars_.end(); ++it) {
      if (it->second.get() == watcher) {
        toolbars_.erase(it);
        return;
      }
    }
  }

  // ExtensionRegistryObserver:
  void OnExtensionLoaded(content::BrowserContext*, const extensions::Extension*) override { NotifyChanged(); }
  void OnExtensionUnloaded(content::BrowserContext*, const extensions::Extension*,
                           extensions::UnloadedExtensionReason) override { NotifyChanged(); }
  void OnExtensionInstalled(content::BrowserContext* context, const extensions::Extension*, bool) override {
    SyncInstalledExtensions(Profile::FromBrowserContext(context));
    NotifyChanged();
  }
  void OnExtensionUninstalled(content::BrowserContext* context, const extensions::Extension*,
                              extensions::UninstallReason) override {
    SyncInstalledExtensions(Profile::FromBrowserContext(context));
    NotifyChanged();
  }
  void OnShutdown(extensions::ExtensionRegistry* registry) override {
    registries_.RemoveObservation(registry);
  }

  // ProfileManagerObserver:
  void OnProfileAdded(Profile* profile) override {
    if (IsRegularProfile(profile)) {
      Watch(profile);
      SyncInstalledExtensions(profile);
      NotifyChanged();
    }
  }
  void OnProfileManagerDestroying() override {
    profiles_.Reset();
    registries_.RemoveAllObservations();
  }

 private:
  void SyncInstalledExtensions(Profile* profile) {
    if (!web_store_handler_ || !IsRegularProfile(profile)) return;
    auto* registry = extensions::ExtensionRegistry::Get(profile);
    if (!registry) return;
    NSMutableArray<NSDictionary<NSString*, id>*>* rows = [NSMutableArray array];
    for (const auto& extension : registry->GenerateInstalledExtensionsSet()) {
      if (!extensions::ui_util::ShouldDisplayInExtensionSettings(*extension)) continue;
      const bool from_web_store = IsWebStoreExtension(*extension);
      [rows addObject:@{
        @"id": base::SysUTF8ToNSString(extension->id()),
        @"name": ExtensionDisplayName(*extension),
        @"icon": (from_web_store ? CachedExtensionIcon(*extension) : nil) ?: NSNull.null,
        @"fromWebStore": @(from_web_store),
      }];
    }
    web_store_handler_(base::SysUTF8ToNSString(profile->GetPath().BaseName().value()), rows);
  }

  void Watch(Profile* profile) {
    if (auto* registry = extensions::ExtensionRegistry::Get(profile)) {
      if (!registries_.IsObservingSource(registry)) registries_.AddObservation(registry);
    }
    if (toolbars_.contains(profile)) return;
    if (auto* model = ToolbarActionsModel::Get(profile)) {
      toolbars_.emplace(profile, std::make_unique<ToolbarWatcher>(model, this));
    }
  }

  base::ScopedObservation<ProfileManager, ProfileManagerObserver> profiles_{this};
  base::ScopedMultiSourceObservation<extensions::ExtensionRegistry,
                                     extensions::ExtensionRegistryObserver>
      registries_{this};
  std::map<Profile*, std::unique_ptr<ToolbarWatcher>> toolbars_;
  void (^handler_)(void) = nil;
  WebStoreExtensionsHandler web_store_handler_ = nil;
};

ToolbarWatcher::ToolbarWatcher(ToolbarActionsModel* model, ExtensionWatcher* owner)
    : model_(model), owner_(owner) {
  model_->AddObserver(this);
}

ToolbarWatcher::~ToolbarWatcher() {
  if (model_) model_->RemoveObserver(this);
}

void ToolbarWatcher::OnToolbarActionAdded(const ToolbarActionsModel::ActionId&) {
  owner_->NotifyChanged();
}

void ToolbarWatcher::OnToolbarActionRemoved(const ToolbarActionsModel::ActionId&) {
  owner_->NotifyChanged();
}

// The action's badge or state changed; the pin state did not, and a re-list on every badge would
// churn the pane for nothing.
void ToolbarWatcher::OnToolbarActionUpdated(const ToolbarActionsModel::ActionId&) {}

void ToolbarWatcher::OnToolbarModelInitialized() {
  owner_->NotifyChanged();
}

void ToolbarWatcher::OnToolbarPinnedActionsChanged() {
  owner_->NotifyChanged();
}

void ToolbarWatcher::OnToolbarActionsModelShutdown() {
  auto* model = model_.get();
  model_ = nullptr;
  if (model) model->RemoveObserver(this);
  // Erasing the entry deletes this watcher; nothing below may touch a member.
  owner_->ForgetToolbar(this);
}

// Lists an existing but not yet loaded profile on demand: LoadProfileByPath never creates one, and
// a profile that Chromium has never created has no extensions, so its empty list is true. A path
// with no profile-attributes entry is therefore answered empty without a load: LoadProfileByPath
// would run its callback synchronously with nullptr, and notifying from that callback would make
// the pane re-list and load forever. While a real load runs the list answers "loading" and the pane
// keeps its rows; only a load that produced a profile notifies the pane.
Profile* ListProfileForDirectory(NSString* directory, bool* loading) {
  auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
  base::FilePath path = PathForDirectory(directory, manager);
  if (path.empty()) return nullptr;
  Profile* profile = manager->GetProfileByPath(path);
  if (profile) return IsRegularProfile(profile) ? profile : nullptr;
  if (!manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(path)) return nullptr;
  const std::string key = path.value();
  auto& pending = LoadingProfiles();
  if (pending.contains(key)) {
    if (loading) *loading = true;
    return nullptr;
  }
  pending.insert(key);
  manager->LoadProfileByPath(path, /*incognito=*/false, base::BindOnce(^(Profile* loaded) {
    LoadingProfiles().erase(key);
    if (IsRegularProfile(loaded)) ExtensionWatcher::Get().NotifyChanged();
  }));
  if (loading) *loading = true;
  return nullptr;
}

// The two registry sets the pane lists, plus terminated (a crashed extension stays listed in
// chrome://extensions and reads enabled). Sorted by name, then id for a stable tie-break.
std::vector<scoped_refptr<const extensions::Extension>> ListedExtensions(Profile* profile) {
  auto* registry = extensions::ExtensionRegistry::Get(profile);
  std::vector<scoped_refptr<const extensions::Extension>> extensions;
  if (!registry) return extensions;
  for (const auto* set : {&registry->enabled_extensions(), &registry->terminated_extensions(),
                          &registry->disabled_extensions()}) {
    for (const auto& extension : *set) {
      // X2 (design): what Chromium's own extensions page shows, external-pref installs included;
      // component extensions stay out through this helper.
      if (extensions::ui_util::ShouldDisplayInExtensionSettings(*extension))
        extensions.push_back(extension);
    }
  }
  std::sort(extensions.begin(), extensions.end(),
            [](const scoped_refptr<const extensions::Extension>& a,
               const scoped_refptr<const extensions::Extension>& b) {
              const int name = base::CompareCaseInsensitiveASCII(a->name(), b->name());
              return name != 0 ? name < 0 : a->id() < b->id();
            });
  return extensions;
}

class SettingsWebStoreInstall : public extensions::WebstoreInstallWithPrompt {
 public:
  SettingsWebStoreInstall(const std::string& id, Profile* profile, NSWindow* window,
                          std::unique_ptr<ScopedProfileKeepAlive> keep_alive, Callback callback)
      : WebstoreInstallWithPrompt(id, profile, gfx::NativeWindow(window), std::move(callback)),
        keep_alive_(std::move(keep_alive)) {
    set_show_post_install_ui(false);
  }

 private:
  ~SettingsWebStoreInstall() override {
    if (close_observer_) [NSNotificationCenter.defaultCenter removeObserver:close_observer_];
  }

  ExtensionInstallPrompt::ShowDialogCallback GetShowDialogCallback() override {
    return base::BindRepeating(&SettingsWebStoreInstall::ShowPermissionSheet, base::Unretained(this));
  }

  void ShowPermissionSheet(std::unique_ptr<ExtensionInstallPromptShowParams> params,
                           ExtensionInstallPrompt::DoneCallback done,
                           std::unique_ptr<extensions::InstallPromptData> prompt) {
    gfx::NativeWindow parent = params->GetParentWindow();
    NSWindow* settings = parent.GetNativeNSWindow();
    if (!settings || !CheckRequestorAlive()) {
      std::move(done).Run(ExtensionInstallPrompt::DoneCallbackPayload(
          ExtensionInstallPrompt::Result::USER_CANCELED));
      return;
    }
    auto dialog = std::make_unique<ExtensionInstallDialogView>(
        std::move(params), std::move(done), std::move(prompt));
    auto* widget = constrained_window::CreateBrowserModalDialogViews(std::move(dialog), parent);
    auto* bridge = remote_cocoa::NativeWidgetNSWindowBridge::GetFromNSWindow(
        widget->GetNativeWindow().GetNativeNSWindow());
    if (!bridge) {
      widget->Close();
      return;
    }
    bridge->SetAppKitSheetParent(settings);
    auto weak_widget = widget->GetWeakPtr();
    close_observer_ = [NSNotificationCenter.defaultCenter
        addObserverForName:NSWindowWillCloseNotification object:settings queue:nil
        usingBlock:^(NSNotification*) {
          if (weak_widget && !weak_widget->IsClosed())
            weak_widget->widget_delegate()->AsDialogDelegate()->CancelDialog();
        }];
    widget->Show();
  }

  ::id close_observer_ = nil;
  std::unique_ptr<ScopedProfileKeepAlive> keep_alive_;
};

// Chromium's re-enable prompt (X3), the dialog Chrome shows for an extension it disabled for a
// permissions increase. This object owns the prompt until the dialog reports, then grants and
// enables through the same registrar call the management API's enable path uses.
class ReviewRequest {
 public:
  static void Start(Profile* profile, const extensions::Extension* extension,
                    gfx::NativeWindow parent, void (^completion)(BOOL)) {
    auto* request = new ReviewRequest(profile, extension, completion);
    auto prompt_type = ExtensionInstallPrompt::GetReEnablePromptTypeForExtension(profile, extension);
    request->prompt_ = std::make_unique<ExtensionInstallPrompt>(
        profile, parent, std::make_unique<extensions::InstallPromptData>(prompt_type));
    // The request owns `prompt_`; the dialog takes the prompt data, and may report synchronously
    // when no dialog can be shown.
    ExtensionInstallPrompt* prompt = request->prompt_.get();
    prompt->ShowDialog(
        base::BindOnce(^(ExtensionInstallPrompt::DoneCallbackPayload payload) {
          request->Finish(payload.result == ExtensionInstallPrompt::Result::ACCEPTED);
        }),
        extension, nullptr, ExtensionInstallPrompt::GetDefaultShowDialogCallback());
  }

 private:
  ReviewRequest(Profile* profile, const extensions::Extension* extension,
                void (^completion)(BOOL))
      : profile_(profile->GetWeakPtr()), extension_(extension), completion_([completion copy]) {}

  void Finish(bool accepted) {
    accepted = accepted && IsRegularProfile(profile_.get());
    if (accepted && extension_) {
      if (auto* registrar = extensions::ExtensionRegistrar::Get(profile_.get()))
        registrar->GrantPermissionsAndEnableExtension(*extension_);
    }
    void (^completion)(BOOL) = completion_;
    // The prompt only lives through its callback; delete the request after the stack unwinds.
    base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(^{
          if (completion) completion(accepted && IsRegularProfile(profile_.get()));
          delete this;
        }));
  }

  base::WeakPtr<Profile> profile_;
  scoped_refptr<const extensions::Extension> extension_;
  void (^completion_)(BOOL);
  std::unique_ptr<ExtensionInstallPrompt> prompt_;
};

// Check-only: installs a fixture directory into one loaded profile.
void InstallUnpacked(Profile* profile, const base::FilePath& directory, void (^report)(NSString*)) {
  if (!IsRegularProfile(profile)) { if (report) report(@"unknown"); return; }
  auto weak_profile = profile->GetWeakPtr();
  // Chrome disables an unpacked extension when the profile's developer mode is off
  // (ExtensionManagement::IsAllowedByUnpackedDeveloperModePolicy, extension_management.cc:455-473,
  // reached through StandardManagementPolicyProvider::MustRemainDisabled,
  // standard_management_policy_provider.cc:276-281), and a fresh profile has it off. The check turns
  // it on for the scratch profile, as chrome://extensions' Developer mode switch does; a
  // --load-extension fixture is kCommandLine instead and needs no such switch (:463-465).
  profile->GetPrefs()->SetBoolean(prefs::kExtensionsUIDeveloperMode, true);
  auto installer = extensions::UnpackedInstaller::Create(profile);
  installer->set_be_noisy_on_failure(false);
  installer->set_completion_callback(
      base::BindOnce(^(const extensions::Extension* extension, const base::FilePath& path,
                       const std::u16string& error) {
        if (!report) return;
        if (!IsRegularProfile(weak_profile.get())) { report(@"unknown"); return; }
        if (extension && IsCheckRun()) {
          // The install's context, what was loaded and whether the action manager knows its action
          // right away; the per-row trace reports the same lookups on every later list.
          std::string keys;
          for (const auto& [key, value] : extension->manifest()->available_values()) {
            if (!keys.empty()) keys += ",";
            keys += key;
          }
          auto* actions = extensions::ExtensionActionManager::Get(profile);
          std::fprintf(stderr,
                       "ararat-trace: extension-install profile=%s path=%s otr=%d original=%d "
                       "id=%s location=%d manifest_version=%d keys=%s action_now=%d\n",
                       profile->GetPath().BaseName().value().c_str(), path.value().c_str(),
                       profile->IsOffTheRecord(), profile->GetOriginalProfile() == profile,
                       extension->id().c_str(), static_cast<int>(extension->location()),
                       extension->manifest_version(), keys.c_str(),
                       actions && actions->GetExtensionAction(*extension) != nullptr);
        }
        report(extension ? @"loaded" : base::SysUTF16ToNSString(error));
      }));
  installer->Load(directory);
}

}  // namespace

void AraratSearchEngines(NSString* directory,
                        void (^completion)(NSArray<NSDictionary<NSString*, id>*>*)) {
  auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
  const auto path = RegularProfilePath(directory, manager);
  if (path.empty()) {
    completion(@[]);
    return;
  }
  if (!manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(path)) {
    completion(NewProfileSearchEngines());
    return;
  }
  manager->LoadProfileByPath(path, /*incognito=*/false, base::BindOnce(^(Profile* profile) {
    WithLoadedSearchService(profile, ^(TemplateURLService* service) {
      completion(service ? SearchEngines(service) : @[]);
    });
  }));
}

void AraratSetDefaultSearchEngine(NSString* directory, NSString* identifier,
                                 void (^completion)(BOOL)) {
  auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
  const auto path = RegularProfilePath(directory, manager);
  if (path.empty()) {
    completion(NO);
    return;
  }
  auto select = base::BindOnce(^(Profile* profile) {
    WithLoadedSearchService(profile, ^(TemplateURLService* service) {
      if (!service || !service->CanDefaultSearchProviderBeModifiedByUser()) {
        completion(NO);
        return;
      }
      const auto guid = base::SysNSStringToUTF8(identifier);
      auto* engine = service->GetTemplateURLForGUID(guid);
      if (!engine || (engine != service->GetDefaultSearchProvider() &&
                      !service->CanMakeDefault(engine))) {
        completion(NO);
        return;
      }
      service->SetUserSelectedDefaultSearchProvider(engine);
      const auto* selected = service->GetDefaultSearchProvider();
      completion(selected && selected->sync_guid() == guid);
    });
  });
  if (manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(path)) {
    manager->LoadProfileByPath(path, /*incognito=*/false, std::move(select));
    return;
  }
  for (NSDictionary* row in NewProfileSearchEngines()) {
    if ([row[@"id"] isEqualToString:identifier]) {
      manager->CreateProfileAsync(path, std::move(select));
      return;
    }
  }
  completion(NO);
}

NSArray<NSDictionary<NSString*, id>*>* AraratExtensions(NSString* profile) {
  bool loading = false;
  Profile* target = ListProfileForDirectory(profile, &loading);
  if (loading) return @[ @{@"loading": @YES} ];
  NSMutableArray<NSDictionary<NSString*, id>*>* result = [NSMutableArray array];
  if (!target) return result;
  auto* registry = extensions::ExtensionRegistry::Get(target);
  auto* prefs = extensions::ExtensionPrefs::Get(target);
  auto* toolbar = ToolbarActionsModel::Get(target);
  if (!registry || !prefs) return result;
  auto installed = registry->GenerateInstalledExtensionsSet();
  for (const auto& extension : ListedExtensions(target)) {
    installed.Remove(extension->id());
    const extensions::DisableReasonSet reasons = prefs->GetDisableReasons(extension->id());
    const bool enabled = registry->enabled_extensions().Contains(extension->id()) ||
                         registry->terminated_extensions().Contains(extension->id());
    NSMutableArray<NSNumber*>* encoded_reasons = [NSMutableArray array];
    for (int reason : reasons) [encoded_reasons addObject:@(reason)];
    const bool needs_review = reasons.contains(extensions::disable_reason::DISABLE_PERMISSIONS_INCREASE);
    const bool can_pin = toolbar && toolbar->HasAction(extension->id());
    if (IsCheckRun() &&
        base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-screen") ==
            "settings-extensions") {
      // The toolbar model is created lazily and initializes after the profile's extensions load;
      // the check needs to see where it stands when a row's pin is read.
      auto* actions = extensions::ExtensionActionManager::Get(target);
      std::fprintf(stderr,
                   "ararat-trace: extension-row id=%s toolbar=%d initialized=%d has_action=%d "
                   "action_manager_has=%d action_ids=%zu\n",
                   extension->id().c_str(), toolbar != nullptr,
                   toolbar ? toolbar->actions_initialized() : false, can_pin,
                   actions && actions->GetExtensionAction(*extension) != nullptr,
                   toolbar ? static_cast<size_t>(toolbar->action_ids().size()) : 0u);
    }
    [result addObject:@{
      @"id": base::SysUTF8ToNSString(extension->id()),
      @"name": ExtensionDisplayName(*extension),
      @"icon": IconFor(*extension) ?: NSNull.null,
      @"enabled": @(enabled),
      @"needsReview": @(needs_review),
      @"disableReasons": encoded_reasons,
      @"siteAccess": SiteAccessFor(target, *extension),
      @"pinned": @(can_pin && toolbar->IsActionPinned(extension->id())),
      @"canPin": @(can_pin && !toolbar->IsActionForcePinned(extension->id())),
      @"canDisable": @(CanDisable(target, *extension)),
      @"removable": @(CanRemove(target, extension.get())),
      @"fromWebStore": @(IsWebStoreExtension(*extension)),
    }];
  }
  for (const auto& extension : installed)
    [result addObject:@{@"hiddenInstalledID": base::SysUTF8ToNSString(extension->id())}];
  return result;
}

void AraratInstallExtensionFromWebStore(NSString* profile, NSString* identifier,
                                      NSWindow* window, void (^completion)(NSString* error)) {
  auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
  const base::FilePath path = RegularProfilePath(profile, manager);
  const std::string id = base::SysNSStringToUTF8(identifier);
  if (path.empty() || !window.isVisible || !crx_file::id_util::IdIsValid(id)) {
    completion(@"Could not start the Web Store installation.");
    return;
  }
  __weak NSWindow* parent = window;
  auto start = base::BindOnce(^(std::unique_ptr<ui::NativeWindowTracker> tracker, Profile* target) {
    if (tracker->WasNativeWindowDestroyed()) {
      completion(@"Installation cancelled.");
      return;
    }
    NSWindow* settings = parent;
    auto* registry = IsRegularProfile(target) ? extensions::ExtensionRegistry::Get(target) : nullptr;
    auto keep_alive = registry ? ScopedProfileKeepAlive::TryAcquire(
        target, ProfileKeepAliveOrigin::kCrxInstaller) : nullptr;
    if (!settings || !keep_alive) {
      completion(@"Could not open the selected profile for installation.");
      return;
    }
    if (registry->GetExtensionById(id, extensions::ExtensionRegistry::EVERYTHING)) {
      completion(@"This extension is already installed in the selected profile.");
      return;
    }
    const auto* command = base::CommandLine::ForCurrentProcess();
    if (command->GetSwitchValueASCII("ararat-check") == "webstore-fixture" &&
        command->GetSwitchValueASCII("ararat-webstore-case") == "install") {
      static const base::NoDestructor<GURL> fixture_url(
          GURL(command->GetSwitchValueASCII("apps-gallery-url")).Resolve("item/"));
      static const base::NoDestructor<base::AutoReset<const GURL*>> fixture_override(
          extension_urls::SetItemSnippetURLForTesting(fixture_url.get()));
    }
    auto request = base::MakeRefCounted<SettingsWebStoreInstall>(
        id, target, settings, std::move(keep_alive),
        base::BindOnce(^(std::unique_ptr<ui::NativeWindowTracker> origin, bool success,
                         const std::string& error, extensions::webstore_install::Result result) {
          if (result == extensions::webstore_install::USER_CANCELLED ||
              (result == extensions::webstore_install::ABORTED && origin->WasNativeWindowDestroyed())) {
            completion(@"Installation cancelled.");
          } else if (success) {
            completion(@"");
          } else {
            completion(error.empty() ? @"Web Store installation failed."
                                     : base::SysUTF8ToNSString(error));
          }
        }, std::move(tracker)));
    request->BeginInstall();
  }, ui::NativeWindowTracker::Create(gfx::NativeWindow(window)));
  if (Profile* loaded = manager->GetProfileByPath(path)) {
    std::move(start).Run(loaded);
  } else if (manager->GetProfileAttributesStorage().GetProfileAttributesWithPath(path)) {
    manager->LoadProfileByPath(path, /*incognito=*/false, std::move(start));
  } else {
    manager->CreateProfileAsync(path, std::move(start));
  }
}

NSString* AraratSetExtensionEnabled(NSString* profile, NSString* identifier, BOOL enabled) {
  Profile* target = LoadedProfileForDirectory(profile);
  if (!target || ![identifier isKindOfClass:NSString.class] || identifier.length == 0) return @"unknown";
  const std::string id = base::SysNSStringToUTF8(identifier);
  auto* registry = extensions::ExtensionRegistry::Get(target);
  auto* prefs = extensions::ExtensionPrefs::Get(target);
  auto* registrar = extensions::ExtensionRegistrar::Get(target);
  const extensions::Extension* extension = registry ? registry->GetInstalledExtension(id) : nullptr;
  if (!extension || !prefs || !registrar) return @"unknown";
  auto* system = extensions::ExtensionSystem::Get(target);
  auto* policy = system ? system->management_policy() : nullptr;
  const bool currently_enabled = registry->enabled_extensions().Contains(id) ||
                                 registry->terminated_extensions().Contains(id);
  if (!enabled) {
    if (!currently_enabled) return @"unchanged";
    if (!CanDisable(target, *extension)) return @"policy";
    registrar->DisableExtension(id, {extensions::disable_reason::DISABLE_USER_ACTION});
    ExtensionWatcher::Get().NotifyChanged();
    return @"done";
  }
  if (currently_enabled) return @"unchanged";
  // Chromium disabled it for a permissions increase: only the prompt may enable it again (X3).
  if (prefs->HasDisableReason(id, extensions::disable_reason::DISABLE_PERMISSIONS_INCREASE) ||
      prefs->HasDisableReason(id, extensions::disable_reason::DISABLE_REMOTE_INSTALL)) {
    return @"review";
  }
  if (policy && policy->MustRemainDisabled(extension, nullptr)) return @"policy";
  if (!policy || !policy->UserMayModifySettings(extension, nullptr)) return @"policy";
  registrar->EnableExtension(id);
  ExtensionWatcher::Get().NotifyChanged();
  return @"done";
}

NSString* AraratSetExtensionSiteAccess(NSString* profile, NSString* identifier, NSString* access) {
  Profile* target = LoadedProfileForDirectory(profile);
  if (!target || ![identifier isKindOfClass:NSString.class] || identifier.length == 0 ||
      ![access isKindOfClass:NSString.class]) {
    return @"unknown";
  }
  const std::string id = base::SysNSStringToUTF8(identifier);
  auto* registry = extensions::ExtensionRegistry::Get(target);
  scoped_refptr<const extensions::Extension> extension =
      registry ? registry->GetInstalledExtension(id) : nullptr;
  auto* permissions = extensions::PermissionsManager::Get(target);
  if (!extension || !permissions) return @"unknown";
  if (!permissions->CanAffectExtension(*extension)) return @"unsupported";
  // "specific" is a state Chromium can report when sites were granted one by one; the pane
  // sends only the two modes that need no site picker (X2). The picker stays Chromium's page.
  if ([access isEqual:@"all"]) {
    extensions::ScriptingPermissionsModifier(target, extension)
        .SetWithholdHostPermissions(false);
    ExtensionWatcher::Get().NotifyChanged();
    return @"done";
  }
  if ([access isEqual:@"click"]) {
    extensions::ScriptingPermissionsModifier modifier(target, extension);
    modifier.SetWithholdHostPermissions(true);
    modifier.RemoveAllGrantedHostPermissions();
    ExtensionWatcher::Get().NotifyChanged();
    return @"done";
  }
  return @"unsupported";
}

NSString* AraratSetExtensionPinned(NSString* profile, NSString* identifier, BOOL pinned) {
  Profile* target = LoadedProfileForDirectory(profile);
  if (!target || ![identifier isKindOfClass:NSString.class] || identifier.length == 0) return @"unknown";
  if (target->IsOffTheRecord()) return @"incognito";
  auto* model = ToolbarActionsModel::Get(target);
  const std::string id = base::SysNSStringToUTF8(identifier);
  if (!model || !model->HasAction(id)) return @"unknown";
  if (model->IsActionForcePinned(id)) return @"forced";
  if (model->IsActionPinned(id) == static_cast<bool>(pinned)) return @"unchanged";
  model->SetActionVisibility(id, pinned);
  return @"done";
}

void AraratReviewExtension(NSString* profile, NSString* identifier, NSWindow* window,
                           void (^completion)(BOOL allowed)) {
  void (^report)(BOOL) = [completion copy];
  Profile* target = LoadedProfileForDirectory(profile);
  auto* registry = target ? extensions::ExtensionRegistry::Get(target) : nullptr;
  auto* prefs = target ? extensions::ExtensionPrefs::Get(target) : nullptr;
  scoped_refptr<const extensions::Extension> extension =
      registry && [identifier isKindOfClass:NSString.class]
          ? registry->GetInstalledExtension(base::SysNSStringToUTF8(identifier))
          : nullptr;
  if (!target || !prefs || !extension) {
    if (report) report(NO);
    return;
  }
  const bool escalated =
      prefs->HasDisableReason(extension->id(), extensions::disable_reason::DISABLE_PERMISSIONS_INCREASE) ||
      prefs->HasDisableReason(extension->id(), extensions::disable_reason::DISABLE_REMOTE_INSTALL);
  if (!escalated) {
    // Nothing to review (the state changed since the row was drawn): run the same enable the
    // switch would, with its policy check.
    NSString* result = AraratSetExtensionEnabled(profile, identifier, YES);
    if (report) report([result isEqual:@"done"] || [result isEqual:@"unchanged"]);
    return;
  }
  ReviewRequest::Start(target, extension.get(), gfx::NativeWindow(window), report);
}

// The pane's Remove… asks in its own AppKit sheet (Swift) and this entry performs the uninstall.
// Chromium's ExtensionUninstallDialog cannot host a Views modal under an AppKit window (review 5),
// and its accept is only this lookup plus the registrar call (extension_uninstall_dialog.cc:224-239),
// so sync, data removal and the observers are the registrar's own path.
NSString* AraratRemoveExtension(NSString* profile, NSString* identifier) {
  Profile* target = LoadedProfileForDirectory(profile);
  if (!target || ![identifier isKindOfClass:NSString.class] || identifier.length == 0)
    return @"unknown";
  const std::string id = base::SysNSStringToUTF8(identifier);
  auto* registry = extensions::ExtensionRegistry::Get(target);
  auto* registrar = extensions::ExtensionRegistrar::Get(target);
  // The registrar CHECKs that the extension exists (extension_registrar.cc:729), so it is looked up
  // immediately before the call, as the dialog's accept does.
  const extensions::Extension* extension =
      registry ? registry->GetExtensionById(id, extensions::ExtensionRegistry::EVERYTHING) : nullptr;
  if (!extension || !registrar) return @"unknown";
  if (!CanRemove(target, extension)) return @"forced";
  std::u16string error;
  // The registrar re-applies UserMayModifySettings and MustRemainInstalled itself
  // (extension_registrar.cc:749-751).
  if (!registrar->UninstallExtension(id, extensions::UNINSTALL_REASON_USER_INITIATED, &error))
    return error.empty() ? @"failed" : base::SysUTF16ToNSString(error);
  ExtensionWatcher::Get().NotifyChanged();
  return @"";
}

void AraratSetExtensionsChangedHandler(void (^handler)(void)) {
  auto& watcher = ExtensionWatcher::Get();
  watcher.Start();
  watcher.SetHandler(handler);
}

void AraratSetWebStoreExtensionsHandler(WebStoreExtensionsHandler handler) {
  auto& watcher = ExtensionWatcher::Get();
  watcher.Start();
  watcher.SetWebStoreHandler(handler);
}

// Check-only: installs an unpacked fixture into one profile, so `settings-extensions` can show
// two profiles with different extensions. The profile is loaded when it exists and created when it
// does not (the check seeds the workspace's second profile, whose space was never shown). Unpacked
// installs are trusted locations, so a newer version of the same fixture does not disable the
// extension for a permissions increase; the check marks that state through
// AraratCheckDisableExtensionForReview below.
void AraratCheckLoadUnpackedExtension(NSString* profile, NSString* path,
                                      void (^completion)(NSString* result)) {
  void (^report)(NSString*) = [completion copy];
  if (!IsCheckRun()) {
    if (report) report(@"refused");
    return;
  }
  auto* manager = g_browser_process ? g_browser_process->profile_manager() : nullptr;
  base::FilePath profile_path = PathForDirectory(profile, manager);
  base::FilePath directory([path isKindOfClass:NSString.class] ? base::SysNSStringToUTF8(path) : std::string());
  if (profile_path.empty() || directory.empty() || !directory.IsAbsolute()) {
    if (report) report(@"unknown");
    return;
  }
  Profile* loaded = manager->GetProfileByPath(profile_path);
  if (loaded) {
    InstallUnpacked(loaded, directory, report);
    return;
  }
  // A load that fails for a path that does not exist yet is answered with a profile creation; the
  // workspace can name a profile Chrome has not made yet. The callback also runs synchronously
  // when that is the case, so it is the one place that creates and installs.
  manager->LoadProfileByPath(
      profile_path, /*incognito=*/false, base::BindOnce(^(Profile* profile_loaded) {
        if (AraratProfileBlocked(profile_path)) { if (report) report(@"unknown"); return; }
        if (profile_loaded) {
          InstallUnpacked(profile_loaded, directory, report);
          return;
        }
        manager->CreateProfileAsync(profile_path, base::BindOnce(^(Profile* created) {
          if (created) {
            InstallUnpacked(created, directory, report);
          } else if (report) {
            report(@"unknown");
          }
        }));
      }));
}

// Check-only: the state Chromium sets when an update asks for more permissions, without needing
// a store-installed CRX (an unpacked update is a trusted location and is never disabled).
void AraratCheckDisableExtensionForReview(NSString* profile, NSString* identifier) {
  if (!IsCheckRun()) return;
  Profile* target = LoadedProfileForDirectory(profile);
  auto* registry = target ? extensions::ExtensionRegistry::Get(target) : nullptr;
  auto* registrar = target ? extensions::ExtensionRegistrar::Get(target) : nullptr;
  if (!registry || !registrar || ![identifier isKindOfClass:NSString.class]) return;
  const std::string id = base::SysNSStringToUTF8(identifier);
  if (!registry->GetInstalledExtension(id)) return;
  registrar->DisableExtension(id, {extensions::disable_reason::DISABLE_PERMISSIONS_INCREASE});
}

namespace {

views::DialogDelegate* DialogForWindow(NSWindow* window) {
  views::Widget* widget = views::Widget::GetWidgetForNativeWindow(gfx::NativeWindow(window));
  views::WidgetDelegate* delegate = widget ? widget->widget_delegate() : nullptr;
  return delegate ? delegate->AsDialogDelegate() : nullptr;
}

}  // namespace

NSString* AraratCheckExtensionDialog(NSWindow* parent, NSString* action) {
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  const bool webstore = check == "webstore-live" || check == "webstore-fixture";
  const bool post_install = webstore && [action isEqual:@"post-install"];
  const bool close_policy = check == "webstore-fixture" && [action isEqual:@"close-policy"];
  const bool model_dialog = post_install || close_policy;
  if (!IsCheckRun() || !parent ||
      (!model_dialog && ![action isEqual:@"accept"] &&
       !(webstore && ([action isEqual:@"probe"] || [action isEqual:@"cancel"]))))
    return @"";
  const char* expected = "ExtensionInstallDialogView";
  if (post_install) expected = "ExtensionPostInstallDialog";
  if (close_policy) expected = "ExtensionInstallBlockedDialog";
  auto resolve = [&](NSWindow* window, const char* pass) -> NSString* {
    if (!window.isVisible) return nil;
    auto* dialog = DialogForWindow(window);
    if (!dialog || dialog->GetWidget()->IsClosed()) return nil;
    std::string name = dialog->internal_name();
    if (!model_dialog) {
      auto* contents = dialog->GetContentsView();
      if (!contents) return nil;
      name = contents->GetClassName();
    }
    if (name != expected) return nil;
    std::fprintf(stderr, "ararat-trace: extension-dialog pass=%s action=%s name=%s\n", pass,
                 action.UTF8String, name.c_str());
    const bool attached = window.parentWindow == parent || window.sheetParent == parent;
    if (webstore && !attached) {
      NSWindow* actual = window.sheetParent ?: window.parentWindow;
      NSString* number = actual ? @(actual.windowNumber).stringValue : @"none";
      return [NSString stringWithFormat:@"%s/detached (parent=%@, expected=%ld)",
                       name.c_str(), number, (long)parent.windowNumber];
    }
    if (model_dialog) {
      if (close_policy) dialog->AcceptDialog();
      if (post_install) dialog->GetWidget()->Close();
      return base::SysUTF8ToNSString(name + "/source");
    }
    if ([action isEqual:@"accept"]) {
      if (webstore && !dialog->IsDialogButtonEnabled(ui::mojom::DialogButton::kOk)) return nil;
      dialog->AcceptDialog();
    }
    if ([action isEqual:@"cancel"]) dialog->CancelDialog();
    return base::SysUTF8ToNSString(name);
  };
  if (parent.attachedSheet) {
    if (NSString* name = resolve(parent.attachedSheet, "sheet")) return name;
  }
  for (NSWindow* sheet in parent.sheets) {
    if (sheet == parent.attachedSheet) continue;
    if (NSString* name = resolve(sheet, "sheet")) return name;
  }
  for (NSWindow* child in parent.childWindows) {
    if (NSString* name = resolve(child, "child")) return name;
  }
  for (NSWindow* window in NSApp.windows) {
    if (window == parent) continue;
    if (NSString* name = resolve(window, window.parentWindow == parent ? "parented" : "free")) return name;
  }
  return @"";
}

void AraratInstallExtensionUpdateHooks(bool fixture, bool live) {
  g_ararat_use_manual_extension_updates = [] { return true; };
  if (fixture) g_ararat_allow_fixture_extension_updates = [] { return true; };
  if (fixture || live) g_ararat_observe_update_post = &ObserveWebStoreUpdatePost;
}

void AraratCheckForExtensionUpdates(NSString* profile, void (^completion)(NSInteger)) {
  Profile* target = LoadedProfileForDirectory(profile);
  auto* service = target ? extensions::UpdateService::Get(target) : nullptr;
  auto keep_alive = target ? ScopedProfileKeepAlive::TryAcquire(
      target, ProfileKeepAliveOrigin::kExtensionUpdater) : nullptr;
  if (!service || !keep_alive) {
    completion(-1);
    return;
  }

  auto* registry = extensions::ExtensionRegistry::Get(target);
  auto* management = extensions::ExtensionManagementFactory::GetForBrowserContext(target);
  extensions::ExtensionUpdateCheckParams params;
  params.priority = extensions::ExtensionUpdateCheckParams::FOREGROUND;
  params.install_immediately = true;
  std::map<extensions::ExtensionId, base::Version> versions;
  for (const auto& extension : registry->GenerateInstalledExtensionsSet(
           extensions::ExtensionRegistry::EVERYTHING & ~extensions::ExtensionRegistry::BLOCKED)) {
    if (extension->from_webstore() && !management->IsUpdateUrlOverridden(extension->id()) &&
        extensions::Manifest::IsAutoUpdateableLocation(extension->location())) {
      params.update_info.try_emplace(extension->id());
      versions.emplace(extension->id(), extension->version());
    }
  }
  if (versions.empty()) {
    completion(0);
    return;
  }

  auto checked = base::MakeRefCounted<base::RefCountedData<std::set<std::string>>>();
  params.state_change_callback = base::BindRepeating(
      [](const scoped_refptr<base::RefCountedData<std::set<std::string>>>& checked,
         const update_client::CrxUpdateItem& item) {
        using update_client::ComponentState;
        using update_client::ErrorCategory;
        using update_client::ProtocolError;
        const auto error = static_cast<ProtocolError>(item.error_code);
        // Chromium also reports transport and malformed responses as kUpdateCheck.
        const bool unavailable =
            item.state == ComponentState::kUpdateError &&
            item.error_category == ErrorCategory::kUpdateCheck &&
            (error == ProtocolError::UNKNOWN_APPLICATION ||
             error == ProtocolError::RESTRICTED_APPLICATION ||
             error == ProtocolError::INVALID_APPID ||
             error == ProtocolError::OS_NOT_SUPPORTED ||
             error == ProtocolError::HW_NOT_SUPPORTED);
        if (item.state == ComponentState::kUpToDate ||
            item.state == ComponentState::kUpdated || unavailable)
          checked->data.insert(item.id);
      }, checked);
  const auto check = base::CommandLine::ForCurrentProcess()->GetSwitchValueASCII("ararat-check");
  if (check == "webstore-fixture" || check == "webstore-live")
    std::fprintf(stderr, "ararat-webstore-manual-check\n");
  service->StartUpdateCheck(
      params, {},
      base::BindOnce(
          [](std::unique_ptr<ScopedProfileKeepAlive>, Profile* profile,
             std::map<extensions::ExtensionId, base::Version> versions,
             scoped_refptr<base::RefCountedData<std::set<std::string>>> checked,
             void (^completion)(NSInteger)) {
            if (!IsRegularProfile(profile)) { completion(-1); return; }
            auto* registry = extensions::ExtensionRegistry::Get(profile);
            NSInteger updated = 0;
            for (const auto& [id, previous] : versions) {
              const auto version = registry->GetStoredVersion(id);
              if (version.IsValid() && version > previous) ++updated;
            }
            completion(checked->data.size() == versions.size() ? updated : -1);
          }, std::move(keep_alive), target, std::move(versions), std::move(checked), completion));
}
