import { spawn } from "node:child_process";
import { once } from "node:events";
import { createServer } from "vite";

const [argument] = process.argv.slice(2);
if (argument && argument !== "--staging") throw new Error("Expected --staging or no argument");
const staging = argument === "--staging";
const server = await createServer(staging ? { mode: "staging-probe" } : {});
try {
  await server.listen();
  const result = spawn("cargo", [
    "test", "--locked", "--manifest-path", "../core/Cargo.toml",
    "-p", "ararat-core", "--test", "sync_http", "--", "--ignored",
  ], {
    stdio: "inherit",
    env: { ...process.env, ARARAT_SYNC_SCENARIO: staging ? "staging" : "local" },
  });
  const [code] = await once(result, "exit");
  if (code !== 0) process.exitCode = code ?? 1;
} finally {
  await server.close();
}
process.exit();
