import type { Env } from "../src/routes";
import { binary, cbor, decode, encode, now, tuple } from "../src/wire";
import worker, { Relay as BaseRelay } from "../src/worker";

export class Relay extends BaseRelay {
  private requests = 0;
  private wakes = 0;
  private rows = 0;
  private deletions = 0;
  private proofDeletes = 0;
  private pageRows = 0;
  private alarms = 0;
  private started = false;

  override async alarm() {
    this.wakes++;
    await super.alarm();
  }

  override async fetch(request: Request) {
    this.requests++;
    const path = new URL(request.url).pathname;
    const storage = this.ctx.storage;
    const sql = storage.sql;
    if (path === "/start") {
      const [head, read, writers] = tuple(decode(new Uint8Array(await request.arrayBuffer())), 3);
      const scope = tuple(tuple(tuple(head, 2)[0], 7)[0], 6);
      if (!Array.isArray(writers)) return new Response(null, { status: 400 });
      storage.transactionSync(() => {
        sql.exec(`INSERT INTO sync_group (slot, group_id, epoch, revision, roster_hash, locator, read_key,
          recovery_read, recovery_admit, capsule, provision, base_hash, checkpoint, metadata)
          VALUES (1, ?, 1, 1, ?, x'', ?, x'', x'', x'', x'', x'', x'', 0)`,
          binary(scope[2]), binary(scope[5]), binary(read));
        for (const [index, writer] of writers.entries()) {
          const [device, key, incarnation] = tuple(writer, 3);
          sql.exec("INSERT INTO device VALUES (?, ?, x'', 1, NULL)", binary(device), binary(key));
          sql.exec("INSERT INTO writer VALUES (?, ?, ?)", index, binary(device), binary(incarnation));
        }
        sql.exec("INSERT INTO meta(n,b) VALUES (1, ?), (2, ?), (3, ?), (4, ?)", encode(head),
          encode([0n, new Uint8Array(32), 0n]), encode(new Uint8Array()), encode([1n, head]));
        sql.exec("INSERT INTO day_budget VALUES (1, ?, 0, 0, 0, 0)", Number(now() / 86400n));
      });
      const exec = sql.exec.bind(sql);
      sql.exec = <T extends Record<string, SqlStorageValue>>(statement: string, ...args: SqlStorageValue[]) => {
        const cursor = exec<T>(statement, ...args);
        this.rows += cursor.rowsWritten;
        if (/^\s*DELETE\s+FROM\s+/i.test(statement)) {
          this.deletions += cursor.rowsWritten;
          if (/^\s*DELETE\s+FROM\s+proof\b/i.test(statement)) this.proofDeletes += cursor.rowsWritten;
        }
        if (/\bINTO\s+page_budget\b/i.test(statement)) this.pageRows += cursor.rowsWritten;
        return cursor;
      };
      const setAlarm = storage.setAlarm.bind(storage);
      storage.setAlarm = async (...args) => {
        await setAlarm(...args);
        this.alarms++;
      };
      this.started = true;
      return cbor(null);
    }
    if (!this.started) return new Response(null, { status: 503 });
    if (path === "/finish") {
      const alarms = this.alarms;
      let drains = 0;
      while (sql.exec("SELECT 1 FROM proof LIMIT 1").toArray().length) {
        const before = this.proofDeletes;
        await storage.deleteAlarm();
        await super.alarm();
        drains++;
        if (before === this.proofDeletes) throw new Error("Uncollected proofs");
      }
      return cbor([this.rows, this.deletions, this.proofDeletes, this.pageRows, alarms, this.requests, this.wakes, drains].map(BigInt));
    }
    return super.fetch(request);
  }
}

export default {
  async fetch(request: Request, env: Env) {
    const { origin, pathname } = new URL(request.url);
    const run = request.headers.get("X-Measure-Run");
    if (origin !== env.ORIGIN || !run || !/^[0-9a-f]{32}$/.test(run)) return new Response(null, { status: 403 });
    const relay = env.RELAY.getByName("v2/measure/" + run);
    if (pathname === "/start" || pathname === "/finish") return relay.fetch(request);
    if (!pathname.startsWith("/v2/") && pathname !== "/v1/time") return new Response(null, { status: 404 });
    return worker.fetch(request, { ...env, RELAY: { getByName: () => relay } as unknown as Env["RELAY"] });
  },
};
