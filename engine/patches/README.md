# Engine patch set

`series` is the only source of patch order; paths in it are relative to this
directory, ungoogled/generic before ungoogled/macos. The vendored patches
come from ungoogled-software/ungoogled-chromium (the tag in `ungoogled_tag`)
and ungoogled-software/ungoogled-chromium-macos (a commit made for Chromium
159.0.8154.112); `../build-inputs.toml` pins both commits. Each patch of ours
names the project it reuses, if any, in its first lines.

The generic patches are byte-for-byte copies of the 159.0.8154.112-1 tag.
Of the two macOS patches, `add-local-network-usage-description.patch` is a
copy. `disable-crashpad-handler.patch` was rebased by hand for the
`InitialStart` signature in 157; the pinned upstream commit now makes the same
change and differs only in whitespace.
`InitialStart` returns an empty send right and `StartHandler` returns false.

Both projects are BSD-3-Clause; their LICENSE files are kept unchanged at
`ungoogled/generic/LICENSE` and `ungoogled/macos/LICENSE`.

## Why these upstream patches

Every per-patch keep/skip/counter-patch decision and its security consequence
is in `docs/research/ungoogled-inventory.md` §8.

## Notes on our patches

`ararat/remove-screenai-sandbox-parameter.patch` deletes the ScreenAI branch of
the sandbox parameters in `chrome/browser/chrome_content_browser_client.cc`:
with ScreenAI removed by `disable-ai`, that branch's
`ScreenAIInstallState::GetInstance()` is an undefined symbol and the link fails.

`ararat/restore-component-updater.patch` reverses only `block-requests`'s hunk
in `components/update_client/update_checker.cc`, so the component updater
performs its network update checks again; every other hunk of that patch stays
in force. Google Safe Browsing likewise stays in the build:
`fix-building-without-safebrowsing` is not vendored and `engine/args.gn` does
not set `safe_browsing_mode=0` (no API key is set either way).

`ararat/daily-component-updater.patch` limits automatic checks to one batch
per 24 hours after a successful batch, using the wall time saved in Local
State. The startup delay defaults to two minutes and honors Chromium's delay
switches. Subsequent timer ticks occur every five awake hours. Missing or
future timestamps make the check due. A batch-level error keeps the previous
timestamp. A successful batch advances it even if one component fails. That
component can be checked automatically after 24 hours at the next timer
tick. A failed first Widevine download can therefore leave protected media
unavailable on a fresh profile for a day plus that wait. “Check for update”
in `chrome://components` can request an immediate retry. The mock-clock test
covers the daily limit after a component failure, overlap prevention,
relaunch, wall-time expiry and clock rollback.

`ararat/safe-browsing-proto-path.patch` corrects a GN path that
`missing-dependencies.patch` still names after Chromium 159 moved it. Drop it
when the pinned ungoogled-chromium tag names the new path.

`ararat/disable-ambient-sign-in.patch` turns off ambient WebAuthn sign-in,
which Chromium 159 turned on for an origin trial. Its account list is a bubble
anchored to Chromium's toolbar. In an Ararat window the request would reach the
plain permission dialog, where Allow signs in with the first account without
naming it. With the feature off, Chromium treats such a request as an autofill
request, as 158 did.

`ararat/passwords-async-authentication.patch` sends every device authentication through
the `LAContext` prompt that Chromium already uses with Touch ID. Without Touch ID,
Chromium called `AuthorizationCopyRights` on the UI thread, so Ararat could not respond
or quit until the user answered. `Cancel` now closes the prompt in both cases.

`ararat/disable-code-sign-clone.patch` turns off Chromium's hard link to the main
executable in a temporary `code_sign_clone` directory. Once the link exists, macOS can
report it as the running app's path. The path is new on each launch, so macOS can ask
again for a Local Network permission that the user has already answered. The link
protects a browser whose bundle is replaced while it runs. Sparkle replaces Ararat
after it quits.

`ararat/stop-keyless-safe-browsing-updates.patch` skips the V4 Safe Browsing
local-list timer for an empty API key or the unset token `dummytoken` used
when Ararat ships without a configured key. A fake-clock test covers both
values and counts URL loader requests across startup, idle time and restart.

The PDF viewer's Searchify toast is removed by `disable-ai`, so its browser test is excluded.

The Web Store patches restore frame protection and enable strict content verification
for eligible Store and policy-repaired extensions. Private and guest profiles refuse
installs before the permission prompt. Closing the initiating tab aborts the prompt.
The fixture and signed-out checks identify the policy and completion dialogs and
observe Omaha POSTs. Settings reports the results of manual extension checks (§9 of
`docs/architecture.md`).

The branding patches set the product name in the Store install heading and sign-in
subtitle, macOS usage descriptions and file kinds, and the PDF viewer name. They
also replace the version page artwork. With `CHROMIUM_SRC` set to the unpatched
Chromium source tree, each command prints the corresponding GRIT patch:

```sh
uv run --script engine/scripts/webstore-branding-strings.py "$CHROMIUM_SRC"
uv run --script engine/scripts/product-branding-strings.py "$CHROMIUM_SRC"
```

`ararat/link-peek.patch` identifies trusted anchor activations and uses renderer
preferences to ask the browser before eligible source navigations. It reuses
Chromium's newly created contents for eligible `_blank` links, adds a native
link-menu command, and forwards page-initiated closes to the host.

The runtime placement of the chooser and file-system restore bubbles under
`ararat/viewless-bubble-anchor.patch` remains to be verified. The
external-install error dialog still assumes a `BrowserView`; supporting
external installs requires a guard or patch (ours).

The four `ararat/protected-media-*.patch` files are the Chromium side of protected
audio playback (`docs/protected-media.ja.md`). They add the `skd` init data type
and hooks that are unset unless the `AraratProtectedMedia` feature is on. The name
`skd` is accepted only when the main world of a protected document calls
`generateRequest` on a session of that same document. Everywhere else
`generateRequest('skd', …)` is refused as any unknown type is: at the same place,
with the same words and without a usage record.
