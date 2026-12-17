# Sync relay

Run these commands in `server/` with the repository's Node 22 devshell.

```sh
npm ci
npm test
npm exec -- cf dev
```

The dev server binds `http://127.0.0.1:8787`. Each start uses an empty local SQLite Durable Object. Stop the dev server before running the tests. The Vitest suite runs inside workerd. The HTTP test starts the same local Worker, builds the Rust Core test and uses `curl` over loopback. Its two SQLite stores use disposable synthetic data.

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
