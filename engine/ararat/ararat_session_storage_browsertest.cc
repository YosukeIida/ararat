#include "ararat/core/ararat_session_storage.h"
#include "ararat/core/ararat_hooks.h"
#include "base/test/bind.h"
#include "base/test/scoped_feature_list.h"
#include "base/threading/thread_restrictions.h"
#include "chrome/browser/browsing_data/chrome_browsing_data_remover_constants.h"
#include "chrome/browser/profiles/profile.h"
#include "chrome/browser/ui/browser_window/public/browser_window_interface.h"
#include "chrome/test/base/in_process_browser_test.h"
#include "content/public/browser/browsing_data_filter_builder.h"
#include "content/public/browser/browsing_data_remover.h"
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
    areas_.Restore(profile(), files_->SessionIds(directory(), {{"tab", site.spec()}, {"other", other.spec()}}));
  }
  void TearDownOnMainThread() override {
    areas_.Shutdown();
    interceptor_.reset();
  }
  Profile* profile() { return browser()->GetProfile(); }
  std::string directory() { return profile()->GetPath().BaseName().value(); }

  std::unique_ptr<content::WebContents> Open(const std::string& item, const GURL& url) {
    std::string id;
    {
      base::ScopedAllowBlockingForTesting allow;
      if (auto history = files_->Read(directory(), item, url.spec())) id = history->storage_id;
    }
    auto handle = areas_.Acquire(item, id);
    auto tab = content::WebContents::CreateWithSessionStorage(
        content::WebContents::CreateParams(profile()),
        content::CreateMapWithDefaultSessionStorageNamespace(profile(), handle));
    EXPECT_TRUE(content::NavigateToURL(tab.get(), url));
    areas_.Track(item, 1, tab.get());
    return tab;
  }
  void Save(const std::string& item, const GURL& url) {
    auto tab = Open(item, url);
    ASSERT_TRUE(content::ExecJs(tab.get(), "sessionStorage.note='draft'"));
    Restore history;
    history.url = url.spec();
    history.selected = 0;
    history.entries.emplace_back();
    history.storage_id = tab->GetController().GetDefaultSessionStorageNamespace()->id();
    base::ScopedAllowBlockingForTesting allow;
    ASSERT_TRUE(files_->WriteCurrent(directory(), item, 1, history));
  }
  void Check(const std::string& item, const GURL& url, const std::string& value) {
    auto tab = Open(item, url);
    EXPECT_EQ(value, content::EvalJs(tab.get(), "sessionStorage.note || ''"));
  }
  void Clear(bool filtered) {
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
  }

  const GURL site{"https://example.test/"};
  const GURL other{"https://other.test/"};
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
  const auto id = tab->GetController().GetDefaultSessionStorageNamespace()->id();
  EXPECT_FALSE(areas_.Acquire("tab", id));
  EXPECT_FALSE(areas_.Acquire("duplicate", id));
  Check("duplicate", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, CloseAndReopen) {
  Save("tab", site);
  Check("tab", site, "draft");
  areas_.Purge("tab", 2);
  Check("tab", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, PRE_NewWindow) {
  Save("tab", site);
  g_ararat_restore_session_data = [] { return false; };
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, NewWindow) {
  Check("tab", site, "");
}
IN_PROC_BROWSER_TEST_F(AraratSessionStorageTest, Private) {
  Save("tab", site);
  auto* otr = profile()->GetPrimaryOTRProfile(true);
  SessionAreas private_areas;
  base::ScopedAllowBlockingForTesting allow;
  auto ids = files_->SessionIds(directory(), {{"tab", site.spec()}});
  ASSERT_TRUE(ids.contains("tab"));
  private_areas.Restore(otr, ids);
  EXPECT_FALSE(private_areas.Acquire("tab", ids.at("tab").first));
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
