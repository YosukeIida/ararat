import { expect, test } from "vitest";
import { RelayStorage, maxSlot } from "../src/storage";
import { append, epochSeed, fill, groupPath, result, send, signedBlob, sql, started } from "./support";

const ordinary = 1_000_000_000 - 240 * 1024 * 1024 - 256 * 1024 - 65536;

test("the last ordinary byte leaves a full rotation and its metadata available", () => {
  for (const remaining of [0, 1, 2]) {
    const storage = { sql: { databaseSize: ordinary - remaining } } as DurableObjectStorage;
    const db = new RelayStorage(storage);
    if (remaining === 0) expect(() => db.capacity(undefined, 0, 1)).toThrow("507");
    else db.capacity(undefined, 0, 1);
    db.capacity(undefined, 256 * 1024, maxSlot, true);
  }
});

test("limits and append agree on physical space and charge the unique blob index once", async () => {
  const a = await started();
  const limits = async () => await result(await send("GET", groupPath + "/epochs/1/limits", a.author,
    undefined, { epoch: 1n, read: epochSeed })) as bigint[];
  const before = await limits();
  const log = await signedBlob(a.author, 1n, 1n, 1n, fill(32, 34), null, a.initial.digest);
  const receipt = await result(await append(a.author, 1n, log));
  const after = await limits();
  expect(after[6] - before[6]).toBe(8n);
  expect(after[5]).toBe(BigInt(ordinary - await sql(db => db.databaseSize)));
  expect(await result(await append(a.author, 1n, log))).toEqual(receipt);
  expect((await limits()).slice(0, 5)).toEqual(after.slice(0, 5));
  expect(await sql(db => db.exec("INSERT INTO blob VALUES (2, zeroblob(32), 1, zeroblob(1))").rowsWritten)).toBe(2);
});

test("the last log and last charged byte can be acknowledged again at capacity", async () => {
  const a = await started();
  const last = await signedBlob(a.author, 1n, 1n, 1n, fill(32, 43), null, a.initial.digest);
  const total = 224 * 1024 * 1024;
  await sql(db => db.exec("UPDATE sync_group SET log_count = 99999, log_bytes = ?", total - last.raw.length - 127).toArray());
  await result(await append(a.author, 1n, last), 507);
  await sql(db => db.exec("UPDATE sync_group SET log_bytes = log_bytes - 1").toArray());
  const receipt = await result(await append(a.author, 1n, last));
  expect(await result(await append(a.author, 1n, last))).toEqual(receipt);
  await sql(db => db.exec("UPDATE sync_group SET log_bytes = 0").toArray());
  const next = await signedBlob(a.author, 1n, 1n, 2n, fill(32, 44), last.chain, a.initial.digest);
  await result(await append(a.author, 1n, next), 507);
});
