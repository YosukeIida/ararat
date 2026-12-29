// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/browser/webkit_cdm.{h,cc}.
// Changes: the CDM never holds the page; the browser names the sessions; a session
// names the key request it answers, which must be of the current load; only "skd", and
// no server certificate; sizes, counts and the order of calls are checked; in a recorded
// run, a call that fails ends every document.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_CDM_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_CDM_H_

#include <cstdint>
#include <map>
#include <string>
#include <string_view>
#include <vector>

#include "base/memory/raw_ref.h"
#include "base/unguessable_token.h"
#include "base/values.h"
#include "media/mojo/mojom/content_decryption_module.mojom.h"
#include "mojo/public/cpp/bindings/associated_remote.h"
#include "mojo/public/cpp/bindings/receiver.h"

namespace ararat {

class ProtectedMediaDocument;

class ProtectedMediaCdm : public media::mojom::ContentDecryptionModule {
 public:
  ProtectedMediaCdm(
      ProtectedMediaDocument& document,
      const base::UnguessableToken& id,
      mojo::PendingReceiver<media::mojom::ContentDecryptionModule> receiver);
  ~ProtectedMediaCdm() override;

  bool HasSession(const std::string& session) const;
  uint32_t KeyRequestOf(const std::string& session) const;
  void CloseSessions();
  void OnPageMessage(std::string_view op,
                     const std::string& session,
                     const base::DictValue& message);

  void SetClient(
      mojo::PendingAssociatedRemote<media::mojom::ContentDecryptionModuleClient>
          client) override;
  void SetServerCertificate(const std::vector<uint8_t>& certificate,
                            SetServerCertificateCallback callback) override;
  void GetStatusForPolicy(media::HdcpVersion min_hdcp_version,
                          GetStatusForPolicyCallback callback) override;
  void CreateSessionAndGenerateRequest(
      media::CdmSessionType session_type,
      media::EmeInitDataType init_data_type,
      const std::vector<uint8_t>& init_data,
      CreateSessionAndGenerateRequestCallback callback) override;
  void LoadSession(media::CdmSessionType session_type,
                   const std::string& session_id,
                   LoadSessionCallback callback) override;
  void UpdateSession(const std::string& session_id,
                     const std::vector<uint8_t>& response,
                     UpdateSessionCallback callback) override;
  void CloseSession(const std::string& session_id,
                    CloseSessionCallback callback) override;
  void RemoveSession(const std::string& session_id,
                     RemoveSessionCallback callback) override;

 private:
  struct Session {
    uint32_t key_request;
    bool created = false;
  };

  const raw_ref<ProtectedMediaDocument> document_;
  const base::UnguessableToken id_;
  mojo::Receiver<media::mojom::ContentDecryptionModule> receiver_;
  mojo::AssociatedRemote<media::mojom::ContentDecryptionModuleClient> client_;
  std::map<std::string, Session> sessions_;
};

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_CDM_H_
