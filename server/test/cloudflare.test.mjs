import assert from "node:assert/strict";
import { generateKeyPairSync } from "node:crypto";
import test from "node:test";
import config from "../cloudflare.config.ts";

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
  assert.equal(worker("http-test").env.SOURCE_LIMIT.simple.limit, 120);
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
