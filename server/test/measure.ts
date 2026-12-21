import { AsyncLocalStorage } from "node:async_hooks";
import type { Env } from "../src/routes";
import { binary, cbor, decode, encode, now, tuple } from "../src/wire";
import worker, { Relay as BaseRelay } from "../src/worker";

function counters(syncMeasure: string, object: string) {
  return { syncMeasure, object, rows: 0, deletions: 0, proofDeletes: 0, pageRows: 0, alarms: 0, drains: 0 };
}

const invocation = new AsyncLocalStorage<ReturnType<typeof counters>>();

export class Relay extends BaseRelay {
  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    const storage = ctx.storage;
    const sql = storage.sql;
    const exec = sql.exec.bind(sql);
    sql.exec = <T extends Record<string, SqlStorageValue>>(statement: string, ...args: SqlStorageValue[]) => {
      const cursor = exec<T>(statement, ...args);
      const sample = invocation.getStore();
      if (!sample || sample.syncMeasure === "start") return cursor;
      sample.rows += cursor.rowsWritten;
      if (/^\s*DELETE\s+FROM\s+/i.test(statement)) {
        sample.deletions += cursor.rowsWritten;
        if (/^\s*DELETE\s+FROM\s+proof\b/i.test(statement)) sample.proofDeletes += cursor.rowsWritten;
      }
      if (/\bINTO\s+page_budget\b/i.test(statement)) sample.pageRows += cursor.rowsWritten;
      return cursor;
    };
    const setAlarm = storage.setAlarm.bind(storage);
    storage.setAlarm = async (...args) => {
      await setAlarm(...args);
      const sample = invocation.getStore();
      if (sample && sample.syncMeasure !== "finish") sample.alarms++;
    };
  }

  private async measure<T>(kind: string, work: (sample: ReturnType<typeof counters>) => Promise<T>) {
    const sample = counters(kind, this.ctx.id.toString());
    try {
      return await invocation.run(sample, work, sample);
    } finally {
      console.log(this.env.ORIGIN === "http://127.0.0.1:18760" ? JSON.stringify(sample) : sample);
    }
  }

  override async alarm() {
    await this.measure("alarm", () => super.alarm());
  }

  override async fetch(request: Request) {
    const path = new URL(request.url).pathname;
    const kind = path === "/start" ? "start" : path === "/finish" ? "finish" : "fetch";
    return this.measure(kind, sample => this.dispatch(request, sample));
  }

  private async dispatch(request: Request, sample: ReturnType<typeof counters>) {
    const storage = this.ctx.storage;
    const sql = storage.sql;
    if (sample.syncMeasure === "start") {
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
      return cbor(null);
    }
    if (!sql.exec("SELECT 1 FROM sync_group WHERE slot = 1").toArray().length) {
      return new Response(null, { status: 503 });
    }
    if (sample.syncMeasure === "finish") {
      while (sql.exec("SELECT 1 FROM proof LIMIT 1").toArray().length) {
        const before = sample.proofDeletes;
        await storage.deleteAlarm();
        await super.alarm();
        sample.drains++;
        if (before === sample.proofDeletes) throw new Error("Uncollected proofs");
      }
      return cbor(null);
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
