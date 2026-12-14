# Picture-in-Picture fixture

Run from this directory to regenerate the 40-second clip from FFmpeg's test pattern and sine wave.

```sh
ffmpeg -nostdin -v error \
  -f lavfi -i 'testsrc2=size=160x90:rate=5:duration=40' \
  -f lavfi -i 'sine=frequency=330:sample_rate=48000:duration=40' \
  -ac 2 -c:v libvpx-vp9 -b:v 24k -c:a vorbis -strict experimental clip.webm
```

For the same-guest comparison, generate the matching video-only clip from the same pattern:

```sh
ffmpeg -nostdin -v error \
  -f lavfi -i 'testsrc2=size=160x90:rate=5:duration=40' \
  -an -c:v libvpx-vp9 -b:v 24k video-only.webm
```

Set `ARARAT_PIP_VARIANT=av` or `video-only` for the screen check. The first click starts inline playback. After two seconds of inline playback, a click opens a foreground tab. With Automatic picture-in-picture set to Allow in the isolated profile, the video-only case expects zero PiP entries and exits. The audio/video case keeps the default Ask. It first covers the window with another window while the tab stays selected, then plays the fixture in a private window and leaves it for a foreground tab. Both cases require audible playback before the operation and zero PiP entries for six seconds after the page becomes hidden or the private tab switch completes, respectively. It then leaves the audible tab in the normal window under the same Ask and expects one entry on departure and one exit on return. Both variants request manual PiP and check moving frames, playback controls, and the Next track, Skip Ad and Live Caption buttons. They minimize and restore the same window, allow ten seconds from the restore click to observe a change between captures of its central video area after the controls have hidden, and use Back to Tab to return keyboard input to the opener. The final phase opens and closes a Document PiP window.
