import { expect, test } from "vitest";
import worker from "../src/worker";
import { base64url, decode, encode, tuple } from "../src/wire";
import {
  config, fill, generation, group, groupPath, locator, recoverySeed, result, send, sign, signedRequest, sql, started,
} from "./support";

test("the Worker fence covers restored SQLite state, including the stale recovery locator", async () => {
  const a = await started();
  const path = "/v2/recovery/" + base64url(locator);
  const auth = { locator, recovery: recoverySeed };
  await result(await send("GET", path, null, undefined, auth));
  const statement = ["ararat-sync/v1/retire", config.ORIGIN, generation, group, a.tip];
  const notice = encode([statement, sign(fill(32, 66), statement)]);
  const retirement = JSON.stringify({ [base64url(group)]: base64url(notice) });
  const origin = config.ORIGIN;
  const request = () => signedRequest("GET", path, null, undefined, auth);
  await sql(db => db.exec("UPDATE sync_group SET locator = ? WHERE slot = 1", fill(32, 57).buffer).toArray());
  await result(await send("GET", path, null, undefined, auth), 401);
  await sql(db => db.exec("UPDATE sync_group SET locator = ? WHERE slot = 1", locator.buffer).toArray());
  const stopped = { ...config, SERVING: "0" };
  expect(tuple(await result(await worker.fetch(new Request(origin + "/v1/time"), stopped)), 2)[1]).toEqual(generation);
  await result(await worker.fetch(new Request(origin + "/v1/retired/" + base64url(group)), stopped), 404);
  await result(await worker.fetch(await request(), stopped), 401);
  await result(await worker.fetch(await request(), { ...config, RETIREMENT_NOTICES: retirement }), 401);
  await result(await worker.fetch(new Request(origin + groupPath + "/bootstrap?after=0"),
    { ...config, RETIREMENT_NOTICES: retirement }), 403);
  expect(await result(await worker.fetch(new Request(origin + "/v1/retired/" + base64url(group)),
    { ...config, RETIREMENT_NOTICES: retirement }))).toEqual(decode(notice));
  expect(await sql(db => db.exec<{ epoch: number }>("SELECT epoch FROM sync_group").one())).toEqual({ epoch: 1 });
  await result(await send("GET", path, null, undefined, auth));
});
