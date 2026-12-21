import { execFileSync, spawn } from "node:child_process";
import { readFileSync } from "node:fs";
import { loadMetrics, totals } from "./measure.mjs";
import { once } from "node:events";
import { parseArgs } from "node:util";
import { createLogger, createServer } from "vite";

const { values: { count, devices, speed, stagger, staging, report } } = parseArgs({ options: {
  count: { type: "string", default: "120" },
  devices: { type: "string", default: "2" },
  speed: { type: "string", default: "6" },
  stagger: { type: "boolean" },
  report: { type: "string" },
  staging: { type: "boolean" },
} });
function print(stats, metrics, label) {
  const { commits, peerFetches, checks, inserts, proof, winners, commitRetries, slotConflicts,
    retried, retryMs, maxRetries, maxWait, maxTtl, elapsed } = stats;
  const { rows, deletions, proofDeletes, pageRows, alarms, wakes, drains, cpu } = metrics;
  if (proofDeletes !== commits || pageRows !== peerFetches + checks) {
    throw new Error("Proof deletions or page_budget writes differ from the driver counts");
  }
  const columns = {
    commits, "peer fetches": peerFetches, "checks + ACKs": checks, inserts, "page_budget rows": pageRows,
    "rowsWritten incl. DELETE": rows, DELETE: deletions, "real setAlarm": alarms, "real wakes": wakes,
    "forced drains": drains, total: rows + alarms, "proof mean/max B": proof, "first slots": winners,
    "commit 409 retries": commitRetries, "slot 409 responses": slotConflicts, "retried slots": retried,
    "real retry p50/p95 ms": retryMs, "max retries/device": maxRetries, "real max wait/device ms": maxWait,
    "real max slot TTL s": maxTtl, "elapsed s": elapsed, [label]: cpu,
  };
  console.log("| " + Object.keys(columns).join(" | ") + " |");
  console.log("|" + "---|".repeat(Object.keys(columns).length));
  console.log("| " + Object.values(columns).join(" | ") + " |");
}

if (report) {
  const { from, to, stats } = JSON.parse(readFileSync(report, "utf8"));
  if (![from, to, stats?.requests].every(Number.isSafeInteger) || to <= from || stats.requests < 2) {
    throw new Error("Invalid staging interval");
  }
  print(stats, await loadMetrics(from, to, stats.requests), "Worker + DO CPU ms");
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
const entries = [];
const logger = createLogger("error");
logger.info = line => {
  if (line.startsWith('{"syncMeasure":')) entries.push(JSON.parse(line));
};
const server = await createServer({
  customLogger: logger, mode: staging ? "measure-probe" : "measure", server: { port: 18760 },
});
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
  const line = output.split("\n").find(line => line.startsWith("load "));
  if (code !== 0 || !line) throw new Error(output);
  const stats = JSON.parse(line.slice(5));
  if (staging) {
    console.log(JSON.stringify({ from, to: Date.now(), stats }));
  } else {
    print(stats, { ...totals(entries, stats.requests), cpu: (cpu() - before).toFixed(2) }, "workerd CPU s");
  }
} finally {
  await server.close();
}
process.exit();
