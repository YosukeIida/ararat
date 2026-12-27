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

## Start a new group from the only remaining Mac

Use this procedure when the owner cannot pair with a member or use the current recovery phrase. Retiring a generation stops **every Mac in the old group**. Only the workspace on the chosen Mac seeds the new group. Review unsent edits on each other Mac when it joins. Edits held only by the old relay will be missing.

1. **Review and back up the workspace.** Check the visible spaces, folders, tabs, Archive, profiles, rules, shortcuts and settings, especially on a restored copy. A title or URL already present in that copy can be published even if the old history cannot be verified. Quit Ararat and retain a consistent backup of the local database including any WAL. Keep the deployment record and the signed creation proof separately. Reopen Ararat and check that the local data is usable. On a restored copy, try **Review Replacement…** or **Resume Replacement** while the old generation is still serving. If replacement or **Match Sync Group…** is available, review what will happen to unsent edits and stop this procedure. A connection error does not establish that the copy cannot rejoin.
2. **Identify the old group.** Read **Group ID** under Settings → Sync → Deployment details. With the keys missing this can be the only field available. Check it against the deployment record, including the origin, operator public key and generation. If available, compare the original provisioning request and signed proof, including the genesis digest. Stop if you cannot identify the group or the records disagree. Only the last verified roster hash may be `null`. Confirm retirement with the owner and [sign the retirement notice](#sign-a-retirement-notice) using the old values.
3. **Fence the old generation.** Preserve every earlier notice, add the signed JSON entry and deploy with the old generation and `SERVING=0`. Follow the [relay deployment checks](../server/README.md). On every route serving this origin, check that `GET /v1/retired/{G}` returns the exact signed CBOR file. Check the fence before switching generations. A valid old group route, pairing and `POST /v2/groups` must return 403, and the old recovery locator must return 401. Verify the locator check with known test data on an isolated relay if the old locator is unavailable. Keep locators out of logs. The time endpoint remains available.
4. **Record and deploy a fresh generation.** Generate 16 random bytes locally, for example with `openssl rand -base64 16 | tr '+/' '-_' | tr -d '='`. Check the result against all prior generations. Keep the origin, operator public key and retirement notices. Set `DEPLOYMENT_GENERATION` to the new value and `SERVING=1`. Verify the generated configuration and deploy. The second CBOR field of `GET /v1/time` must match the new generation. Check the old retirement notice again.
5. **Create the group on the chosen Mac.** Open Settings → Sync. If the Mac still has the old keys, run **Retry**, **Review Replacement…** or **Resume Replacement** as offered. Ararat checks the signed retirement notice even on a copy restored without a phrase change. Select **Start a New Sync Group…** and confirm. If an item is too large, follow the advice beside its name and click **Check Again**. Enter the same origin, the new generation and the operator public key. [Approve creation](#approve-creation) with the new generation. Record the new group ID and genesis digest. Import the signed proof on this Mac, save the new recovery phrase offline and wait for the first upload to finish.
6. **Pair each other Mac.** On a Mac with the old keys, let sync run or click **Retry**. For a restored copy, repeat the replacement review. Wait for Settings to report that the operator retired the old group. If it doesn’t, check connectivity and the notice from step 3. Keep the old keys. On the first Mac choose **Pair a Mac**. On the joining Mac choose **Pair with another Mac**, enter the new deployment details and use the invitation. Ararat takes a local backup. Review the merge, including unsent edits, before approving it.
7. **After an interruption**, reopen Ararat. Unlock the Keychain if prompted and let Ararat finish installing the keys. For an interrupted pairing, keep the old notice available and resume the invitation or **Review Workspace Merge** on the joining Mac. On a restored copy, retry **Review Replacement…** or **Resume Replacement** so Ararat can verify the signed retirement notice. Only the Mac chosen to create the group should repeat step 5, with the same deployment, if it still shows the old workspace. Export again to include later edits. If the request matches the previously signed request, reuse its proof. If you approved a mistyped origin, correct it and export again. Verify the same generation, group ID and genesis digest before signing the corrected request. Never approve a different group to work around an occupied generation. Identify and retire that group first.

**Redeployment and rollback.** The production defaults in `server/cloudflare.config.ts` specify a fixed generation, an empty notice map and an open serving fence. Update the durable deployment configuration before resuming ordinary deployments. Check the complete generated `worker.config.json` against the operator record on every deploy, including code rollbacks. Stop if a notice is missing or the generation or serving state differs. Never restore an old Worker configuration or reopen the old Durable Object. A database backup preserves local content only. Restoring it cannot restore group membership or undo retirement.

## Investigate relay errors

Production disables Workers Logs because Cloudflare can attach the request URL, including the group ID, to console entries. The relay writes one point per unexpected exception or explicit `HttpError(500)` to the Workers Analytics Engine dataset `ararat_sync_errors`. [Cloudflare retains points for three months](https://developers.cloudflare.com/analytics/analytics-engine/limits/). A failed write leaves the response unchanged. Forced termination before error handling leaves no point. Sampling can also hide individual failures.

Set `CLOUDFLARE_ACCOUNT_ID` and use a token with **Account Analytics Read** for that account as `ANALYTICS_READ_TOKEN`. Query the [SQL API](https://developers.cloudflare.com/analytics/analytics-engine/sql-api/) and compare `timestamp` with the incident time. Adjust the time range for older incidents.

```sh
curl -fsS "https://api.cloudflare.com/client/v4/accounts/$CLOUDFLARE_ACCOUNT_ID/analytics_engine/sql" \
  -H "Authorization: Bearer $ANALYTICS_READ_TOKEN" \
  --data "SELECT * FROM ararat_sync_errors ORDER BY timestamp DESC LIMIT 50"
```

`index1` is always `sync-relay-error`. In order, `blob1` through `blob4` give the method, route template, exception type and diagnostic. The relay replaces free text with `Exception message omitted` unless it recognizes a SQLite code or `Invalid URL`. Read the JSON booleans in `blob5` for retry eligibility (`retryable`), overload (`overloaded`) and Durable Object reset (`durableObjectReset`). Only explicit `true` sets a flag. Read the available frames in `blob6` through `blob8` in order. Skip shared functions such as `requireThat` and `id`. Match the first remaining caller to the deployed build using `function (file:line:column)`.

### Verify stored fields before production deployment

1. Obtain owner approval for the private measurement deployment. In `server/`, [check the deployment environment](../server/README.md#check-the-deployment-environment) and confirm that `ararat-sync-measure` is unused. Use the measurement account and deployment credentials with remote binding access. Keep workers.dev, preview URLs and domains disabled.

   In the Cloudflare dashboard, check that Workers Analytics Engine is enabled for each deployment account. If it is disabled, Cloudflare rejects deployments that include the `ERRORS` binding with code `10089`. Ask the account administrator to enable Analytics Engine and confirm access before retrying the deployment.

2. For this check only, set `observability.enabled` to `false` in `cloudflare.config.ts` and set `RETIREMENT_NOTICES` to `bindings.text(measure ? '{"invalid":"A"}' : "{}")`. This malformed proof triggers an explicit 500 before authentication. Check the dry run for `ararat-sync-measure` and `ERRORS` bound to `ararat_sync_errors_measure` before deploying.

```sh
export MEASURE_ORIGIN=https://ararat-sync-measure.invalid
pnpm exec cf deploy --dry-run --mode measure
pnpm exec cf deploy --mode measure
pnpm exec vite --mode measure-probe --port 18760
```

3. In another terminal, note the UTC time and send one synthetic request. Expect HTTP 500 without `Retry-After`.

```sh
curl -sS -D - -o /dev/null -H 'X-Measure-Run: 0123456789abcdef0123456789abcdef' \
  -H 'Ararat-Auth-Device: probe-device' --data 'probe-body' \
  http://127.0.0.1:18760/v2/groups/AAAAAAAAAAAAAAAAAAAAAA/epochs/123/commit
```

4. Run the SQL command above with `SELECT * FROM ararat_sync_errors_measure ORDER BY timestamp DESC LIMIT 50`. Allow time for ingestion. Expect one new row with `POST`, `/v2/groups/:group/epochs/:epoch/commit`, `HttpError`, `Exception message omitted` and three false flags. Check every column, including `dataset`, `timestamp`, `_sample_interval`, the index, unused fields and any extra metadata. Stop production rollout if the row is missing, duplicated, or contains a literal URL, group, epoch value, IP, header, body, key or other identifying data.
5. Even if the check fails, stop the local probe, verify the account and remove the temporary Worker with `pnpm exec cf workers delete ararat-sync-measure`. Undo only the temporary config edits. Treat test rows as retained for three months. Obtain separate owner approval before production deployment.

## Sync limits for Mac owners

Before removing a Mac, wait for **Last checked** to update in Settings › Sync on each Mac you plan to keep. You can then click **Remove…** even if Connection shows **Waiting to send**. Leave Ararat open and online on a remaining Mac.

On a Mac restored from a backup, open Settings › Sync and click **Review Replacement…**. If you see **Replace**, check **Previous device ID** and **New device ID**, then click **Replace**. This Mac keeps its unsent edits.

If you see **Match Sync Group…**, the backup is too old to keep unsent edits during replacement. Click **Match Sync Group…** and review both device IDs and the number of unsent edits. **Match** appears if there are none. **Discard and Match** permanently discards those edits.

If Ararat cannot verify previously seen changes, keep your backup and check your latest edits on another Mac before continuing. If you see **Resume Replacement**, click it when you are ready to continue.

If receiving takes longer than three seconds, Settings › Sync shows **Receiving edits…** or **Waiting to send** with the number of queued edits. In a test with 1,028 entries, publishing took 3.1 seconds on a simulated clock if the remaining Mac was up to date, but about three minutes if it had missed the latest checkpoint, even by just four entries. It can take a few more minutes before that sync starts. Near the 100,000-entry limit, the request rate alone implies about five and a half hours for a full check. Actual times vary.

With four or more Macs in heavy daily use, sync storage can fill within 30 days of release. In a one-day test with 4,000 tabs and eight hours of use at 120 entries per Mac per hour, two Macs added 1,920 entries and five added 4,800. At that rate, we calculate that four Macs would reach 100,000 entries on day 27 and five on day 21. Five Macs also used 49,595 of the 50,000 daily writes. That separate limit can interrupt sending sooner. Settings › Sync warns at 75% of storage capacity. If storage fills, edits stay on each Mac. We plan to raise the limit in an update.
