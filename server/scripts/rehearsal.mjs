import { mkdirSync, symlinkSync, existsSync } from "node:fs";
import { resolve } from "node:path";
import { execFileSync, spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { once } from "node:events";
import { createServer as listener } from "node:net";
import { checkDeploymentEnvironment, target } from "./rehearsal-target.ts";

export function plan([action, name, hex, ...extra]) {
  checkDeploymentEnvironment();
  const worker = target(name, hex);
  if (extra.length) throw new Error("Unexpected arguments");
  switch (action) {
    case "dry-run-old":
    case "deploy-old":
      return { worker, args: ["deploy", "--mode", "rehearsal-old", ...(action === "dry-run-old" ? ["--dry-run"] : [])] };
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

function archive(dir, revision, ...paths) {
  mkdirSync(dir, { recursive: true });
  const input = execFileSync("git", ["-C", "..", "archive", revision, ...paths], { maxBuffer: 32 << 20 });
  execFileSync("tar", ["-xf", "-", "-C", dir], { input });
}

function oldRelay() {
  const dir = "../.scratch/rehearsal-9505107e";
  archive(dir, "9505107e58bdeb2ffbcc7862e6f3ab9bd596406d", "server/src");
  if (!existsSync(dir + "/node_modules")) symlinkSync(resolve("node_modules"), dir + "/node_modules");
}

async function run(action, worker, env) {
  const local = action === "smoke" || action === "local";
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
  const mode = !local ? "rehearsal-probe" : "rehearsal-local";
  const server = await createServer({ mode, server: { port }, plugins: [trace] });
  try {
    await server.listen();
    await command("cargo", ["test", "--locked", "--release", "--manifest-path", "../core/Cargo.toml",
      "-p", "ararat-core", "--test", "sync_http", "state::rotation_switch::rehearsal",
      "--", "--ignored", "--nocapture", "--exact"], env);
    if (created !== 1) throw new Error("Unexpected group count");
    if (local && !injected) throw new Error("Missing slot request");
  } finally {
    await server.close();
  }
}

if (import.meta.main) {
  const action = process.argv[2];
  const { worker, args: cf } = plan(process.argv.slice(2));
  process.chdir(fileURLToPath(new URL("../", import.meta.url)));
  const env = { ...process.env, REHEARSAL_WORKER: worker.name, REHEARSAL_HEX: worker.generation.toString("hex") };
  if (action.endsWith("-old")) oldRelay();
  delete process.env.REHEARSAL_PERSIST;
  if (cf) await command("./node_modules/.bin/cf", cf, env);
  else await run(action, worker, env);
  process.exit(0);
}
