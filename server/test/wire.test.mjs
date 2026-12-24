import assert from "node:assert/strict";
import test from "node:test";
import { decode, failure, HttpError } from "../src/wire.ts";

const time = new Request("https://example.invalid/v1/time");

async function checkResponse(response, status, retry = null) {
  assert.equal(response.status, status);
  assert.equal(response.headers.get("Retry-After"), retry === null ? null : String(retry));
  assert.deepEqual(decode(new Uint8Array(await response.arrayBuffer())), [BigInt(status), retry]);
}

test("one point contains only fixed diagnostics even with private inputs in every source", async () => {
  const points = [];
  const dataset = { writeDataPoint: point => points.push(point) };
  const group = "MS4xMjM0NTY3ODkwYWJjZA";
  const url = `https://private.example/v2/groups/${group}/epochs/123/commit`;
  const request = new Request(url, {
    method: "POST", body: "private-body",
    headers: { "Ararat-Auth-Device": "private-device", "Ararat-Auth-Epoch-Proof": "private-key",
      "CF-Connecting-IP": "192.0.2.42" },
  });
  const error = new Error(`private-body private-device private-key ${url}: SQLITE_BUSY`);
  error.name = group;
  error.stack = "Error: private-body\n    at privateDevice (privateKey.ts:12:34)";
  error.retryable = true;
  error.overloaded = "private-device";
  error.durableObjectReset = true;
  await checkResponse(failure(error, { dataset, request, kind: "commit" }), 500);
  assert.deepEqual(points, [{
    indexes: ["sync-relay-error"],
    blobs: ["POST", "/v2/groups/:group/epochs/:epoch/commit", "Error", "SQLITE_BUSY",
      '{"retryable":true,"overloaded":false,"durableObjectReset":true}'],
  }]);
});

test("unknown methods, URLs and exception text never enter the point", async () => {
  const points = [];
  const dataset = { writeDataPoint: point => points.push(point) };
  const request = new Request("https://private.example/private-path?key=private-key", { method: "private-method" });
  const error = new TypeError("private-body: SQLITE_PRIVATE_KEY");
  error.overloaded = true;
  error.stack = "private";
  await checkResponse(failure(error, { dataset, request }), 500);
  assert.deepEqual(points, [{
    indexes: ["sync-relay-error"],
    blobs: ["other", "unknown", "TypeError", "Exception message omitted",
      '{"retryable":false,"overloaded":true,"durableObjectReset":false}'],
  }]);
});

test("only the first three runtime frames identify the failure location", () => {
  const points = [];
  const dataset = { writeDataPoint: point => points.push(point) };
  function failureOrigin() {
    return new Error("private-body\n    at privateDevice (privateKey.ts:12:34)\nhttps://private.example/group");
  }
  function inner() {
    return failureOrigin();
  }
  function outer() {
    return inner();
  }
  const prepare = Error.prepareStackTrace;
  failure(outer(), { dataset, request: time, kind: "time" });
  assert.equal(Error.prepareStackTrace, prepare);
  const locations = points[0].blobs.slice(5);
  assert.equal(locations.length, 3);
  assert.match(locations[0], /^failureOrigin \(wire\.test\.mjs:\d+:\d+\)$/);
  assert.match(locations[1], /^inner \(wire\.test\.mjs:\d+:\d+\)$/);
  assert.match(locations[2], /^outer \(wire\.test\.mjs:\d+:\d+\)$/);
  assert.doesNotMatch(JSON.stringify(points), /private|file:\/\/|\/Users\//);
});

test("a failed write cannot change the response or cause a retry", async () => {
  let writes = 0;
  const dataset = { writeDataPoint() { writes++; throw new Error("unavailable"); } };
  const context = { dataset, request: time, kind: "time" };
  await checkResponse(failure(new HttpError(429, 60n), context), 429, 60n);
  assert.equal(writes, 0);
  await checkResponse(failure(new HttpError(500, 30n), context), 500, 30n);
  await checkResponse(failure(new Error("unexpected"), context), 500);
  await checkResponse(failure(new Error("SQLITE_FULL"), context), 507);
  assert.equal(writes, 3);
});
