import { reset, runInDurableObject } from "cloudflare:test";
import { expect, test } from "vitest";
import { fitsState } from "../src/rotation";
import { RelayStorage } from "../src/storage";
import { config } from "./support";

test("editing the same 1,000 items again retains one row per item and both sets of proofs", async () => {
  await reset();
  const relay = config.RELAY.getByName("v2/measure/" + "b".repeat(32));
  await runInDurableObject(relay, (_, { storage }) => {
    const db = storage.sql;
    const start = db.databaseSize;
    const series = "WITH RECURSIVE seq(n) AS (VALUES(1) UNION ALL SELECT n+1 FROM seq WHERE n<1000)";
    db.exec(series + " INSERT INTO item SELECT 1,randomblob(32),n,zeroblob(4096) FROM seq").toArray();
    const items = db.databaseSize;
    db.exec(series + " INSERT INTO proof SELECT n,zeroblob(1024) FROM seq").toArray();
    const proofs = db.databaseSize;
    db.exec("UPDATE item SET v=v+1000").toArray();
    db.exec(series + " INSERT INTO proof SELECT n+1000,zeroblob(1024) FROM seq").toArray();
    expect(db.exec("SELECT count(*) AS items, min(v) AS first FROM item").one()).toEqual({ items: 1000, first: 1001 });
    expect(db.exec("SELECT count(*) AS proofs FROM proof").one()).toEqual({ proofs: 2000 });
    expect(fitsState(new RelayStorage(storage), 2000 * 1024, 4096 + 1024 + 4096)).toBe(true);
    console.log({ itemBytes: (items - start) / 1000, proofBytes: (proofs - items) / 1000 });
  });
});
