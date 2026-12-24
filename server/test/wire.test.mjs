import assert from "node:assert/strict";
import test from "node:test";
import { decode, failure, HttpError } from "../src/wire.ts";

test("unexpected relay errors log only the method, route shape, and safe diagnostic", async t => {
  const log = t.mock.method(console, "error", () => {});
  const group = "MS4xMjM0NTY3ODkwYWJjZA";
  const url = `https://private.example/v2/groups/${group}/epochs/123/commit`;
  const request = new Request(url, {
    method: "POST", body: "private-body",
    headers: { "Ararat-Auth-Device": "private-device", "Ararat-Auth-Epoch-Proof": "private-key" },
  });
  const error = new Error(`private-body private-device private-key ${url}: SQLITE_BUSY`);
  error.name = group;
  const response = failure(error, request, "commit");
  assert.equal(response.status, 500);
  assert.deepEqual(decode(new Uint8Array(await response.arrayBuffer())), [500n, null]);
  assert.deepEqual(log.mock.calls.map(call => call.arguments), [[{
    event: "sync-relay-error", method: "POST", route: "/v2/groups/:group/epochs/:epoch/commit",
    name: "Error", message: "SQLITE_BUSY",
  }]]);
});

test("unrecognized errors and requests omit arbitrary text", async t => {
  const log = t.mock.method(console, "error", () => {});
  const request = new Request("https://private.example/private-path?key=private-key", { method: "private-method" });
  const response = failure(new TypeError("private-body: SQLITE_PRIVATE_KEY"), request);
  assert.equal(response.status, 500);
  assert.deepEqual(decode(new Uint8Array(await response.arrayBuffer())), [500n, null]);
  assert.deepEqual(log.mock.calls.map(call => call.arguments), [[{
    event: "sync-relay-error", method: "other", route: "unknown",
    name: "TypeError", message: "Exception message omitted",
  }]]);
});

test("HttpError stays silent and preserves the response and retry header", async t => {
  const log = t.mock.method(console, "error", () => {});
  const response = failure(new HttpError(429, 60n), new Request("https://example.invalid/v1/time"), "time");
  assert.equal(response.status, 429);
  assert.equal(response.headers.get("Retry-After"), "60");
  assert.deepEqual(decode(new Uint8Array(await response.arrayBuffer())), [429n, 60n]);
  assert.equal(log.mock.callCount(), 0);
});
