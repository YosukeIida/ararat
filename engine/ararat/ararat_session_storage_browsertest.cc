#include <set>

#include "ararat/core/ararat_tab_history.h"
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
#include "chrome/browser/extensions/chrome_test_extension_loader.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/profiles/profile_manager.h"
#include "chrome/browser/profiles/profile_test_util.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/browser/ui/tabs/tab_strip_model.h"
#include "chrome/test/base/chrome_test_path_utils.h"
#include "chrome/test/base/in_process_browser_test.h"
#include "components/browsing_data/content/browsing_data_model.h"
#include "components/content_settings/core/browser/cookie_settings.h"
#include "components/sessions/content/content_platform_specific_tab_data.h"
#include "components/sessions/content/content_serialized_navigation_builder.h"
#include "content/public/browser/browsing_data_filter_builder.h"
#include "content/public/browser/browsing_data_remover.h"
#include "content/public/browser/navigation_entry.h"
#include "content/public/browser/session_storage_usage_info.h"
#include "content/public/browser/web_contents.h"
#include "content/public/common/content_features.h"
#include "content/public/test/browser_test.h"
#include "content/public/test/browser_test_utils.h"
#include "content/public/test/browsing_data_remover_test_util.h"
#include "content/public/test/url_loader_interceptor.h"

bool AraratProfileDeletionCommitted(const base::FilePath&) { return false; }

