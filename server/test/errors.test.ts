import { expect, test } from "vitest";
import worker from "../src/worker";
import { type Bytes } from "../src/wire";
import { config, groupPath, identity, result, seed, signedRequest } from "./support";

test("an interrupted upload stays retryable without recording a relay error", async () => {
  const signed = await signedRequest("POST", "/v2/groups", await identity(seed));
  const request = new Request(signed, {
    body: new ReadableStream<Bytes>({
      start(controller) { controller.enqueue(Uint8Array.of(1)); },
      pull(controller) { controller.error(new TypeError("disconnected")); },
    }),
  });
  let writes = 0;
  const response = await worker.fetch(request, {
    ...config, ERRORS: { writeDataPoint() { writes++; } },
  });
  expect(writes).toBe(0);
  expect(response.headers.get("Retry-After")).toBeNull();
  expect(await result(response, 408)).toEqual([408n, null]);
});

test("the Worker records both configuration and parser failures once per request", async () => {
  for (const [notices, name] of [['{"invalid":"A"}', "HttpError"], ["{", "SyntaxError"]]) {
    const points: AnalyticsEngineDataPoint[] = [];
    const request = new Request(config.ORIGIN + groupPath + "/epochs/1/commit", { method: "POST" });
    const response = await worker.fetch(request, {
      ...config, RETIREMENT_NOTICES: notices,
      ERRORS: { writeDataPoint(point) { if (point) points.push(point); } },
    });
    expect(response.headers.get("Retry-After")).toBeNull();
    expect(await result(response, 500)).toEqual([500n, null]);
    expect(points).toHaveLength(1);
    expect(points[0].blobs?.slice(0, 3)).toEqual(["POST", "/v2/groups/:group/epochs/:epoch/commit", name]);
  }
});
