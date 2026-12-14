#ifndef ARARAT_CORE_ARARAT_VIDEO_OVERLAY_WINDOW_H_
#define ARARAT_CORE_ARARAT_VIDEO_OVERLAY_WINDOW_H_

namespace content {
class WebContents;
}

void AraratRevealPictureInPictureTab(content::WebContents* opener);
void AraratInstallVideoOverlayWindow();

#endif
