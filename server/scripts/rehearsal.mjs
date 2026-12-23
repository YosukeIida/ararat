import { spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { once } from "node:events";
import { createServer as listener } from "node:net";
import { target } from "./rehearsal-target.ts";

export function plan([action, name, hex, ...extra]) {
  const worker = target(name, hex);
  if (extra.length) throw new Error("Unexpected arguments");
  switch (action) {
    case "dry-run":
    case "deploy":
      return { worker, args: ["deploy", "--mode", "rehearsal", ...(action === "dry-run" ? ["--dry-run"] : [])] };
    case "delete":
      return { worker, args: ["workers", "delete", worker.name] };
    case "smoke":
    case "local":
    case "run":
      return { worker };
    default: throw new Error("Unknown action");
  }
}

async function command(cmd, args, env) {
  const child = spawn(cmd, args, { env, stdio: "inherit" });
  const [code] = await once(child, "close");
  if (code !== 0) throw new Error(cmd + " failed");
}

async function run(action, worker, env) {
  const local = action !== "run";
  const { createServer } = await import("vite");
  const socket = listener().listen(0, "127.0.0.1");
  await once(socket, "listening");
  const port = socket.address().port;
  await new Promise(resolve => socket.close(resolve));
  if ([8787, 18762].includes(port)) throw new Error("Reserved port");
  process.env.ARARAT_SYNC_HTTP_PORT = env.ARARAT_SYNC_HTTP_PORT = String(port);
  process.env.REHEARSAL_WORKER = worker.name;
  process.env.REHEARSAL_HEX = env.REHEARSAL_HEX;
  delete env.REHEARSAL_SHORT;
  env.ARARAT_SYNC_SCENARIO = local ? "rehearsal-local" : "rehearsal";
  if (action === "smoke") env.REHEARSAL_SHORT = "1";
  let injected = false;
  let created = 0;
  const trace = {
    name: "rehearsal", enforce: "pre",
    configureServer(server) {
      server.middlewares.use((req, res, next) => {
        const parts = req.url.split("?")[0].split("/");
        const last = parts.at(-1);
        const kind = last.length >= 22 ? parts.at(-2) : last;
        res.on("finish", () => {
          if (res.statusCode === 200 && req.method === "POST" && last === "groups") created++;
          console.log(Date.now(), req.method, kind, res.statusCode);
        });
        if (local && !injected && kind === "slot") {
          injected = true;
          res.writeHead(500, { "cf-ray": "synthetic-ray" });
          res.end("synthetic slot failure");
        } else next();
      });
    },
  };
  const server = await createServer({ mode: local ? "rehearsal-local" : "rehearsal-probe",
    server: { port }, plugins: [trace] });
  try {
    await server.listen();
    for (const test of ["signed_edit_survives_lost_ack_and_replays_into_a_separate_sqlite_store",
      "state::rotation_switch::rehearsal"]) {
      await command("cargo", ["test", "--locked", "--release", "--manifest-path", "../core/Cargo.toml",
        "-p", "ararat-core", "--test", "sync_http", test, "--", "--ignored", "--nocapture", "--exact"], env);
    }
    if (created !== 2) {
      throw new Error("Unexpected group count");
    }
    if (local && !injected) throw new Error("Missing slot request");
  } finally {
    await server.close();
  }
}

if (import.meta.main) {
  const { worker, args: cf } = plan(process.argv.slice(2));
  process.chdir(fileURLToPath(new URL("../", import.meta.url)));
  const env = { ...process.env, REHEARSAL_WORKER: worker.name, REHEARSAL_HEX: worker.generation.toString("hex") };
  if (cf) await command("./node_modules/.bin/cf", cf, env);
  else await run(process.argv[2], worker, env);
  process.exit(0);
}
