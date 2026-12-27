# Sign Ararat Sync requests offline

[日本語](sync-operator.ja.md)

On the operator’s Mac, run this once from the repository root. The tool uses neither Keychain nor the relay.

```sh
cargo install --locked --path core/ararat-core --bin sync-operator --root "$HOME/.local" --target-dir core/target
```

With `$HOME/.local/bin` on your `PATH`, you can run `sync-operator` from any directory. If needed, add `export PATH="$HOME/.local/bin:$PATH"` to `~/.zshrc` and open a new terminal. If this deployment already has a key, skip to [Approve creation](#approve-creation).

## Generate the deployment key

Run this once in a trusted account with a home directory outside Git worktrees.

```sh
sync-operator keygen
```

The tool creates `~/.config/ararat/operator/ed25519.seed` with mode `0600`. Keep this unencrypted 32-byte Ed25519 seed offline for both creation and retirement. Keep a secure backup. The tool refuses existing keys and symlinks below the home directory. It prints only the public key. Save that line with the deployment record.

Use unpadded base64url for all public binary fields. Set the same 32-byte public key in Ararat and in `ARARAT_OPERATOR_PUBLIC_KEY` for the [production relay](../server/README.md) with `--mode ararat-production`. Use the same 16-byte generation in Ararat and the Worker's `DEPLOYMENT_GENERATION`. Check the origin and generation against the deployment record before signing. The initial production values are shown below.

```sh
origin=https://ararat-sync.iodine2.net
generation=RnDk0yCloqEok7QnDsFYqg
```

## Approve creation

The default server is private. Its operator must approve each new group. Only run a command copied directly from Ararat. If someone else requests approval, accept only the base64url request and supply the deployment arguments yourself.

1. On the first Mac, choose **Settings › Sync › Create a sync group**. For a different deployment, choose **Use another sync server…** first. Resolve any oversized items and keep the request open.
2. Check the server and click **Copy**. On the operator’s Mac, run the copied line in a terminal. For the default origin and generation the command is `sync-operator approve REQUEST`. If either differs it is `sync-operator approve REQUEST ORIGIN GENERATION`. Check those arguments against the deployment record. The tool rejects requests for a different origin or generation.
3. Compare the eight-digit number with the one in Ararat on the first Mac. Type `y` and press Return only if they match. Any other reply cancels. Piped input cannot approve a request.
4. The tool prints the proof on one line and calls `pbcopy` on macOS. If the operator used a different Mac, copy that output line to the first Mac. Click **Paste** in the same request. For **Create a sync group**, review the first sync. For **Start a New Sync Group…**, pasting the proof starts the group immediately. A new request needs a new proof. Save the 24 words in order when prompted.

After **Back**, reopen the request on the same Mac with the same deployment. Once Ararat accepts the proof, it saves the request and keys before contacting the relay. If Ararat quits or loses the reply, reopen **Create a sync group** with the same values and paste the same proof. If **Review Workspace Merge** is available, resume there. If Ararat quit before accepting the proof, check the request again before signing.

The request encodes the action, origin, generation, group ID and SHA-256 digest of the genesis entry. To verify the entry itself, compare the digest with an independent record. The proof adds the operator’s signature. Both use unpadded base64url over CBOR and contain no private keys or recovery words.

### Pair another Mac

Click **Pair a Mac** and **Copy Link**. On the second Mac, select **Pair with another Mac** and paste the link. The QR code contains the same link. Check that both Macs show the same server, enter the separate eight-digit code and click **Start pairing**. Compare device IDs, approve on both Macs and review the merge. If the link is outdated, update both Macs and create a new invitation.

Paste into the intended app. Ararat does not register a URL handler for invitations. [Apple documents](https://developer.apple.com/documentation/xcode/defining-a-custom-url-scheme-for-your-app) that a shared scheme could open either Stable or Preview and that other apps can trigger a launch. Pasting alone makes no connection.

## Sign a retirement notice

Choose an unused output path for the signed CBOR notice.

First verify and export the last usable workspace. Retain each Mac's local copy. Use the old deployment's key, origin, and generation. Set `group` to its 16-byte group ID and `last` to the last verified 32-byte roster hash, both in unpadded base64url. Use the literal `null` if the hash is unavailable.

```sh
sync-operator sign-retire "$origin" "$generation" "$group" "$last" "$HOME/retire.cbor"
```

Check the retirement action and all four fields before entering the confirmation line. The tool also prints one JSON object. Its key is the group ID and its value is the entire CBOR proof, both in unpadded base64url. Merge this entry into the Worker's `RETIREMENT_NOTICES`. Preserve earlier notices. Publishing the notice fences the matching generation. Signing alone changes no deployment. Follow the [retirement procedure](sync-protocol.md#deployment-retirement-and-replacement).

## Start a new group from the only remaining Mac

Use this procedure when the owner cannot pair with a member or use the current recovery phrase. Retiring a generation stops **every Mac in the old group**. Only the workspace on the chosen Mac seeds the new group. Review unsent edits on each other Mac when it joins. Edits held only by the old relay will be missing.

1. **Review and back up the workspace.** Check the visible spaces, folders, tabs, Archive, profiles, rules, shortcuts and settings, especially on a restored copy. A title or URL already present in that copy can be published even if the old history cannot be verified. Quit Ararat and retain a consistent backup of the local database including any WAL. Keep the deployment record and the signed creation proof separately. Reopen Ararat and check that the local data is usable. On a restored copy, try **Review Replacement…** or **Resume Replacement** while the old generation is still serving. If replacement or **Match Sync Group…** is available, review what will happen to unsent edits and stop this procedure. A connection error does not establish that the copy cannot rejoin.
2. **Identify the old group.** Read **Group ID** under Settings → Sync → Deployment details. With the keys missing this can be the only field available. Check it against the deployment record, including the origin, operator public key and generation. If available, compare the original provisioning request and signed proof, including the genesis digest. Stop if you cannot identify the group or the records disagree. Only the last verified roster hash may be `null`. Confirm retirement with the owner and [sign the retirement notice](#sign-a-retirement-notice) using the old values.
3. **Fence the old generation.** Preserve every earlier notice, add the signed JSON entry and deploy with the old generation and `SERVING=0`. Follow the [relay deployment checks](../server/README.md). On every route serving this origin, check that `GET /v1/retired/{G}` returns the exact signed CBOR file. Check the fence before switching generations. A valid old group route, pairing and `POST /v2/groups` must return 403, and the old recovery locator must return 401. Verify the locator check with known test data on an isolated relay if the old locator is unavailable. Keep locators out of logs. The time endpoint remains available.
4. **Record and deploy a fresh generation.** Generate 16 random bytes locally, for example with `openssl rand -base64 16 | tr '+/' '-_' | tr -d '='`. Check the result against all prior generations. Keep the origin, operator public key and retirement notices. Set `DEPLOYMENT_GENERATION` to the new value and `SERVING=1`. Verify the generated configuration and deploy. The second CBOR field of `GET /v1/time` must match the new generation. Check the old retirement notice again. For the default relay, set `DEFAULT_GENERATION` in `core/ararat-core/src/sync/setup.rs` to the same 22 characters, publish a new Ararat release and reinstall `sync-operator` from that revision. Both use this value when the command omits the deployment arguments.
5. **Create the group on the chosen Mac.** Open Settings → Sync. If the Mac still has the old keys, run **Retry**, **Review Replacement…** or **Resume Replacement** as offered. Ararat checks the signed retirement notice even on a copy restored without a phrase change. Select **Start a New Sync Group…** and confirm. If an item is too large, follow the advice beside its name and click **Check Again**. Check the prefilled origin and operator public key against the deployment record, especially if this Mac lost its keys. Enter the new **Deployment generation** and click **Request Approval**. Follow [Approve creation](#approve-creation) from step 2. Record **Group** and **Genesis SHA-256** from the terminal. **Paste** starts the group. Save the new recovery phrase offline and wait for the first upload to finish.
6. **Pair each other Mac.** On a Mac with the old keys, let sync run or click **Retry**. For a restored copy, repeat the replacement review. Wait for Settings to report that the operator retired the old group. If it doesn’t, check connectivity and the notice from step 3. Keep the old keys. [Pair by link and code](#pair-another-mac). The link supplies the new generation. If Ararat warns that the server differs, check the address and key on both Macs. The operator key must match the saved key. Ararat takes a local backup. Review the merge, including unsent edits, before approving it.
7. **After an interruption**, reopen Ararat. Unlock the Keychain if prompted and let Ararat finish installing the keys. For an interrupted pairing, keep the old notice available and resume the invitation or **Review Workspace Merge** on the joining Mac. On a restored copy, retry **Review Replacement…** or **Resume Replacement** so Ararat can verify the signed retirement notice. Only the Mac chosen to create the group should repeat step 5, with the same deployment, if it still shows the old workspace. Click **Request Approval** again to include later edits. If the request matches the previously signed request, reuse its proof. If you approved a mistyped origin, correct it and click **Request Approval** again. Verify the same generation, group ID and genesis digest before signing the corrected request. Never approve a different group to work around an occupied generation. Identify and retire that group first.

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
