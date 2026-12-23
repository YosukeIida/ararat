interface ProbeEnv {
  TARGET: Fetcher;
  LOOPBACK: string;
  ORIGIN: string;
}

export default {
  fetch(request: Request, env: ProbeEnv): Promise<Response> | Response {
    const url = new URL(request.url);
    if (url.origin !== env.LOOPBACK) return new Response(null, { status: 404 });
    const headers = new Headers(request.headers);
    headers.delete("Host");
    return env.TARGET.fetch(env.ORIGIN + url.pathname + url.search, {
      method: request.method,
      body: request.body,
      headers,
      redirect: "manual",
    });
  },
} satisfies ExportedHandler<ProbeEnv>;
