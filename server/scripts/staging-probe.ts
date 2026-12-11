interface ProbeEnv {
  TARGET: Fetcher;
  ORIGIN: string;
}

export default {
  fetch(request: Request, env: ProbeEnv): Promise<Response> | Response {
    const url = new URL(request.url);
    if (url.origin !== "http://127.0.0.1:8787") return new Response(null, { status: 404 });
    const headers = new Headers(request.headers);
    headers.delete("Host");
    return env.TARGET.fetch(env.ORIGIN + url.pathname + url.search, {
      method: request.method,
      body: request.body,
      headers,
    });
  },
} satisfies ExportedHandler<ProbeEnv>;
