import { values } from "../src/objects";
import { binary, decode, encode, tuple } from "../src/wire";
import { metaSlot, RelayStorage } from "../src/storage";
import type { Env } from "../src/routes";
import worker, { Relay as BaseRelay } from "../src/worker";

const realNow = Date.now;

function setClock(request: Request) {
  const seconds = Number(request.headers.get("Ararat-Auth-Time") ?? 1796000000);
  const millis = Number(request.headers.get("X-Test-Clock") ?? seconds * 1000);
  Date.now = () => millis;
}

function rateLimit(max: number): RateLimit {
  let minute = 0;
  let count = 0;
  return {
    async limit() {
      const current = Math.floor(Date.now() / 60000);
      if (minute !== current) {
        minute = current;
        count = 0;
      }
      return { success: ++count <= max };
    },
  };
}

const nextGeneration = "LCwsLCwsLCwsLCwsLCwsLA";
const source = rateLimit(120);
const group = rateLimit(240);

export class Relay extends BaseRelay {
  override async fetch(request: Request) {
    setClock(request);
    this.env.GROUP_LIMIT = group;
    if (request.headers.has("X-Test-New-Generation")) this.env.DEPLOYMENT_GENERATION = nextGeneration;
    const path = new URL(request.url).pathname;
    if (path === "/rotation-status") {
      const db = new RelayStorage(this.ctx.storage);
      const writers = db.query("SELECT device FROM writer");
      const reports = db.query("SELECT device FROM writer JOIN meta ON n=7+2*slot");
      return new Response(encode([BigInt(writers.length), BigInt(reports.length), tuple(db.meta(metaSlot.boundary), 2)[0]]));
    }
    if (path === "/budgets") {
      const db = new RelayStorage(this.ctx.storage);
      const pages = db.get<{ requests: number }>("SELECT requests FROM page_budget WHERE slot=1");
      return new Response(encode([BigInt(pages?.requests ?? 0), BigInt(db.budget().ordinary)]));
    }
    if (path === "/rotate-roster") {
      const db = this.ctx.storage.sql;
      const [entry, hash, read, device, box, removed] = tuple(decode(new Uint8Array(await request.arrayBuffer())), 6);
      db.exec("INSERT INTO roster VALUES (3, 2, ?, ?)", binary(hash), binary(entry));
      db.exec("INSERT INTO handoff VALUES (2, ?, ?)", binary(device), binary(box));
      db.exec("UPDATE device SET removed=3 WHERE id=?", binary(removed));
      db.exec("UPDATE sync_group SET epoch=2, revision=3, roster_hash=?, read_key=?", binary(hash), binary(read));
      return new Response();
    }
    if (path === "/rotate-state") {
      const db = this.ctx.storage.sql;
      const [head, base, read, count] = tuple(decode(new Uint8Array(await request.arrayBuffer())), 4);
      const [scope] = tuple(tuple(head, 2)[0], 7);
      const [, , , epoch, roster, hash] = tuple(scope, 6);
      db.exec("UPDATE sync_group SET epoch=?, revision=?, roster_hash=?, base_hash=?, read_key=?",
        Number(epoch), Number(roster), binary(hash), binary(base), binary(read));
      db.exec("UPDATE meta SET b=? WHERE n=1", encode(head));
      db.exec("UPDATE meta SET b=? WHERE n=2", encode([1n, base, count]));
      db.exec("UPDATE meta SET b=? WHERE n=3", encode(new Uint8Array(Math.ceil(Number(count) / 8))));
      db.exec("UPDATE meta SET overlay=0, added=0 WHERE n IN (1,5)");
      db.exec("INSERT INTO proof VALUES (?, ?)", Number(tuple(tuple(head, 2)[0], 7)[1]), encode([["rotation", hash], head]));
      return new Response();
    }
    if (path === "/admit-state" || path === "/replace-state") {
      const db = this.ctx.storage.sql;
      const [head, key, id, prior] = tuple(decode(new Uint8Array(await request.arrayBuffer())), path === "/replace-state" ? 4 : 3);
      const [scope, revision] = tuple(tuple(head, 2)[0], 7);
      const [, , , , roster, hash] = tuple(scope, 6);
      db.exec("UPDATE sync_group SET revision=?, roster_hash=?", Number(roster), binary(hash));
      db.exec("INSERT INTO device VALUES (?, ?, x'', ?, NULL)", binary(id), binary(key), Number(roster));
      db.exec("INSERT INTO writer VALUES ((SELECT max(slot)+1 FROM writer), ?, ?)", binary(id), binary(hash).slice(0, 16));
      if (prior) {
        db.exec("UPDATE device SET removed=? WHERE id=?", Number(roster), binary(prior));
        new RelayStorage(this.ctx.storage).replaceWriter(binary(prior), binary(id));
      }
      db.exec("INSERT INTO proof VALUES (?, ?)", Number(revision), encode([["membership", hash], head]));
      db.exec("UPDATE meta SET b=? WHERE n=1", encode(head));
      return new Response();
    }
    if (new URL(request.url).pathname === "/seed-state") {
      const db = this.ctx.storage.sql;
      const [head, read, writers, base] = tuple(decode(new Uint8Array(await request.arrayBuffer())), 4);
      const manifest = decode(binary(head));
      const [scope, revision] = tuple(tuple(manifest, 2)[0], 7);
      const [, , group, , roster, hash] = tuple(scope, 6);
      const fill = (size: number, n: number) => new Uint8Array(size).fill(n);
      db.exec(`INSERT INTO sync_group (slot, group_id, epoch, revision, roster_hash, locator, read_key,
        recovery_read, recovery_admit, capsule, provision, base_hash, checkpoint, metadata)
        VALUES (1, ?, 1, ?, ?, x'', ?, x'', x'', x'', x'', x'', x'', 0)`, binary(group), Number(roster), binary(hash), binary(read));
      values(writers, 8).forEach((writer, i) => {
        const [id, key] = tuple(writer, 2);
        db.exec("INSERT INTO device VALUES (?, ?, x'', 1, NULL)", binary(id), binary(key));
        db.exec("INSERT INTO writer VALUES (?, ?, ?)", i, binary(id), fill(16, i + 1));
      });
      db.exec("INSERT INTO meta(n,b) VALUES (1, ?), (2, ?), (3, ?), (4, ?)",
        binary(head), encode([0n, base, 0n]), encode(fill(0, 0)), encode([revision, manifest]));
      return new Response();
    }
    if (request.headers.has("X-Test-Pages")) {
      this.ctx.storage.sql.exec("INSERT OR REPLACE INTO page_budget VALUES (1, ?, 0, 8000, 0)", Math.floor(Date.now() / 86400000));
    }
    if (request.headers.has("X-Test-Quota")) {
      this.ctx.storage.sql.exec("UPDATE day_budget SET ordinary = 50000, day = ?", Math.floor(Date.now() / 86400000));
    }
    if (request.headers.has("X-Test-Forget")) {
      this.ctx.storage.sql.exec("DELETE FROM blob WHERE name = (SELECT name FROM log ORDER BY seq DESC LIMIT 1)");
    }
    const response = await super.fetch(request);
    const alarm = await this.ctx.storage.getAlarm();
    if (alarm !== null && alarm <= Date.now() + 1000) await this.ctx.storage.setAlarm(realNow());
    return response;
  }
}

export default {
  async fetch(request: Request, env: Env) {
    setClock(request);
    if (["/budgets", "/rotation-status", "/seed-state", "/rotate-roster", "/admit-state", "/rotate-state", "/replace-state"].includes(new URL(request.url).pathname)) {
      return env.RELAY.getByName("v2/" + env.DEPLOYMENT_GENERATION).fetch(request);
    }
    if (request.headers.has("X-Test-New-Generation")) env = { ...env, DEPLOYMENT_GENERATION: nextGeneration };
    const relay = request.headers.has("X-Test-Second-Group")
      ? { getByName: (key: string) => env.RELAY.getByName(key + "-second") } as Env["RELAY"]
      : env.RELAY;
    const response = await worker.fetch(request, { ...env, RELAY: relay, SOURCE_LIMIT: source });
    return request.url.includes("?names=") ? new Response(await response.arrayBuffer(), response) : response;
  },
};
