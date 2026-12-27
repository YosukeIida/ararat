#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_FAKE_PAGE_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_FAKE_PAGE_H_

#include <memory>
#include <set>
#include <string>
#include <string_view>
#include <vector>

#include "ararat/core/ararat_protected_media_page.h"
#include "base/memory/raw_ptr.h"
#include "base/memory/weak_ptr.h"
#include "base/values.h"

namespace ararat {

class FakeProtectedMediaPages {
 public:
  FakeProtectedMediaPages();
  ~FakeProtectedMediaPages();

  void Install();
  void Uninstall();
  std::unique_ptr<ProtectedMediaPage> Create(ProtectedMediaPage::Client* client);

  void MakeReady();
  void Send(base::DictValue message);
  void SendRaw(std::string json);
  void Crash();

  int Count(std::string_view op) const;
  const base::DictValue& Last(std::string_view op) const;
  int generation() const { return generation_; }
  int created() const { return created_; }
  bool alive() const { return page_; }

  bool ready_at_once = true;
  std::string key;
  std::set<std::string, std::less<>> silent;

 private:
  class Page;

  void Received(const std::string& json);
  void Answer(const base::DictValue& message);

  std::vector<base::DictValue> messages_;
  raw_ptr<Page> page_ = nullptr;
  int created_ = 0;
  int generation_ = 0;
  int spc_ = 0;
};

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_FAKE_PAGE_H_
