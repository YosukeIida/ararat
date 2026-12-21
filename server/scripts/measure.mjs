import { pathToFileURL } from "node:url";

const script = "ararat-sync-staging";
const eventLimit = 1000;

export function summarize(events) {
  const workerCpu = [];
  const durableObjectCpu = [];
  const sql = [];
  for (const event of events) {
    const runtime = event.$workers;
    if (runtime?.scriptName !== script) continue;
    if (runtime.eventType === "fetch" && Number.isFinite(runtime.cpuTimeMs)) {
      const collection = runtime.executionModel === "durableObject" || runtime.durableObjectId
        ? durableObjectCpu : workerCpu;
      collection.push({ ms: runtime.cpuTimeMs, outcome: runtime.outcome });
    }
    const source = event.source;
    const entry = source?.syncRelay ? source : source?.message;
    if (entry?.syncRelay) {
      const { syncRelay: operation, status, rowsRead, rowsWritten, sqliteBytes } = entry;
      if (![status, rowsRead, rowsWritten, sqliteBytes].every(Number.isSafeInteger)) {
        throw new Error("The relay emitted invalid SQL metrics");
      }
      sql.push({ operation, status, rowsRead, rowsWritten, sqliteBytes });
    }
  }
  if (!workerCpu.length || !durableObjectCpu.length || !sql.length) {
    throw new Error("Missing Worker CPU, DO CPU, or SQL samples. Check the staging window and log ingestion.");
  }
  return {
    workerCpu,
    durableObjectCpu,
    sql,
    maxWorkerCpuMs: Math.max(...workerCpu.map(sample => sample.ms)),
    maxDurableObjectCpuMs: Math.max(...durableObjectCpu.map(sample => sample.ms)),
    sqlitePeakBytes: Math.max(...sql.map(sample => sample.sqliteBytes)),
    totalRowsRead: sql.reduce((sum, sample) => sum + sample.rowsRead, 0),
    totalRowsWritten: sql.reduce((sum, sample) => sum + sample.rowsWritten, 0),
  };
}

async function measure() {
  const from = Number(process.argv[2]);
  const to = Number(process.argv[3]);
  if (!Number.isSafeInteger(from) || !Number.isSafeInteger(to) || from <= 0 || to <= from) {
    throw new Error("Usage: node scripts/measure.mjs <start-unix-ms> <end-unix-ms>");
  }
  const data = summarize(await events(script, from, to));
  console.log(JSON.stringify({ from, to, ...data }, null, 2));
  if (data.maxWorkerCpuMs >= 10 || data.workerCpu.some(sample => sample.outcome !== "ok")) {
    process.exitCode = 1;
  }
}

export async function events(script, from, to) {
  const account = process.env.CLOUDFLARE_ACCOUNT_ID ?? "";
  const token = process.env.CLOUDFLARE_API_TOKEN;
  if (!/^[a-f0-9]{32}$/.test(account) || !token) {
    throw new Error("Set CLOUDFLARE_ACCOUNT_ID and CLOUDFLARE_API_TOKEN in the shell");
  }
  const url = `https://api.cloudflare.com/client/v4/accounts/${account}/workers/observability/telemetry/query`;
  const response = await fetch(url, {
    method: "POST",
    headers: { Authorization: `Bearer ${token}`, "Content-Type": "application/json" },
    body: JSON.stringify({
      queryId: "ararat-sync-3a-measurement",
      timeframe: { from, to },
      view: "events",
      limit: eventLimit,
      parameters: {
        filters: [{ key: "$workers.scriptName", operation: "eq", type: "string", value: script }],
      },
    }),
  });
  if (!response.ok) throw new Error(`Workers Observability returned HTTP ${response.status}`);
  const payload = await response.json();
  const page = payload.result?.events;
  if (!payload.success || !Array.isArray(page?.events)) throw new Error("Workers Observability returned no events");
  if (page.events.length >= eventLimit || page.count > page.events.length) {
    throw new Error("Staging sample was truncated. Query a shorter interval.");
  }
  return page.events;
}

export function totals(entries, requests) {
  const sums = { rows: 0, deletions: 0, proofDeletes: 0, pageRows: 0, alarms: 0, drains: 0 };
  const counts = { start: 0, finish: 0, fetch: 0, alarm: 0 };
  for (const entry of entries) {
    if (!entry.object || entry.object !== entries[0].object || !Object.hasOwn(counts, entry.syncMeasure)) {
      throw new Error("Invalid or overlapping measurement runs");
    }
    counts[entry.syncMeasure]++;
    for (const key of Object.keys(sums)) {
      if (!Number.isSafeInteger(entry[key]) || entry[key] < 0) throw new Error("Invalid measurement count");
      sums[key] += entry[key];
    }
  }
  if (counts.start !== 1 || counts.finish !== 1 || counts.fetch !== requests - 2) {
    throw new Error("Incomplete or overlapping DO measurements. Check log ingestion.");
  }
  return { ...sums, wakes: counts.alarm };
}

export async function loadMetrics(from, to, requests, query = events) {
  const entries = [];
  let worker = 0;
  let relay = 0;
  let alarms = 0;
  let cpu = 0;
  for (let start = from; start < to; start += 60000) {
    const page = await query("ararat-sync-measure", start, Math.min(start + 60000, to));
    for (const { $workers: runtime, source } of page) {
      const entry = source?.syncMeasure ? source : source?.message;
      if (entry?.syncMeasure) {
        entries.push(entry);
        continue;
      }
      if (runtime?.eventType !== "fetch" && runtime?.eventType !== "alarm") continue;
      if (runtime.outcome !== "ok" || !Number.isFinite(runtime.cpuTimeMs)) throw new Error("Invalid CPU sample");
      cpu += runtime.cpuTimeMs;
      if (runtime.eventType === "alarm") alarms++;
      else if (runtime.executionModel === "durableObject" || runtime.durableObjectId) relay++;
      else worker++;
    }
  }
  const result = totals(entries, requests);
  if (alarms !== result.wakes || worker !== requests + 1 || relay !== requests) {
    throw new Error("Incomplete or overlapping CPU samples. Retry the saved interval after log ingestion.");
  }
  return { ...result, cpu };
}

if (process.argv[1] && import.meta.url === pathToFileURL(process.argv[1]).href) {
  await measure();
}
