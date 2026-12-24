# Ararat

Branch work units from `develop` and merge them into `develop`, except for Stable fixes (see §12 of `docs/architecture.md`).

Put host working directories that outlive the command under the worktree's gitignored `.scratch/`. Directories removed on exit may use the system `$TMPDIR`. You can empty `.scratch/` at any time. Keep engine clones in `~/chromium-build/engines.noindex` and release engine copies in `src/out/<name>` on the build volume. Guest temporary files stay on the guest.

## Way of working

Work by pstack (`~/.claude/plugins/marketplaces/cursor-plugins/pstack/`). Each unit picks its playbook from `skills/poteto-mode/SKILL.md` and reads the playbook file and the principle `SKILL.md` files it applies. A seat that cannot load the plugin reads those files by path. The playbooks for pull requests (opening a PR, shipping, babysit) do not apply: units merge into `develop` without pull requests. Every envelope to an implementation or review seat opens with `Read ~/.claude/plugins/marketplaces/cursor-plugins/pstack/skills/poteto-mode/worker.md before anything else.`, and its PR rules do not apply here.

When a unit changes a design or drops a premise, the same unit lists the tests that existed only to protect the old one and deletes or rewrites them. A test earns its run time by guarding behavior that a current user can reach. If a test blocks a unit, first check that its premise still holds.

## Other projects

- Reuse another open-source project's code only where its license allows it in this GPL-3.0 repository. Every file that reuses it keeps that project's copyright and license and states the changes; that project's LICENSE and NOTICE go under `third_party/<project>/`.
- A project's names, logos, app icons and separately licensed assets are never copied.
- Arc and Dia are closed source. Use only published analyses and static analysis within their terms, and never their code or assets.
