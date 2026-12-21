# Sync relay

Run these commands in `server/` with the repository's Node 22 devshell.

```sh
npm ci
npm test
npm exec -- cf dev
```

The dev server binds `http://127.0.0.1:8787`. Each start uses an empty local SQLite Durable Object. Stop the dev server before running the tests. The Vitest suite runs inside workerd. The HTTP test starts the same local Worker, builds the Rust Core test and uses `curl` over loopback. Its two SQLite stores use disposable synthetic data.

## Measure v2 writes

Run `node scripts/sync-load.mjs --devices 2 --count 120 --stagger --speed 1` in `server/` for one hour of §6 writes on local workerd (port 18760). Each of 1–8 writers commits every 30 seconds. After each commit every peer fetches changes from its last revision. Every ten rounds and at the end each writer checks the page and sends a signed ACK. With two writers, 960 rounds cover eight active hours (1,920 commits, 200 inserts, 3,448 updates).

- `--stagger` spaces writers evenly. Omitting it forces simultaneous slot requests every round. First wins then depend on arrival order. Use at least three writers to study repeated contention since a lone loser retries unopposed. Per-writer maxima count retries per acquisition and time from first request to acquisition. Retry p50 and p95 start at the first slot 409 response. The table counts slot 409 responses and slots requiring retries separately. If the collection floor advances after reservation and commit returns `[409, null]`, the driver fetches the reservation and floor again, signs again and counts a commit retry.
- `--speed` (default 6) compresses only writes and periodic checks. Slot expiry, 409 waits plus jitter, setAlarm, alarm wakes and collection run in real time. Use `--speed 1` for §6 comparisons.
- Each run uses a fresh Durable Object. Post-setup rowsWritten includes page_budget updates and proof deletions. The total adds successful setAlarm calls during the run. Forced drains at the end contribute SQL writes only and are excluded from wakes and setAlarm. The measurement Worker checks sync_group after eviction and logs one record per Durable Object fetch or alarm. The driver sums local workerd logs or queries Workers Logs with the CPU samples on staging. It checks request counts, proof deletions and page writes before printing the table. Eviction between slot and commit can still invalidate the reservation and stop the run. Local CPU is the change in workerd process CPU time from ps, including setup.

At the default speed of 6, up to three writers pass the preflight check. At speed 1, all eight pass. With d writers, each writer requests a slot, commits and fetches d − 1 peer changes per round. Every ten rounds, a page check and an ACK add two requests. Allow `c = 2 × ⌈speed / 5⌉` requests per minute for these checks and ACKs. The relay counts requests within each calendar minute. Rounding up the number of rounds per minute gives the per-writer estimate `r = (d + 1) × ⌈2 × speed⌉ + c`. Before sending any request, the driver requires both `r ≤ 60` per writer and `d × r ≤ 240` per group.

| Writers | Example speed | Per writer/min | Group/min | Preflight |
|---|---:|---:|---:|---|
| 3 | 6 | 52 | 156 | Pass |
| 4 | 5.5 | 59 | 236 | Pass |
| 4 | 5.6 | 64 | 256 | Reject |
| 8 | 1.5 | 29 | 232 | Pass |
| 8 | 2 | 38 | 304 | Reject |

All writers share a source, so the measurement Worker allows 480 requests per minute per source. The estimate excludes retries and any extra check at the end of a partial ten-round cycle. Reduce speed on HTTP 429.

Before sending requests, the driver checks that the entire run fits within one UTC day’s allowances. For `count` rounds per writer, page requests must satisfy `d(d − 1) × count + d × ⌈count / 10⌉ ≤ 8,000` and proof deletions must satisfy `d × count ≤ 6,400`. Reduce `--count` if either limit is exceeded. Eight active hours with two writers produce 192 checks. The 576 daily checks in §6 include another 384 idle checks. Add one page write and two ACK writes per idle check for that daily comparison.

The Free daily quota is shared across the account. On the production account, an eight-hour run consumes about 20,000 writes from the same allowance.

Only design runs private staging. Set MEASURE_ORIGIN to the internal HTTPS origin without a trailing slash and set CLOUDFLARE_ACCOUNT_ID and CLOUDFLARE_API_TOKEN with the permissions below. Use the dedicated measurement Worker through a remote Service Binding. Run one load at a time. After logs arrive, repeat only the last command if samples are missing.

```sh
npm exec -- cf deploy --dry-run --mode measure
npm exec -- cf deploy --mode measure
mkdir -p ../.scratch
node scripts/sync-load.mjs --staging --stagger --speed 1 > ../.scratch/load.json
node scripts/sync-load.mjs --report ../.scratch/load.json
```

After saving the results or abandoning the run, design checks the account and Worker name and removes the dedicated Worker with `npm exec -- cf workers delete ararat-sync-measure`.

The staging table sums Worker and Durable Object CPU milliseconds including alarm invocations. The fixture uses synthetic data and a shared in-memory reference state. It does not measure two Macs or their local stores.

## Private staging

The `staging` mode uses a separate generation, script name and synthetic operator verifier. The signed origin `https://ararat-sync-staging.invalid` is an internal Service Binding URL. The config disables workers.dev and preview URLs and defines no routes or custom domains. The `staging-probe` mode connects the local loopback server to the deployed staging Worker through a remote Service Binding. The probe is for local development. The fixture signing seeds are public test values.

After the owner authorizes staging and makes the scoped Cloudflare token and account ID available in the shell, design runs:

