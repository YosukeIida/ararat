# Ararat

Branch work units from `develop` and merge them into `develop`, except for Stable fixes (see §12 of `docs/architecture.md`).

Put host working directories that outlive the command under the worktree's gitignored `.scratch/`. Directories removed on exit may use the system `$TMPDIR`. You can empty `.scratch/` at any time. Keep engine clones in `~/chromium-build/engines.noindex` and release engine copies in `src/out/<name>` on the build volume. Guest temporary files stay on the guest.

## Way of working

Work by pstack. One orchestrator session runs `/pstack:poteto-mode` and starts a worker for each unit through the `pstack-hc` skill, which holds the procedure. The pull-request playbooks (opening a PR, shipping, babysit) do not apply: the orchestrator merges units into `develop` without pull requests.

- At session start and with the daily full suite, the orchestrator runs `uv run --no-project python engine/scripts/release-watch`. On exit 10, create or update one High backlog task for the reported stable version and start the update immediately (§4.9). Report any other nonzero exit to the owner.
- A unit runs the tests of the code it touches and its own new tests. Run every test suite and the full VM suite (`docs/vm-checks.md`) once a day or after six merged units, whichever comes first, and before every Preview.
- A unit gets a separate review when it changes how data is deleted, the sync protocol, keys or encryption, or a migration of stored data. The orchestrator reads the diff of every other unit.
- A problem that a unit did not introduce holds its merge only when it loses user data or leaves personal data behind. Any other problem becomes a backlog task.

When a unit changes a design or drops a premise, the same unit lists the tests that existed only to protect the old one and deletes or rewrites them. A test earns its run time by guarding behavior that a current user can reach. If a test blocks a unit, first check that its premise still holds.

## Other projects

- Reuse another open-source project's code only where its license allows it in this GPL-3.0 repository. Every file that reuses it keeps that project's copyright and license and states the changes; that project's LICENSE and NOTICE go under `third_party/<project>/`.
- A project's names, logos, app icons and separately licensed assets are never copied.
- Arc and Dia are closed source. Use only published analyses and static analysis within their terms, and never their code or assets.
