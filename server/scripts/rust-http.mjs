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
  "whole_backup_before_ack", "whole_backup_after_ack", "whole_backup_before_commit", "whole_backup_after_commit",
  "whole_backup_before_rotation", "whole_backup_after_rotation", "whole_backup_collected", "whole_backup_random",
  "copy_after_phrase",
  "copy_after_remove",
  "copy_after_twice",
  "copy_after_edit",
  "copy_after_delete",
  "copy_after_old_lost",
  "copy_after_rotated_lost",
  "replica_rotation_refusals",
  "replica_rotation_actions",
  "rotation_notice_and_removal_priority",
  "rotation_during_follow_retries_are_bounded",
  "rotation_during_follow_ack_1",
  "rotation_during_follow_ack_2",
  "rotation_during_follow_page_1",
  "rotation_during_follow_base_1",
  "rotation_during_follow_base_2",
  "rotation_during_follow_base_3",
  "reset_after_floor_moves",
  "replica_replacement_late_approval", "replica_replacement_collected", "replica_replacement_at_pinned_floor", "replica_replacement_changed_epoch", "replica_replacement_pinned_epoch",
  "replica_replacement_sync_before_rotation",
  "rotation_during_admission_follow", "retained_pages_after_a_delayed_roster", "retry_admission_after_unverified_revision",
  "unchanged_admission_refusal",
  "rotation_follow_keeps_base_on_admission",
  "rejoin_copy_before_review_phrase",
  "rejoin_copy_before_review_pair",
  "rejoin_copy_before_send_phrase",
  "rejoin_copy_before_send_pair",
  "rejoin_copy_after_send_phrase",
  "rejoin_copy_after_send_pair",
  "removed_rejoins_same_group",
  "removed_rejoins_another_group",
  "removed_recovers_by_phrase",
  "recovery_rotation_new_head",
  "recovery_rotation_new_head_lost_reply",
  "recovery_rotation_new_content",
  "recovery_late_add_unauthorized",
  "recovery_late_add_before",
  "recovery_late_add_after",
  "recovery_late_rotate_before",
  "recovery_late_rotate_after",
  "recovery_phrase_other_group",
  "recovery_phrase_add",
  "recovery_phrase_rotate",
  "recovery_changed_cancel_0",
  "recovery_changed_resume_0",
  "recovery_changed_cancel_1",
  "recovery_changed_resume_1",
  "recovery_changed_cancel_3",
  "recovery_changed_resume_3",
  "recovery_abort_retry",
  "recovery_abort_expires",
  "recovery_abort_late",
  "recovery_cancel_add",
  "recovery_cancel_rotation_after_restart",
  "recovery_cancel_delayed_switch",
  "recovery_cancel_after_switch_wins",
  "recovery_cancel_lost_abort",
  "recovery_cancel_lost_freeze",
  "recovery_review_releases_lease",
  "recovery_review_add",
  "recovery_add_limit_after_commit",
  "recovery_switch_limit_after_commit",
  "recovery_add_limit_unknown",
  "recovery_switch_limit_unknown",
  "recovery_new_head",
  "recovery_new_head_lost_reply",
  "recovery_new_content",
  "recovery_removed_add",
  "recovery_removed_add_lost_reply",
  "recovery_removed_rotate",
  "recovery_removed_rotate_lost_reply",
  "recovery_add_after_two_unauthorized_replies",
  "recovery_changed_after_admission",
  "recovery_rotation_after_two_unauthorized_replies",
  "bad_slot_after_an_ordinary_commit",
  "bad_slot_during_admission",
  "bad_slot_during_second_admission",
  "scheduled_flush_before_sleep",
  "scheduled_send_window",
  "limits_before_sending",
  "edit_while_confirming",
  "edit_during_admission",
  "edit_during_admission_with_two_slots_left",
  "periodic_ack_during_continuous_edits",
  "bad_page_signature_retries_without_review", "fork_stops_scheduling_and_reports_conflicting_history",
  "discarded_restore_does_not_report_a_workspace_match",
  "authorization_after_removal", "rotated_roster_after_unauthorized_page",
  "rotation_after_lost_commit", "rotation_after_unsent_commit", "rotation_after_saved_receipt", "sponsor_installs_before_clearing_rotation", "sponsor_installs_after_lost_switch", "rotation_during_pairing", "pairing_after_two_rotations_with_deletion", "rotation_resumes_after_disconnect_and_daily_limit", "rotation_restarts_after_second_switch", "rotation_page_budget_resumes_at_midnight",
  "collected_rotation_without_edits", "collected_rotation_replaces_old_confirmation",
  "ordinary_commit_before_rotation_preserves_edits", "reset_after_collected_rotation", "replica_replacement_before_rotation",
  "replica_replacement_after_lost_reply", "replica_replacement_without_pins",
  "restore_after_removal", "restore_expires_after_removal", "restore_first_blocked_by_rotation",
  "rotation_while_admission_is_staged", "interrupted_membership_pages", "busy_membership_pages", "second_admission_after_the_roster_is_fetched",
  "head_with_an_earlier_roster_stops_after_one_request",
  "head_with_an_unknown_roster_stops_after_one_request",
  "reset_after_absent_admission",
  "busy_relay_resumes_each_request",
  "page_limit_stays_in_the_group",
  "page_busy_still_blocks_the_origin",
  "page_limit_with_clock_error",
  "page_busy_near_midnight_expires_within_minutes",
  "release_retries_after_busy",
  "foreground_clock_requests",
  "scheduled_replica_receives_during_capacity_wait",
  "invitation_crosses_a_relay_second",
  "one_wait_for_sponsor",
  "six_waits_for_sponsor",
  "invitation_and_ticket_ahead_of_sample",
  "one_report_per_poll_across_admissions",
  "update_notice_clears_only_on_replica_activation",
  "cancel_interrupted_install_then_pair_again",
  "first_ack_refused_without_admission",
  "first_ack_after_key_rotation",
  "admission_during_install_needs_approval",
  "first_ack_after_admission",
  "first_ack_after_two_admissions_and_edits",
  "joined_mac_acks_and_sponsors_after_collection",
  "joined_mac_sponsors_with_a_floor_before_its_chain",
  "relay_hides_a_deletion_behind_a_false_boundary",
  "replica_creator_resumes_initial_publication",
  "periodic_replica_ack_advances_collection",
  "sponsor_recovers_after_membership_disconnect",
  "sponsor_recovers_after_membership_lock",
  "sponsor_recovers_after_membership_wait",
  "sponsor_recovers_after_membership_timeout",
  "replica_pairing_after_collection",
  "replica_pairing_collects_deletion_during_offer",
  "replica_pairing_collects_without_deletion_during_offer",
  "replica_pairing_below_collection_floor",
  "preview_before_rotation", "preview_before_removal", "removal_after_preview_check",
  "another_mac_joins_during_download",
  "roster_change_reuses_join_base",
  "join_rejects_stale_approval",
  "approved_join_survives_continuous_edits",
  "replica_pairing_from_recent_proof",
  "browsing_during_receive",
  "arc_reimport_before_sending_deletions",
  "large_arc_import",
  "held_parent_deleted",
  "split_test::reset_after_reordered_tab_closes",
  "split_test::join_after_reordered_tab_closes",
  "split_test::join_after_recreation_during_admission",
  "split_test::late_join_with_two_shared_profiles",
  "split_test::join_after_one_commit",
  "split_test::join_after_profile_deletion",
  "split_test::pending_space_rename_meets_deletion",
  "split_test::join_after_offline_routes_and_space_outlive_their_profile",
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
  "split_test::clear_after_held_folder_waits_for_relay",
  "split_test::idle_poll_keeps_held_rows",
  "split_test::flush_sends_an_edit_behind_a_held_folder",
  "split_test::import_counts_remaining_items_across_commits",
  "split_test::reduce_by_archiving",
  "split_test::reduce_by_deleting",
  "split_test::departure_before_folder_survives_restart_and_renames",
  "split_test::departure_during_folder_deletion",
  "split_test::mixed_held_edits",
  "split_test::delete_against_restore",
  "split_test::select_deleted_tab_then_collect",
  "split_test::reimport_after_collection",
  "split_test::reimport_after_expiry_and_collection",
  "split_test::quiet_receive_after_dismissing_a_restore_reloads_once",
  "split_test::quiet_receive_preserves_offline_and_daily_page_limit",
  "split_test::second_writer_advancing_during_page_does_not_fork",
  "split_test::quiet_receive_rechecks_local_edits_and_reuses_the_page",
  "split_test::quiet_receive_defers_archive_expiry_until_ack",
  "split_test::expiry_resumes_after_restart_without_counting_the_first_batch_twice",
  "split_test::short_absence_before_recreation",
  "split_test::long_absence_before_recreation",
  "split_test::split_inside_moving_folder",
  "split_test::wrap_inside_moving_folder",
  "split_test::clear_keeps_a_tab_renamed_before_the_archive_is_sent",
  "split_test::clear_keeps_a_tab_renamed_after_the_archive_is_sent",
  "split_test::departure_into_a_held_folder_keeps_the_source_waiting",
  "split_test::departure_into_a_new_folder_inside_a_held_folder_keeps_the_source_waiting",
  "split_test::reimport_while_held_shows_a_concurrent_rename_on_both_macs",
  "split_test::import_accepts_a_profile_change_beside_a_large_reorder",
  "split_test::clear_of_a_peer_restored_tab_shows_it_again",
  "split_test::tabs_return_to_a_folder_wrapped_during_its_profile_move",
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
  "daily_history_during_join",
  "receive_cost_and_interruption",
].map(name => "sync_actions::cycle_test::" + name) : [
  ...(argument === "--checkpoint" ? [
    "state::rotation_requests",
    "state::recovery::phrase_without_other_macs",
    "state::recovery::changed_merge_or_roster_requires_review",
    "state::recovery::full_roster_requires_removal",
    "state::recovery::lost_add_and_install",
    "state::recovery::lost_recovery_switch_and_install",
    "state::rotation_switch::late_renew",
    "state::rotation_switch::late_abort",
    "state::rotation_switch::missing_pin",
    "state::rotation_switch::writing",
    "state::rotation_switch::refused_freeze",
    "state::rotation_switch::random_interruptions",
    "state::rotation_switch::remove_before_first_ack",
    "state::rotation_switch::change_phrase",
    "state::rotation_switch::lost_switch_followed_by_admission_and_rotation",
    "state::rotation_switch::lost_switch_followed_by_removal",
    "state::rotation_switch::remove_and_change_phrase",
    "sync::replica::ack_test::reset_test::collected_rotation_stops_after_admission_http",
    "sync::replica::ack_test::reset_test::rotation_reset_roster_http",
    "sync::replica::ack_test::reset_test::replacement_reset_roster_http",
    "sync::replica::ack_test::reset_test::collected_base_reset_http",
    "sync::replica::ack_test::reset_test::collection_advances_during_reset_http",
    "sync::replica::ack_test::reset_test::recreation_after_rotation_http",
    "sync::replica::ack_test::reset_test::reset_writer_rotates_then_recreates_below_known_deletion_http",
    "sync::replica::ack_test::reset_test::recreation_by_a_mac_that_joined_after_collection_http",
    "sync::replica::ack_test::reset_test::recreation_by_a_mac_that_joined_before_collection_http",
    "sync::replica::ack_test::reset_test::archive_expiry_waits_for_recovery_http",
    "sync::replica::ack_test::reset_test::collection_before_the_slot_allows_recreation_but_discards_restore_http",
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

const pastFailures = [
  501, 504, 505, 506, 507, 508, 509, 512, 514, 516, 518, 528, 529, 533, 534, 538, 540, 547, 550, 551, 552, 554, 556, 557, 558, 560, 561, 562, 565, 568, 569, 570, 572, 573, 577, 579, 580, 634, 40168, 40182, 40198, 40352, 40446, 40462,
];
const { ARARAT_RANDOM_SEED: first, ARARAT_RANDOM_COUNT: count } = process.env;
const custom = cycle && (first !== undefined || count !== undefined);
const runs = custom ? [] : tests.map(test => ({ test }));
if (cycle) {
  const past = first === "past";
  const start = BigInt(past ? "0" : first ?? "501");
  const length = past ? pastFailures.length : custom ? Number(count ?? 1) : 2;
  if (!Number.isSafeInteger(length) || length < 1 || start < 0n || start + BigInt(length) > 2n ** 64n)
    throw new Error("Invalid random seed range");
  for (let i = 0; i < length; i++) {
    const seed = past ? pastFailures[i] : custom ? start + BigInt(i) : [501, 634][i];
    runs.push({ test: "sync_actions::cycle_test::split_test::random_edits", seed: String(seed) });
  }
}
for (const { test, seed } of runs) {
  if (seed) console.error(`ARARAT_RANDOM_SEED=${seed} ARARAT_RANDOM_COUNT=1`);
  const server = await createServer(staging ? { mode: "staging-probe" } : {
    mode: checkpoint ? "checkpoint-test" : "http-test", server: { port: Number(process.env.ARARAT_SYNC_HTTP_PORT) },
  });
  try {
    await server.listen();
    const checkAck = test.endsWith("::periodic_replica_ack_advances_collection");
    const result = spawn("cargo", [
      "test", "--locked", "--release", "--manifest-path", "../core/Cargo.toml",
      "-p", ...(cycle ? ["ararat-ffi", "--lib"] : ["ararat-core", ...(test.startsWith("sync::") ? ["--lib"] : ["--test", "sync_http"])]),
      test, "--", "--ignored", "--nocapture", "--exact",
    ], {
      stdio: seed || checkAck ? ["inherit", "inherit", "pipe"] : "inherit",
      env: { ...process.env, ARARAT_SYNC_SCENARIO: scenario, ARARAT_RANDOM_SEED: seed },
    });
    let diagnostics = "";
    result.stderr?.setEncoding("utf8").on("data", chunk => {
      diagnostics += chunk;
      process.stderr.write(chunk);
    });
    const [code] = await once(result, "close");
    if (code !== 0 || diagnostics.includes("Sync validation failed:")) process.exitCode = 1;
    if (checkAck && diagnostics.match(/^Sync ACK failed: wait$/gm)?.length !== 1) {
      throw new Error("Expected one ACK wait log for 507");
    }
  } finally {
    await server.close();
  }
}
process.exit();
