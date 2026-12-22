import { DurableObject } from "cloudflare:workers";
import { acknowledge, advance, collect } from "./collection";
import { change, fitsState, register, retire, rotate } from "./rotation";
import * as membership from "./membership";
import { genesis, snapshot } from "./objects";
import { page } from "./pages";
import { mailbox, newInvite } from "./pairing";
import {
  authenticate, bodyLimit, deployment, epochRead, fresh, proof, recoveryReadProof, route, type Env, type Route,
} from "./routes";
import { chunkInput, exclusive, ingest, publish, stageSnapshot } from "./snapshots";
import { checkCommit, checkTicket, digest, parseCommit, requestDigest, type Admission } from "./state";
import { bind, bytes, matches, metaSlot, randomId, RelayStorage, schema, stateSchema, type GroupRow } from "./storage";
import * as streams from "./streams";
import {
  HttpError, base64url, binary, boundedBody, cbor, decode, encode, equal, failure,
  hash, now, raw, requireThat, tuple, uint, validSignature, type Bytes, type Value,
} from "./wire";

const limitProfile = "history-v2";

export class Relay extends DurableObject<Env> {
  private ticket?: Value[];
  private ranges = { day: -1, reserved: 0, requests: 0, rowsLeft: 0, callsLeft: 0 };
  private minute = 0n;
  private groupRequests = 0;
  private readonly deviceRequests = new Map<string, number>();
  private readonly snapshotReaders = new Map<string, number>();

  constructor(ctx: DurableObjectState, env: Env) {
    super(ctx, env);
    ctx.storage.sql.exec(schema);
    if (ctx.id.name?.startsWith("v2/")) ctx.storage.sql.exec(stateSchema);
  }

  async alarm() {
    const db = new RelayStorage(this.ctx.storage);
    const holder = this.ticket && binary(tuple(tuple(this.ticket[0], 2)[0], 6)[1]);
    const { floor, wake, invalidate } = db.run(() => advance(db, holder));
    if (invalidate) this.ticket = undefined;
    const next = db.run(() => retire(db, floor, collect(db, floor, wake)));
    if (next) await this.ctx.storage.setAlarm(Number(next) * 1000);
  }

  private readRange(db: RelayStorage, group: GroupRow, target: Extract<Route, { through: bigint }>) {
    const seconds = now();
    const day = Number(seconds / 86400n);
    if (this.ranges.day !== day) {
      const spent = db.get<{ reserved: number; requests: number }>(
        "SELECT reserved, requests FROM range_budget WHERE slot = 1 AND day = ?", day);
      this.ranges = { day, reserved: spent?.reserved ?? 0, requests: spent?.requests ?? 0, rowsLeft: 0, callsLeft: 0 };
    }
    const budget = this.ranges;
    const proofs = target.kind === "proof-range";
    const entries = Math.min(Number(target.through - target.after), proofs ? 512 : 256);
    const rows = 16 + entries * (proofs ? 2 : 3);
    const addRows = budget.rowsLeft < rows ? Math.min(4096, 2500000 - budget.reserved) : 0;
    const addCalls = budget.callsLeft === 0 ? Math.min(32, 8000 - budget.requests) : 0;
    if (budget.rowsLeft + addRows < rows || budget.callsLeft + addCalls < 1) {
      const response = cbor([429n, "range"], 429);
      response.headers.set("Retry-After", String(86400n - seconds % 86400n));
      return response;
    }
    if (addRows || addCalls) {
      db.query("INSERT OR REPLACE INTO range_budget VALUES (1, ?, ?, ?)",
        day, budget.reserved + addRows, budget.requests + addCalls);
      budget.reserved += addRows;
      budget.requests += addCalls;
      budget.rowsLeft += addRows;
      budget.callsLeft += addCalls;
    }
    budget.rowsLeft -= rows;
    --budget.callsLeft;
    return streams.range(db, group, target);
  }

  private async limitAuthenticated(groupKey: string, principal: string) {
    if (!(await this.env.GROUP_LIMIT.limit({ key: groupKey })).success) throw new HttpError(429, 60n);
    const minute = now() / 60n;
    if (this.minute !== minute) {
      this.minute = minute;
      this.groupRequests = 0;
      this.deviceRequests.clear();
    }
    const requests = this.deviceRequests.get(principal) ?? 0;
    if (requests >= 60 || this.groupRequests >= 240) throw new HttpError(429, 60n);
    ++this.groupRequests;
    this.deviceRequests.set(principal, requests + 1);
  }

