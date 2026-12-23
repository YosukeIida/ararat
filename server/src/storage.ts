import { binary, decode, encode, equal, fromKey, HttpError, now, requireThat, tuple, u64key, uint, type Bytes, type Value } from "./wire";
import { fresh, principal, type Proof, type Route } from "./routes";

export const metaSlot = { expired: -3, retired: -2, switched: -1, head: 1, base: 2, bitmap: 3, boundary: 4, collected: 5 };

export const stateSchema = `
CREATE TABLE IF NOT EXISTS page_budget (
  slot INTEGER PRIMARY KEY CHECK (slot = 1), day INTEGER NOT NULL, reads INTEGER NOT NULL, requests INTEGER NOT NULL,
  next_lease INTEGER NOT NULL
);
CREATE TABLE IF NOT EXISTS base (n INTEGER PRIMARY KEY, b BLOB NOT NULL, digest BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS rotation (
  slot INTEGER PRIMARY KEY AUTOINCREMENT, id BLOB UNIQUE, size INTEGER, controls INTEGER,
  retries INTEGER, attempts INTEGER, count INTEGER, total INTEGER, cut INTEGER, parts INTEGER, maps INTEGER DEFAULT 1, idx BLOB
);
CREATE TABLE IF NOT EXISTS item (
  e INTEGER NOT NULL, k BLOB NOT NULL, v INTEGER NOT NULL, b BLOB NOT NULL, PRIMARY KEY (e, k)
);
CREATE INDEX IF NOT EXISTS item_revision ON item(e, v, k);
CREATE TABLE IF NOT EXISTS proof (v INTEGER PRIMARY KEY, b BLOB NOT NULL);
CREATE TABLE IF NOT EXISTS meta (
  n INTEGER PRIMARY KEY, b BLOB NOT NULL, overlay INTEGER DEFAULT 0,
  added INTEGER DEFAULT 0, proof_bytes INTEGER DEFAULT 0
);
CREATE TABLE IF NOT EXISTS writer (
  slot INTEGER PRIMARY KEY CHECK (slot >= 0), device BLOB NOT NULL UNIQUE, incarnation BLOB NOT NULL
);
CREATE TRIGGER IF NOT EXISTS retire_writers AFTER UPDATE OF epoch ON sync_group
WHEN NEW.epoch > OLD.epoch BEGIN
  DELETE FROM meta WHERE n = -2;
  DELETE FROM meta WHERE n IN (
    SELECT 6 + 2 * slot FROM writer JOIN device ON writer.device = device.id WHERE removed IS NOT NULL
    UNION ALL SELECT 7 + 2 * slot FROM writer JOIN device ON writer.device = device.id WHERE removed IS NOT NULL
  );
  DELETE FROM writer WHERE device IN (SELECT id FROM device WHERE removed IS NOT NULL);
END;
`;

