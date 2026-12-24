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
  assert.deepEqual(log.mock.calls.map(({ arguments: [{ locations, ...record }] }) => record), [{
    event: "sync-relay-error", method: "POST", route: "/v2/groups/:group/epochs/:epoch/commit",
    name: "Error", message: "SQLITE_BUSY",
  }]);
});

test("unrecognized errors and requests omit arbitrary text", async t => {
  const log = t.mock.method(console, "error", () => {});
  const request = new Request("https://private.example/private-path?key=private-key", { method: "private-method" });
  const response = failure(new TypeError("private-body: SQLITE_PRIVATE_KEY"), request);
  assert.equal(response.status, 500);
  assert.deepEqual(decode(new Uint8Array(await response.arrayBuffer())), [500n, null]);
  assert.deepEqual(log.mock.calls.map(({ arguments: [{ locations, ...record }] }) => record), [{
    event: "sync-relay-error", method: "other", route: "unknown",
    name: "TypeError", message: "Exception message omitted",
  }]);
});

test("relay error locations come from runtime frames even when the message imitates a frame", t => {
  const log = t.mock.method(console, "error", () => {});
  function failureOrigin() {
    return new Error("private-body\n    at privateDevice (privateKey.ts:12:34)\nhttps://private.example/group");
  }
  function inner() {
    return failureOrigin();
  }
  function outer() {
    return inner();
  }
  function beyondLimit() {
    return outer();
  }
  const prepare = Error.prepareStackTrace;
  const response = failure(beyondLimit(), new Request("https://example.invalid/v1/time"), "time");
  assert.equal(response.status, 500);
  assert.equal(Error.prepareStackTrace, prepare);
  const [[record]] = log.mock.calls.map(call => call.arguments);
  assert.equal(record.locations?.length, 3);
  assert.match(record.locations[0], /^failureOrigin \(wire\.test\.mjs:\d+:\d+\)$/);
  assert.match(record.locations[1], /^inner \(wire\.test\.mjs:\d+:\d+\)$/);
  assert.match(record.locations[2], /^outer \(wire\.test\.mjs:\d+:\d+\)$/);
  assert.doesNotMatch(JSON.stringify(record), /private|file:\/\/|\/Users\//);
});

test("relay errors omit locations when only stack text is available", t => {
  const log = t.mock.method(console, "error", () => {});
  const error = new Error("private-body");
  error.stack = "Error: private-body\n    at privateDevice (privateKey.ts:12:34)";
  const response = failure(error, new Request("https://example.invalid/v1/time"), "time");
  assert.equal(response.status, 500);
  assert.equal(log.mock.callCount(), 1);
  assert.equal(Object.hasOwn(log.mock.calls[0].arguments[0], "locations"), false);
});

test("HttpError stays silent and preserves the response and retry header", async t => {
  const log = t.mock.method(console, "error", () => {});
  const response = failure(new HttpError(429, 60n), new Request("https://example.invalid/v1/time"), "time");
  assert.equal(response.status, 429);
  assert.equal(response.headers.get("Retry-After"), "60");
  assert.deepEqual(decode(new Uint8Array(await response.arrayBuffer())), [429n, 60n]);
  assert.equal(log.mock.callCount(), 0);
});
