#ifndef ARARAT_PUBLIC_ARARAT_ENGINE_H_
#define ARARAT_PUBLIC_ARARAT_ENGINE_H_

#include <stdbool.h>

// The engine's C entry points, for launchers outside the engine tree. The
// exported definitions carry default visibility in ararat_main.mm; the names
// are listed in both ararat.exports and the link patch's framework.order additions.

#ifdef __cplusplus
extern "C" {
#endif

#ifdef __BLOCKS__
typedef void (^AraratContinueQuit)(void);
#else
typedef void* AraratContinueQuit;
#endif

typedef enum AraratHostKind {
  AraratHostNormal,
  AraratHostPopup,
  AraratHostExtensionPopup,
  AraratHostDevTools,
} AraratHostKind;

// The callbacks the engine calls on its own stages; any function may be null.
typedef struct AraratCallbacks {
  bool spotify_playback;
  void (*prepare_profiles)(void* ctx, void* engine, const char* user_data);
  bool (*restore_session_data)(void);
  void* (*session_storage_rows)(const char* profile);
  bool (*is_in_today)(const char* item);
  void (*started)(void* ctx);
  void (*will_shut_down)(void* ctx);
  bool (*reopen)(void* ctx, bool has_visible_windows);
  void* (*create_host)(void* ctx, AraratHostKind kind, bool off_the_record, void* profile, const char* profile_name, int x, int y, int width, int height);
  void (*open_urls)(void* ctx, void* urls);
  void (*open_passwords)(void* ctx, void* window, const char* profile);
  bool (*confirm_quit)(void* ctx, bool powering_off, bool shortcut,
                       bool is_repeat, AraratContinueQuit continue_quit);
  void* ctx;
} AraratCallbacks;

// Runs the browser process with the engine's main delegate. Helpers must not
// call this: they run the stock ChromeMain.
enum { ARARAT_SAFE_STORAGE_UNAVAILABLE = 44 };
int AraratMain(int argc, const char** argv, const AraratCallbacks* callbacks);

typedef enum AraratQuitReason {
  AraratQuitStartupFailure = 1,
  AraratQuitCheck = 2,
  AraratQuitMeasurement = 3,
} AraratQuitReason;

// Posts the engine's own exit to the UI thread; callable from anywhere.
void AraratQuit(AraratQuitReason reason);

#ifdef __cplusplus
}  // extern "C"
#endif

#endif  // ARARAT_PUBLIC_ARARAT_ENGINE_H_