  async fetch(request: Request): Promise<Response> {
    const db = new RelayStorage(this.ctx.storage, this.snapshotReaders);
    let operation = "invalid";
    const report = (status: number) => {
      if (this.env.METRICS === "1") {
        console.log({ syncRelay: operation, status, rowsRead: db.rowsRead, rowsWritten: db.rowsWritten,
          sqliteBytes: db.storage.sql.databaseSize });
      }
    };
    let response: Response;
    try {
      const scope = deployment(this.env);
      const target = route(request, scope.origin);
      operation = target.kind;
      response = await this.handle(db, request, target, scope, report);
    } catch (error) {
      response = failure(error);
    }
    if (operation !== "bulk" || response.status !== 200) report(response.status);
    return response;
  }

  private publication(
    db: RelayStorage, group: GroupRow, scope: Value, device: Bytes, key: Bytes,
    action: "slot" | "commit" | "release", body: Bytes,
  ) {
    const registration = db.writer(device);
    requireThat(registration, 403);
    const { receipt, incarnation, receiptSlot } = registration;
    const sequence = receipt ? uint(receipt[0]) + 1n : 1n;
    const commit = action === "commit" ? parseCommit(body) : null;
    const request = commit && requestDigest(body);
    if (commit && request) {
      requireThat(equal(binary(commit.author, 32), device) && equal(binary(commit.incarnation, 16), incarnation));
      if (receipt && commit.sequence === receipt[0]) {
        requireThat(equal(binary(commit.operation, 16), binary(receipt[1])) &&
          equal(binary(commit.id, 16), binary(receipt[2])) && equal(request, binary(receipt[3], 32)), 409);
        return cbor([receipt[4], request]);
      }
      requireThat(commit.sequence === sequence, 409);
    }

    const time = now();
    const live = this.ticket && time < uint(this.ticket[3]) ? this.ticket : undefined;
    if (action === "release") {
      requireThat(live && equal(body, encode(live)), 409);
      const slot = tuple(tuple(live[0], 2)[0], 6);
      requireThat(equal(binary(slot[1]), device) && equal(binary(slot[2]), incarnation), 403);
      this.ticket = undefined;
      return cbor(null);
    }
    const lease = db.lease(group);
    if (lease?.purpose === "rotation") throw new HttpError(409, BigInt(lease.expires) - time);
    const head = db.meta(metaSlot.head);
    const [, previous, positions] = tuple(tuple(head, 2)[0], 7);
    const revision = uint(previous) + 1n;
    const parent = digest("manifest", head);
    const [, base, count] = tuple(db.meta(metaSlot.base), 3);
    const reclaimed = new Set<string>();
    const state: Admission = {
      key, incarnation, sequence, revision, parent, positions, now: time, ticket: live ?? null,
      scope,
      base: binary(base, 32), count: Number(uint(count)), bitmap: binary(db.meta(metaSlot.bitmap)),
      floor: uint(tuple(db.meta(metaSlot.boundary), 2)[0]),
      override(id) {
        const row = db.get<{ v: number; b: ArrayBuffer }>("SELECT v,b FROM item WHERE e = ? AND k = ?", group.epoch, bind(id));
        if (!row) return null;
        const desc = tuple(decode(bytes(row.b)), 2)[0];
        if (BigInt(row.v) <= state.floor && tuple(desc, 4)[3] === true) {
          reclaimed.add(base64url(id));
          return null;
        }
        return desc;
      },
      committed: db.committed.bind(db),
    };
    if (action === "slot") {
      const signed = decode(body);
      const slot = tuple(tuple(signed, 2)[0], 6);
      requireThat(slot[3] === sequence, 409);
      const limit = uint(slot[5]);
      const ticket = live && equal(encode(live[0]), body) ? live :
        [signed, randomId(), time, limit < time + 5n ? limit : time + 5n, parent, revision];
      checkTicket({ ...state, ticket }, ticket);
      if (live && ticket !== live) throw new HttpError(409, uint(live[3]) - time);
      this.ticket = ticket;
      return cbor([ticket, head, state.floor]);
    }

    requireThat(live && commit && request, 409);
    const change = checkCommit(state, commit);
    const usage = db.get<{ overlay: number; added: number; proofs: number }>(
      `SELECT sum(overlay) AS overlay, sum(added) AS added, sum(proof_bytes) AS proofs
       FROM meta WHERE n IN (1,5)`)!;
    requireThat(revision <= BigInt(Number.MAX_SAFE_INTEGER) && fitsState(db, usage.proofs, body.length + 4096), 507);
    const inserted = change.items.filter(item => item.insert && !reclaimed.has(base64url(item.id))).length;
    const added = change.items.filter(item => item.added && !reclaimed.has(base64url(item.id))).length;
    requireThat(usage.overlay + inserted <= 100000 && state.count + usage.added + added <= 100000, 507);
    const writes = change.items.reduce((n, item) => n + (item.insert ? 3 : 2), 6);
    if (change.expiry) {
      const day = time / 86400n;
      const saved = db.meta(metaSlot.expired);
      const [date, used] = saved === null ? [day, 0n] : tuple(saved, 2);
      const total = (date === day ? uint(used) : 0n) + BigInt(change.items.length);
      requireThat(total <= 1024n, 507);
      db.setMeta(metaSlot.expired, [day, total]);
    }
    db.charge(writes, "commit");
    for (const item of change.items) {
      db.query(`INSERT INTO item VALUES (?, ?, ?, ?)
        ON CONFLICT(e, k) DO UPDATE SET v = excluded.v, b = excluded.b`,
        group.epoch, bind(item.id), Number(revision), bind(item.value));
    }
    if (change.bitmap) db.setMeta(metaSlot.bitmap, change.bitmap);
    const proof = bind(encode(change.proof));
    db.query("INSERT INTO proof VALUES (?, ?)", Number(revision), proof);
    db.query("UPDATE meta SET b=?, overlay=overlay+?, added=added+?, proof_bytes=proof_bytes+? WHERE n=1",
      bind(encode(change.manifest)), inserted, added, proof.byteLength);
    db.setMeta(receiptSlot, [sequence, change.operation, live[1], request, revision]);
    this.ticket = undefined;
    return cbor([revision, request]);
  }

