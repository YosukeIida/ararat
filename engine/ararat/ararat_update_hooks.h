#ifndef ARARAT_ARARAT_UPDATE_HOOKS_H_
#define ARARAT_ARARAT_UPDATE_HOOKS_H_

#include <string>

namespace network {
struct ResourceRequest;
}

extern void (*g_ararat_observe_update_post)(const network::ResourceRequest&,
                                            const std::string&);
extern bool (*g_ararat_use_manual_extension_updates)();
extern bool (*g_ararat_allow_fixture_extension_updates)();

void AraratInstallExtensionUpdateHooks(bool fixture, bool live);

#endif  // ARARAT_ARARAT_UPDATE_HOOKS_H_
