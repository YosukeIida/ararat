import { evictDurableObject, SELF } from "cloudflare:test";
import { expect, test } from "vitest";
import { base64url, binary, decode, encode, now, failure, hash, tuple, u64key, type Bytes } from "../src/wire";
import {
  append, paced, relay, epochSeed, fill, groupPath, result, send, signedBlob, signedRequest, sql, started,
} from "./support";

const prefix = groupPath + "/epochs/1/";
const auth = { epoch: 1n, read: epochSeed };

function path(kind: string, device: Bytes, after: number, through: number, chain: Bytes) {
  return prefix + kind + "?device=" + base64url(device) + "&after=" + after + "&through=" + through + "&chain=" + base64url(chain);
}

test("range requests sign both boundaries and return the original signed bytes", async () => {
  const { author, initial } = await started();
  const one = await signedBlob(author, 1n, 1n, 1n, fill(32, 12), null, initial.digest);
  await result(await append(author, 1n, one));
  const url = path("log-range", author.id, 0, 1, one.chain);
  const signed = await signedRequest("GET", url, author, undefined, auth);
  for (const changed of [url.replace("after=0", "after=1"), url.replace("through=1", "through=2"),
    url.replace(base64url(one.chain), base64url(fill(32, 3))), url.replace("log-range", "proof-range")]) {
    await result(await SELF.fetch(signed.url.replace(url, changed), { headers: signed.headers }), 401);
  }
  await result(await send("GET", url + "&after=0", author, undefined, auth), 400);
  await result(await send("GET", url.replace("after=0", "after=2"), author, undefined, auth), 400);
  await result(await send("GET", url, author, undefined, { epoch: 1n }), 401);
  for (const kind of ["log-range", "proof-range"]) {
    for (const end of [path(kind, author.id, 0, 1, fill(32, 3)), path(kind, author.id, 0, 2, one.chain)]) {
      expect(await result(await send("GET", end, author, undefined, auth), 409)).toEqual([409n, "head"]);
    }
  }
  const two = await signedBlob(author, 1n, 1n, 2n, fill(32, 13), one.chain, initial.digest);
  await result(await append(author, 1n, two));
  expect(await result(await SELF.fetch(signed))).toEqual([[[1n, one.raw]], null]);
  const [header, nonce, sealed, signature] = tuple(decode(one.raw), 4);
  const proof = encode([header, nonce, await hash(binary(sealed)), signature]);
  const old = prefix + "proofs?device=" + base64url(author.id) + "&after=0&limit=1";
  expect(await result(await send("GET", old, author, undefined, auth))).toEqual([[decode(proof)], null]);
  expect(await result(await send("GET", path("proof-range", author.id, 0, 1, one.chain), author, undefined, auth)))
    .toEqual([[[1n, proof]], null]);
  expect(await result(await send("GET", path("log-range", author.id, 1, 1, one.chain), author, undefined, auth)))
    .toEqual([[], null]);
});

async function fixture(lengths: number[]) {
  const { author } = await started();
  const chain = fill(32, 21);
  await sql(db => {
    for (const [i, length] of lengths.entries()) {
      const seq = u64key(BigInt(i + 1)).buffer;
      const name = new Uint8Array(32);
      name.set(new Uint8Array(seq));
      db.exec("INSERT INTO log VALUES (1, ?, ?, ?, ?, zeroblob(294))", author.id.buffer, seq, name.buffer, chain.buffer);
      db.exec("INSERT INTO blob VALUES (1, ?, ?, zeroblob(?))", name.buffer, length, length);
    }
  });
  return (kind: string, after = 0) => send("GET", path(kind, author.id, after, lengths.length, chain), author, undefined, auth);
}