export const schema = `
CREATE TABLE IF NOT EXISTS sync_group (
  slot INTEGER PRIMARY KEY CHECK (slot = 1), group_id BLOB NOT NULL, epoch INTEGER NOT NULL,
  revision INTEGER NOT NULL, roster_hash BLOB NOT NULL, locator BLOB NOT NULL,
  read_key BLOB NOT NULL, recovery_read BLOB NOT NULL, recovery_admit BLOB NOT NULL,
  capsule BLOB NOT NULL, provision BLOB NOT NULL, base_hash BLOB NOT NULL, checkpoint BLOB NOT NULL,
  tail_count INTEGER NOT NULL DEFAULT 0, tail_bytes INTEGER NOT NULL DEFAULT 0,
  log_count INTEGER NOT NULL DEFAULT 0, log_bytes INTEGER NOT NULL DEFAULT 0,
  metadata INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS roster (
  revision INTEGER PRIMARY KEY, epoch INTEGER NOT NULL, digest BLOB NOT NULL, entry BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS device (
  id BLOB PRIMARY KEY, sign BLOB NOT NULL, seal BLOB NOT NULL, added INTEGER NOT NULL, removed INTEGER
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS handoff (
  epoch INTEGER, device BLOB, body BLOB NOT NULL,
  PRIMARY KEY (epoch, device)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS log (
  epoch INTEGER, device BLOB, seq BLOB, name BLOB NOT NULL, chain BLOB NOT NULL, detached BLOB NOT NULL,
  PRIMARY KEY (epoch, device, seq)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS blob (
  epoch INTEGER, name BLOB, length INTEGER NOT NULL, body BLOB NOT NULL,
  PRIMARY KEY (epoch, name)
);
CREATE TABLE IF NOT EXISTS stream_head (
  epoch INTEGER, device BLOB, seq BLOB NOT NULL, name BLOB NOT NULL, chain BLOB NOT NULL,
  PRIMARY KEY (epoch, device)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS manifest (
  digest BLOB PRIMARY KEY, epoch INTEGER NOT NULL, author BLOB NOT NULL, snapshot BLOB NOT NULL UNIQUE,
  body BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS snapshot_chunk (
  snapshot_id BLOB, idx INTEGER, epoch INTEGER NOT NULL, name BLOB NOT NULL,
  digest BLOB NOT NULL, padded INTEGER NOT NULL, length INTEGER NOT NULL, body BLOB NOT NULL,
  PRIMARY KEY (snapshot_id, idx)
) WITHOUT ROWID;
CREATE UNIQUE INDEX IF NOT EXISTS snapshot_name ON snapshot_chunk(epoch, name);
CREATE TABLE IF NOT EXISTS snapshot_cleanup (snapshot BLOB PRIMARY KEY) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS stage (
  slot INTEGER PRIMARY KEY CHECK (slot = 1), id BLOB NOT NULL, snapshot BLOB NOT NULL,
  holder BLOB NOT NULL, lease BLOB, roster BLOB NOT NULL, expires INTEGER NOT NULL,
  count INTEGER NOT NULL DEFAULT 0, bytes INTEGER NOT NULL DEFAULT 0
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS lease (
  slot INTEGER PRIMARY KEY CHECK (slot = 1), id BLOB NOT NULL, holder BLOB NOT NULL,
  purpose TEXT NOT NULL, roster BLOB NOT NULL, checkpoint BLOB NOT NULL, heads BLOB NOT NULL,
  expires INTEGER NOT NULL, provisional INTEGER NOT NULL, day INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS provisional (
  slot INTEGER PRIMARY KEY CHECK (slot = 1), id BLOB NOT NULL, sign BLOB NOT NULL, seal BLOB NOT NULL, roster BLOB NOT NULL, expires INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS epoch_close (
  epoch INTEGER PRIMARY KEY, frozen BLOB NOT NULL, cutoff BLOB NOT NULL, revision INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS ack (
  epoch INTEGER, device BLOB, body BLOB NOT NULL,
  PRIMARY KEY (epoch, device)
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS pairing (
  id BLOB PRIMARY KEY, sponsor BLOB NOT NULL, epoch INTEGER NOT NULL, expires INTEGER NOT NULL,
  join_key BLOB, token BLOB, sponsor_queue BLOB NOT NULL, joiner_queue BLOB NOT NULL
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS pairing_expiry ON pairing(expires);
CREATE TABLE IF NOT EXISTS invite_budget (
  device BLOB PRIMARY KEY, times BLOB NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS nonce (
  principal BLOB, value BLOB, expires INTEGER NOT NULL,
  PRIMARY KEY (principal, value)
) WITHOUT ROWID;
CREATE INDEX IF NOT EXISTS nonce_expiry ON nonce(expires);
CREATE TABLE IF NOT EXISTS range_budget (
  slot INTEGER PRIMARY KEY CHECK (slot = 1), day INTEGER NOT NULL, reserved INTEGER NOT NULL, requests INTEGER NOT NULL
) WITHOUT ROWID;
CREATE TABLE IF NOT EXISTS day_budget (
  slot INTEGER PRIMARY KEY CHECK (slot = 1), day INTEGER NOT NULL, ordinary INTEGER NOT NULL,
  protection INTEGER NOT NULL, remaining INTEGER NOT NULL, replacements INTEGER NOT NULL
) WITHOUT ROWID;
`;

