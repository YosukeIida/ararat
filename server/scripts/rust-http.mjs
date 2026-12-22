import { spawn } from "node:child_process";
import { once } from "node:events";
import { createServer as createListener } from "node:net";
import { createServer } from "vite";

const [argument] = process.argv.slice(2);
const cycle = argument === "--cycle";
const checkpoint = cycle || ["--checkpoint", "--lease"].includes(argument);
if (argument && !checkpoint && argument !== "--staging") throw new Error("Unexpected scenario");
const staging = argument === "--staging";
const scenario = checkpoint ? "checkpoint" : staging ? "staging" : "local";
const tests = cycle ? [
  "cancel_interrupted_install_then_pair_again",
  "joined_mac_acks_and_sponsors_after_collection",
  "relay_hides_a_deletion_behind_a_false_boundary",
  "replica_creator_resumes_initial_publication",
  "periodic_replica_ack_advances_collection",
  "replica_pairing_after_collection",
  "replica_pairing_collects_deletion_during_offer",
  "replica_pairing_collects_without_deletion_during_offer",
  "replica_pairing_below_collection_floor",
  "replica_pairing_from_recent_proof",
  "browsing_during_receive",
  "arc_reimport_before_sending_deletions",
  "large_arc_import",
  "held_parent_deleted",
  "split_test::repeated_import",
  "split_test::subfolder",
  "split_test::wrap",
  "split_test::into_new",
  "split_test::new_space",
  "split_test::undo",
  "split_test::review_reimport_a_deleted_tab_while_held",
  "split_test::review_reimport_after_splitting_distant_tabs",
  "split_test::review_reimport_into_the_held_folder",
  "split_test::reimport_deleted_folder_then_reopen_and_reduce",
  "split_test::reduce_by_moving",
  "split_test::reduce_by_archiving",
  "split_test::reduce_by_deleting",
  "split_test::departure_before_folder_survives_restart_and_renames",
  "split_test::departure_during_folder_deletion",
  "split_test::mixed_held_edits",
  ...(process.env.ARARAT_SPLIT_SEED ? ["split_test::long_mixed_held_edits"] : []),
  "split_test::large_reorder",
  "split_test::concurrent_reorder",
  "split_test::small_reorder",
  "split_test::import_margin",
  "split_test::first_peer_commit_after_check",
  "title_changes_on_every_request_allow_receive",
  "lease_blocks_writes_but_not_receive",
  "receiving_a_folder_deletion_excludes_tab_moves_until_signing",
  "publication_duplicate_approval_keeps_the_live_lease",
  "publication_missing_append",
  "publication_lost_receipt",
  "publication_lost_checkpoint_release",
  "daily_history_resumes_after_restart",
  "daily_history_during_join_and_recovery",
  "receive_cost_and_interruption",
  "recovery_resumes_admission_without_adding_a_second_device",
  "restored_copy_replacement",
].map(name => "sync_actions::cycle_test::" + name) : [
  ...(argument === "--checkpoint" ? [
    "sync::replica::ack_test::reset_test::rotation_reset_roster_http",
    "sync::replica::ack_test::reset_test::replacement_reset_roster_http",
    "sync::replica::ack_test::review_capacity_507_http", "sync::replica::ack_test::quota_http", "sync::replica::ack_test::reset_test::collected_admission_http", "sync::replica::ack_test::reset_test::collected_reset_http", "sync::replica::ack_test::reset_test::long_absence_without_hint_http", "sync::replica::ack_test::reset_test::lost_response_http", "state::two_writers", "state::receive_before_admission", "state::receive_across_admission", "state::overwritten_across_admission", "state::two_admissions_with_overwrite", "state::two_admissions_without_overwrite", "state::three_admissions_with_overwrites"] : []),
  checkpoint ? "checkpoint::checkpoint_continuity" + (argument === "--lease" ? "_recovers_lost_lease_after_restart" : "")
    : "signed_edit_survives_lost_ack_and_replays_into_a_separate_sqlite_store",
];

if (!staging) {
  const listener = createListener();
  listener.listen(0, "127.0.0.1");
  await once(listener, "listening");
  process.env.ARARAT_SYNC_HTTP_PORT = String(listener.address().port);
  await new Promise(resolve => listener.close(resolve));
}

for (const test of tests) {
  const server = await createServer(staging ? { mode: "staging-probe" } : {
    mode: checkpoint ? "checkpoint-test" : "http-test", server: { port: Number(process.env.ARARAT_SYNC_HTTP_PORT) },
  });
  try {
    await server.listen();
    const result = spawn("cargo", [
      "test", "--locked", "--release", "--manifest-path", "../core/Cargo.toml",
      "-p", ...(cycle ? ["ararat-ffi", "--lib"] : ["ararat-core", ...(test.startsWith("sync::") ? ["--lib"] : ["--test", "sync_http"])]),
      test, "--", "--ignored", "--nocapture", "--exact",
    ], {
      stdio: "inherit",
      env: { ...process.env, ARARAT_SYNC_SCENARIO: scenario },
    });
    const [code] = await once(result, "exit");
    if (code !== 0) process.exitCode = code ?? 1;
  } finally {
    await server.close();
  }
}
process.exit();