```sh
npm exec -- cf deploy --dry-run --mode staging
npm exec -- cf deploy --mode staging
sync_start_ms=$(node -p 'Date.now()')
node scripts/rust-http.mjs --staging
sync_end_ms=$(node -p 'Date.now()')
node scripts/measure.mjs "$sync_start_ms" "$sync_end_ms"
```

The token needs Worker deployment and remote-binding access for this account, plus Workers Observability Read for the measurement query. The fixture consumes the staging generation's one creation authorization. Run it once against an empty staging generation. The Rust test checks the generation returned by the Worker before it sends a provisioning request. Once telemetry for the interval arrives, the measurement command can be repeated for the same bounds. [Remote Service Bindings](https://developers.cloudflare.com/workers/local-development/bindings-per-env/) · [Observability query API](https://developers.cloudflare.com/api/observability/telemetry/methods/query/)

If a run may have sent the creation request, use a fresh generation for the next run, even after a failure. Generate the same 16 bytes in both formats.

```sh
node -e 'const g = require("node:crypto").randomBytes(16); console.log(g.toString("base64url"), JSON.stringify([...g]))'
```

1. In `cloudflare.config.ts`, replace the `generation` value next to `name: stagingName` with the printed base64url string. Leave the local value unchanged.
2. In `../core/ararat-core/tests/sync_http.rs`, replace the array immediately after `STAGING_ORIGIN` in `Ok("staging")` with the printed array. Keep the operator key unchanged.
3. Repeat the commands above from the dry run. The new generation names an empty Durable Object and leaves the old data intact. Keep the same generation when repeating only the measurement query.

The measurements show CPU milliseconds for each Worker and Durable Object fetch, plus per-operation SQL cursor rows read and written and allocated SQLite bytes. They cover only the 3a synthetic workload. Workers Logs reports CPU in whole milliseconds. Compare stateless Worker CPU against the 10 ms Workers Free gate. The script rejects missing or truncated data and flags a failed Worker invocation or a sample that reaches that threshold. [Workers Logs fields](https://developers.cloudflare.com/workers/observability/logs/workers-logs/)

## Production

Only `--mode ararat-production` selects the public Worker. Vite’s default build mode (`production`) selects the local Worker. Keep the private key offline. Copy the single public line from the operator tool’s `keygen` output into `ARARAT_OPERATOR_PUBLIC_KEY` in the deployment shell. The config rejects missing keys and the local and staging fixture keys.

1. Run a dry run without Cloudflare credentials.

   ```sh
   export ARARAT_OPERATOR_PUBLIC_KEY='<public line from keygen>'
   npm exec -- cf deploy --dry-run --mode ararat-production
   ```

2. Check `.cloudflare/output/v1/workers/default/worker.config.json` against the deployment record. The Worker is `ararat-sync`, its only Custom Domain is `ararat-sync.iodine2.net`, and both `workersDev` and `previewUrls` are false. Check the rate-limit namespaces for `SOURCE_LIMIT` and `GROUP_LIMIT` (3 and 4 in production, 1 and 2 in staging). Compare the full public key in the file because the CLI abbreviates it. Use these same values in Settings → Sync on both Macs and when signing the request.

   | Setting | Worker binding | Value |
   |---|---|---|
   | Relay origin | `ORIGIN` | `https://ararat-sync.iodine2.net` |
   | Deployment generation | `DEPLOYMENT_GENERATION` | `RnDk0yCloqEok7QnDsFYqg` (16 bytes, 22 characters) |
   | Operator public key | `OPERATOR_PUBLIC_KEY` | Ed25519 public key from `keygen` (32 bytes, 43 characters) |

   Both binary values use unpadded base64url. Keep the generation across redeployments. Changing it selects an empty Durable Object.

3. Before deployment, enforce the raw path check below for this hostname. After the owner authorizes deployment, supply the scoped Cloudflare credentials for the account that owns `iodine2.net` and run in the same shell with the same public key.

   For the first rollout of the new table layout, count production Durable Objects immediately before deployment, immediately afterwards and ten minutes later. While the new version spreads, the old version can still handle requests and create an old table even without a group.

   Use read-only access. Call `GET /accounts/{account_id}/workers/durable_objects/namespaces` and select the production Worker's `Relay` namespace. [List its objects](https://developers.cloudflare.com/api/durable-objects/namespaces/objects/methods/list/) with `GET /accounts/{account_id}/workers/durable_objects/namespaces/{namespace_id}/objects`. Follow the cursor through all pages and sum the lengths of the `result` arrays. Finish the check only after three zero counts. If any count is positive, stop and verify that no group exists. If the check fails or finds any objects, leave group creation on hold until resolved.

   ```sh
   npm exec -- cf deploy --mode ararat-production
   ```

4. Verify that the Worker lists the Custom Domain as active with TLS and that workers.dev and preview URLs remain disabled. Check that `GET https://ararat-sync.iodine2.net/v1/time` returns HTTP 200 and the second element of the CBOR array matches the recorded generation. Verify that ingress rejects `/v1/extra/../time` with `curl --path-as-is` before provisioning.

### Raw path check

Cloudflare can normalize dot segments before a public request reaches a Worker. When adding a public Sync hostname, enforce the canonical-path requirement against raw request paths at ingress. The local server checks the raw target before Miniflare receives it. [URL normalization settings](https://developers.cloudflare.com/rules/normalization/settings/) · [Raw path field](https://developers.cloudflare.com/ruleset-engine/rules-language/fields/reference/raw.http.request.uri.path/)
