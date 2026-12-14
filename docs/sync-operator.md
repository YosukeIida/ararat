# Sign Ararat Sync requests offline

[日本語](sync-operator.ja.md)

Build the standalone operator tool from the repository root. Run it on the operator's Mac. It does not use Keychain or contact the relay.

```sh
cargo build --locked --manifest-path core/Cargo.toml --bin sync-operator --target-dir .scratch/target
operator="$PWD/.scratch/target/debug/sync-operator"
```

## Generate the deployment key

Run this once in a trusted account with a home directory outside Git worktrees.

```sh
"$operator" keygen
```

The tool creates `~/.config/ararat/operator/ed25519.seed` with mode `0600`. Keep this unencrypted 32-byte Ed25519 seed offline for both creation and retirement. Keep a secure backup. The tool refuses existing keys and symlinks below the home directory. It prints only the public key. Save that line with the deployment record.

Use unpadded base64url for all public binary fields. Set the same 32-byte public key in Ararat and in `ARARAT_OPERATOR_PUBLIC_KEY` for the [production relay](../server/README.md) with `--mode ararat-production`. Use the same 16-byte generation in Ararat and the Worker's `DEPLOYMENT_GENERATION`. Check the origin and generation against the deployment record before signing. The initial production values are shown below.

```sh
origin=https://ararat-sync.iodine2.net
generation=RnDk0yCloqEok7QnDsFYqg
```

## Approve creation

In Ararat, select **Export public provisioning request…**. Transfer the original file to the operator's home directory. Keep the creation session open.

```sh
"$operator" sign-provision "$origin" "$generation" \
  "$HOME/Ararat Sync Provisioning.cbor" "$HOME/provision.cbor"
```

Check the action, origin, generation, group ID, and SHA-256 digest of the genesis entry against the trusted request. The tool checks the deployment arguments. The request contains only the digest, so the operator needs an independent record to check the genesis entry. Enter the complete confirmation line from standard error only if every field matches. Press Return on an empty line to cancel.

Return `provision.cbor` to the same session and select **Import signed operator proof…**. Both signing commands create a new binary CBOR file containing `[statement, signature]`. Choose an unused output path each time.

## Sign a retirement notice

First verify and export the last usable workspace. Retain each Mac's local copy. Use the old deployment's key, origin, and generation. Set `group` to its 16-byte group ID and `last` to the last verified 32-byte roster hash, both in unpadded base64url. Use the literal `null` if the hash is unavailable.

```sh
"$operator" sign-retire "$origin" "$generation" "$group" "$last" "$HOME/retire.cbor"
```

Check the retirement action and all four fields before entering the confirmation line. The tool also prints one JSON object. Its key is the group ID and its value is the entire CBOR proof, both in unpadded base64url. Merge this entry into the Worker's `RETIREMENT_NOTICES`. Preserve earlier notices. Publishing the notice fences the matching generation. Signing alone changes no deployment. Follow the [retirement procedure](sync-protocol.md#deployment-retirement-and-replacement).
