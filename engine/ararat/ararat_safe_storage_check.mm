#include "ararat/core/ararat_window_check.h"

#include <algorithm>
#include <cstdio>
#include <optional>
#include <string>
#include <utility>
#include <vector>

#import "ararat/core/public/AraratHostAPI.h"
#include "base/functional/bind.h"
#include "base/run_loop.h"
#include "base/task/single_thread_task_runner.h"
#include "base/time/time.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/password_manager/factories/profile_password_store_factory.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "components/password_manager/core/browser/password_store/password_store_consumer.h"
#include "content/public/browser/storage_partition.h"
#include "net/cookies/canonical_cookie.h"
#include "net/cookies/cookie_options.h"
#include "services/network/public/mojom/cookie_manager.mojom.h"
#include "url/gurl.h"

namespace {

constexpr char kSite[] = "https://safe-storage-check.invalid/";
constexpr char kCookieName[] = "ararat-safe-storage";
constexpr char kCookieValue[] = "fixture-cookie";
constexpr char16_t kUsername[] = u"fixture-user";
constexpr char16_t kPassword[] = u"fixture-password";

class PasswordCheck : public password_manager::PasswordStoreConsumer {
 public:
  bool Run(password_manager::PasswordStoreInterface& store, bool seed) {
    if (seed) {
      password_manager::StoredCredential login;
      login.url = GURL(kSite);
      login.signon_realm = kSite;
      login.username_value = kUsername;
      login.password_value = password_manager::PasswordString(std::u16string(kPassword));
      login.date_created = base::Time::Now();
      base::RunLoop added(base::RunLoop::Type::kNestableTasksAllowed);
      store.AddLogin(std::move(login), added.QuitClosure());
      added.Run();
    }
    store.GetAllLogins(weak_.GetWeakPtr());
    loaded_.Run();
    return found_;
  }

 private:
  void OnGetPasswordStoreResultsOrErrorFrom(
      password_manager::PasswordStoreInterface*,
      base::expected<std::vector<password_manager::StoredCredential>,
                     password_manager::PasswordStoreBackendError> rows) override {
    found_ = rows && std::ranges::any_of(*rows, [](const auto& row) {
      return row.signon_realm == kSite && row.username_value == kUsername &&
             row.password_value == kPassword;
    });
    loaded_.Quit();
  }

  bool found_ = false;
  base::RunLoop loaded_{base::RunLoop::Type::kNestableTasksAllowed};
  base::WeakPtrFactory<PasswordCheck> weak_{this};
};

bool CheckCookie(network::mojom::CookieManager& cookies, bool seed) {
  if (seed) {
    auto cookie = net::CanonicalCookie::Create(
        GURL(kSite), "ararat-safe-storage=fixture-cookie; Max-Age=86400; Secure",
        base::Time::Now(), std::nullopt, std::nullopt, net::CookieSourceType::kHTTP,
        nullptr);
    if (!cookie)
      return false;
    base::RunLoop added(base::RunLoop::Type::kNestableTasksAllowed);
    cookies.SetCanonicalCookie(
        *cookie, GURL(kSite), net::CookieOptions::MakeAllInclusive(),
        base::BindOnce([](base::OnceClosure done, net::CookieAccessResult) {
          std::move(done).Run();
        }, added.QuitClosure()));
    added.Run();
    base::RunLoop flushed(base::RunLoop::Type::kNestableTasksAllowed);
    cookies.FlushCookieStore(flushed.QuitClosure());
    flushed.Run();
  }
  bool found = false;
  base::RunLoop loaded(base::RunLoop::Type::kNestableTasksAllowed);
  cookies.GetAllCookies(base::BindOnce(
      [](bool* found, base::OnceClosure done,
         const std::vector<net::CanonicalCookie>& rows) {
        *found = std::ranges::any_of(rows, [](const auto& row) {
          return row.Domain() == "safe-storage-check.invalid" &&
                 row.Name() == kCookieName && row.Value() == kCookieValue;
        });
        std::move(done).Run();
      }, &found, loaded.QuitClosure()));
  loaded.Run();
  return found;
}

void CheckProfile(bool seed, bool denied, Profile* profile) {
  bool cookie = false;
  bool password = false;
  if (profile && !profile->IsOffTheRecord()) {
    cookie = CheckCookie(*profile->GetDefaultStoragePartition()
                              ->GetCookieManagerForBrowserProcess(), seed);
    auto store = ProfilePasswordStoreFactory::GetForProfile(
        profile, ServiceAccessType::EXPLICIT_ACCESS);
    password = store && PasswordCheck().Run(*store, seed);
  }
  const bool passed = !denied && cookie && password;
  std::printf("{\"check\":\"safe-storage-%s\",\"cookie\":%s,\"password\":%s,\"ok\":%s}\n",
              seed ? "seed" : denied ? "denied" : "verify",
              cookie ? "true" : "false", password ? "true" : "false",
              passed ? "true" : "false");
  std::fflush(stdout);
  AraratFinishSliceCheck(passed);
}

}  // namespace

void AraratRunSafeStorageCheck(bool seed, bool denied) {
  base::SingleThreadTaskRunner::GetCurrentDefault()->PostTask(
      FROM_HERE, base::BindOnce([](bool seed, bool denied) {
        auto* manager = g_browser_process->profile_manager();
        manager->CreateProfileAsync(manager->user_data_dir().AppendASCII("Default"),
                                    base::BindOnce(&CheckProfile, seed, denied));
      }, seed, denied));
}
