#ifndef ARARAT_CORE_ARARAT_PROFILE_ACCESS_H_
#define ARARAT_CORE_ARARAT_PROFILE_ACCESS_H_

#include "base/files/file_path.h"

extern bool (*g_ararat_forbid_profile_creation)(const base::FilePath&);
extern bool (*g_ararat_forbid_profile_window)(const base::FilePath&);

bool AraratProfileDeletionCommitted(const base::FilePath& directory);

inline bool AraratProfileBlocked(const base::FilePath& directory) {
  return g_ararat_forbid_profile_window && g_ararat_forbid_profile_window(directory);
}

#endif
