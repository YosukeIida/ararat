#ifndef ARARAT_CORE_ARARAT_PROFILE_DELETION_H_
#define ARARAT_CORE_ARARAT_PROFILE_DELETION_H_

#include <optional>
#include <string>

#import "ararat/core/public/AraratHostAPI.h"
#include "base/files/file_path.h"
#include "base/values.h"

std::string AraratDirectoryIdentity(const base::FilePath& path);
std::optional<base::DictValue> AraratReadLocalState(const base::FilePath& user_data);
id<ARProfileDeletionAPI> AraratProfileDeletionEngine();
void AraratScheduleStartupCompletionForPendingDeletion();
void AraratReleaseProfileHosts(NSString* directory, NSString* fallback);
void AraratRestoreProfilePresentation();
class BrowserWindowInterface;
void AraratShowProfileForUnload(BrowserWindowInterface* browser);

#endif
