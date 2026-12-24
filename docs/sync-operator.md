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

## Investigate relay errors

In the Cloudflare dashboard, open the `ararat-sync` Worker's **Observability** page. Filter for `event = "sync-relay-error"` around the reported time. Each entry gives the HTTP method, route template, exception type, and a safe diagnostic. The relay records recognized SQLite codes and omits free-form exception text. JSON parsers, runtime bindings, and dependencies can include input values in their exception messages. The event contains no request body, keys, IDs, or literal URL.

The production configuration enables Workers Logs so operators can look up failures after they happen. It keeps invocation logs disabled because they include request URLs and headers. The relay sets the sampling rate to 100% so it does not deliberately sample out rare failures. See [Workers Logs configuration and invocation data](https://developers.cloudflare.com/workers/observability/logs/workers-logs/).

When `locations` is present, use the first `function (file:line:column)` entry to locate the error in the matching Worker build.

Workers Logs has a seven-day retention limit. Cloudflare measures ingestion and storage by data volume across the account. On Paid plans, usage beyond the included allowances can incur charges. See [Workers Logs limits](https://developers.cloudflare.com/workers/observability/logs/workers-logs/#limits) and [Cloudflare Observability pricing](https://developers.cloudflare.com/observability/pricing/).

## Sync limits for Mac owners

Before removing a Mac or replacing its sync key, wait for **Up to date** in Settings › Sync on each Mac you plan to keep. **Remove…** creates a new checkpoint as part of key rotation. **Confirm Writer Replacement** can leave the latest checkpoint signed by the old key. In that case, even if all Macs were up to date, sending pauses on all Macs until one verifies the history and publishes a new checkpoint. Leave Ararat open and online on a remaining Mac. Finishing **Review Workspace Merge** on the restored Mac also lets sending resume. Avoid further edits until the key is replaced so Ararat can reuse the latest verified checkpoint. Edits stay on each Mac and sync resumes afterwards.

If receiving takes longer than three seconds, Settings › Sync shows **Receiving edits…** or **Waiting to send** with the number of queued edits. In a test with 1,028 entries, publishing took 3.1 seconds on a simulated clock if the remaining Mac was up to date, but about three minutes if it had missed the latest checkpoint, even by just four entries. It can take a few more minutes before that sync starts. Near the 100,000-entry limit, the request rate alone implies about five and a half hours for a full check. Actual times vary.

With four or more Macs in heavy daily use, sync storage can fill within 30 days of release. In a one-day test with 4,000 tabs and eight hours of use at 120 entries per Mac per hour, two Macs added 1,920 entries and five added 4,800. At that rate, we calculate that four Macs would reach 100,000 entries on day 27 and five on day 21. Five Macs also used 49,595 of the 50,000 daily writes. That separate limit can interrupt sending sooner. Settings › Sync warns at 75% of storage capacity. If storage fills, edits stay on each Mac. We plan to raise the limit in an update.
