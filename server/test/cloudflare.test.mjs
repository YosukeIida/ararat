import assert from "node:assert/strict";
import { generateKeyPairSync } from "node:crypto";
import test from "node:test";
import config from "../cloudflare.config.ts";
import { relayTests, requireOnePass } from "../scripts/relay-tests.mjs";

const worker = mode => config({ mode, isPreview: false }).worker;

test("only explicit ararat-production serves the signed production origin", () => {
  const key = generateKeyPairSync("ed25519").publicKey.export({ format: "jwk" }).x;
  process.env.ARARAT_OPERATOR_PUBLIC_KEY = key;
  for (const mode of [undefined, "development", "production", "test", "staging", "staging-probe"]) {
    const other = worker(mode);
    assert.equal(other.domains?.length ?? 0, 0);
    assert.notEqual(other.name, "ararat-sync");
    assert.notEqual(other.env.OPERATOR_PUBLIC_KEY?.value, key);
  }
  const relay = worker("ararat-production");
  const staging = worker("staging").env;
  assert.equal(new Set([staging.SOURCE_LIMIT.namespace, staging.GROUP_LIMIT.namespace,
    relay.env.SOURCE_LIMIT.namespace, relay.env.GROUP_LIMIT.namespace]).size, 4);
  assert.equal(relay.name, "ararat-sync");
  assert.deepEqual(relay.domains, ["ararat-sync.iodine2.net"]);
  assert.equal(relay.env.SOURCE_LIMIT.simple.limit, 120);
  assert.equal(relay.env.GROUP_LIMIT.simple.limit, 240);
  assert.equal(relay.workersDev, false);
  assert.equal(relay.previewUrls, false);
  assert.equal(relay.observability.enabled, false);
  assert.equal(relay.env.ERRORS.type, "analytics-engine-dataset");
  assert.equal(relay.env.ERRORS.name, "ararat_sync_errors");
  assert.equal(staging.ERRORS, undefined);
  assert.equal(relay.observability.logs.invocationLogs, false);
  assert.equal(relay.env.ORIGIN.value, "https://ararat-sync.iodine2.net");
  assert.equal(relay.env.DEPLOYMENT_GENERATION.value, "RnDk0yCloqEok7QnDsFYqg");
  assert.equal(relay.env.OPERATOR_PUBLIC_KEY.value, key);
});

test("production rejects missing, malformed, weak and fixture operator keys", () => {
  delete process.env.ARARAT_OPERATOR_PUBLIC_KEY;
  assert.throws(() => worker("ararat-production"), /ARARAT_OPERATOR_PUBLIC_KEY/);
  for (const key of ["", "invalid", "A".repeat(43), worker().env.OPERATOR_PUBLIC_KEY.value,
    worker("staging").env.OPERATOR_PUBLIC_KEY.value, worker().env.OPERATOR_PUBLIC_KEY.value + "="]) {
    process.env.ARARAT_OPERATOR_PUBLIC_KEY = key;
    assert.throws(() => worker("ararat-production"), /ARARAT_OPERATOR_PUBLIC_KEY/);
  }
});

test("load instrumentation is isolated from staging and production", () => {
  delete process.env.MEASURE_ORIGIN;
  assert.throws(() => worker("measure"), /MEASURE_ORIGIN/);
  process.env.MEASURE_ORIGIN = "http://127.0.0.1:18760";
  const measure = worker("measure");
  delete process.env.MEASURE_ORIGIN;
  assert.equal(measure.env.SOURCE_LIMIT.simple.limit, 8 * 60);
  assert.equal(measure.env.GROUP_LIMIT.simple.limit, 240);
  assert.equal(worker("staging").env.SOURCE_LIMIT.simple.limit, 120);
  assert.equal(worker("checkpoint-test").env.SOURCE_LIMIT.simple.limit, 120);
  assert.equal(measure.env.ERRORS.name, "ararat_sync_errors_measure");
  assert.equal(measure.entrypoint, "./test/measure.ts");
  assert.equal(measure.workersDev, false);
  assert.equal(measure.previewUrls, false);
  assert.deepEqual(measure.domains, []);
  assert.equal(worker("staging").entrypoint, "./src/worker.ts");
  assert.notEqual(measure.name, worker("staging").name);
  assert.notEqual(measure.env.SOURCE_LIMIT.namespace, worker("staging").env.SOURCE_LIMIT.namespace);
});

