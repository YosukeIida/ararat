import { evictDurableObject, reset, runInDurableObject } from "cloudflare:test";
import { expect, test, vi } from "vitest";
import { base64url, encode } from "../src/wire";
import { Relay } from "./measure";
import { config, epochSeed, fill, generation, group, identity, result, signedRequest } from "./support";

test("measurement survives eviction between setup, page, alarm and finish", async () => {
  await reset();
  const stub = config.RELAY.getByName("v2/measure/" + "a".repeat(32));
  const writer = await identity(fill(32, 7));
  const scope = [2n, generation, group, 1n, 1n, fill(32, 3)];
  const head = [[scope, 1n, [], fill(32, 0), fill(32, 0), null, writer.id], fill(64, 0)];
  const setup = encode([head, (await identity(epochSeed)).sign, [[writer.id, writer.sign, fill(16, 1)]]]);
  const invoke = async (request?: () => Request | Promise<Request>) => {
    await runInDurableObject(stub, async (_, ctx) => {
      const relay = new Relay(ctx, config);
      if (request) return result(await relay.fetch(await request()));
      await relay.alarm();
    });
    await evictDurableObject(stub);
  };
  const seedProof = () => runInDurableObject(stub, (_, ctx) => {
    ctx.storage.sql.exec("INSERT INTO proof VALUES (1, ?)", encode([["membership"], head]));
  });
  const log = vi.spyOn(console, "log");
  try {
    await invoke(() => new Request(config.ORIGIN + "/start", { method: "POST", body: setup }));
    await invoke(() => signedRequest("POST", "/v2/groups/" + base64url(group) + "/epochs/1/page", writer,
      encode([[fill(32, 0), 1n, 1n, fill(32, 0)], 128n, false]), { epoch: 1n, read: epochSeed, domain: "ararat-sync/v2/request" }));
    await seedProof();
    await invoke();
    await seedProof();
    await invoke(() => new Request(config.ORIGIN + "/finish"));
    expect(log.mock.calls.map(([entry]) => [entry.syncMeasure, entry.rows, entry.pageRows, entry.proofDeletes, entry.drains])).toEqual([
      ["start", 0, 0, 0, 0], ["fetch", 1, 1, 0, 0], ["alarm", 2, 0, 1, 0], ["finish", 2, 0, 1, 1],
    ]);
  } finally {
    log.mockRestore();
  }
});
