import { cloudflare } from "@cloudflare/vite-plugin";
import { defineConfig, type Plugin } from "vite";
import { encode } from "./src/wire.ts";

const loopback = "http://127.0.0.1:8787";
const canonicalPath: Plugin = {
  name: "sync-canonical-path",
  enforce: "pre",
  configureServer(server) {
    server.middlewares.use((request, response, next) => {
      const target = request.url ?? "";
      const url = new URL(loopback + (target.startsWith("/") ? target : "/"));
      if (target === url.pathname + url.search) return next();
      response.writeHead(404, { "Content-Type": "application/cbor", "Cache-Control": "no-store" });
      response.end(encode([404n, null]));
    });
  },
};

export default defineConfig(({ mode }) => ({
  plugins: [canonicalPath, cloudflare({
    persistState: (mode === "rehearsal-old-local" || mode === "rehearsal-local") && process.env.REHEARSAL_PERSIST
      ? { path: process.env.REHEARSAL_PERSIST } : false,
    remoteBindings: mode === "staging-probe" || mode === "measure-probe" || mode === "rehearsal-probe",
    inspectorPort: mode.startsWith("rehearsal-") || mode === "http-test" || mode === "checkpoint-test" ? false : undefined,
  })],
  server: { host: "127.0.0.1", port: Number(process.env.ARARAT_SYNC_TEST_PORT ?? 8787), strictPort: true },
}));