type Row = Record<string, SqlStorageValue>;
export interface GroupRow extends Row {
  group_id: ArrayBuffer;
  epoch: number;
  revision: number;
  roster_hash: ArrayBuffer;
  locator: ArrayBuffer;
  read_key: ArrayBuffer;
  recovery_read: ArrayBuffer;
  recovery_admit: ArrayBuffer;
  capsule: ArrayBuffer;
  provision: ArrayBuffer;
  base_hash: ArrayBuffer;
  checkpoint: ArrayBuffer;
  tail_count: number;
  tail_bytes: number;
  log_count: number;
  log_bytes: number;
  metadata: number;
}
export interface DeviceRow extends Row {
  id: ArrayBuffer;
  sign: ArrayBuffer;
  seal: ArrayBuffer;
  added: number;
  removed: number | null;
}
export interface ProvisionalRow extends Row {
  id: ArrayBuffer;
  sign: ArrayBuffer;
  seal: ArrayBuffer;
  roster: ArrayBuffer;
  expires: number;
}
export interface LeaseRow extends Row {
  id: ArrayBuffer;
  holder: ArrayBuffer;
  purpose: "initial" | "rotation" | "read";
  roster: ArrayBuffer;
  checkpoint: ArrayBuffer;
  heads: ArrayBuffer;
  expires: number;
  provisional: number;
  day: number;
}
export interface StageRow extends Row {
  id: ArrayBuffer;
  snapshot: ArrayBuffer;
  holder: ArrayBuffer;
  lease: ArrayBuffer | null;
  roster: ArrayBuffer;
  expires: number;
  count: number;
  bytes: number;
}
export interface HeadRow extends Row {
  device: ArrayBuffer;
  seq: ArrayBuffer;
  name: ArrayBuffer;
  chain: ArrayBuffer;
}
export interface PairRow extends Row {
  id: ArrayBuffer;
  sponsor: ArrayBuffer;
  epoch: number;
  expires: number;
  join_key: ArrayBuffer | null;
  token: ArrayBuffer | null;
  sponsor_queue: ArrayBuffer;
  joiner_queue: ArrayBuffer;
}

export const bytes = (data: ArrayBuffer): Bytes => new Uint8Array(data);
export const bind = (data: Bytes): ArrayBuffer =>
  data.byteOffset === 0 && data.byteLength === data.buffer.byteLength ? data.buffer : data.slice().buffer;
export const matches = (stored: ArrayBuffer | null, value: Bytes): boolean => stored !== null && equal(bytes(stored), value);
export const utcDay = () => Number(now() / 86400n);
export const randomId = () => crypto.getRandomValues(new Uint8Array(16));
const maxMetadata = 16 * 1024 * 1024;
const transientReserve = 3 * 1024 * 1024;
const rotationMetadata = 256 * 1024;
export const maxSlot = 225 * 1024 * 1024;
export const maxLog = 224 * 1024 * 1024;
const physicalLimit = 1_000_000_000 - 65536;
const ordinaryLimit = physicalLimit - maxSlot - 15 * 1024 * 1024 - rotationMetadata;
export const rotationWrites = 16000;
export const untilMidnight = () => 86400n - now() % 86400n;
type Mutation = "ordinary" | "protection" | "reserve" | { reserve: number };
export const protectionLimit = 30000;
export const cleanupLimit = protectionLimit - rotationWrites;

interface Budget extends Row {
  day: number;
  ordinary: number;
  protection: number;
  remaining: number;
  replacements: number;
}

export class RelayStorage {
  rowsRead = 0;
  rowsWritten = 0;

  constructor(readonly storage: DurableObjectStorage, readonly snapshotReaders = new Map<string, number>()) {}

  query<T extends Row = Row>(statement: string, ...params: SqlStorageValue[]): T[] {
    const cursor = this.storage.sql.exec<T>(statement, ...params);
    const result = cursor.toArray();
    this.rowsRead += cursor.rowsRead;
    this.rowsWritten += cursor.rowsWritten;
    return result;
  }

  get<T extends Row>(statement: string, ...params: SqlStorageValue[]): T | undefined {
    return this.query<T>(statement, ...params)[0];
  }

  run<T>(mutate: () => T): T {
    return this.storage.transactionSync(mutate);
  }

  meta(slot: number): Value {
    const row = this.get<{ b: ArrayBuffer }>("SELECT b FROM meta WHERE n = ?", slot);
    return row ? decode(bytes(row.b)) : null;
  }

  setMeta(slot: number, value: Value) {
    this.query("INSERT INTO meta(n,b) VALUES (?, ?) ON CONFLICT(n) DO UPDATE SET b = excluded.b",
      slot, bind(encode(value)));
  }

  writer(device: Bytes) {
    const row = this.get<{ slot: number; incarnation: ArrayBuffer }>(
      "SELECT slot, incarnation FROM writer WHERE device = ?", bind(device));
    if (!row) return;
    const receiptSlot = 6 + 2 * row.slot;
    const receipt = this.meta(receiptSlot);
    return { incarnation: bytes(row.incarnation), receiptSlot, ackSlot: receiptSlot + 1,
      receipt: receipt === null ? null : tuple(receipt, 5) };
  }

  private retired?: Value[];

  private replacements() {
    if (!this.retired) {
      const rows = this.meta(metaSlot.retired) ?? [];
      requireThat(Array.isArray(rows));
      this.retired = rows;
    }
    return this.retired;
  }