  private async handle(
    db: RelayStorage, request: Request, target: Route, scope: ReturnType<typeof deployment>, report: (status: number) => void,
  ) {
    requireThat(target.kind !== "time" && target.kind !== "retired", 404);
    const body = await boundedBody(request, bodyLimit(target));
    const limit = (device: string) => this.limitAuthenticated(scope.key, device);
    if (target.kind === "pair") return mailbox(db, request, target, scope.origin, body, limit);
    if (target.kind === "recovery") {
      const row = db.group();
      requireThat(row && matches(row.locator, target.locator), 401);
      const auth = recoveryReadProof(request);
      requireThat(await validSignature(bytes(row.recovery_read), [
        "ararat-sync/v1/request", "recovery-read", "GET", scope.origin, target.target, target.locator,
        null, auth.timestamp, auth.nonce, await hash(body),
      ], auth.signature), 401);
      await limit(base64url(target.locator));
      fresh(auth.timestamp);
      const committed = db.group();
      requireThat(committed && matches(committed.roster_hash, bytes(row.roster_hash)), 401);
      return cbor([bytes(committed.group_id), BigInt(committed.epoch), bytes(committed.roster_hash),
        bytes(committed.capsule), BigInt(committed.revision)]);
    }

    const auth = proof(request, target);
    if (target.kind === "create") {
      const state = target.target === "/v2/groups";
      const [rawInitial, head] = state ? tuple(decode(body), 2) : [body, null];
      const initial = await genesis(binary(rawInitial), scope);
      requireThat(equal(initial.device, auth.device), 401);
      await authenticate(request, scope.origin, target, auth, body, initial.signKey, null);
      await limit(base64url(auth.device));
      return db.run(() => {
        requireThat(!db.group(), 409);
        const metadata = initial.entry.length + initial.manifest.length + initial.provision.length +
          initial.capsule.length + 1024;
        db.capacity(undefined, metadata, initial.inline.length);
        db.mutation(target, auth, state ? 14 : 7);
        db.query(`INSERT INTO sync_group (slot, group_id, epoch, revision, roster_hash, locator, read_key,
          recovery_read, recovery_admit, capsule, provision, base_hash, checkpoint, metadata)
          VALUES (1, ?, 1, 1, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)`,
          bind(initial.groupId), bind(initial.entryHash), bind(initial.locator), bind(initial.readKey),
          bind(initial.recoveryRead), bind(initial.recoveryAdmit), bind(initial.capsule), bind(initial.provision),
          bind(initial.manifestHash), bind(initial.manifestHash), metadata);
        db.query("INSERT INTO roster VALUES (1, 1, ?, ?)", bind(initial.entryHash), bind(initial.entry));
        db.query("INSERT INTO device VALUES (?, ?, ?, 1, NULL)", bind(initial.device), bind(initial.signKey), bind(initial.seal));
        db.query("INSERT INTO manifest VALUES (?, 1, ?, ?, ?)", bind(initial.manifestHash), bind(initial.device),
          bind(initial.snapshotId), bind(initial.manifest));
        db.query("INSERT INTO snapshot_chunk VALUES (?, 0, 1, ?, ?, ?, ?, ?)", bind(initial.snapshotId),
          bind(initial.chunkName), bind(initial.chunkHash), initial.padded, initial.inline.length, bind(initial.inline));
        if (state) register(db, [2n, scope.generation, initial.groupId, 1n, 1n, initial.entryHash],
          initial.device, initial.signKey, head);
        return cbor([initial.groupId, initial.entryHash]);
      });
    }

    const group = db.group();
    requireThat(group && ("locator" in target ? matches(group.locator, target.locator)
      : "group" in target && matches(group.group_id, target.group)), 401);
    const registration = target.kind === "prepare" ? await membership.candidate(body) : null;
    const device = db.device(auth.device);
    const provisional = !device && db.provisional(group, auth.device);
    const key = registration?.key ?? (device ? bytes(device.sign) : provisional ? bytes(provisional.sign) : null);
    requireThat(key && (!registration || equal(registration.device, auth.device)), 401);
    await authenticate(request, scope.origin, target, auth, body, key, bytes(group.read_key), bytes(group.recovery_admit));
    await limit(base64url(auth.device));
    if (device && device.removed !== null) requireThat(target.kind === "bootstrap", 403);
    if (!device && !registration) {
      requireThat(epochRead(target) || target.kind === "bootstrap" || auth.recoveryProof, 403);
    }
    if (device) requireThat(!auth.recoveryProof, 403);

    const recheck = (): GroupRow => {
      fresh(auth.timestamp);
      const current = db.group();
      requireThat(current && matches(current.roster_hash, bytes(group.roster_hash)), "locator" in target ? 401 : 409);
      if (provisional && !registration) {
        const live = db.provisional(current, auth.device);
        requireThat(live && matches(live.sign, key) && matches(live.seal, bytes(provisional.seal)), 403);
      }
      return current;
    };

    if (target.target.startsWith("/v2/") && ["freeze", "renew", "abort", "upload", "switch", "membership", "recover"].includes(target.kind)) {
      if (target.kind === "switch" && device) {
        const saved = db.meta(metaSlot.switched);
        if (saved !== null) {
          const [request, revision, tip] = tuple(saved, 3);
          if (equal(binary(request), digest("request", body))) {
            recheck();
            return cbor([revision, tip]);
          }
        }
      }
      const update = ["switch", "membership", "recover"].includes(target.kind)
        ? await change(body, group, auth, key, !!auth.recoveryProof) : undefined;
      const response = db.run(() => rotate(db, recheck(), target, auth, scope.generation, body, update));
      if (response.ok && (target.kind === "freeze" || update)) this.ticket = undefined;
      if (response.ok && target.kind === "switch") {
        for (const socket of this.ctx.getWebSockets()) socket.close(1008, "Reauthenticate");
      }
      if (db.rowsWritten && (target.kind !== "upload" || !response.ok)) await this.ctx.storage.setAlarm(Date.now() + 1000);
      return response;
    }
    if (target.kind === "base" || target.kind === "state-ack" || target.kind === "page" || target.kind === "slot" ||
      target.kind === "commit" || target.kind === "release") {
      const { kind, epoch } = target;
      const schedule = kind === "state-ack" || kind === "commit";
      const alarm = schedule ? await this.ctx.storage.getAlarm() : null;
      const response = db.run(() => {
        const current = recheck();
        const member = db.device(auth.device);
        const reading = kind === "base" || kind === "page";
        requireThat((reading && provisional || member && member.removed === null && matches(member.sign, key)) &&
          matches(current.read_key, bytes(group.read_key)), 403);
        requireThat(epoch === BigInt(current.epoch), 409);
        if (reading) return page(db, current, target, auth, body, this.ticket);
        const area = [2n, scope.generation, target.group, epoch, BigInt(current.revision), bytes(current.roster_hash)];
        if (kind === "state-ack") return acknowledge(db, auth.device, key, area, body);
        if (kind === "slot") {
          const lease = db.lease(current);
          if (lease?.purpose === "read") throw new HttpError(409, BigInt(lease.expires) - now());
        }
        return this.publication(db, current, area, auth.device, key, kind, body);
      });
      const next = Date.now() + 60000;
      if (schedule && db.rowsWritten && (!alarm || alarm > next)) await this.ctx.storage.setAlarm(next);
      return response;
    }

    if (target.kind === "claim" || target.kind === "claims") {
      requireThat(device, 403);
      return db.run(() => {
        const current = recheck();
        const tip = bytes(current.roster_hash);
        requireThat(target.epoch === BigInt(current.epoch), 409);
        if (target.kind === "claim") {
          const [generation, id, epoch, roster, profile] = tuple(decode(body), 5);
          requireThat(equal(binary(generation, 16), scope.generation) && equal(binary(id, 16), target.group) &&
            epoch === target.epoch && equal(binary(roster, 32), tip) && profile === limitProfile, 409);
          db.claim(current, target, auth, limitProfile);
        }
        return cbor([tip, limitProfile, db.missingClaims(limitProfile)]);
      });
    }

    if (epochRead(target)) {
      const current = recheck();
      requireThat("epoch" in target, 500);
      if (target.kind !== "proofs" && target.kind !== "proof-range") requireThat(target.epoch === BigInt(current.epoch), 409);
      switch (target.kind) {
        case "limits": return cbor(db.limits(current));
        case "heads": return cbor(streams.currentHeads(db, current));
        case "log-range": case "proof-range": return this.readRange(db, current, target);
        case "stream": return streams.stream(db, current, target);
        case "proofs": return streams.proofs(db, current, target);
        case "blob": return streams.readBlob(db, current, target.name);
        case "bulk": return streams.bulk(db, current, target.names, report);
        case "manifest": {
          const record = db.get<{ body: ArrayBuffer }>(
            "SELECT body FROM manifest WHERE digest = ? AND epoch = ?", bind(target.name), current.epoch);
          requireThat(record, 404);
          return raw(bytes(record.body));
        }
      }
    }

    switch (target.kind) {
      case "bootstrap": {
        const current = recheck();
        const tip = device?.removed ?? current.revision;
        requireThat(target.after <= BigInt(tip), 409);
        const tipRow = db.get<{ digest: ArrayBuffer; epoch: number }>(
          "SELECT digest, epoch FROM roster WHERE revision = ?", tip);
        requireThat(tipRow, 500);
        const entries = db.query<{ entry: ArrayBuffer }>(
          "SELECT entry FROM roster WHERE revision > ? AND revision <= ? ORDER BY revision LIMIT 16",
          Number(target.after), tip);
        const ownBox = device && device.removed === null
          ? db.get<{ body: ArrayBuffer }>("SELECT body FROM handoff WHERE epoch = ? AND device = ?", current.epoch, bind(auth.device))
          : undefined;
        return cbor([BigInt(tipRow.epoch), bytes(tipRow.digest), entries.map(row => bytes(row.entry)),
          ownBox ? bytes(ownBox.body) : null, decode(bytes(current.provision))]);
      }
      case "prepare":
        requireThat(registration, 500);
        return db.run(() => membership.prepare(db, recheck(), target, auth, registration));
      case "recover":
      case "membership": {
        const recovering = target.kind === "recover";
        const input = await membership.proposal(body, group, auth, key, recovering);
        return db.run(() => membership.commit(db, recheck(), target, auth, recovering, input, scope.generation));
      }
      case "lease":
        return db.run(() => exclusive(db, recheck(), target, auth, body, !!provisional));
      case "stage":
        return db.run(() => stageSnapshot(db, recheck(), target, auth, body));
      case "chunk": {
        const parsed = await chunkInput(body, key);
        return db.run(() => ingest(db, recheck(), target, auth, body, parsed));
      }
      case "checkpoint": {
        const [id, manifest] = tuple(decode(body), 2);
        const parsed = await snapshot(binary(manifest), key);
        return db.run(() => publish(db, recheck(), target, auth, binary(id, 16), parsed));
      }
      case "append": {
        const input = await streams.logInput(body, key);
        return db.run(() => streams.append(db, recheck(), target, auth, body, input));
      }
      case "ack": {
        const rotation = await streams.ackInput(body, group, auth, key);
        return db.run(() => streams.acknowledge(db, recheck(), target, auth, body, rotation));
      }
      case "pair-create":
        return db.run(() => newInvite(db, recheck(), target, auth, body));
      default:
        throw new HttpError(404);
    }
  }
}