test("each page continues immediately after the last accepted entry", async () => {
  const read = await fixture(Array(513).fill(1303));
  for (const [kind, sizes] of [["log-range", [256, 256, 1]], ["proof-range", [512, 1]]] as const) {
    for (const count of [sizes[0] - 1, sizes[0], sizes[0] + 1]) {
      const [page] = tuple(await result(await read(kind, 513 - count)), 2);
      expect(page).toHaveLength(Math.min(count, sizes[0]));
    }
    let after = 0;

    for (const size of sizes) {
      const [page, exclusion] = tuple(await result(await read(kind, after)), 2);
      expect(exclusion).toBeNull();
      if (!Array.isArray(page)) throw new Error("Expected a page");
      expect(page.length).toBe(size);
      for (const entry of page) {
        const [seq, raw] = tuple(entry, 2);
        expect(seq).toBe(BigInt(++after));
        expect(binary(raw).length).toBe(kind === "log-range" ? 1303 : 294);
      }
    }
    expect(after).toBe(513);
  }
  await sql(db => { db.exec("DELETE FROM log WHERE seq = ?", u64key(2n).buffer); });
  for (const kind of ["log-range", "proof-range"]) {
    expect(await result(await read(kind), 409)).toEqual([409n, "missing"]);
  }
});

test("a missing final body leaves the signed end and its proof available", async () => {
  const read = await fixture([100, 100]);
  await sql(db => { db.exec("DELETE FROM blob WHERE name = (SELECT name FROM log WHERE seq = ?)", u64key(2n).buffer); });
  expect(await result(await read("log-range"), 409)).toEqual([409n, "missing"]);
  await result(await read("proof-range"));
});

test("the two MiB bound counts framing and never consumes a body that did not fit", async () => {
  const mib = 1024 * 1024;
  const read = await fixture([mib, mib - 17, mib]);
  const exact = await read("log-range");
  expect(exact.status).toBe(200);
  expect((await exact.arrayBuffer()).byteLength).toBe(2 * mib);
  await sql(db => { db.exec("UPDATE blob SET length = length + 1, body = zeroblob(length + 1) WHERE length < ?", mib); });
  for (const after of [0, 1, 2]) {
    const [page] = tuple(await result(await read("log-range", after)), 2);
    expect(tuple(tuple(page, 1)[0], 2)[0]).toBe(BigInt(after + 1));
  }
  await sql(db => { db.exec("UPDATE blob SET length = ?, body = zeroblob(?)", 2 * mib - 1, 2 * mib - 1); });
  await result(await read("log-range"), 413);
});

test.each(["requests", "rows"])("range %s stay spent across eviction until UTC midnight", async column => {
  await paced(async advance => {
    const { author, initial } = await started();
    const one = await signedBlob(author, 1n, 1n, 1n, fill(32, 12), null, initial.digest);
    await result(await append(author, 1n, one));
    const read = (kind: string) => send("GET", path(kind, author.id, 0, 1, one.chain), author, undefined, auth);
    await sql(db => {
      db.exec("INSERT INTO range_budget VALUES (1, ?, ?, ?)", Number(now() / 86400n),
        column === "rows" ? 2495904 : 0, column === "requests" ? 7968 : 0);
    });
    await result(await read("log-range"));
    await result(await read("proof-range"));
    await evictDurableObject(relay());
    for (const kind of ["log-range", "proof-range"]) {
      const stopped = await read(kind);
      expect(stopped.headers.get("Retry-After")).toBe("43200");
      expect(await result(stopped, 429)).toEqual([429n, "range"]);
    }
    const two = await signedBlob(author, 1n, 1n, 2n, fill(32, 13), one.chain, initial.digest);
    await result(await append(author, 1n, two));
    await result(await send("GET", prefix + "proofs?device=" + base64url(author.id) + "&after=0&limit=2",
      author, undefined, auth));
    advance(43199);
    expect((await read("proof-range")).headers.get("Retry-After")).toBe("1");
    advance(1);
    await result(await read("log-range"));
  });
});

test("a caught SQLITE_FULL uses the storage response understood by existing writers", async () => {
  expect(await result(failure(new Error("database or disk is full: SQLITE_FULL")), 507)).toEqual([507n, null]);
  await result(failure(new Error("SQLITE_BUSY")), 500);
});
