// Copyright 2026 The Compass Authors. BSD-3-Clause; see third_party/compass/LICENSE.
// Derived from Compass 647cb87e, media/webkit/renderer/webkit_renderer_hooks.{h,cc},
// webkit_cdm_factory.{h,cc}, fairplay_key_system_info.{h,cc} and safari_page.{h,cc}.
// Changes: the browser decides per document, not the user agent; the key systems ask
// again at each use, so a reused frame gets its own back; what the page asks for can
// be recorded.

#ifndef ARARAT_ARARAT_PROTECTED_MEDIA_RENDERER_H_
#define ARARAT_ARARAT_PROTECTED_MEDIA_RENDERER_H_

#include "media/base/key_system_info.h"

namespace content { class RenderFrame; }

namespace ararat {

void InstallProtectedMediaRendererHooks();
media::GetSupportedKeySystemsCB WrapProtectedMediaKeySystems(
    content::RenderFrame* frame,
    media::GetSupportedKeySystemsCB callback);
void MaybeInjectSafariPage(content::RenderFrame* frame);

}  // namespace ararat

#endif  // ARARAT_ARARAT_PROTECTED_MEDIA_RENDERER_H_
