import { DurableObject } from "cloudflare:workers";
import { blob, genesis } from "./objects";
import { authenticate, bodyLimit, deployment, fresh, proof, recoveryReadProof, route, type Env, type Proof } from "./routes";
import {
  HttpError, binary, boundedBody, cbor, decode, equal, failure, fromKey,
  hash, now, raw, requireThat, tuple, u64key, uint, validSignature, type Bytes,
} from "./wire";

interface Group extends Record<string, SqlStorageValue> {
  group_id: ArrayBuffer;
  device: ArrayBuffer;
  sign_key: ArrayBuffer;
  read_key: ArrayBuffer;
  roster_hash: ArrayBuffer;
  base_hash: ArrayBuffer;
}

interface Log extends Record<string, SqlStorageValue> {
  seq: ArrayBuffer;
  name: ArrayBuffer;
  chain: ArrayBuffer;
}

interface RecoveryRow extends Record<string, SqlStorageValue> {
  group_id: ArrayBuffer;
  roster_hash: ArrayBuffer;
  entry: ArrayBuffer;
  capsule: ArrayBuffer;
}

type Query = <T extends Record<string, SqlStorageValue>>(
  statement: string, ...params: SqlStorageValue[]
) => T[];

const maxTail = 8 * 1024 * 1024;
const maxEntries = 1024n;
const bytes = (data: ArrayBuffer) => new Uint8Array(data);