namespace ararat::tab_history {
bool IsInToday(const std::string& item) { return item != "pinned"; }

SessionRows RestorableRows(const std::string&) {
  return {{"tab", "http://example.test/"}, {"other", "http://other.test/"}, {"duplicate", "http://example.test/"},
          {"pinned", "http://other.test/"},
          {"moving", InProcessBrowserTest::GetTestPreCount() ? "http://other.test/" : "http://example.test/"}};
}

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
    StartHistoryWatcher();
    base::test::TestFuture<void> ready;
    TabHistory::Get().sequence().Barrier(ready.GetCallback());
    ASSERT_TRUE(ready.Wait());
  }
  void TearDownOnMainThread() override {
    areas().Shutdown();
    interceptor_.reset();
  }
  Profile* profile() { return browser()->GetProfile(); }
  std::string directory() { return profile()->GetPath().BaseName().value(); }

  auto Open(const std::string& item, const GURL& url) {
    auto& tabs = TabHistory::Get();
    base::test::TestFuture<std::optional<Restore>> read;
    tabs.Read(directory(), item, url.spec(), read.GetCallback());
    auto history = read.Take();
    SessionAreas::Handle handle;
    if (history) handle = areas().Acquire(profile(), item, *history);
    auto tab = content::WebContents::CreateWithSessionStorage(
        content::WebContents::CreateParams(profile()),
        content::CreateMapWithDefaultSessionStorageNamespace(profile(), handle));
    auto& controller = tab->GetController();
    if (history) {
      auto entries = sessions::ContentSerializedNavigationBuilder::ToNavigationEntries(history->entries, profile());
      controller.Restore(history->selected, content::RestoreType::kRestored, &entries);
    }
    controller.GetDefaultSessionStorageNamespace()->SetShouldPersist(true);
    auto writer = tabs.Bind(tab.get(), item, 1);
    if (history) {
      controller.LoadIfNecessary();
      EXPECT_TRUE(content::WaitForLoadStop(tab.get()));
    } else {
      EXPECT_TRUE(content::NavigateToURL(tab.get(), url));
    }
    EXPECT_EQ(url, tab->GetLastCommittedURL());
    return std::pair(std::move(tab), std::move(writer));
  }
  bool Flush(Writer& writer) {
    base::test::TestFuture<bool> saved;
    writer.Save(saved.GetCallback());
    return saved.Get();
  }
  void Save(const std::string& item, const GURL& url) {
    auto [tab, writer] = Open(item, url);
    ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
    ASSERT_TRUE(Flush(*writer));
  }
  void Check(const std::string& item, const GURL& url, const std::string& value) {
    auto [tab, writer] = Open(item, url);
    ASSERT_TRUE(tab);
    EXPECT_EQ(value, content::EvalJs(tab.get(), "sessionStorage.note || ''"));
  }
  void SetHistoryPermissions(const std::string& item, int mode) {
    base::ScopedAllowBlockingForTesting allow;
    auto path = profile()->GetPath().AppendASCII("Ararat Tab History").AppendASCII(base::HexEncode(item));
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
    return HasData(ids->by_item.at(item).first);
  }
  bool HasData(const std::string& id) {
    using Usage = std::vector<content::SessionStorageUsageInfo>;
    base::test::TestFuture<const Usage&> usage;
    profile()->GetDefaultStoragePartition()->GetDOMStorageContext()->GetSessionStorageUsage(usage.GetCallback());
    return std::ranges::any_of(usage.Get(), [&](const auto& info) {
      return info.namespace_id == id;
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
  SessionAreas& areas() { return TabHistory::Get().Areas(directory()); }
  std::unique_ptr<Files> files_;
  std::unique_ptr<content::URLLoaderInterceptor> interceptor_;
  base::test::ScopedFeatureList features_;
};

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_Restore) {
  Save("tab", site);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, Restore) {
  auto [tab, writer] = Open("tab", site);
  EXPECT_EQ("draft", content::EvalJs(tab.get(), "sessionStorage.note"));
  Restore history;
  history.storage_id = tab->GetController().GetDefaultSessionStorageNamespace()->id();
  EXPECT_FALSE(areas().Acquire(profile(), "tab", history));
  EXPECT_FALSE(areas().Acquire(profile(), "duplicate", history));
  Check("duplicate", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, DuplicateIsIndependent) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  TabHistory::Get().Duplicate(directory(), "tab", "duplicate", site.spec(), 2);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='later'"));
  auto [copy, other_writer] = Open("duplicate", site);
  EXPECT_EQ("draft", content::EvalJs(copy.get(), "sessionStorage.note"));
  ASSERT_TRUE(content::ExecJs(copy.get(), "sessionStorage.note='copy'"));
  EXPECT_EQ("later", content::EvalJs(tab.get(), "sessionStorage.note"));
  EXPECT_TRUE(Flush(*other_writer));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, DuplicateAcrossHistoryClear) {
  auto [tab, writer] = Open("tab", other);
  ASSERT_TRUE(content::NavigateToURL(tab.get(), site));
  ASSERT_TRUE(tab->GetController().CanGoBack());
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  ASSERT_TRUE(Flush(*writer));
  auto& tabs = TabHistory::Get();
  tabs.Duplicate(directory(), "tab", "before", site.spec(), 2);
  tabs.ApplyInvalidationPolicy(directory(), InvalidationSource::Request);
  tabs.Duplicate(directory(), "tab", "duplicate", site.spec(), 3);
  auto [copy, copy_writer] = Open("duplicate", site);
  EXPECT_EQ("draft", content::EvalJs(copy.get(), "sessionStorage.note"));
  EXPECT_FALSE(copy->GetController().CanGoBack());
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='later'"));
  tabs.Duplicate(directory(), "tab", "after", site.spec(), 4);
  Check("after", site, "later");
  EXPECT_EQ("draft", content::EvalJs(copy.get(), "sessionStorage.note"));
  EXPECT_FALSE(Flush(*writer));
  base::ScopedAllowBlockingForTesting allow;
  EXPECT_FALSE(files_->Inspect(directory(), "tab").exists);
  EXPECT_FALSE(files_->Inspect(directory(), "before").exists);
  EXPECT_EQ(1, files_->Inspect(directory(), "duplicate").count);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, CloseAfterHistoryClear) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  ASSERT_TRUE(Flush(*writer));
  const auto id = tab->GetController().GetDefaultSessionStorageNamespace()->id();
  ASSERT_TRUE(HasData(id));
  auto& tabs = TabHistory::Get();
  tabs.ApplyInvalidationPolicy(directory(), InvalidationSource::Request);
  EXPECT_EQ("draft", content::EvalJs(tab.get(), "sessionStorage.note"));
  writer.reset();
  tab.reset();
  base::test::TestFuture<bool> purged;
  tabs.Purge(directory(), "tab", 2, purged.GetCallback());
  ASSERT_TRUE(purged.Get());
  EXPECT_FALSE(HasData(id));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, HistoryClearRemovesStorageOfSleepingTab) {
  Save("tab", site);
  base::test::TestFuture<std::optional<Restore>> read;
  auto& tabs = TabHistory::Get();
  tabs.Read(directory(), "tab", site.spec(), read.GetCallback());
  auto history = read.Take();
  ASSERT_TRUE(history);
  ASSERT_TRUE(HasData(history->storage_id));
  tabs.ApplyInvalidationPolicy(directory(), InvalidationSource::Request);
  EXPECT_FALSE(HasData(history->storage_id));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, TabSavedAgainAfterHistoryClearKeepsStorage) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  auto& tabs = TabHistory::Get();
  tabs.ApplyInvalidationPolicy(directory(), InvalidationSource::Request);
  writer = tabs.Bind(tab.get(), "tab", 2);
  ASSERT_TRUE(Flush(*writer));
  writer.reset();
  tab.reset();
  Check("tab", site, "draft");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, SiteDataRemovalSeparatesEmbeddedStorage) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), content::JsReplace(
      "new Promise(done => { const frame = document.createElement('iframe'); frame.onload = () => done(true);"
      "frame.src = $1; document.body.append(frame); })", other)));
  auto* frame = content::ChildFrameAt(tab.get(), 0);
  ASSERT_TRUE(frame);
  ASSERT_TRUE(content::ExecJs(frame, "sessionStorage.note='embedded'"));
  Save("other", other);
  auto has_embedded = [&] {
    using Usage = std::vector<content::SessionStorageUsageInfo>;
    base::test::TestFuture<const Usage&> usage;
    profile()->GetDefaultStoragePartition()->GetDOMStorageContext()->GetSessionStorageUsage(usage.GetCallback());
    return std::ranges::any_of(usage.Get(), [](const auto& info) { return info.storage_key.IsThirdPartyContext(); });
  };
  ASSERT_TRUE(has_embedded());
  base::test::TestFuture<std::unique_ptr<BrowsingDataModel>> built;
  BrowsingDataModel::BuildFromDisk(profile(), nullptr, built.GetCallback());
  auto model = built.Take();
  base::test::TestFuture<void> unpartitioned;
  model->RemoveUnpartitionedBrowsingData(other.GetHost(), unpartitioned.GetCallback());
  ASSERT_TRUE(unpartitioned.Wait());
  Check("other", other, "");
  EXPECT_TRUE(has_embedded());
  Save("other", other);
  base::test::TestFuture<void> partitioned;
  model->RemovePartitionedBrowsingData(other.GetHost(), net::SchemefulSite(site), partitioned.GetCallback());
  ASSERT_TRUE(partitioned.Wait());
  EXPECT_FALSE(has_embedded());
  Check("other", other, "draft");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, AllSitesExcludesExtensionSessionStorage) {
  extensions::ChromeTestExtensionLoader loader(profile());
  auto extension = loader.LoadExtension(chrome_test_utils::GetTestFilePath(
      base::FilePath("extensions"), base::FilePath("simple_with_file")));
  ASSERT_TRUE(extension);
  auto* page = browser()->GetTabStripModel()->GetActiveWebContents();
  ASSERT_TRUE(content::NavigateToURL(page, extension->GetResourceURL("file.html")));
  ASSERT_TRUE(content::ExecJs(page, "sessionStorage.note='keep'"));
  using Usage = std::vector<content::SessionStorageUsageInfo>;
  base::test::TestFuture<const Usage&> usage;
  profile()->GetDefaultStoragePartition()->GetDOMStorageContext()->GetSessionStorageUsage(usage.GetCallback());
  ASSERT_TRUE(std::ranges::any_of(usage.Get(), [&](const auto& info) {
    return info.storage_key.origin() == extension->origin();
  }));
  Save("tab", site);
  ASSERT_TRUE(Stored("tab", site));
  base::test::TestFuture<std::unique_ptr<BrowsingDataModel>> built;
  BrowsingDataModel::BuildFromDisk(profile(), nullptr, built.GetCallback());
  auto model = built.Take();
  std::set<BrowsingDataModel::DataOwner> owners;
  for (const auto& entry : *model)
    owners.insert(*entry.data_owner);
  EXPECT_FALSE(owners.contains(extension->origin()));
  ASSERT_TRUE(owners.contains(site.GetHost()));
  for (const auto& owner : owners) {
    base::test::TestFuture<void> cleared;
    model->RemoveUnpartitionedBrowsingData(owner, cleared.GetCallback());
    ASSERT_TRUE(cleared.Wait());
  }
  Check("tab", site, "");
  EXPECT_EQ("keep", content::EvalJs(page, "sessionStorage.note"));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, DuplicateAfterSiteListOpened) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  Save("other", other);
  base::test::TestFuture<std::unique_ptr<BrowsingDataModel>> built;
  BrowsingDataModel::BuildFromDisk(profile(), nullptr, built.GetCallback());
  auto model = built.Take();
  auto& tabs = TabHistory::Get();
  tabs.Duplicate(directory(), "tab", "duplicate", site.spec(), 2);
  base::test::TestFuture<void> saved;
  tabs.sequence().Barrier(saved.GetCallback());
  ASSERT_TRUE(saved.Wait());
  ASSERT_TRUE(Stored("duplicate", site));
  base::test::TestFuture<void> cleared;
  model->RemoveUnpartitionedBrowsingData(site.GetHost(), cleared.GetCallback());
  tabs.Duplicate(directory(), "tab", "during", site.spec(), 3);
  ASSERT_TRUE(cleared.Wait());
  Check("duplicate", site, "");
  Check("during", site, "");
  Check("other", other, "draft");
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='new'"));
  tabs.Duplicate(directory(), "tab", "after", site.spec(), 4);
  Check("after", site, "new");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, DuplicateAfterPageInfoOpened) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  auto model = BrowsingDataModel::BuildEmpty(profile()->GetDefaultStoragePartition(), nullptr);
  const auto id = tab->GetController().GetDefaultSessionStorageNamespace()->id();
  ASSERT_TRUE(HasData(id));
  auto key = blink::StorageKey::CreateFirstParty(url::Origin::Create(site));
  model->AddBrowsingData(content::SessionStorageUsageInfo{key, id}, BrowsingDataModel::StorageType::kSessionStorage, 0);
  TabHistory::Get().Duplicate(directory(), "tab", "duplicate", site.spec(), 2);
  base::test::TestFuture<void> cleared;
  model->RemoveBrowsingData(site.GetHost(), cleared.GetCallback());
  ASSERT_TRUE(cleared.Wait());
  Check("duplicate", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, DuplicateAcrossSiteDataClear) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.old='secret'"));
  auto& tabs = TabHistory::Get();
  tabs.ApplyInvalidationPolicy(directory(), InvalidationSource::Notification);
  tabs.Duplicate(directory(), "tab", "before", site.spec(), 2);
  auto* remover = profile()->GetBrowsingDataRemover();
  content::BrowsingDataRemoverCompletionObserver observer(remover);
  remover->RemoveAndReply(base::Time::Now() - base::Hours(1), base::Time::Max(),
      chrome_browsing_data_remover::DATA_TYPE_SITE_DATA,
      content::BrowsingDataRemover::ORIGIN_TYPE_UNPROTECTED_WEB, &observer);
  tabs.Duplicate(directory(), "tab", "during", site.spec(), 3);
  observer.BlockUntilCompletion();
  ASSERT_EQ(0u, observer.failed_data_types());
  for (const auto* item : {"before", "during"}) {
    auto [copy, copy_writer] = Open(item, site);
    EXPECT_EQ(0, content::EvalJs(copy.get(), "sessionStorage.length"));
  }
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='new'"));
  tabs.Duplicate(directory(), "tab", "duplicate", site.spec(), 4);
  auto [copy, copy_writer] = Open("duplicate", site);
  EXPECT_EQ("new", content::EvalJs(copy.get(), "sessionStorage.note"));
  EXPECT_EQ(1, content::EvalJs(copy.get(), "sessionStorage.length"));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, HistoryClearDoesNotRevivePurgedSource) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  auto& tabs = TabHistory::Get();
  base::test::TestFuture<bool> purged;
  tabs.Purge(directory(), "tab", 2, purged.GetCallback());
  tabs.ApplyInvalidationPolicy(directory(), InvalidationSource::Request);
  tabs.Duplicate(directory(), "tab", "duplicate", site.spec(), 3);
  ASSERT_TRUE(purged.Get());
  Check("duplicate", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, DuplicateAcrossHistoryAndSiteDataClear) {
  auto [tab, writer] = Open("tab", other);
  ASSERT_TRUE(content::NavigateToURL(tab.get(), site));
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.old='secret'"));
  ASSERT_TRUE(Flush(*writer));
  auto& tabs = TabHistory::Get();
  tabs.Duplicate(directory(), "tab", "before", site.spec(), 2);
  auto* remover = profile()->GetBrowsingDataRemover();
  content::BrowsingDataRemoverCompletionObserver observer(remover);
  remover->RemoveAndReply(base::Time(), base::Time::Max(),
      chrome_browsing_data_remover::DATA_TYPE_HISTORY | chrome_browsing_data_remover::DATA_TYPE_SITE_DATA,
      content::BrowsingDataRemover::ORIGIN_TYPE_UNPROTECTED_WEB, &observer);
  tabs.Duplicate(directory(), "tab", "during", site.spec(), 3);
  observer.BlockUntilCompletion();
  ASSERT_EQ(0u, observer.failed_data_types());
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='new'"));
  tabs.Duplicate(directory(), "tab", "duplicate", site.spec(), 4);
  for (const auto* item : {"before", "during", "duplicate"}) {
    auto [copy, copy_writer] = Open(item, site);
    EXPECT_EQ("", content::EvalJs(copy.get(), "sessionStorage.old || ''"));
    EXPECT_FALSE(copy->GetController().CanGoBack());
    if (std::string_view(item) == "duplicate")
      EXPECT_EQ("new", content::EvalJs(copy.get(), "sessionStorage.note"));
  }
  base::ScopedAllowBlockingForTesting allow;
  EXPECT_FALSE(files_->Inspect(directory(), "tab").exists);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, DuplicateUnreadableSourceAfterHistoryClear) {
  Save("other", other);
  SetHistoryPermissions("other", 0000);
  auto [tab, writer] = Open("other", other);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='temporary'"));
  auto& tabs = TabHistory::Get();
  tabs.ApplyInvalidationPolicy(directory(), InvalidationSource::Request);
  ASSERT_TRUE(content::NavigateToURL(tab.get(), site));
  ASSERT_TRUE(content::NavigateToURL(tab.get(), other));
  EXPECT_FALSE(Flush(*writer));
  tabs.Duplicate(directory(), "other", "duplicate", other.spec(), 2);
  auto [copy, copy_writer] = Open("duplicate", other);
  EXPECT_EQ("temporary", content::EvalJs(copy.get(), "sessionStorage.note"));
  EXPECT_FALSE(copy->GetController().CanGoBack());
  base::ScopedAllowBlockingForTesting allow;
  EXPECT_FALSE(files_->Inspect(directory(), "other").exists);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, HistoryClearRemovesUnopenedDuplicateOfClearedSource) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  auto& tabs = TabHistory::Get();
  tabs.ApplyInvalidationPolicy(directory(), InvalidationSource::Request);
  tabs.Duplicate(directory(), "tab", "duplicate", site.spec(), 2);
  base::test::TestFuture<std::optional<Restore>> read;
  tabs.Read(directory(), "duplicate", site.spec(), read.GetCallback());
  auto copy = read.Take();
  ASSERT_TRUE(copy);
  ASSERT_TRUE(HasData(copy->storage_id));
  tabs.ApplyInvalidationPolicy(directory(), InvalidationSource::Notification);
  EXPECT_FALSE(HasData(copy->storage_id));
  Check("duplicate", site, "");
  EXPECT_EQ("draft", content::EvalJs(tab.get(), "sessionStorage.note"));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_DuplicateSurvivesSourceRemoval) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  ASSERT_TRUE(Flush(*writer));
  TabHistory::Get().Duplicate(directory(), "tab", "duplicate", site.spec(), 2);
  writer.reset();
  tab.reset();
  base::test::TestFuture<bool> purged;
  TabHistory::Get().Purge(directory(), "tab", 3, purged.GetCallback());
  ASSERT_TRUE(purged.Get());
  EXPECT_TRUE(Stored("duplicate", site));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, DuplicateSurvivesSourceRemoval) {
  Check("duplicate", site, "draft");
  Check("tab", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PurgeUnopenedDuplicate) {
  auto [tab, writer] = Open("tab", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  TabHistory::Get().Duplicate(directory(), "tab", "duplicate", site.spec(), 2);
  base::test::TestFuture<std::optional<Restore>> read;
  TabHistory::Get().Read(directory(), "duplicate", site.spec(), read.GetCallback());
  auto copy = read.Take();
  ASSERT_TRUE(copy);
  ASSERT_TRUE(HasData(copy->storage_id));
  base::test::TestFuture<bool> purged;
  TabHistory::Get().Purge(directory(), "duplicate", 3, purged.GetCallback());
  ASSERT_TRUE(purged.Get());
  EXPECT_FALSE(HasData(copy->storage_id));
  Check("duplicate", site, "");
  EXPECT_EQ("draft", content::EvalJs(tab.get(), "sessionStorage.note"));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_ClearUnopenedDuplicate) {
  Save("tab", site);
  Save("other", other);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ClearUnopenedDuplicate) {
  auto [tab, writer] = Open("source", site);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
  TabHistory::Get().Duplicate(directory(), "source", "duplicate", site.spec(), 2);
  ASSERT_TRUE(Flush(*writer));
  ASSERT_TRUE(Stored("duplicate", site));
  writer.reset();
  tab.reset();
  Clear(true);
  auto [copy, copy_writer] = Open("duplicate", site);
  EXPECT_TRUE(HasData(copy->GetController().GetDefaultSessionStorageNamespace()->id()));
  EXPECT_EQ("", content::EvalJs(copy.get(), "sessionStorage.note || ''"));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, DuplicateOnlyLiveSourceInSameProfile) {
  Save("tab", site);
  TabHistory::Get().Duplicate(directory(), "tab", "unloaded", site.spec(), 2);
  Check("unloaded", site, "");
  auto [tab, writer] = Open("tab", site);
  TabHistory::Get().Duplicate("Other", "tab", "duplicate", site.spec(), 2);
  Check("duplicate", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, CloseAndReopen) {
  Save("tab", site);
  auto [tab, writer] = Open("tab", site);
  EXPECT_EQ("draft", content::EvalJs(tab.get(), "sessionStorage.note"));
  sessions::ContentPlatformSpecificTabData historical(tab.get());
  EXPECT_FALSE(historical.session_storage_namespace());
  writer.reset();
  tab.reset();
  areas().Purge("tab", 2);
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
  SetHistoryPermissions("other", 0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, RetryUnreadableHistory) {
  Check("tab", site, "draft");
  SetHistoryPermissions("other", 0600);
  Check("other", other, "draft");
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_ReopenAfterAccessReturns) {
  Save("other", other);
  SetHistoryPermissions("other", 0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ReopenAfterAccessReturns) {
  Check("other", other, "");
  SetHistoryPermissions("other", 0600);
  auto [tab, writer] = Open("other", other);
  EXPECT_EQ("draft", content::EvalJs(tab.get(), "sessionStorage.note || ''"));
  EXPECT_TRUE(Flush(*writer));
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_CloseUnreadableWithWindow) {
  Save("other", other);
  SetHistoryPermissions("other", 0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, CloseUnreadableWithWindow) {
  auto [tab, writer] = Open("other", other);
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='temporary'"));
  const auto id = tab->GetController().GetDefaultSessionStorageNamespace()->id();
  ASSERT_TRUE(HasData(id));
  auto* strip = browser()->GetTabStripModel();
  strip->AppendWebContents(std::move(tab), false);
  tab = strip->DetachWebContentsAtForInsertion(strip->count() - 1);
  tab.reset();
  areas().Purge("other", 2);
  EXPECT_FALSE(HasData(id));
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ClearAfterUnreadableOpen) {
  Save("other", other);
  SetHistoryPermissions("other", 0000);
  auto [tab, writer] = Open("other", other);
  TabHistory::Get().ApplyInvalidationPolicy(directory(), InvalidationSource::Request);
  base::test::TestFuture<bool> cleared;
  CheckDeletionBarrier(directory(), cleared.GetCallback());
  ASSERT_TRUE(cleared.Get());
  ASSERT_TRUE(content::NavigateToURL(tab.get(), site));
  EXPECT_FALSE(Flush(*writer));
  base::ScopedAllowBlockingForTesting allow;
  EXPECT_FALSE(files_->Inspect(directory(), "other").exists);
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_PurgeBeforeRetry) {
  Save("other", other);
  SetHistoryPermissions("other", 0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PurgeBeforeRetry) {
  SetHistoryPermissions("other", 0600);
  areas().Purge("other", 2);
  Check("other", other, "");
}

IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_PRE_UnreadableHistory) {
  Save("tab", site);
  Save("closed", site);
  Save("moving", other);
  Save("other", other);
  SetHistoryPermissions("other", 0000);
  auto [tab, writer] = Open("pinned", site);
  ASSERT_TRUE(content::NavigateToURL(tab.get(), other));
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='original'"));
  ASSERT_TRUE(Flush(*writer));
  SetHistoryPermissions("pinned", 0000);
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_UnreadableHistory) {
  Check("tab", site, "draft");
  EXPECT_TRUE(Stored("closed", site));
  Check("other", other, "");
  SetHistoryPermissions("other", 0600);
  auto [tab, writer] = Open("pinned", other);
  EXPECT_EQ("", content::EvalJs(tab.get(), "sessionStorage.note || ''"));
  ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='temporary'"));
  TabHistory::Get().Duplicate(directory(), "pinned", "duplicate", other.spec(), 2);
  Check("duplicate", other, "temporary");
  SetHistoryPermissions("pinned", 0600);
  EXPECT_FALSE(Flush(*writer));
  ASSERT_TRUE(content::NavigateToURL(tab.get(), site));
  EXPECT_FALSE(Flush(*writer));

  SetHistoryPermissions("moving", 0000);
  auto [moving, next] = Open("moving", other);
  EXPECT_EQ("", content::EvalJs(moving.get(), "sessionStorage.note || ''"));
  ASSERT_TRUE(content::NavigateToURL(moving.get(), site));
  ASSERT_TRUE(content::ExecJs(moving.get(), "sessionStorage.note='new'"));
  SetHistoryPermissions("moving", 0600);
  EXPECT_TRUE(Flush(*next));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, UnreadableHistory) {
  Check("other", other, "draft");
  auto [tab, writer] = Open("pinned", other);
  EXPECT_EQ("original", content::EvalJs(tab.get(), "sessionStorage.note"));
  ASSERT_TRUE(content::HistoryGoBack(tab.get()));
  EXPECT_EQ(site, tab->GetLastCommittedURL());
  auto [moving, next] = Open("moving", site);
  EXPECT_EQ("new", content::EvalJs(moving.get(), "sessionStorage.note"));
  ASSERT_TRUE(content::HistoryGoBack(moving.get()));
  EXPECT_EQ(other, moving->GetLastCommittedURL());
  EXPECT_FALSE(Stored("closed", site));
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, ClearDuringStartup) {
  Save("tab", site);
  areas().Shutdown();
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
  auto [tab, writer] = Open("tab", site);
  EXPECT_EQ("", content::EvalJs(tab.get(), "sessionStorage.note || ''"));
  EXPECT_TRUE(writer->fenced());
  auto [fresh, next] = Open("other", other);
  EXPECT_EQ("", content::EvalJs(fresh.get(), "sessionStorage.note || ''"));
  EXPECT_FALSE(next->fenced());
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
    EXPECT_FALSE(areas().Acquire(late, "tab", *history));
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
