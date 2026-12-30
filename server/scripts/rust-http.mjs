import { execFileSync, spawn } from "node:child_process";
import { once } from "node:events";
import { createServer as createListener } from "node:net";
import { createServer } from "vite";
import { relayTests, requireOnePass } from "./relay-tests.mjs";

const [argument] = process.argv.slice(2);
const large = argument === "--large-cycle";
const cycle = large || argument === "--cycle";
const checkpoint = cycle || argument === "--checkpoint";
if (!checkpoint && argument !== "--staging") throw new Error("Unexpected scenario");
const staging = argument === "--staging";
const scenario = staging ? "staging" : "checkpoint";
const cargo = ["test", "--locked", "--release", "--manifest-path", "../core/Cargo.toml", "-p"];
const core = ["ararat-core", "--lib"];
const http = ["ararat-core", "--test", "sync_http"];
const ffi = ["ararat-ffi", "--lib"];
const probe = "state::rotation_switch::signed_edit_reaches_peer_once";
const ack = "sync_actions::cycle_test::periodic_replica_ack_advances_collection";
const random = "sync_actions::cycle_test::split_test::random_edits";
const mixed = "sync_actions::cycle_test::split_test::long_mixed_held_edits";
const largeTest = "sync_actions::cycle_test::split_test::twenty_thousand_unnamed_tabs";

function discover(target, prefix, excluded) {
  const list = execFileSync("cargo", [...cargo, ...target, "--", "--list", "--ignored"], {
    encoding: "utf8", stdio: ["ignore", "pipe", "inherit"],
  });
  return relayTests(list, prefix, excluded);
}

function checkpointTests() {
  return [
    ...discover(http, "state::", {
      "measure::load": "Uses the load measurement server on port 18760.",
      "state::measure_creator_wal": "Measures SQLite WAL growth during publication.",
      "state::measure_one_edit_at_capacity": "Measures edit cost at up to 100000 items.",
      "state::rotation_switch::rehearsal": "Requires the generation and origin from rehearsal.mjs.",
    }),
    ...discover(core, "sync::replica::ack_test::", {
      "sync::replica::ack_test::reset_test::clear_capture_cost": "Measures local Clear capture with 20000 tabs.",
      "sync::replica::rotation::tests::large_join_resumes_after_throttling": "Simulates throttling locally with 15000 tabs.",
      "sync::replica::rotation::tests::maximum_join_download": "Uses a synthetic 998-chunk download without HTTP.",
      "sync::replica::rotation::tests::measure_base": "Requires TABS to size a local rotation benchmark.",
      "sync::replica::rotation::tests::measure_read": "Measures local reads of a 5000-tab base.",
      "sync::replica::rotation::tests::rotation_download_large_base": "Simulates rotation retries locally with 15000 tabs.",
    }),
  ];
}

function cycleTests() {
  const tests = discover(ffi, "sync_actions::cycle_test::", {
    [random]: "Runs separately for each random seed.",
    [mixed]: "Replays a long edit sequence when ARARAT_SPLIT_SEED is set.",
    [largeTest]: "Runs under --large-cycle because the regular install check uses 260 tabs.",
    "sync_actions::cycle_test::floor_test::page_load_test::load": "Measures daily budgets with PAGE_LOAD set.",
    "sync_check::tests::snapshot_with_three_thousand_waiting": "Times local snapshots with over 3000 archived tabs.",
  });
  if (process.env.ARARAT_SPLIT_SEED) tests.push(mixed);
  return tests;
}

const tests = staging ? [probe]
  : large ? [largeTest] : cycle ? cycleTests() : checkpointTests();

if (!staging && !large) {
  const required = cycle ? ack : probe;
  if (!tests.includes(required)) throw new Error(`Missing relay test: ${required}`);
}

if (!staging) {
  const listener = createListener();
  listener.listen(0, "127.0.0.1");
  await once(listener, "listening");
  process.env.ARARAT_SYNC_HTTP_PORT = String(listener.address().port);
  await new Promise(resolve => listener.close(resolve));
}

const pastFailures = [
  501, 504, 505, 506, 507, 508, 509, 512, 514, 516, 518, 528, 529, 533, 534, 538, 540, 547, 550, 551, 552, 554, 556, 557, 558, 560, 561, 562, 565, 568, 569, 570, 572, 573, 577, 579, 580, 634, 40168, 40182, 40198, 40352, 40446, 40462,
];
const { ARARAT_RANDOM_SEED: first, ARARAT_RANDOM_COUNT: count } = process.env;
const custom = cycle && !large && (first !== undefined || count !== undefined);
const runs = custom ? [] : tests.map(test => ({ test }));
if (cycle && !large) {
  const past = first === "past";
  const start = BigInt(past ? "0" : first ?? "501");
  const length = past ? pastFailures.length : custom ? Number(count ?? 1) : 2;
  if (!Number.isSafeInteger(length) || length < 1 || start < 0n || start + BigInt(length) > 2n ** 64n)
    throw new Error("Invalid random seed range");
  for (let i = 0; i < length; i++) {
    const seed = past ? pastFailures[i] : custom ? start + BigInt(i) : [501, 634][i];
    runs.push({ test: random, seed: String(seed) });
  }
}
for (const { test, seed } of runs) {
  if (seed) console.error(`ARARAT_RANDOM_SEED=${seed} ARARAT_RANDOM_COUNT=1`);
  const server = await createServer(staging ? { mode: "staging-probe" } : {
    mode: "checkpoint-test", server: { port: Number(process.env.ARARAT_SYNC_HTTP_PORT) },
  });
  try {
    await server.listen();
    const checkAck = test === ack;
    const target = cycle ? ffi : test.startsWith("sync::") ? core : http;
    const result = spawn("cargo", [
      ...cargo, ...target,
      test, "--", "--ignored", "--nocapture", "--exact",
    ], {
      stdio: ["inherit", "pipe", seed || checkAck ? "pipe" : "inherit"],
      env: { ...process.env, ARARAT_SYNC_SCENARIO: scenario, ARARAT_RANDOM_SEED: seed },
    });
    let output = "";
    result.stdout.setEncoding("utf8").on("data", chunk => {
      output += chunk;
      process.stdout.write(chunk);
    });
    let diagnostics = "";
    result.stderr?.setEncoding("utf8").on("data", chunk => {
      diagnostics += chunk;
      process.stderr.write(chunk);
    });
    const [code] = await once(result, "close");
    if (code === 0) requireOnePass(test, output);
    if (code !== 0 || diagnostics.includes("Sync validation failed:")) process.exitCode = 1;
    if (checkAck && diagnostics.match(/^Sync ACK failed: wait$/gm)?.length !== 1) {
      throw new Error("Expected one ACK wait log for 507");
    }
  } finally {
    await server.close();
  }
}
process.exit();
