#include "ararat/core/ararat_protected_media_fake_page.h"

#include <algorithm>
#include <memory>
#include <optional>
#include <utility>

#include "base/base64.h"
#include "base/check.h"
#include "base/functional/bind.h"
#include "base/json/json_reader.h"
#include "base/json/json_writer.h"
#include "base/strings/strcat.h"
#include "base/strings/string_number_conversions.h"
#include "base/task/sequenced_task_runner.h"

namespace ararat {

class FakeProtectedMediaPages::Page : public ProtectedMediaPage {
 public:
  Page(FakeProtectedMediaPages& pages, Client* client)
      : pages_(pages), client_(client) {
    pages_->page_ = this;
    ++pages_->created_;
    if (pages_->ready_at_once) {
      Later(&Client::OnPageReady);
    }
  }
  ~Page() override { pages_->page_ = nullptr; }

  void Post(const std::string& json) override { pages_->Received(json); }
  void AnswerSegment(int task, std::optional<std::string> bytes) override {}

  void Later(void (Client::*method)()) {
    base::SequencedTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(
                       [](base::WeakPtr<Page> page, void (Client::*method)()) {
                         if (page) {
                           (page->client_.get()->*method)();
                         }
                       },
                       weak_factory_.GetWeakPtr(), method));
  }

  void Message(std::string json) {
    base::SequencedTaskRunner::GetCurrentDefault()->PostTask(
        FROM_HERE, base::BindOnce(
                       [](base::WeakPtr<Page> page, std::string json) {
                         if (page) {
                           page->client_->OnPageMessage(json);
                         }
                       },
                       weak_factory_.GetWeakPtr(), std::move(json)));
  }

 private:
  const raw_ref<FakeProtectedMediaPages> pages_;
  const raw_ptr<Client> client_;
  base::WeakPtrFactory<Page> weak_factory_{this};
};

FakeProtectedMediaPages::FakeProtectedMediaPages() = default;

FakeProtectedMediaPages::~FakeProtectedMediaPages() {
  Uninstall();
}

void FakeProtectedMediaPages::Install() {
  SetProtectedMediaPageFactory(base::BindRepeating(
      [](FakeProtectedMediaPages* pages, content::BrowserContext*,
         ProtectedMediaPage::Client* client) { return pages->Create(client); },
      base::Unretained(this)));
}

std::unique_ptr<ProtectedMediaPage> FakeProtectedMediaPages::Create(
    ProtectedMediaPage::Client* client) {
  return std::make_unique<Page>(*this, client);
}

void FakeProtectedMediaPages::Uninstall() {
  SetProtectedMediaPageFactory({});
}

void FakeProtectedMediaPages::MakeReady() {
  page_->Later(&ProtectedMediaPage::Client::OnPageReady);
}

void FakeProtectedMediaPages::Crash() {
  page_->Later(&ProtectedMediaPage::Client::OnPageTerminated);
}

void FakeProtectedMediaPages::Send(base::DictValue message) {
  if (!message.contains("generation")) {
    message.Set("generation", generation_);
  }
  SendRaw(base::WriteJson(message).value());
}

void FakeProtectedMediaPages::SendRaw(std::string json) {
  page_->Message(std::move(json));
}

int FakeProtectedMediaPages::Count(std::string_view op) const {
  return std::ranges::count_if(messages_, [op](const base::DictValue& message) {
    return *message.FindString("op") == op;
  });
}

const base::DictValue& FakeProtectedMediaPages::Last(
    std::string_view op) const {
  for (auto it = messages_.rbegin(); it != messages_.rend(); ++it) {
    if (*it->FindString("op") == op) {
      return *it;
    }
  }
  static const base::DictValue empty;
  return empty;
}

void FakeProtectedMediaPages::Received(const std::string& json) {
  std::optional<base::DictValue> message =
      base::JSONReader::ReadDict(json, base::JSON_PARSE_RFC);
  CHECK(message);
  generation_ = message->FindInt("generation").value();
  messages_.push_back(message->Clone());
  if (!silent.contains(*message->FindString("op"))) {
    Answer(*message);
  }
}

void FakeProtectedMediaPages::Answer(const base::DictValue& message) {
  const std::string& op = *message.FindString("op");
  const std::string* session = message.FindString("session");
  if (message.contains("seq")) {
    Send(base::DictValue()
             .Set("op", "reply")
             .Set("seq", message.FindInt("seq").value())
             .Set("ok", true));
  }
  if (op == "load") {
    Send(base::DictValue().Set("op", "state").Set("time", 0.0).Set("rate", 0.0)
             .Set("enough", true).Set("duration", 30.0));
    Send(base::DictValue().Set("op", "needkey").Set(
        "data",
        base::Base64Encode(
            key.empty() ? base::StrCat({"skd://key-",
                                        base::NumberToString(generation_)})
                        : key)));
  } else if (op == "seek") {
    Send(base::DictValue()
             .Set("op", "state")
             .Set("time", message.FindDouble("time").value())
             .Set("rate", 0.0)
             .Set("enough", true));
  } else if (op == "rate") {
    Send(base::DictValue()
             .Set("op", "state")
             .Set("time", 0.0)
             .Set("rate", message.FindDouble("rate").value())
             .Set("enough", true));
  } else if (op == "create") {
    Send(base::DictValue()
             .Set("op", "message")
             .Set("session", *session)
             .Set("data", base::Base64Encode(base::StrCat(
                              {"spc-", base::NumberToString(++spc_)}))));
  } else if (op == "update") {
    Send(base::DictValue().Set("op", "keys").Set("session", *session).Set(
        "usable", true));
  }
}

}  // namespace ararat
