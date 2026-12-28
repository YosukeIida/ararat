// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_cdm.{h,cc} and
// unpackLegacyRequest() of webkit_player.html.
// Changes: see the header.

#include "ararat/core/ararat_protected_media_cdm.h"

#include <memory>
#include <optional>
#include <utility>

#include "ararat/core/ararat_protected_media_host.h"
#include "ararat/core/ararat_protected_media_record.h"
#include "ararat/core/ararat_protected_media_sites.h"
#include "base/base64.h"
#include "base/containers/span_reader.h"
#include "base/containers/to_vector.h"
#include "base/functional/bind.h"
#include "base/strings/strcat.h"
#include "base/strings/string_util.h"
#include "base/strings/string_view_util.h"
#include "media/base/cdm_key_information.h"
#include "media/base/cdm_promise.h"
#include "media/base/content_decryption_module.h"
#include "media/base/eme_constants.h"
#include "media/base/limits.h"

namespace ararat {
namespace {

using Exception = media::CdmPromise::Exception;

constexpr size_t kMaxSessions = 64;

struct SessionRequest {
  uint32_t key_request;
  std::string key_system;
  std::string type;
  base::span<const uint8_t> data;
};

media::mojom::CdmPromiseResultPtr Success() {
  return media::mojom::CdmPromiseResult::New(
      true, Exception::NOT_SUPPORTED_ERROR, 0, std::string());
}

media::mojom::CdmPromiseResultPtr Failure(Exception exception) {
  return media::mojom::CdmPromiseResult::New(false, exception, 0,
                                             "Ararat protected media");
}

std::optional<std::string> ReadString(base::SpanReader<const uint8_t>& reader) {
  uint32_t size = 0;
  base::span<const uint8_t> bytes;
  if (!reader.ReadU32BigEndian(size) || !reader.ReadInto(size, bytes) ||
      !base::IsStringUTF8(base::as_string_view(bytes))) {
    return std::nullopt;
  }
  return std::string(base::as_string_view(bytes));
}

std::optional<SessionRequest> Unpack(base::span<const uint8_t> bytes) {
  base::SpanReader<const uint8_t> reader(bytes);
  base::span<const uint8_t> magic;
  uint32_t key_request = 0;
  if (!reader.ReadInto(4u, magic) || base::as_string_view(magic) != "cpsk" ||
      !reader.ReadU32BigEndian(key_request)) {
    return std::nullopt;
  }
  std::optional<std::string> key_system = ReadString(reader);
  std::optional<std::string> type = ReadString(reader);
  if (!key_system || !type ||
      !(key_system == kFairPlayKeySystem ||
        base::StartsWith(*key_system, base::StrCat({kFairPlayKeySystem, "."})))) {
    return std::nullopt;
  }
  return SessionRequest(key_request, std::move(*key_system), std::move(*type),
                        reader.remaining_span());
}

void StopUnless(bool done, std::string_view why) {
  if (auto* record = ProtectedMediaRecord::Get(); record && !done) {
    record->Fail(why);
  }
}

}  // namespace

ProtectedMediaCdm::ProtectedMediaCdm(
    ProtectedMediaDocument& document,
    const base::UnguessableToken& id,
    mojo::PendingReceiver<media::mojom::ContentDecryptionModule> receiver)
    : document_(document), id_(id), receiver_(this, std::move(receiver)) {
  receiver_.set_disconnect_handler(
      base::BindOnce(&ProtectedMediaDocument::RemoveCdm,
                     base::Unretained(&document), id));
}

ProtectedMediaCdm::~ProtectedMediaCdm() = default;

bool ProtectedMediaCdm::HasSession(const std::string& session) const {
  auto it = sessions_.find(session);
  return it != sessions_.end() && it->second.created;
}

uint32_t ProtectedMediaCdm::KeyRequestOf(const std::string& session) const {
  return sessions_.at(session).key_request;
}

void ProtectedMediaCdm::CloseSessions() {
  for (const auto& [session, state] : std::exchange(sessions_, {})) {
    client_->OnSessionClosed(session,
                             media::CdmSessionClosedReason::kInternalError);
  }
}

void ProtectedMediaCdm::OnPageMessage(std::string_view op,
                                      const std::string& session,
                                      const base::DictValue& message) {
  if (op == "message") {
    const std::string* data = message.FindString("data");
    if (std::optional<std::vector<uint8_t>> bytes =
            data ? base::Base64Decode(*data) : std::nullopt) {
      if (auto* record = ProtectedMediaRecord::Get()) {
        record->Add("key-message", {{"bytes", bytes->size()}});
      }
      client_->OnSessionMessage(
          session, media::CdmMessageType::LICENSE_REQUEST, *bytes);
    }
  } else if (op == "keys") {
    const std::optional<bool> usable = message.FindBool("usable");
    if (!usable) {
      return;
    }
    std::vector<std::unique_ptr<media::CdmKeyInformation>> keys;
    keys.push_back(std::make_unique<media::CdmKeyInformation>(
        base::ToVector(base::as_byte_span(session)),
        *usable ? media::CdmKeyInformation::USABLE
                : media::CdmKeyInformation::INTERNAL_ERROR,
        0));
    client_->OnSessionKeysChange(session, *usable, std::move(keys));
  } else if (op == "closed") {
    sessions_.erase(session);
    client_->OnSessionClosed(session, media::CdmSessionClosedReason::kClose);
  }
}

void ProtectedMediaCdm::SetClient(
    mojo::PendingAssociatedRemote<media::mojom::ContentDecryptionModuleClient>
        client) {
  if (!client_) {
    client_.Bind(std::move(client));
  }
}

void ProtectedMediaCdm::SetServerCertificate(
    const std::vector<uint8_t>& certificate,
    SetServerCertificateCallback callback) {
  std::move(callback).Run(Failure(Exception::NOT_SUPPORTED_ERROR));
}

void ProtectedMediaCdm::GetStatusForPolicy(
    media::HdcpVersion min_hdcp_version,
    GetStatusForPolicyCallback callback) {
  std::move(callback).Run(Failure(Exception::NOT_SUPPORTED_ERROR),
                          media::CdmKeyInformation::INTERNAL_ERROR);
}

void ProtectedMediaCdm::CreateSessionAndGenerateRequest(
    media::CdmSessionType session_type,
    media::EmeInitDataType init_data_type,
    const std::vector<uint8_t>& init_data,
    CreateSessionAndGenerateRequestCallback answer) {
  auto callback = base::BindOnce(
      [](CreateSessionAndGenerateRequestCallback answer,
         media::mojom::CdmPromiseResultPtr result, const std::string& session) {
        const bool done = result->success;
        std::move(answer).Run(std::move(result), session);
        StopUnless(done, "session");
      },
      std::move(answer));
  if (session_type != media::CdmSessionType::kTemporary ||
      init_data_type != media::EmeInitDataType::SKD) {
    std::move(callback).Run(Failure(Exception::NOT_SUPPORTED_ERROR), "");
    return;
  }
  const std::optional<SessionRequest> request =
      init_data.size() <= media::limits::kMaxInitDataLength
          ? Unpack(init_data)
          : std::nullopt;
  if (!request) {
    std::move(callback).Run(Failure(Exception::TYPE_ERROR), "");
    return;
  }
  if (!client_) {
    std::move(callback).Run(Failure(Exception::INVALID_STATE_ERROR), "");
    return;
  }
  if (sessions_.size() >= kMaxSessions ||
      !document_->HasRoomFor(init_data.size())) {
    std::move(callback).Run(Failure(Exception::QUOTA_EXCEEDED_ERROR), "");
    return;
  }
  const bool answers =
      document_->TakeKeyRequest(request->key_request, request->data);
  auto* record = ProtectedMediaRecord::Get();
  if (record) {
    record->Add("session", {{"key-request", request->key_request},
                            {"bytes", request->data.size()},
                            {"starts-with-request", answers}});
  }
  if (!answers) {
    std::move(callback).Run(Failure(Exception::INVALID_STATE_ERROR), "");
    return;
  }
  if (record && !record->TakeSession()) {
    record->Fail("session-limit");
    std::move(callback).Run(Failure(Exception::QUOTA_EXCEEDED_ERROR), "");
    return;
  }
  const std::string session = document_->NextSessionId();
  sessions_.emplace(session, Session(request->key_request));
  document_->Request(
      base::DictValue()
          .Set("op", "create")
          .Set("cdm", id_.ToString())
          .Set("session", session)
          .Set("keySystem", request->key_system)
          .Set("type", request->type)
          .Set("data", base::Base64Encode(request->data)),
      init_data.size(), id_,
      base::BindOnce(
          [](ProtectedMediaCdm* cdm, std::string session,
             CreateSessionAndGenerateRequestCallback callback, bool done) {
            if (done) {
              cdm->sessions_.at(session).created = true;
              std::move(callback).Run(Success(), session);
              return;
            }
            cdm->sessions_.erase(session);
            cdm->document_->Post(
                base::DictValue().Set("op", "close").Set("session", session));
            std::move(callback).Run(Failure(Exception::INVALID_STATE_ERROR),
                                    "");
          },
          base::Unretained(this), session, std::move(callback)));
}

void ProtectedMediaCdm::LoadSession(media::CdmSessionType session_type,
                                    const std::string& session_id,
                                    LoadSessionCallback callback) {
  std::move(callback).Run(Failure(Exception::NOT_SUPPORTED_ERROR), "");
}

void ProtectedMediaCdm::UpdateSession(const std::string& session_id,
                                      const std::vector<uint8_t>& response,
                                      UpdateSessionCallback answer) {
  auto callback = base::BindOnce(
      [](UpdateSessionCallback answer,
         media::mojom::CdmPromiseResultPtr result) {
        const bool done = result->success;
        std::move(answer).Run(std::move(result));
        StopUnless(done, "update");
      },
      std::move(answer));
  if (!HasSession(session_id)) {
    std::move(callback).Run(Failure(Exception::INVALID_STATE_ERROR));
    return;
  }
  if (response.empty() ||
      response.size() > media::limits::kMaxSessionResponseLength) {
    std::move(callback).Run(Failure(Exception::TYPE_ERROR));
    return;
  }
  if (auto* record = ProtectedMediaRecord::Get()) {
    record->Add("key-response", {{"bytes", response.size()}});
  }
  document_->Request(
      base::DictValue()
          .Set("op", "update")
          .Set("session", session_id)
          .Set("data", base::Base64Encode(response)),
      response.size(), id_,
      base::BindOnce(
          [](UpdateSessionCallback callback, bool done) {
            std::move(callback).Run(
                done ? Success() : Failure(Exception::INVALID_STATE_ERROR));
          },
          std::move(callback)));
}

void ProtectedMediaCdm::CloseSession(const std::string& session_id,
                                     CloseSessionCallback callback) {
  if (HasSession(session_id)) {
    sessions_.erase(session_id);
    document_->Post(
        base::DictValue().Set("op", "close").Set("session", session_id));
    client_->OnSessionClosed(session_id,
                             media::CdmSessionClosedReason::kClose);
  }
  std::move(callback).Run(Success());
}

void ProtectedMediaCdm::RemoveSession(const std::string& session_id,
                                      RemoveSessionCallback callback) {
  std::move(callback).Run(Failure(Exception::NOT_SUPPORTED_ERROR));
}

}  // namespace ararat
