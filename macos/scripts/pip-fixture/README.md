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

Set `ARARAT_PIP_VARIANT=av` or `video-only` for the screen check. The first click starts inline playback. After sampling the inline clock for at least two seconds, the check sends a second click to request PiP. Both variants use the same playback, pixel and window checks.