test("load totals include alarms and reject missing or overlapping samples", async () => {
  const { loadMetrics } = await import("../scripts/measure.mjs");
  const cpu = (executionModel, eventType = "fetch") => ({
    $workers: { executionModel, eventType, cpuTimeMs: 2, outcome: "ok" },
  });
  const log = (syncMeasure, counts) => ({
    $workers: { executionModel: "durableObject", eventType: syncMeasure === "alarm" ? "alarm" : "fetch" },
    source: { syncMeasure, object: "a", rows: 0, deletions: 0, proofDeletes: 0, pageRows: 0, alarms: 0, drains: 0, ...counts },
  });
  const first = [cpu("stateless"), cpu("stateless"), cpu("durableObject"), log("start"),
    cpu("stateless"), cpu("durableObject"), log("fetch", { rows: 8, pageRows: 1, alarms: 1 })];
  const last = [cpu("durableObject", "alarm"), log("alarm", { rows: 2, deletions: 1, proofDeletes: 1 }),
    cpu("stateless"), cpu("durableObject"), log("finish", { rows: 3, deletions: 1, proofDeletes: 1, drains: 1 })];
  last[1].source = { message: last[1].source };
  const query = async (_, start) => start === 1 ? first : last;
  assert.deepEqual(await loadMetrics(1, 60002, 3, query), {
    cpu: 16, rows: 13, deletions: 2, proofDeletes: 2, pageRows: 1, alarms: 1, wakes: 1, drains: 1,
  });
  for (const counts of [{ rows: -1 }, { object: "b" }]) {
    const invalid = [...first, ...last.slice(0, -1), log("finish", counts)];
    await assert.rejects(loadMetrics(1, 100, 3, async () => invalid), /Invalid/);
  }
  for (const broken of [last.slice(1), last.slice(0, -1), [...last, last[1]], [...last, last[0]]]) {
    await assert.rejects(loadMetrics(1, 60002, 3, async (_, start) => start === 1 ? first : broken), /Incomplete/);
  }
});

test("all modes and rehearsal actions reject deployment overrides before running", async () => {
  const { plan } = await import("../scripts/rehearsal.mjs");
  const args = ["ararat-sync-rehearsal", "000102030405060708090a0b0c0d0e0f"];
  for (const key of ["CLOUDFLARE_CI_OVERRIDE_WORKER_NAME", "WRANGLER_CI_OVERRIDE_NAME",
    "CLOUDFLARE_ENV", "WRANGLER_API_ENVIRONMENT", "CLOUDFLARE_COMPLIANCE_REGION",
    "CLOUDFLARE_API_BASE_URL", "CF_API_BASE_URL"]) {
    const previous = process.env[key];
    try {
      for (const value of ["override-check", ""]) {
        process.env[key] = value;
        for (const mode of [undefined, "development", "production", "test", "ararat-production", "staging",
          "staging-probe", "measure", "measure-probe", "rehearsal", "rehearsal-probe",
          "rehearsal-local", "checkpoint-test"]) {
          assert.throws(() => worker(mode), { message: "Unset " + key });
        }
        for (const action of ["dry-run", "deploy", "run", "delete", "local", "smoke"]) {
          assert.throws(() => plan([action, ...args]), { message: "Unset " + key });
        }
        assert.throws(() => plan(["unknown", ...args, "temp"]), { message: "Unset " + key });
      }
    } finally {
      if (previous === undefined) delete process.env[key];
      else process.env[key] = previous;
    }
  }
});

