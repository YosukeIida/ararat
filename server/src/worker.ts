import { bodyLimit, deployment, proof, route, type Env } from "./routes";
import { HttpError, boundedBody, cbor, failure, now, requireThat } from "./wire";

export { Relay } from "./relay";

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    try {
      const scope = deployment(env);
      const source = request.headers.get("CF-Connecting-IP") ?? "loopback";
      if (!(await env.SOURCE_LIMIT.limit({ key: source })).success) throw new HttpError(429, 60n);
      const target = route(request, scope.origin);
      if (target.kind === "time") {
        requireThat(!request.body, 413);
        return cbor([now(), scope.generation]);
      }
      if (!(await env.GROUP_LIMIT.limit({ key: scope.key })).success) throw new HttpError(429, 60n);
      const reading = request.method === "GET";
      proof(request, reading && target.kind !== "bootstrap");
      const body = await boundedBody(request, bodyLimit(target));
      const forwarded = new Request(request.url, {
        method: request.method, headers: request.headers, body: reading ? null : body,
      });
      return await env.RELAY.getByName(scope.key).fetch(forwarded);
    } catch (error) {
      return failure(error);
    }
  },
} satisfies ExportedHandler<Env>;
