import type { Env } from "../src/routes";
import worker, { Relay as BaseRelay } from "../src/worker";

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

const source = rateLimit(120);
const group = rateLimit(240);

export class Relay extends BaseRelay {
  override async fetch(request: Request) {
    setClock(request);
    this.env.GROUP_LIMIT = group;
    if (request.headers.has("X-Test-Quota")) {
      this.ctx.storage.sql.exec("UPDATE day_budget SET ordinary = 50000, day = ?", Math.floor(Date.now() / 86400000));
    }
    if (request.headers.has("X-Test-Forget")) {
      this.ctx.storage.sql.exec("DELETE FROM blob WHERE name = (SELECT name FROM log ORDER BY seq DESC LIMIT 1)");
    }
    return super.fetch(request);
  }
}

export default {
  async fetch(request: Request, env: Env) {
    setClock(request);
    const relay = request.headers.has("X-Test-Second-Group")
      ? { getByName: (key: string) => env.RELAY.getByName(key + "-second") } as Env["RELAY"]
      : env.RELAY;
    const response = await worker.fetch(request, { ...env, RELAY: relay, SOURCE_LIMIT: source });
    return request.url.includes("?names=") ? new Response(await response.arrayBuffer(), response) : response;
  },
};