  committed(device: Bytes, incarnation: Bytes) {
    const writer = this.writer(device);
    if (writer) return writer.receipt && equal(incarnation, writer.incarnation) ? uint(writer.receipt[0]) : 0n;
    for (const entry of this.replacements()) {
      const [id, registered, receipt] = tuple(entry, 3);
      if (equal(binary(id), device) && equal(binary(registered), incarnation)) return uint(tuple(receipt, 5)[0]);
    }
    return 0n;
  }

  replaceWriter(device: Bytes, successor: Bytes) {
    const prior = this.writer(device);
    const next = this.writer(successor);
    requireThat(prior && next, 409);
    if (prior.receipt) {
      this.setMeta(metaSlot.retired, [...this.replacements(), [device, prior.incarnation, prior.receipt]]);
    }
    this.query("UPDATE meta SET n=? WHERE n=?", next.ackSlot, prior.ackSlot);
    this.query("DELETE FROM meta WHERE n=?", prior.receiptSlot);
    this.query("DELETE FROM writer WHERE device=?", bind(device));
  }

  group(): GroupRow | undefined {
    return this.get<GroupRow>("SELECT * FROM sync_group WHERE slot = 1");
  }

  device(id: Bytes): DeviceRow | undefined {
    return this.get<DeviceRow>("SELECT * FROM device WHERE id = ?", bind(id));
  }

  provisional(group: GroupRow, id: Bytes): ProvisionalRow | undefined {
    return this.get<ProvisionalRow>("SELECT * FROM provisional WHERE id = ? AND roster = ? AND expires > ?",
      bind(id), group.roster_hash, Number(now()));
  }

  lease(group: GroupRow): LeaseRow | undefined {
    const lease = this.get<LeaseRow>("SELECT * FROM lease WHERE slot = 1 AND roster = ? AND expires > ?",
      group.roster_hash, Number(now()));
    if (lease?.provisional && !this.provisional(group, bytes(lease.holder))) return undefined;
    return lease;
  }

  stage(group: GroupRow): StageRow | undefined {
    return this.get<StageRow>("SELECT * FROM stage WHERE slot = 1 AND roster = ? AND expires > ?",
      group.roster_hash, Number(now()));
  }

  invite(id: Bytes): PairRow | undefined {
    return this.get<PairRow>("SELECT * FROM pairing WHERE id = ? AND expires > ?", bind(id), Number(now()));
  }

  head(epoch: number, device: Bytes): HeadRow | undefined {
    return this.get<HeadRow>("SELECT device, seq, name, chain FROM stream_head WHERE epoch = ? AND device = ?",
      epoch, bind(device));
  }

  heads(epoch: number): Value[] {
    return this.query<HeadRow>("SELECT device, seq, name, chain FROM stream_head WHERE epoch = ? ORDER BY device", epoch)
      .map(row => [BigInt(epoch), bytes(row.device), fromKey(row.seq), bytes(row.chain)]);
  }

  hasCutoff(epoch: number, device: Bytes, seq: bigint, digest: Bytes): boolean {
    const row = this.get<{ chain: ArrayBuffer }>("SELECT chain FROM log WHERE epoch = ? AND device = ? AND seq = ?",
      epoch, bind(device), bind(u64key(seq)));
    return !!row && matches(row.chain, digest);
  }

  fits(growth: number, protection = false) {
    return this.storage.sql.databaseSize + growth <= (protection ? physicalLimit : ordinaryLimit);
  }

  fitsMetadata(group: GroupRow | undefined, metadata: number, protection: boolean) {
    const reserve = protection ? 0 : rotationMetadata;
    return (group?.metadata ?? 0) + metadata <= maxMetadata - reserve - transientReserve;
  }

  capacity(group: GroupRow | undefined, metadata: number, payload = 0, protection = false) {
    requireThat(this.fitsMetadata(group, metadata, protection), 507);
    requireThat(this.fits(metadata + payload, protection), 507);
  }

  missingClaims(profile: string): Bytes[] {
    if (!this.get("SELECT 1 FROM sqlite_schema WHERE name = 'limit_claim'")) {
      return this.query<{ id: ArrayBuffer }>("SELECT id FROM device WHERE removed IS NULL ORDER BY id").map(row => bytes(row.id));
    }
    const rows = this.query<{ id: ArrayBuffer }>(
      `SELECT d.id FROM device d LEFT JOIN limit_claim c ON d.id = c.device AND c.profile = ?
       WHERE d.removed IS NULL AND c.device IS NULL ORDER BY d.id`, profile);
    return rows.map(row => bytes(row.id));
  }