export class Relay extends DurableObject<Env> {
  private minute = 0n;
  private deviceRequests = 0;

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.storage.sql.exec(`
      CREATE TABLE IF NOT EXISTS sync_group (
        slot INTEGER PRIMARY KEY CHECK (slot = 1),
        group_id BLOB NOT NULL,
        device BLOB NOT NULL,
        sign_key BLOB NOT NULL,
        read_key BLOB NOT NULL,
        roster_hash BLOB NOT NULL,
        base_hash BLOB NOT NULL,
        entry BLOB NOT NULL,
        provision BLOB NOT NULL,
        manifest BLOB NOT NULL,
        locator BLOB NOT NULL,
        capsule BLOB NOT NULL
      ) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS log (
        seq BLOB PRIMARY KEY CHECK (length(seq) = 8),
        name BLOB NOT NULL,
        chain BLOB NOT NULL,
        detached BLOB NOT NULL,
        charged INTEGER NOT NULL
      ) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS blob (
        name BLOB PRIMARY KEY,
        body BLOB NOT NULL
      ) WITHOUT ROWID;
      CREATE TABLE IF NOT EXISTS nonce (
        device BLOB NOT NULL,
        value BLOB NOT NULL,
        expires INTEGER NOT NULL,
        PRIMARY KEY (device, value)
      ) WITHOUT ROWID;
      CREATE INDEX IF NOT EXISTS nonce_expiry ON nonce(expires);
    `);
  }

  private consume(sql: Query, auth: Proof) {
    fresh(auth.timestamp);
    const used = sql("SELECT 1 FROM nonce WHERE device = ? AND value = ?", auth.device.buffer, auth.nonce.buffer);
    requireThat(used.length === 0, 401);
    sql(`DELETE FROM nonce WHERE (device, value) IN (
      SELECT device, value FROM nonce WHERE expires < ? ORDER BY expires LIMIT 8
    )`, Number(now()));
    sql("INSERT INTO nonce VALUES (?, ?, ?)", auth.device.buffer, auth.nonce.buffer, Number(auth.timestamp + 120n));
  }

  private async limitAuthenticated(groupKey: string) {
    const minute = now() / 60n;
    if (this.minute !== minute) {
      this.minute = minute;
      this.deviceRequests = 0;
    }
    if (this.deviceRequests >= 60) throw new HttpError(429, 60n);
    ++this.deviceRequests;
    if (!(await this.env.GROUP_LIMIT.limit({ key: groupKey })).success) throw new HttpError(429, 60n);
  }

  async fetch(request: Request): Promise<Response> {
    let rowsRead = 0;
    let rowsWritten = 0;
    let operation = "invalid";
    const storage = this.ctx.storage;
    function sql<T extends Record<string, SqlStorageValue>>(statement: string, ...params: SqlStorageValue[]): T[] {
      const cursor = storage.sql.exec<T>(statement, ...params);
      const rows = cursor.toArray();
      rowsRead += cursor.rowsRead;
      rowsWritten += cursor.rowsWritten;
      return rows;
    }
    let response: Response;
    try {
      const scope = deployment(this.env);
      const target = route(request, scope.origin);
      operation = target.kind;
      requireThat(target.kind !== "time", 404);
      if (target.kind === "recovery") {
        const load = () => sql<RecoveryRow>(
          "SELECT group_id, roster_hash, entry, capsule FROM sync_group WHERE locator = ?",
          target.locator.buffer,
        )[0];
        const row = load();
        requireThat(row, 401);
        const auth = recoveryReadProof(request);
        const statement = tuple(tuple(decode(bytes(row.entry)), 3)[0], 17);
        const message = [
          "ararat-sync/v1/request", "recovery-read", "GET", scope.origin, target.target, target.locator,
          null, auth.timestamp, auth.nonce, await hash(new Uint8Array()),
        ];
        requireThat(await validSignature(binary(statement[10], 32), message, auth.signature), 401);
        await this.limitAuthenticated(scope.key);
        fresh(auth.timestamp);
        const committed = load();
        requireThat(committed && equal(bytes(committed.roster_hash), bytes(row.roster_hash)), 401);
        const active = tuple(tuple(decode(bytes(committed.entry)), 3)[0], 17);
        return cbor([bytes(committed.group_id), uint(active[3], 1n), bytes(committed.roster_hash),
          bytes(committed.capsule), uint(active[4], 1n)]);
      }
      const reading = request.method === "GET";
      const auth = proof(request, reading && target.kind !== "bootstrap");
      const body = await boundedBody(request, bodyLimit(target));

      if (target.kind === "create") {
        const initial = await genesis(body, scope);
        requireThat(equal(initial.device, auth.device), 401);
        await authenticate(request, scope.origin, target, auth, body, initial.signKey, null);
        await this.limitAuthenticated(scope.key);
        response = storage.transactionSync(() => {
          this.consume(sql, auth);
          if (sql("SELECT 1 FROM sync_group WHERE slot = 1").length) return failure(new HttpError(409));
          sql("INSERT INTO sync_group VALUES (1, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
            initial.groupId.slice().buffer, initial.device.slice().buffer, initial.signKey.slice().buffer, initial.readKey.slice().buffer,
            initial.entryHash.buffer, initial.manifestHash.slice().buffer,
            initial.entry.slice().buffer, initial.provision.buffer, initial.manifest.slice().buffer,
            initial.locator.slice().buffer, initial.capsule.slice().buffer);
          sql("INSERT INTO blob VALUES (?, ?)", initial.chunkName.slice().buffer, initial.inline.slice().buffer);
          return cbor([initial.groupId, initial.entryHash]);
        });
      } else {
        const getGroup = () => sql<Group>(
          "SELECT group_id, device, sign_key, read_key, roster_hash, base_hash FROM sync_group WHERE slot = 1",
        )[0];
        const group = getGroup();
        requireThat(group && equal(bytes(group.group_id), target.group) && equal(bytes(group.device), auth.device), 401);
        await authenticate(request, scope.origin, target, auth, body, bytes(group.sign_key), bytes(group.read_key));
        await this.limitAuthenticated(scope.key);
        if ("epoch" in target) requireThat(target.epoch === 1n, 409);

        if (target.kind === "append") {
          const info = await blob(body, bytes(group.sign_key), "log");
          const seq = uint(info.coordinate, 1n);
          const previous = seq === 1n ? null : binary(info.previous, 32);
          requireThat((seq !== 1n || info.previous === null) &&
            info.revision === 1n && info.epoch === target.epoch &&
            equal(info.device, auth.device) && equal(info.group, target.group) && equal(info.name, target.name));
          const checkpoint = binary(info.checkpoint, 32);
          const chain = await hash(info.proof);
          response = storage.transactionSync(() => {
            const current = getGroup();
            requireThat(current && equal(bytes(current.group_id), target.group) &&
              equal(bytes(current.device), auth.device) && equal(bytes(current.sign_key), bytes(group.sign_key)) &&
              equal(bytes(current.roster_hash), bytes(group.roster_hash)), 401);
            this.consume(sql, auth);
            const sequence = u64key(seq);
            const accepted = sql<Log>("SELECT seq, name, chain FROM log WHERE seq = ?", sequence.buffer)[0];
            if (accepted) {
              return equal(bytes(accepted.chain), chain)
                ? cbor([target.epoch, auth.device, seq, bytes(accepted.chain)])
                : failure(new HttpError(409));
            }
            const head = sql<Log & { charged: number }>(
              "SELECT seq, name, chain, charged FROM log ORDER BY seq DESC LIMIT 1",
            )[0];
            if (seq !== (head ? fromKey(head.seq) : 0n) + 1n ||
                (head && (!previous || !equal(previous, bytes(head.chain)))) ||
                !equal(checkpoint, bytes(current.base_hash))) return failure(new HttpError(409));
            const charged = (head?.charged ?? 0) + body.length + 128;
            if (seq > maxEntries || charged > maxTail) return failure(new HttpError(507));
            if (sql("SELECT 1 FROM blob WHERE name = ?", target.name.buffer).length) return failure(new HttpError(409));
            sql("INSERT INTO log VALUES (?, ?, ?, ?, ?)",
              sequence.buffer, target.name.buffer, chain.buffer, info.proof.buffer, charged);
            sql("INSERT INTO blob VALUES (?, ?)", target.name.buffer, body.buffer);
            return cbor([target.epoch, auth.device, seq, chain]);
          });
        } else if (target.kind === "bootstrap") {
          const [stored] = sql<{ entry: ArrayBuffer; provision: ArrayBuffer }>(
            "SELECT entry, provision FROM sync_group WHERE slot = 1",
          );
          response = cbor([1n, bytes(group.roster_hash), target.after === 0n ? [bytes(stored.entry)] : [],
            null, decode(bytes(stored.provision))]);
        } else if (target.kind === "manifest") {
          requireThat(equal(bytes(group.base_hash), target.name), 404);
          response = raw(bytes(sql<{ manifest: ArrayBuffer }>("SELECT manifest FROM sync_group WHERE slot = 1")[0].manifest));
        } else if (target.kind === "blob") {
          const [stored] = sql<{ body: ArrayBuffer }>("SELECT body FROM blob WHERE name = ?", target.name.buffer);
          requireThat(stored, 404);
          response = raw(bytes(stored.body));
        } else {
          const visible = target.kind === "heads" || equal(target.device, bytes(group.device));
          const head = visible ? sql<Log>("SELECT seq, name, chain FROM log ORDER BY seq DESC LIMIT 1")[0] : undefined;
          if (target.kind === "heads") {
            response = cbor([head ? [[1n, bytes(group.device), fromKey(head.seq), bytes(head.chain)]] : [],
              bytes(group.roster_hash), bytes(group.base_hash), bytes(group.base_hash), []]);
          } else {
            const list = visible ? sql<Log>("SELECT seq, name, chain FROM log WHERE seq > ? ORDER BY seq LIMIT ?",
              u64key(target.after).buffer, Number(target.limit)) : [];
            const link = (row: Log) => [fromKey(row.seq), bytes(row.name), bytes(row.chain)];
            response = cbor([head ? link(head) : [0n, null, null], list.map(link)]);
          }
        }
      }
    } catch (error) {
      response = failure(error);
    }
    if (this.env.METRICS === "1") {
      console.log({ syncRelay: operation, status: response.status, rowsRead, rowsWritten,
        sqliteBytes: storage.sql.databaseSize });
    }
    return response;
  }
}
