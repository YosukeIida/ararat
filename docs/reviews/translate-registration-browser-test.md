# Translation registration browser test on macOS

After building `out/Ararat/browser_tests`, run `engine/scripts/tests/run-translate-registration` from the Ararat worktree. The runner stages the executable and its runtime resources under the macOS temporary directory. It preserves Chromium's source layout for the embedded test server and removes the temporary copy on exit.

On the locked build host at revision `34298cb4`, the French fixture loaded with HTTP 200 from the external-volume build. Blink dispatches the finished-parsing layout notification during a full widget lifecycle update. Chrome captures the page text on that notification, and the renderer then registers the detected language. The trace reached DOMContentLoaded and load completion but recorded no page capture. A sample of the GPU child showed its main thread in dyld opening the executable before Chromium startup. The reason that open stalled is unconfirmed.

Changing only the working directory or disabling occlusion backgrounding still timed out at the first registration. Staging the runtime in the system temporary directory passed all three iterations with the screen locked, a separate GPU process, and retries disabled. The assertions covered initial language detection, same-URL reload, rejection of stale registrations and restoration from the back-forward cache.