  claim(group: GroupRow, route: Route, auth: Proof, profile: string) {
    const before = this.rowsWritten;
    this.query(`CREATE TABLE IF NOT EXISTS limit_claim (
      device BLOB, profile TEXT, PRIMARY KEY (device, profile)
    ) WITHOUT ROWID`);
    const existing = this.get("SELECT 1 FROM limit_claim WHERE device = ? AND profile = ?", bind(auth.device), profile);
    if (!existing) this.capacity(group, 96);
    this.mutation(route, auth, this.rowsWritten - before + (existing ? 0 : 2));
    if (!existing) {
      this.query("INSERT INTO limit_claim VALUES (?, ?)", bind(auth.device), profile);
      this.adjustMetadata(96);
    }
  }

  limits(group: GroupRow) {
    const budget = this.budget();
    const available = ordinaryLimit - this.storage.sql.databaseSize;
    return [group.tail_count, group.tail_bytes, group.log_count, group.log_bytes, group.metadata,
      Math.max(0, available), budget.ordinary, budget.protection, (budget.day + 1) * 86400].map(BigInt);
  }

  budget(): Budget {
    const day = utcDay();
    const budget = this.get<Budget>("SELECT day, ordinary, protection, remaining, replacements FROM day_budget WHERE slot = 1");
    return budget?.day === day ? budget : { day, ordinary: 0, protection: 0, remaining: 0, replacements: 0 };
  }

  charge(writes: number, mode: "commit" | Mutation | "cleanup", replace = false, release = false) {
    const budget = this.budget();
    if (mode === "ordinary" || mode === "commit") {
      if (budget.ordinary + writes > 50000) {
        throw new HttpError(507, mode === "commit" ? untilMidnight() : null);
      }
      budget.ordinary += writes;
    } else if (mode === "cleanup") {
      requireThat(budget.protection + writes <= cleanupLimit, 507);
      budget.protection += writes;
    } else {
      if (mode !== "protection") {
        const reserve = mode === "reserve" ? rotationWrites : mode.reserve;
        if (budget.protection + reserve > protectionLimit) {
          throw new HttpError(507, mode === "reserve" ? null : untilMidnight());
        }
        budget.remaining = reserve;
      }
      requireThat(budget.remaining >= writes + (release ? 0 : 8) && budget.protection + writes <= protectionLimit, 507);
      budget.protection += writes;
      budget.remaining -= writes;
    }
    if (replace) {
      if (budget.replacements >= 2) throw new HttpError(429, untilMidnight());
      ++budget.replacements;
    }
    if (release) budget.remaining = 0;
    this.query(`INSERT INTO day_budget VALUES (1, ?, ?, ?, ?, ?)
      ON CONFLICT(slot) DO UPDATE SET day = excluded.day, ordinary = excluded.ordinary,
      protection = excluded.protection, remaining = excluded.remaining, replacements = excluded.replacements`,
      budget.day, budget.ordinary, budget.protection, budget.remaining, budget.replacements);
  }

  mutation(
    target: Route, auth: Proof, writes: number, mode: Mutation = "ordinary",
    replace = false, release = false,
  ) {
    fresh(auth.timestamp);
    const key = bind(principal(target, auth));
    const nonce = bind(auth.nonce);
    requireThat(!this.get("SELECT 1 FROM nonce WHERE principal = ? AND value = ?", key, nonce), 401);
    const expired = this.get<{ principal: ArrayBuffer; value: ArrayBuffer }>(
      "SELECT principal, value FROM nonce WHERE expires < ? ORDER BY expires LIMIT 1", Number(now()));
    const state = target.target.startsWith("/v2/");
    this.charge(state && mode !== "ordinary" ? writes : writes + 3 + (expired ? 2 : 0),
      state && (target.kind === "prepare" || target.kind === "recover") ? "commit" : mode, replace, release);
    if (expired) this.query("DELETE FROM nonce WHERE principal = ? AND value = ?", expired.principal, expired.value);
    this.query("INSERT INTO nonce VALUES (?, ?, ?)", key, nonce, Number(auth.timestamp + 120n));
  }

  adjustMetadata(amount: number) {
    if (amount !== 0) this.query("UPDATE sync_group SET metadata = metadata + ? WHERE slot = 1", amount);
  }
}

export function receipt(lease: LeaseRow): Value {
  return [bytes(lease.id), BigInt(lease.expires), bytes(lease.checkpoint), decode(bytes(lease.heads))];
}

export const serializedHeads = (db: RelayStorage, epoch: number) => bind(encode(db.heads(epoch)));
