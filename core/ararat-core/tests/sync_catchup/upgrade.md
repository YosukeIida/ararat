# Testing an upgrade from schema 9

Run these commands from the repository root. The test uses a fresh directory for the three synthetic databases, relay replies and independent pins. The first invocation runs the released writer at edbbc72f. The second reads copies of its databases with the current code. Both use the same Cargo target. No relay or Keychain is needed.

```sh
set -eu
mkdir -p .scratch
work=$(mktemp -d "$PWD/.scratch/upgrade.XXXXXX")
export UPGRADE_DIR="$work" CARGO_TARGET_DIR="$PWD/core/target"
git archive edbbc72f core macos/Sources/AraratHarness/Fixtures/arc-sidebar-synthetic.json | tar -xf - -C "$work"
tests=core/ararat-core/tests
cp "$tests/sync_catchup/upgrade.rs" "$work/$tests/sync_catchup/"
printf '\n#[path = "sync_catchup/upgrade.rs"]\nmod upgrade;\n' >> "$work/$tests/sync_catchup.rs"
for manifest in "$work/core/Cargo.toml" core/Cargo.toml
do
    cargo test --locked --release --manifest-path "$manifest" -p ararat-core --test sync_catchup \
        upgrade::retired_checkpoint_from_version_nine -- --ignored --exact --nocapture
done
```

The first two cases store 300 and 1,500 entries after the checkpoint author is replaced. The third starts with 300 and receives one more from the new author. Each case reopens twice. Even an empty log has at least 1,024 encrypted payload bytes, so the case that exceeds the 1,024-entry limit alone requires more than 1 MiB before database and relay overhead.
