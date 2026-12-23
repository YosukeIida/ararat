import { mkdirSync, readFileSync, writeFileSync, rmSync, symlinkSync, existsSync, lstatSync } from "node:fs";
import { resolve } from "node:path";
import { setTimeout as wait } from "node:timers/promises";
import { execFileSync, spawn } from "node:child_process";
import { fileURLToPath } from "node:url";
import { once } from "node:events";
import { createServer as listener } from "node:net";
import { checkDeploymentEnvironment, target } from "./rehearsal-target.ts";

export function plan([action, name, hex, ...extra]) {
  checkDeploymentEnvironment();
  const worker = target(name, hex);
  if (["before", "after", "replace-local"].includes(action)) {
    if (extra.length !== 1 || !extra[0]) throw new Error("Expected a temporary directory");
    return { worker, state: resolve(extra[0], "rehearsal-" + hex) };
  }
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

async function v1(phase, worker, env, local) {
  const dir = "../.scratch/rehearsal-v009";
  archive(dir, "33fb1243f8f97f92ff14335a0ea3a68ac0e1a997", "core",
    "macos/Sources/AraratHarness/Fixtures/arc-sidebar-synthetic.json");
  const file = dir + "/core/ararat-ffi/src/sync_actions/cycle_test.rs";
  const host = "127.0.0.1:" + env.ARARAT_SYNC_HTTP_PORT;
  const origin = local ? "http://" + host : worker.origin;
  const source = readFileSync(file, "utf8")
    .replace("http://127.0.0.1:18759", origin)
    .replace(/fn send\([\s\S]*?\ntype Hook/, "type Hook")
    .replace("[43; 16]", JSON.stringify([...worker.generation]))
    .replace(/let dir = std::path::PathBuf::from[\s\S]+?std::fs::create_dir_all/, "let dir = state_dir();\n    std::fs::create_dir_all")
    .replace("NOW.fetch_add(ms, SeqCst);", "let _ = ms; NOW.store(std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis() as u64, SeqCst);");
  writeFileSync(file, source + "\n" + readFileSync("scripts/rehearsal-v1.rs", "utf8"));
  await command("cargo", ["test", "--locked", "--manifest-path", dir + "/core/Cargo.toml",
    "-p", "ararat-ffi", "--lib", "sync_actions::cycle_test::replacement_" + phase, "--", "--ignored", "--nocapture", "--exact"], env);
}

async function run(action, worker, env, state, reusePort) {
  const local = ["smoke", "local", "replace-local"].includes(action);
  const before = action === "before" || (action === "replace-local" && !reusePort);
  const { createServer } = await import("vite");
  const socket = listener().listen(reusePort ?? 0, "127.0.0.1");
  await once(socket, "listening");
  const port = socket.address().port;
  await new Promise(resolve => socket.close(resolve));
  if ([8787, 18762].includes(port)) throw new Error("Reserved port");
  process.env.ARARAT_SYNC_HTTP_PORT = env.ARARAT_SYNC_HTTP_PORT = String(port);
  process.env.REHEARSAL_WORKER = worker.name;
  process.env.REHEARSAL_HEX = env.REHEARSAL_HEX;
  delete env.REHEARSAL_SHORT;
  env.ARARAT_SYNC_SCENARIO = local ? "rehearsal-local" : "rehearsal";
  if (action === "smoke" || state) env.REHEARSAL_SHORT = "1";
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
        if (local && !state && !injected && kind === "slot") {
          injected = true;
          res.writeHead(500, { "cf-ray": "synthetic-ray" });
          res.end("synthetic slot failure");
        } else next();
      });
    },
  };
  const mode = !local ? "rehearsal-probe" : before ? "rehearsal-old-local" : "rehearsal-local";
  const server = await createServer({ mode, ...(state && { cacheDir: "node_modules/.vite-replace" }),
    server: { port }, plugins: [trace] });
  try {
    await server.listen();
    if (before) {
      await v1("before", worker, env, local);
      if (created !== 1) throw new Error("Unexpected v1 group count");
      return port;
    }
    for (const test of (state ? ["state::rotation_switch::rehearsal"] : ["signed_edit_survives_lost_ack_and_replays_into_a_separate_sqlite_store",
      "state::rotation_switch::rehearsal"])) {
      await command("cargo", ["test", "--locked", "--release", "--manifest-path", "../core/Cargo.toml",
        "-p", "ararat-core", "--test", "sync_http", test, "--", "--ignored", "--nocapture", "--exact"], env);
    }
    if (created !== (state ? 1 : 2)) {
      throw new Error("Unexpected group count");
    }
    if (local && !state && !injected) throw new Error("Missing slot request");
    if (state) {
      await wait(61000);
      await v1("after", worker, env, local);
      if (created !== 1) throw new Error("Unexpected v1 group count");
    }
  } finally {
    await server.close();
  }
}

if (import.meta.main) {
  const action = process.argv[2];
  const { worker, args: cf, state } = plan(process.argv.slice(2));
  process.chdir(fileURLToPath(new URL("../", import.meta.url)));
  const env = { ...process.env, REHEARSAL_WORKER: worker.name, REHEARSAL_HEX: worker.generation.toString("hex") };
  if (action.endsWith("-old") || action === "replace-local") oldRelay();
  delete process.env.REHEARSAL_PERSIST;
  if (state) {
    process.umask(0o077);
    env.REHEARSAL_STATE = state;
    const marker = state + "/worker";
    if (action === "after") {
      if (!lstatSync(state).isDirectory() || readFileSync(marker, "utf8") !== worker.name + env.REHEARSAL_HEX)
        throw new Error("Expected matching rehearsal state");
    } else {
      mkdirSync(state, { mode: 0o700 });
      writeFileSync(marker, worker.name + env.REHEARSAL_HEX);
    }
    if (action === "replace-local") process.env.REHEARSAL_PERSIST = state + "/relay";
    const port = await run(action, worker, env, state);
    if (action === "replace-local") await run(action, worker, env, state, port);
    if (action !== "before") rmSync(state, { recursive: true });
  } else if (cf) await command("./node_modules/.bin/cf", cf, env);
  else await run(process.argv[2], worker, env);
  process.exit(0);
}
