#ifndef ARARAT_CORE_ARARAT_PROFILE_DELETION_H_
#define ARARAT_CORE_ARARAT_PROFILE_DELETION_H_

#import "ararat/core/public/AraratHostAPI.h"

id<ARProfileDeletionAPI> AraratProfileDeletionEngine();
void AraratScheduleStartupCompletionForPendingDeletion();
void AraratReleaseProfileHosts(NSString* directory, NSString* fallback);
void AraratRestoreProfilePresentation();
class BrowserWindowInterface;
void AraratShowProfileForUnload(BrowserWindowInterface* browser);

#endif
