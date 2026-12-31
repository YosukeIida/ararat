#import "ararat/core/ararat_passwords.h"

#include <memory>
#include <string>

#include "base/memory/ref_counted.h"
#include "base/functional/bind.h"
#include "base/test/test_future.h"
#include "chrome/browser/affiliations/affiliation_service_factory.h"
#include "chrome/browser/password_manager/factories/profile_password_store_factory.h"
#include "chrome/test/base/testing_profile.h"
#include "components/affiliations/core/browser/fake_affiliation_service.h"
#include "components/password_manager/core/browser/password_store/test_password_store.h"
#include "content/public/test/browser_task_environment.h"
#include "device/fido/mac/authenticator_config.h"
#include "device/fido/mac/scoped_touch_id_test_environment.h"
#include "testing/gtest/include/gtest/gtest.h"
#include "url/gurl.h"

namespace {

using Snapshot = base::test::TestFuture<ARPasswordsState,
                                       NSArray<id<ARPasswordRowAPI>>*>;

void TakeSnapshot(id<ARPasswordsAPI> handle, Snapshot& done) {
  Snapshot* reply = &done;
  [handle snapshot:^(ARPasswordsState state, NSArray<id<ARPasswordRowAPI>>* rows) {
    reply->SetValue(state, rows);
  }];
}

void UseTestStores(Profile* profile) {
  ProfilePasswordStoreFactory::GetInstance()->SetTestingFactory(
      profile, base::BindRepeating([](content::BrowserContext*)
          -> scoped_refptr<RefcountedKeyedService> {
        auto store = base::MakeRefCounted<password_manager::TestPasswordStore>();
        store->Init();
        return store;
      }));
  AffiliationServiceFactory::GetInstance()->SetTestingFactory(
      profile, base::BindRepeating([](content::BrowserContext*)
          -> std::unique_ptr<KeyedService> {
        return std::make_unique<affiliations::FakeAffiliationService>();
      }));
}

TEST(AraratPasswordsTest, RecognizesOnlyThePasswordManagerHost) {
  EXPECT_TRUE(AraratIsPasswordsURL(GURL("chrome://password-manager")));
  EXPECT_TRUE(AraratIsPasswordsURL(GURL("chrome://password-manager/passwords")));
  EXPECT_TRUE(AraratIsPasswordsURL(GURL("chrome://PASSWORD-MANAGER/settings?x=1#y")));
  EXPECT_FALSE(AraratIsPasswordsURL(GURL("https://password-manager/passwords")));
  EXPECT_FALSE(AraratIsPasswordsURL(GURL("chrome://password-manager-internals/")));
  EXPECT_FALSE(AraratIsPasswordsURL(GURL("view-source:chrome://password-manager/")));
}

TEST(AraratPasswordsTest, StoresSyntheticCredentialsAndRejectsStaleHandles) {
  content::BrowserTaskEnvironment environment;
  TestingProfile profile;
  UseTestStores(&profile);

  id<ARPasswordsAPI> handle = AraratPasswordsForProfile(&profile);
  ASSERT_TRUE(handle);
  ASSERT_TRUE(handle.enabled);
  EXPECT_FALSE(AraratPasswordsForProfile(
      profile.GetPrimaryOTRProfile(/*create_if_needed=*/true)));

  const unichar secret[] = {'t', 'e', 's', 't'};
  base::test::TestFuture<void> changed;
  auto* notification = &changed;
  [handle setChangedHandler:^{ if (!notification->IsReady()) notification->SetValue(); }];
  ASSERT_TRUE(changed.Wait());
  Snapshot empty;
  TakeSnapshot(handle, empty);
  ASSERT_EQ(empty.Get<0>(), ARPasswordsStateReady);
  EXPECT_EQ(empty.Get<1>().count, 0u);

  changed.Clear();
  EXPECT_FALSE([handle addWebsite:@"data:text/html,invalid" username:@"user"
                          password:secret length:4]);
  ASSERT_TRUE([handle addWebsite:@"example.com/sign-in?ignored=1" username:@"user"
                         password:secret length:4]);
  ASSERT_TRUE(changed.Wait());
  Snapshot added;
  TakeSnapshot(handle, added);
  ASSERT_EQ(added.Get<0>(), ARPasswordsStateReady);
  ASSERT_EQ(added.Get<1>().count, 1u);
  id<ARPasswordRowAPI> row = added.Get<1>().firstObject;
  EXPECT_TRUE([row.website isEqualToString:@"https://example.com/sign-in"]);
  EXPECT_TRUE([row.username isEqualToString:@"user"]);

  changed.Clear();
  NSString* oldID = row.rowID;
  ASSERT_TRUE([handle editRow:oldID username:@"renamed" password:nullptr length:0]);
  EXPECT_FALSE([handle deleteRow:oldID]);
  ASSERT_TRUE(changed.Wait());
  Snapshot edited;
  TakeSnapshot(handle, edited);
  ASSERT_EQ(edited.Get<1>().count, 1u);
  EXPECT_TRUE([edited.Get<1>().firstObject.username isEqualToString:@"renamed"]);

  changed.Clear();
  ASSERT_TRUE([handle deleteRow:edited.Get<1>().firstObject.rowID]);
  ASSERT_TRUE(changed.Wait());
  Snapshot removed;
  TakeSnapshot(handle, removed);
  ASSERT_EQ(removed.Get<0>(), ARPasswordsStateReady);
  EXPECT_EQ(removed.Get<1>().count, 0u);

  [handle invalidate];
  EXPECT_FALSE([handle deleteRow:oldID]);
  Snapshot closed;
  TakeSnapshot(handle, closed);
  EXPECT_EQ(closed.Get<0>(), ARPasswordsStateFailed);
  [handle setChangedHandler:nil];
}

struct Reveal {
  int replies = 0;
  std::u16string password;
};

class AraratPasswordsAuthenticationTest : public testing::Test {
 protected:
  void SetUp() override {
    UseTestStores(&profile_);
    handle_ = AraratPasswordsForProfile(&profile_);
    [handle_ setChangedHandler:^{}];
    environment_.RunUntilIdle();
    const unichar secret[] = {'t', 'e', 's', 't'};
    ASSERT_TRUE([handle_ addWebsite:@"example.com" username:@"user"
                           password:secret length:4]);
    environment_.RunUntilIdle();
    Snapshot added;
    TakeSnapshot(handle_, added);
    ASSERT_EQ(added.Get<1>().count, 1u);
    row_ = added.Get<1>().firstObject.rowID;
  }

