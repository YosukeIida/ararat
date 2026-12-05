# Engine patch set

`series` is the only source of patch order; paths in it are relative to this
directory, ungoogled/generic before ungoogled/macos. The vendored patches
come from ungoogled-software/ungoogled-chromium (the tag in `ungoogled_tag`)
and ungoogled-software/ungoogled-chromium-macos (a commit made for Chromium
156.0.8078.79); `../build-inputs.toml` pins both commits. Each patch of ours
names the project it reuses, if any, in its first lines.

The generic patches are byte-for-byte copies of the 158.0.8127.107-1 tag.
Of the two macOS patches, `add-local-network-usage-description.patch` is a
copy. `disable-crashpad-handler.patch` was rebased by hand for the
`InitialStart` signature in 157 and also applies to 158.0.8127.107.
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

The runtime placement of the chooser and file-system restore bubbles under
`ararat/viewless-bubble-anchor.patch` remains to be verified. The
external-install error dialog still assumes a `BrowserView`; supporting
external installs requires a guard or patch (ours).
