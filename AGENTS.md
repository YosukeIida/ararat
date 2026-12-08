# Ararat

Branch work units from `develop` and merge them into `develop`, except for Stable fixes (see §12 of `docs/architecture.md`).

Put host working directories under the worktree's gitignored `.scratch/` and keep `/private/tmp` and the system `$TMPDIR` free of them. Keep engine clones in `~/chromium-build/engines.noindex` and release copies in `src/out/<name>` on the build volume. Guest temporary files stay on the guest.

## Other projects

- Reuse another open-source project's code only where its license allows it in this GPL-3.0 repository. Every file that reuses it keeps that project's copyright and license and states the changes; that project's LICENSE and NOTICE go under `third_party/<project>/`.
- A project's names, logos, app icons and separately licensed assets are never copied.
- Arc and Dia are closed source. Use only published analyses and static analysis within their terms, and never their code or assets.
