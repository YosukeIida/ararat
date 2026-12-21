import { execFileSync, spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { loadCpu } from "./measure.mjs";
import { once } from "node:events";
import { parseArgs } from "node:util";
import { createServer } from "vite";

const { values: { count, devices, speed, stagger, staging, report } } = parseArgs({ options: {
  count: { type: "string", default: "120" },
  devices: { type: "string", default: "2" },
  speed: { type: "string", default: "6" },
  stagger: { type: "boolean" },
  report: { type: "string" },
  staging: { type: "boolean" },
} });
function print(table, label, seconds) {
  console.log(table[0], label, "|");
  console.log(table[1] + "---|");
  console.log(table[2], seconds, "|");
}

if (report) {
  const { from, to, requests, wakes, table } = JSON.parse(readFileSync(report, "utf8"));
  if (![from, to, requests, wakes].every(Number.isSafeInteger) || to <= from || requests < 1) {
    throw new Error("Invalid staging interval");
  }
  print(table, "Worker + DO CPU ms", await loadCpu(from, to, requests, wakes));
  process.exit();
}

const origin = staging ? process.env.MEASURE_ORIGIN : "http://127.0.0.1:18760";
if (staging && (!origin || !origin.startsWith("https://") || new URL(origin).origin !== origin ||
    !process.env.CLOUDFLARE_ACCOUNT_ID || !process.env.CLOUDFLARE_API_TOKEN)) {
  throw new Error("Set MEASURE_ORIGIN, CLOUDFLARE_ACCOUNT_ID and CLOUDFLARE_API_TOKEN for the isolated staging measurement Worker");
}

function cpu() {
  const lines = execFileSync("ps", ["-axo", "ppid,time,comm"], { encoding: "utf8" });
  const times = lines.trim().split("\n").map(line => line.trim().split(/\s+/))
    .filter(([parent,, path]) => Number(parent) === process.pid && path.endsWith("/workerd"))
    .map(([, time]) => time.split(":").reduce((total, part) => total * 60 + Number(part), 0));
  if (!times.length) throw new Error("No workerd child");
  return times.reduce((a, b) => a + b);
}

process.env.MEASURE_ORIGIN = origin;
const server = await createServer({ logLevel: "error", mode: staging ? "measure-probe" : "measure", server: { port: 18760 } });
try {
  await server.listen();
  const from = Date.now();
  const before = staging ? null : cpu();
  const child = spawn("cargo", [
    "test", "--locked", "--release", "--manifest-path", "../core/Cargo.toml",
    "-p", "ararat-core", "--test", "sync_http", "measure::load", "--", "--ignored", "--nocapture", "--exact",
  ], {
    stdio: ["ignore", "pipe", "inherit"],
    env: { ...process.env, MEASURE_COUNT: count, MEASURE_DEVICES: devices, MEASURE_SPEED: speed, MEASURE_STAGGER: String(!!stagger) },
  });
  let output = "";
  child.stdout.on("data", chunk => output += chunk);
  const [code] = await once(child, "close");
  const table = output.split("\n").filter(line => line.startsWith("|"));
  if (code !== 0 || table.length !== 3) throw new Error(output);
  if (staging) {
    const [, requests, wakes] = output.match(/events (\d+) (\d+)/).map(Number);
    console.log(JSON.stringify({ from, to: Date.now(), requests, wakes, table }));
  } else {
    print(table, "workerd CPU s", (cpu() - before).toFixed(2));
  }
} finally {
  await server.close();
}
process.exit();