  void TearDown() override {
    [handle_ invalidate];
    environment_.RunUntilIdle();
  }

  void Show(Reveal& reveal) {
    Reveal* result = &reveal;
    [handle_ revealRow:row_ completion:^(const unichar* password, NSUInteger length) {
      ++result->replies;
      if (password)
        result->password.assign(reinterpret_cast<const char16_t*>(password), length);
    }];
  }

  content::BrowserTaskEnvironment environment_;
  TestingProfile profile_;
  device::fido::mac::ScopedTouchIdTestEnvironment system_{
      device::fido::mac::AuthenticatorConfig{}};
  id<ARPasswordsAPI> handle_;
  NSString* row_;
};

TEST_F(AraratPasswordsAuthenticationTest, ShowsThePasswordOnlyAfterSuccess) {
  Reveal refused;
  system_.SimulateTouchIdPromptFailure();
  Show(refused);
  environment_.RunUntilIdle();
  EXPECT_EQ(refused.replies, 1);
  EXPECT_TRUE(refused.password.empty());

  Reveal allowed;
  system_.SimulateTouchIdPromptSuccess();
  Show(allowed);
  environment_.RunUntilIdle();
  EXPECT_EQ(allowed.replies, 1);
  EXPECT_EQ(allowed.password, u"test");
}

TEST_F(AraratPasswordsAuthenticationTest, CancellingHidesThePasswordAndAsksAgain) {
  Reveal cancelled;
  system_.DoNotResolveNextPrompt();
  Show(cancelled);
  [handle_ cancelAuthentication];
  environment_.RunUntilIdle();
  EXPECT_EQ(cancelled.replies, 0);

  Reveal again;
  system_.SimulateTouchIdPromptFailure();
  Show(again);
  environment_.RunUntilIdle();
  EXPECT_FALSE(system_.HasPendingPrompt());
  EXPECT_EQ(again.replies, 1);
  EXPECT_TRUE(again.password.empty());
}

TEST_F(AraratPasswordsAuthenticationTest, CancellingDropsASuccessNotYetDelivered) {
  Reveal reveal;
  system_.SimulateTouchIdPromptSuccess();
  Show(reveal);
  [handle_ cancelAuthentication];
  environment_.RunUntilIdle();
  EXPECT_EQ(reveal.replies, 0);
}

TEST_F(AraratPasswordsAuthenticationTest, ClosingThePageNeverShowsThePassword) {
  Reveal reveal;
  system_.DoNotResolveNextPrompt();
  Show(reveal);
  [handle_ invalidate];
  environment_.RunUntilIdle();
  EXPECT_EQ(reveal.replies, 0);
}

TEST_F(AraratPasswordsAuthenticationTest, RefusesASecondRequestWhileOneIsPending) {
  Reveal first;
  Reveal second;
  system_.DoNotResolveNextPrompt();
  Show(first);
  Show(second);
  environment_.RunUntilIdle();
  EXPECT_EQ(first.replies, 0);
  EXPECT_EQ(second.replies, 1);
  EXPECT_TRUE(second.password.empty());
}

}  // namespace
