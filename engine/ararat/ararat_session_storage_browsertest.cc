#include "ararat/core/ararat_session_storage.h"
#include "ararat/core/ararat_hooks.h"
#include "base/files/file_util.h"
#include "base/strings/string_number_conversions.h"
#include "base/test/bind.h"
#include "base/test/test_future.h"
#include "base/test/scoped_feature_list.h"
#include "base/threading/thread_restrictions.h"
#include "chrome/browser/browser_process.h"
#include "chrome/browser/browsing_data/chrome_browsing_data_remover_constants.h"
#include "chrome/browser/content_settings/cookie_settings_factory.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/browser/profiles/profile_test_util.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/test/base/in_process_browser_test.h"
#include "components/content_settings/core/browser/cookie_settings.h"
#include "components/sessions/content/content_platform_specific_tab_data.h"
#include "content/public/browser/browsing_data_filter_builder.h"
#include "content/public/browser/browsing_data_remover.h"
#include "content/public/browser/session_storage_usage_info.h"
#include "content/public/browser/web_contents.h"
#include "content/public/common/content_features.h"
#include "content/public/test/browser_test.h"
#include "content/public/test/browser_test_utils.h"
#include "content/public/test/browsing_data_remover_test_util.h"
#include "content/public/test/url_loader_interceptor.h"

namespace ararat::tab_history {
namespace {
class AraratSessionStorageTest : public InProcessBrowserTest {
 protected:
  AraratSessionStorageTest() {
    features_.InitAndEnableFeature(features::kDeferSessionStorageScavengingOnStartup);
  }
  void SetUpInProcessBrowserTestFixture() override {
    g_ararat_restore_session_data = [] { return true; };
  }
  void TearDownInProcessBrowserTestFixture() override {
    g_ararat_restore_session_data = nullptr;
  }
  void SetUpOnMainThread() override {
    interceptor_ = std::make_unique<content::URLLoaderInterceptor>(
        base::BindLambdaForTesting([](content::URLLoaderInterceptor::RequestParams* params) {
          if (!params->url_request.url.DomainIs("example.test") &&
              !params->url_request.url.DomainIs("other.test")) return false;
          content::URLLoaderInterceptor::WriteResponse(
              "HTTP/1.1 200 OK\nContent-Type: text/html\n\n", "<title>Ready</title>", params->client.get());
          return true;
        }));
    base::ScopedAllowBlockingForTesting allow;
    files_ = std::make_unique<Files>(profile()->GetPath().DirName());
    FileSequence sequence(profile()->GetPath().DirName());
    areas_.Watch(profile(), sequence, {{"tab", site.spec()}, {"other", other.spec()}});
    base::test::TestFuture<void> ready;
    sequence.Barrier(ready.GetCallback());
    ASSERT_TRUE(ready.Wait());
  }
  void TearDownOnMainThread() override {
    areas_.Shutdown();
    interceptor_.reset();
  }
  Profile* profile() { return browser()->GetProfile(); }
  std::string directory() { return profile()->GetPath().BaseName().value(); }

