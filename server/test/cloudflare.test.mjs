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