test("only the private rehearsal Worker can receive a rehearsal", async () => {
  const { plan } = await import("../scripts/rehearsal.mjs");
  const name = "ararat-sync-rehearsal";
  const generation = "000102030405060708090a0b0c0d0e0f";
  for (const action of ["dry-run", "deploy", "run", "delete", "local", "smoke"]) {
    for (const invalid of ["ararat-sync-measure",
      name + ".example", name + "@example.com", name + "/", name + "\n", "--mode", "https://" + name + ".invalid"]) {
      assert.throws(() => plan([action, invalid, generation]), /Expected ararat-sync-rehearsal/);
    }
    assert.throws(() => plan([action, name, generation, "https://another.invalid"]));
    assert.throws(() => plan([action, name, generation + "/"]));
    assert.equal(plan([action, name, generation]).worker.name, name);
  }
  assert.throws(() => plan(["unknown", name, generation]), /Unknown action/);
  assert.throws(() => plan(["run", name, generation, "temp", "extra"]), /Unexpected arguments/);
  assert.throws(() => plan(["run", name, Buffer.from("RnDk0yCloqEok7QnDsFYqg", "base64url").toString("hex"), "temp"]));
  assert.throws(() => plan(["ararat-production", name, generation]));
  assert.deepEqual(plan(["delete", name, generation]).args, ["workers", "delete", name]);
  assert.deepEqual(plan(["deploy", name, generation]).args, ["deploy", "--mode", "rehearsal"]);
  for (const invalid of ["ararat-sync", "ararat-sync-staging"]) {
    for (const action of ["run", "deploy", "delete"]) {
      assert.throws(() => plan([action, invalid, generation, "temp"]), /Expected ararat-sync-rehearsal/);
    }
    process.env.REHEARSAL_WORKER = invalid;
    process.env.REHEARSAL_HEX = generation;
    for (const mode of ["rehearsal", "rehearsal-local", "rehearsal-probe"]) assert.throws(() => worker(mode));
  }
  process.env.REHEARSAL_WORKER = name;
  process.env.ARARAT_SYNC_HTTP_PORT = "19749";
  const relay = worker("rehearsal");
  const probe = worker("rehearsal-probe");
  assert.equal(relay.name, name);
  assert.equal(relay.entrypoint, "./src/worker.ts");
  assert.equal(relay.env.DEPLOYMENT_GENERATION.value, "AAECAwQFBgcICQoLDA0ODw");
  assert.equal(relay.env.ORIGIN.value, "https://" + name + ".invalid");
  assert.deepEqual(relay.domains, []);
  assert.equal(relay.workersDev, false);
  assert.equal(relay.previewUrls, false);
  assert.equal(relay.env.SOURCE_LIMIT.simple.limit, 120);
  assert.equal(probe.env.TARGET.worker, name);
  assert.equal(probe.env.ORIGIN.value, relay.env.ORIGIN.value);
  assert.equal(probe.env.LOOPBACK.value, "http://127.0.0.1:19749");
  const { default: proxy } = await import("../scripts/staging-probe.ts");
  let calls = 0;
  const env = {
    LOOPBACK: probe.env.LOOPBACK.value, ORIGIN: probe.env.ORIGIN.value,
    TARGET: { fetch(url, init) {
      calls++;
      assert.equal(new URL(url).origin, relay.env.ORIGIN.value);
      assert.equal(init.headers.has("Host"), false);
      assert.equal(init.redirect, "manual");
      return Response.redirect("https://another.invalid");
    } },
  };
  for (const url of ["https://another.invalid/", env.LOOPBACK + "@another.invalid/", "http://127.0.0.1:19750/"]) {
    assert.equal(proxy.fetch({ url }, env).status, 404);
  }
  assert.equal(calls, 0);
  for (const path of ["/v1/time", "//another.invalid/", "/https://another.invalid/"]) {
    const request = new Request(env.LOOPBACK + path, { headers: { Host: "another.invalid" } });
    assert.equal(proxy.fetch(request, env).status, 302);
  }
  assert.equal(calls, 3);
});

test("the relay runs new ignored tests and reports unclassified or stale names", () => {
  const list = "state::new: test\nstate::cost: test\n\n2 tests, 0 benchmarks\n";
  const excluded = { "state::cost": "Measures storage." };
  assert.deepEqual(relayTests(list, "state::", excluded), ["state::new"]);
  assert.throws(() => relayTests("other::lost: test\n" + list, "state::", excluded), /other::lost/);
  assert.throws(() => relayTests(list, "state::", { "state::gone": "Retired." }), /state::gone/);
  assert.throws(() => relayTests(list, "state::", { "state::cost": " " }), /state::cost/);
});

test("a successful cargo exit with zero exact matches fails the relay run", () => {
  requireOnePass("state::new", "test result: ok. 1 passed; 0 failed; 0 ignored;");
  assert.throws(() => requireOnePass("state::new", "test result: ok. 0 passed; 0 failed; 0 ignored;"), /state::new/);
});
