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

test("load CPU includes alarms and rejects missing or overlapping invocations", async () => {
  const { loadCpu } = await import("../scripts/measure.mjs");
  const sample = (executionModel, eventType = "fetch") => ({
    $workers: { executionModel, eventType, cpuTimeMs: 2, outcome: "ok" },
  });
  const fetches = [sample("stateless"), sample("stateless"), sample("durableObject")];
  const alarm = sample("durableObject", "alarm");
  const query = async (_, start) => start === 1 ? fetches : [alarm];
  assert.equal(await loadCpu(1, 120002, 1, 1, query), 8);
  await assert.rejects(loadCpu(1, 120002, 1, 0, query), /overlapping/);
  await assert.rejects(loadCpu(1, 100, 1, 1, query), /Incomplete/);
});