  std::unique_ptr<content::WebContents> Open(const std::string& item, const GURL& url) {
    SessionAreas::Handle handle;
    {
      base::ScopedAllowBlockingForTesting allow;
      auto history = areas_.ForOpen(item, files_->Read(directory(), item, url.spec()));
      if (history) handle = areas_.Acquire(profile(), item, *history);
    }
    auto tab = content::WebContents::CreateWithSessionStorage(
        content::WebContents::CreateParams(profile()),
        content::CreateMapWithDefaultSessionStorageNamespace(profile(), handle));
    EXPECT_TRUE(content::NavigateToURL(tab.get(), url));
    areas_.Track(item, 1, tab.get());
    return tab;
  }
  void Save(const std::string& item, const GURL& url) {
    auto tab = Open(item, url);
    ASSERT_TRUE(tab);
    ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
    ASSERT_TRUE(Persist(item, tab.get()));
  }
  bool Persist(const std::string& item, content::WebContents* tab) {
    if (!areas_.CanSave(item)) return false;
    Restore history;
    history.url = tab->GetLastCommittedURL().spec();
    history.selected = 0;
    history.entries.emplace_back();
    history.storage_id = tab->GetController().GetDefaultSessionStorageNamespace()->id();
    base::ScopedAllowBlockingForTesting allow;
    return files_->WriteCurrent(directory(), item, 1, history);
  }
  void Check(const std::string& item, const GURL& url, const std::string& value) {
    auto tab = Open(item, url);
    ASSERT_TRUE(tab);
    EXPECT_EQ(value, content::EvalJs(tab.get(), "sessionStorage.note || ''"));
  }
  void SetOtherHistoryPermissions(int mode) {
    base::ScopedAllowBlockingForTesting allow;
    auto path = profile()->GetPath().AppendASCII("Ararat Tab History").AppendASCII(base::HexEncode("other"));
    ASSERT_TRUE(base::SetPosixFilePermissions(path, mode));
  }
  bool Stored(const std::string& item, const GURL& url) {
    std::optional<StorageIds> ids;
    {
      base::ScopedAllowBlockingForTesting allow;
      ids = files_->SessionIds(directory(), {{item, url.spec()}});
    }
    EXPECT_TRUE(ids && ids->by_item.contains(item));
    if (!ids || !ids->by_item.contains(item)) return false;
    using Usage = std::vector<content::SessionStorageUsageInfo>;
    base::test::TestFuture<const Usage&> usage;
    profile()->GetDefaultStoragePartition()->GetDOMStorageContext()->GetSessionStorageUsage(usage.GetCallback());
    return std::ranges::any_of(usage.Get(), [&](const auto& info) {
      return info.namespace_id == ids->by_item.at(item).first;
    });
  }
  void Clear(bool filtered) {
    ASSERT_TRUE(Stored("tab", site));
    ASSERT_TRUE(Stored("other", other));
    auto* remover = profile()->GetBrowsingDataRemover();
    content::BrowsingDataRemoverCompletionObserver observer(remover);
    if (filtered) {
      auto filter = content::BrowsingDataFilterBuilder::Create(content::BrowsingDataFilterBuilder::Mode::kDelete);
      filter->AddRegisterableDomain("example.test");
      remover->RemoveWithFilterAndReply(base::Time(), base::Time::Max(),
          content::BrowsingDataRemover::DATA_TYPE_DOM_STORAGE | content::BrowsingDataRemover::DATA_TYPE_COOKIES |
              content::BrowsingDataRemover::DATA_TYPE_CACHE,
          content::BrowsingDataRemover::ORIGIN_TYPE_UNPROTECTED_WEB, std::move(filter), &observer);
    } else {
      remover->RemoveAndReply(base::Time(), base::Time::Max(), chrome_browsing_data_remover::DATA_TYPE_SITE_DATA,
          content::BrowsingDataRemover::ORIGIN_TYPE_UNPROTECTED_WEB, &observer);
    }
    observer.BlockUntilCompletion();
    EXPECT_EQ(0u, observer.failed_data_types());
    EXPECT_FALSE(Stored("tab", site));
    EXPECT_EQ(filtered, Stored("other", other));
  }

