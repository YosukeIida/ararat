import { reap } from "./snapshots";
import { same, values } from "./objects";
import { authenticate, proof, type Proof, type Route } from "./routes";
import { bind, bytes, matches, randomId, type GroupRow, type PairRow, type RelayStorage } from "./storage";
import { base64url, binary, cbor, decode, encode, equal, id, now, requireThat, tuple, uint, type Bytes } from "./wire";

type PairTarget = Route & { pair: Bytes };
type Limit = (device: string) => Promise<void>;

export function newInvite(db: RelayStorage, group: GroupRow, target: PairTarget, auth: Proof, body: Bytes) {
  tuple(decode(body), 0);
  requireThat(!db.lease(group) && !db.invite(target.pair), 409);
  const current = now();
  const prior = db.get<{ times: ArrayBuffer }>("SELECT times FROM invite_budget WHERE device = ?", bind(auth.device));
  const times = prior ? values(decode(bytes(prior.times)), 6).filter(value => uint(value) > current - 3600n) : [];
  requireThat(times.length < 6, 429);
  const expired = db.query<{ id: ArrayBuffer }>("SELECT id FROM pairing WHERE expires <= ? ORDER BY expires LIMIT 4",
    Number(current));
  requireThat(db.query("SELECT id FROM pairing ORDER BY id LIMIT 64").length - expired.length < 64, 507);
  if (!db.fits(512)) {
    const cleaning = reap(db, target, auth, false);
    if (cleaning) return cleaning;
  }
  db.capacity(group, 512);
  db.mutation(target, auth, 4 + expired.length * 2);
  for (const row of expired) db.query("DELETE FROM pairing WHERE id = ?", row.id);
  const expiry = current + 300n;
  db.query("INSERT OR REPLACE INTO pairing VALUES (?, ?, ?, ?, NULL, NULL, ?, ?)",
    bind(target.pair), bind(auth.device), group.epoch, Number(expiry), bind(encode([])), bind(encode([])));
  db.query("INSERT OR REPLACE INTO invite_budget VALUES (?, ?)", bind(auth.device), bind(encode([...times, current])));
  return cbor([expiry]);
}

export async function mailbox(
  db: RelayStorage, request: Request, target: PairTarget, origin: string, body: Bytes, limit: Limit,
) {
  const group = db.group();
  const seen = db.invite(target.pair);
  requireThat(group && seen && seen.epoch === group.epoch, 404);
  const signed = request.headers.has("Ararat-Auth-Device");
  const auth = signed ? proof(request, target) : null;
  const post = request.method === "POST" ? tuple(decode(body), 2) : null;
  const reserve = post?.[0] === "reserve";
  let token: Bytes | null = null;
  if (auth) {
    const signer = db.device(auth.device);
    requireThat(signer && signer.removed === null && matches(seen.sponsor, auth.device) && !reserve, 403);
    await authenticate(request, origin, target, auth, body, bytes(signer.sign), null);
    await limit(base64url(auth.device));
  } else if (!reserve) {
    token = id(request.headers.get("Ararat-Pair-Slot") ?? "", 16, 401);
    requireThat(matches(seen.token, token), 401);
    await limit(base64url(token));
  }

  const check = (): PairRow => {
    const current = db.group();
    const row = db.invite(target.pair);
    requireThat(current && row && current.epoch === seen.epoch && row.epoch === seen.epoch &&
      matches(row.sponsor, bytes(seen.sponsor)), 404);
    const sponsor = db.device(bytes(row.sponsor));
    requireThat(sponsor?.removed === null && (!token || matches(row.token, token)), 403);
    return row;
  };
  if (!post) {
    const row = check();
    return cbor(decode(bytes(auth ? row.joiner_queue : row.sponsor_queue)));
  }
  return db.run(() => {
    const row = check();
    requireThat(!db.lease(group), 409);
    if (reserve) {
      requireThat(row.join_key === null, 409);
      const sign = binary(post[1], 32);
      const slot = randomId();
      db.capacity(group, 64);
      db.charge(1, "ordinary");
      db.query("UPDATE pairing SET join_key = ?, token = ? WHERE id = ?", bind(sign), bind(slot), row.id);
      return cbor([slot, BigInt(row.expires)]);
    }
    requireThat(post[0] === "send" && row.join_key, 403);
    const [role, ordinal, message] = tuple(post[1], 3);
    requireThat(role === (auth ? "sponsor" : "joiner"));
    const sequence = uint(ordinal, 1n);
    const payload = binary(message);
    requireThat(payload.length > 0 && payload.length <= 4096, 413);
    if (!auth && sequence === 1n) {
      const [key, ke1] = tuple(decode(payload), 2);
      requireThat(equal(binary(key, 32), bytes(row.join_key)), 403);
      requireThat(binary(ke1).length > 0);
    }
    const queue = values(decode(bytes(auth ? row.sponsor_queue : row.joiner_queue)), 8);
    if (sequence <= BigInt(queue.length)) {
      requireThat(same(queue[Number(sequence) - 1], post[1]), 409);
      if (auth) db.mutation(target, auth, 0);
      return cbor([]);
    }
    requireThat(queue.length < 8 && sequence === BigInt(queue.length + 1), 409);
    const body = encode([...queue, post[1]]);
    requireThat(body.length <= 16 * 1024, 413);
    db.capacity(group, payload.length + 128);
    if (auth) db.mutation(target, auth, 1);
    else db.charge(1, "ordinary");
    if (auth) db.query("UPDATE pairing SET sponsor_queue = ? WHERE id = ?", bind(body), row.id);
    else db.query("UPDATE pairing SET joiner_queue = ? WHERE id = ?", bind(body), row.id);
    return cbor([]);
  });
}
