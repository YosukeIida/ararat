#ifndef ARARAT_CORE_ARARAT_PROTECTED_MEDIA_STORE_H_
#define ARARAT_CORE_ARARAT_PROTECTED_MEDIA_STORE_H_

#import <Foundation/Foundation.h>

#include "ararat/core/ararat_protected_media_page.h"
#include "base/files/file_path.h"

namespace ararat {

inline constexpr char kMediaStores[] = "ararat.protected_media";
bool HasMediaStores();
void PrepareMediaStores(NSString* pending);
void AfterMediaRecovery(dispatch_block_t ready);
void ClearPlaybackData(void (^done)(bool));
void DeleteProfileMedia(const base::FilePath& path, bool finish, void (^done)(bool));
std::unique_ptr<ProtectedMediaPage> OpenMediaPage(content::BrowserContext* context,
                                                  ProtectedMediaPage::Client* client);
bool MediaStoreCheckEnabled();
Class MediaStoreCheckWebKit();
void CheckMediaStoreArguments(int argc, const char** argv, const std::string& temp_dir);
bool CheckMediaStore(NSString* step);
void MediaStoreCheckpoint(std::string_view step);

}

#endif