  const GURL site{"http://example.test/"};
  const GURL other{"http://other.test/"};
  SessionAreas areas_;
  std::unique_ptr<Files> files_;
  std::unique_ptr<content::URLLoaderInterceptor> interceptor_;
  base::test::ScopedFeatureList features_;
};

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_Restore) {
  Save("tab", site);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, Restore) {
  auto tab = Open("tab", site);
  EXPECT_EQ("draft", content::EvalJs(tab.get(), "sessionStorage.note"));
  Restore history;
  history.storage_id = tab->GetController().GetDefaultSessionStorageNamespace()->id();
  EXPECT_FALSE(areas_.Acquire(profile(), "tab", history));
  EXPECT_FALSE(areas_.Acquire(profile(), "duplicate", history));
  Check("duplicate", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, CloseAndReopen) {
  Save("tab", site);
  auto tab = Open("tab", site);
  EXPECT_EQ("draft", content::EvalJs(tab.get(), "sessionStorage.note"));
  sessions::ContentPlatformSpecificTabData historical(tab.get());
  EXPECT_FALSE(historical.session_storage_namespace());
  tab.reset();
  areas_.Purge("tab", 2);
  EXPECT_FALSE(Stored("tab", site));
  Check("tab", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_ClearOnExit) {
  CookieSettingsFactory::GetForProfile(profile())->SetCookieSetting(site, CONTENT_SETTING_SESSION_ONLY);
  Save("tab", site);
  Save("other", other);
  ASSERT_TRUE(Stored("tab", site));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ClearOnExit) {
  EXPECT_FALSE(Stored("tab", site));
  Check("tab", site, "");
  Check("other", other, "draft");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_RetryUnreadableHistory) {
  Save("tab", site);
  Save("other", other);
  SetOtherHistoryPermissions(0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, RetryUnreadableHistory) {
  Check("tab", site, "draft");
  SetOtherHistoryPermissions(0600);
  Check("other", other, "draft");
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_ReopenAfterAccessReturns) {
  Save("other", other);
  SetOtherHistoryPermissions(0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ReopenAfterAccessReturns) {
  Check("other", other, "");
  EXPECT_FALSE(areas_.CanSave("other"));
  SetOtherHistoryPermissions(0600);
  auto tab = Open("other", other);
  EXPECT_EQ("draft", content::EvalJs(tab.get(), "sessionStorage.note || ''"));
  EXPECT_TRUE(Persist("other", tab.get()));
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_CloseUnreadableWithWindow) {
  Save("other", other);
  SetOtherHistoryPermissions(0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, CloseUnreadableWithWindow) {
  auto tab = content::WebContents::Create(content::WebContents::CreateParams(profile()));
  SessionAreas::Handle handle = tab->GetController().GetDefaultSessionStorageNamespace();
  handle->SetShouldPersist(true);
  ASSERT_TRUE(content::NavigateToURL(tab.get(), other));
  {
    base::ScopedAllowBlockingForTesting allow;
    ASSERT_FALSE(areas_.ForOpen("other", files_->Read(directory(), "other", other.spec())));
  }
  areas_.Track("other", 1, tab.get());
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='temporary'"));
  const auto id = handle->id();
  auto on_disk = [&] {
    using Usage = std::vector<content::SessionStorageUsageInfo>;
    base::test::TestFuture<const Usage&> usage;
    profile()->GetDefaultStoragePartition()->GetDOMStorageContext()->GetSessionStorageUsage(usage.GetCallback());
    return std::ranges::any_of(usage.Get(), [&](const auto& info) { return info.namespace_id == id; });
  };
  ASSERT_TRUE(on_disk());
  handle.reset();
  tab.reset();
  areas_.Purge("other", 2);
  EXPECT_FALSE(on_disk());
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_PurgeBeforeRetry) {
  Save("other", other);
  SetOtherHistoryPermissions(0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PurgeBeforeRetry) {
  SetOtherHistoryPermissions(0600);
  areas_.Purge("other", 2);
  Check("other", other, "");
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_PRE_UnreadableHistory) {
  Save("tab", site);
  Save("other", other);
  Save("closed", site);
  SetOtherHistoryPermissions(0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_UnreadableHistory) {
  Check("tab", site, "draft");
  auto tab = Open("other", other);
  ASSERT_TRUE(tab);
  EXPECT_EQ("", content::EvalJs(tab.get(), "sessionStorage.note || ''"));
  ASSERT_TRUE(content::NavigateToURL(tab.get(), site));
  EXPECT_FALSE(Persist("other", tab.get()));
  ASSERT_TRUE(content::NavigateToURL(tab.get(), other));
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='temporary'"));
  SetOtherHistoryPermissions(0600);
  EXPECT_FALSE(Persist("other", tab.get()));
  EXPECT_TRUE(Stored("other", other));
  EXPECT_TRUE(Stored("closed", site));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, UnreadableHistory) {
  Check("other", other, "draft");
  EXPECT_TRUE(areas_.CanSave("other"));
  EXPECT_FALSE(Stored("closed", site));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ClearDuringStartup) {
  Save("tab", site);
  areas_.Shutdown();
  base::ScopedAllowBlockingForTesting allow;
  auto saved = files_->Read(directory(), "tab", site.spec());
  ASSERT_TRUE(saved);
  FileSequence sequence(profile()->GetPath().DirName());
  std::map<std::string, SessionAreas> areas;
  areas[directory()].Watch(profile(), sequence, {{"tab", site.spec()}});
  areas.erase(directory());
  auto& fresh = areas[directory()];
  base::test::TestFuture<bool> cleared;
  sequence.Clear(directory(), NewGeneration(), cleared.GetCallback());
  ASSERT_TRUE(cleared.Get());
  EXPECT_FALSE(fresh.Acquire(profile(), "tab", *saved));
  Check("tab", site, "");
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_BrokenGeneration) {
  Save("tab", site);
  base::ScopedAllowBlockingForTesting allow;
  auto marker = profile()->GetPath().AppendASCII("Ararat Tab History Generation");
  ASSERT_TRUE(base::DeleteFile(marker));
  ASSERT_TRUE(base::CreateDirectory(marker));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, BrokenGeneration) {
  Check("tab", site, "");
  EXPECT_FALSE(areas_.CanSave("tab"));
  Check("other", other, "");
  EXPECT_TRUE(areas_.CanSave("other"));
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_Orphan) {
  Save("tab", site);
  Save("closed", site);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, Orphan) {
  EXPECT_FALSE(Stored("closed", site));
  Check("tab", site, "draft");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_NewWindow) {
  Save("tab", site);
  g_ararat_restore_session_data = [] { return false; };
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, NewWindow) {
  EXPECT_FALSE(Stored("tab", site));
  Check("tab", site, "");
}
class AraratNewSessionStorageTest : public AraratSessionStorageTest {
 protected:
  void SetUpInProcessBrowserTestFixture() override {
    g_ararat_restore_session_data = [] { return false; };
  }
};
IN_PROC_BROWSER_TEST_F(AraratNewSessionStorageTest, PRE_ChangeSetting) {
  g_ararat_restore_session_data = [] { return true; };
  Save("tab", site);
}
IN_PROC_BROWSER_TEST_F(AraratNewSessionStorageTest, ChangeSetting) {
  EXPECT_FALSE(Stored("tab", site));
  Check("tab", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, OtherProfile) {
  Save("tab", site);
  auto* manager = g_browser_process->profile_manager();
  auto* late = &profiles::testing::CreateProfileSync(manager, manager->user_data_dir().AppendASCII("Profile 1"));
  {
    base::ScopedAllowBlockingForTesting allow;
    auto ids = files_->SessionIds(directory(), {{"tab", site.spec()}});
    ASSERT_TRUE(ids && ids->by_item.contains("tab"));
    auto history = files_->Read(directory(), "tab", site.spec());
    ASSERT_TRUE(history);
    EXPECT_FALSE(areas_.Acquire(late, "tab", *history));
  }
  auto tab = content::WebContents::Create(content::WebContents::CreateParams(late));
  ASSERT_TRUE(content::NavigateToURL(tab.get(), site));
  EXPECT_EQ("", content::EvalJs(tab.get(), "sessionStorage.note || ''"));
  Check("tab", site, "draft");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ClearBeforeRestart) {
  Save("tab", site);
  Save("other", other);
  auto* remover = profile()->GetBrowsingDataRemover();
  content::BrowsingDataRemoverCompletionObserver observer(remover);
  remover->RemoveAndReply(base::Time(), base::Time::Max(), chrome_browsing_data_remover::DATA_TYPE_SITE_DATA,
      content::BrowsingDataRemover::ORIGIN_TYPE_UNPROTECTED_WEB, &observer);
  observer.BlockUntilCompletion();
  ASSERT_EQ(0u, observer.failed_data_types());
  Check("tab", site, "");
  Check("other", other, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, Private) {
  Save("tab", site);
  auto* otr = profile()->GetPrimaryOTRProfile(true);
  SessionAreas private_areas;
  base::ScopedAllowBlockingForTesting allow;
  auto ids = files_->SessionIds(directory(), {{"tab", site.spec()}});
  ASSERT_TRUE(ids && ids->by_item.contains("tab"));
  private_areas.Restore(otr, *ids);
  auto history = files_->Read(directory(), "tab", site.spec());
  ASSERT_TRUE(history);
  EXPECT_FALSE(private_areas.Acquire(otr, "tab", *history));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_PRE_ClearSite) {
  Save("tab", site);
  Save("other", other);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_ClearSite) {
  Clear(true);
  Check("tab", site, "");
  Check("other", other, "draft");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ClearSite) {
  Check("tab", site, "");
  Check("other", other, "draft");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_PRE_ClearBrowsingData) {
  Save("tab", site);
  Save("other", other);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_ClearBrowsingData) {
  Clear(false);
  Check("tab", site, "");
  Check("other", other, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ClearBrowsingData) {
  Check("tab", site, "");
  Check("other", other, "");
}
}
}
