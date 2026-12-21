import { bodyLimit, deployment, proof, recoveryReadProof, route, type Env } from "./routes";
import { HttpError, base64url, binary, boundedBody, cbor, decode, equal, failure, id, now, raw, requireThat, tuple, validSignature } from "./wire";

export { Relay } from "./relay";

export default {
  async fetch(request: Request, env: Env): Promise<Response> {
    try {
      const scope = deployment(env);
      const source = request.headers.get("CF-Connecting-IP") ?? "loopback";
      if (!(await env.SOURCE_LIMIT.limit({ key: source })).success) throw new HttpError(429, 60n);
      const target = route(request, scope.origin);
      const notices = JSON.parse(env.RETIREMENT_NOTICES) as Record<string, string>;
      if (target.kind === "retired") {
        const notice = notices[base64url(target.group)];
        requireThat(notice, 404);
        const encoded = id(notice, Math.floor(notice.length * 3 / 4), 500);
        const [statement, signature] = tuple(decode(encoded), 2);
        const [domain, origin, generation, group, roster] = tuple(statement, 5);
        requireThat(domain === "ararat-sync/v1/retire" && origin === scope.origin &&
          binary(generation, 16) && equal(binary(group, 16), target.group) &&
          (roster === null || binary(roster, 32)) &&
          await validSignature(scope.operator, statement, binary(signature, 64)), 500);
        return raw(encoded);
      }
      if (target.kind === "time") {
        requireThat(!request.body, 413);
        return cbor([now(), scope.generation]);
      }
      requireThat(env.SERVING === "1" && !Object.values(notices).some(notice => {
        const [statement] = tuple(decode(id(notice, Math.floor(notice.length * 3 / 4), 500)), 2);
        return equal(binary(tuple(statement, 5)[2], 16), scope.generation);
      }), "locator" in target ? 401 : 403);
      if (target.kind === "recovery") recoveryReadProof(request);
      else if (target.kind !== "pair" || request.headers.has("Ararat-Auth-Device")) proof(request, target);
      const body = await boundedBody(request, bodyLimit(target));
      const forwarded = new Request(request.url, {
        method: request.method, headers: request.headers, body: request.method === "GET" ? null : body,
      });
      return await env.RELAY.getByName(target.target.startsWith("/v2/") ? "v2/" + scope.key : scope.key).fetch(forwarded);
    } catch (error) {
      return failure(error);
    }
  },
} satisfies ExportedHandler<Env>;
