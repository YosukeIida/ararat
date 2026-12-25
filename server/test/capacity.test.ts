import { expect, test } from "vitest";
import { RelayStorage, maxSlot } from "../src/storage";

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
