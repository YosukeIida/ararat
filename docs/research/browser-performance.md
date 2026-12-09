# Browser performance baseline

The earlier Phase 5 run used Ararat `435ad4bd` in arm64 Release, the C1 engine configuration, and Chromium 157.0.8103.39. The host was a Mac Studio with 28 logical CPUs and 96 GiB of RAM. The `ararat-test` guest had four vCPUs and 6 GiB of RAM. The raw run logs and original harness were lost. The tables preserve the retained summaries.

## Re-run the browser measurements

Build an instrumented Release app from this checkout using the devshell and the existing read-only Chromium build.

```sh
macos/scripts/build-core.sh
(cd macos && env -u SDKROOT DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer swift build -c release)
env -u SDKROOT DEVELOPER_DIR=/Applications/Xcode.app/Contents/Developer macos/scripts/bundle-app.sh "$HOME/chromium-build/src/out/Ararat/Chromium.app" "$PWD/macos/.build/browser-perf"
```

Use the following command both on the host and in the guest's logged-in Aqua session. On the guest, stage the app and script on local disk. Run the host and guest sequentially.

```sh
macos/scripts/browser-performance.rb /path/to/Ararat.app /path/to/new-results-directory
```

The command generates nine spaces with 448 tabs, including 320 Today rows in the first space, and 20,000 loopback history URLs. It seeds the fixture once, then launches three fresh browser processes with independent copies of the workspace and profile and a mock Keychain. Each run leaves raw JSON and stderr in the output directory. `summary.md` shows the median and range of per-run endpoint medians or per-run maximum queue delays and busy intervals. The browser's OS file cache stays as-is.

The page endpoint requires a selected and attached native page with a synthetic title set after two animation frames. Restored-page readback also checks the copied surface color. A main run-loop observer in common modes records busy intervals of at least 8 ms, from wake to the next wait. Scroll timings include the event intervals, and drag release includes settling. Memory is for the browser PID.
The check waits for the selection reply before the next space switch, records `sync_tabs_calls` and `visibility_transitions` on keyboard switches (requiring at least one call and two transitions on each revisit), and verifies that resetting an already empty split frame adds no `syncTabs` call.

The sidebar acceptance constraints are at most 100 ms of main-queue delay on the 320-row return and on drag release, and page usability within 500 ms on the host's 320-row return. A background probe enqueues one block at a time and waits for it to run before posting the next, with a 2 ms pause after receipt. `queue_delay_ms` is the largest enqueue-to-execution delay of a probe that overlaps the action. `hitch_ms` reports the largest overlapping run-loop busy interval for diagnosis. Ararat's design sets these constraints because Arc timings for these actions are unavailable.

## Sidebar acceptance measurements

Ararat `ba24118f` ran three times per environment in arm64 Release with Chromium 157.0.8103.39 C1. The table shows the worst observed main-queue delay.

| Action | Host | ararat-test |
|---|---:|---:|
| Return to a 320-row space | 45.5 ms | 106.5 ms |
| Drag release | 104.6 ms | 108.3 ms |

The 100 ms criterion was exceeded in one guest return, one host drag release, and two guest drag releases. All other runs met it. The host's slowest 320-row return reached a usable page in 109.3 ms, within the 500 ms criterion.

### Sidebar icon redraw

Ararat `a3411b00` reuses sidebar icon backing contents when a row moves with the same image and tint. In `ararat-test`, baseline `0a50a5be` and row-only `a3411b00` each ran in five fresh browser processes with the same Chromium framework. Each cell shows the maximum main-queue delay and, alongside it for diagnosis, the maximum run-loop busy interval for that action. The two maxima can occur at different times.

| Run | Baseline 320-row return (ms) | Baseline drag release (ms) | Row-only 320-row return (ms) | Row-only drag release (ms) |
|---:|---:|---:|---:|---:|
| 1 | 70.81 / 74.90 | 82.71 / 84.43 | 65.80 / 69.35 | 80.78 / 81.84 |
| 2 | 66.77 / 70.04 | 79.13 / 60.13 | 68.91 / 71.86 | 76.67 / 81.72 |
| 3 | 68.31 / 72.92 | 73.85 / 123.47 | 66.34 / 69.52 | 82.79 / 84.24 |
| 4 | 67.07 / 72.03 | 77.55 / 80.51 | 65.92 / 70.46 | 79.41 / 121.14 |
| 5 | 72.30 / 74.88 | 111.44 / 111.80 | 66.96 / 70.75 | 85.36 / 86.04 |
| Maximum | 72.30 / 74.90 | 111.44 / 123.47 | 68.91 / 71.86 | 85.36 / 121.14 |

The host ran the row-only build from `4b86fade` in arm64 Release with `engine-importvisit`. The cells use the same queue-delay and busy-interval format as the guest table.

| Run | Host 320-row return (ms) | Host drag release (ms) |
|---:|---:|---:|
| 1 | 70.00 / 119.47 | 87.28 / 247.42 |
| 2 | 32.84 / 83.28 | 76.81 / 128.90 |
| 3 | 65.61 / 108.75 | 79.84 / 239.45 |
| 4 | 66.25 / 153.96 | 80.65 / 243.15 |
| 5 | 34.39 / 147.71 | 81.69 / 246.00 |
| Maximum | 70.00 / 153.96 | 87.28 / 247.42 |

Both actions met the 100 ms main-queue delay limit in all five host runs and all five guest runs. The run-loop busy intervals are diagnostic. On the host they exceeded 100 ms in all five drag releases (maximum 247.42 ms, with a guest maximum of 121.14 ms) and four of five 320-row returns (maximum 153.96 ms, with a guest maximum of 71.86 ms). Open a follow-up work unit only if drag-release jank becomes perceptible.

During separate guest profiling at `0a50a5be`, drag-release stacks captured the main thread waiting in `EngineAdapter.deliverIfCurrent` while the workspace queue built a `WorkspaceStore.snapshot`. The maximum queue delays across the three corresponding drag-release actions were 96.45, 99.07, and 102.30 ms. The synchronous `queue.sync` wait on the workspace queue remains a known path. Asynchronous delivery is on hold because it would affect 18 call sites with ordering dependencies involving selection, close successors, and splits. If host queue delay exceeds 100 ms, first reduce the cost of building the snapshot by optimizing outline construction and sorting in Rust. Consider asynchronous delivery after that work, with explicit ordering invariants and tests for dropped, deferred, and stale delivery.

## Bounded history search after re-import

Ararat `e4ae7892` used the arm64 Release bundle with Chromium 157.0.8103.39 C1 from `engine-perfhistory3`. The `ararat-test` guest ran macOS 26.4 (25E246) with four vCPUs and 6 GiB of RAM.

The harness measured from inserting `history` in the command bar to observing the first matching result. Each fixture ran in three fresh processes with independent profile copies. Both fixtures contained 20,000 matching URLs. The re-import fixture added 20,000 unrelated URLs with newer Safari-source visits and older stored last-visit timestamps. The newer visits were all above the cutoff. Chromium recorded the bounded-query fallback decision in each run.

| Fixture | First result by run (ms) | Median (ms) | Full-sort fallbacks |
|---|---:|---:|---:|
| Ordinary history | 121.976, 112.886, 105.490 | 112.886 | 0/3 |
| Re-import of unrelated URLs | 191.852, 182.168, 180.477 | 182.168 | 0/3 |

The `importvisit` run used the same Swift executable code with `engine-importvisit` (`ce866391`). A Chromium test called `AddPagesWithDetails` twice on 20,000 unrelated URLs. Every URL's stored timestamp matched its newer Safari-source visit, and the cutoff check found zero stale URLs. Previously imported rows keep their stored timestamps without a one-time repair, and the cutoff guard preserves correct results by falling back to a full sort when stale timestamps could affect them. The test's mock clock dated the re-import fixture to January 1970. The command-bar query uses all history, and the fixture kept the same timestamp spacing relative to the cutoff. SQL supplied the original 20,000 matching URLs for each condition.

| Fixture | First result by run (ms) | Median (ms) | Full-sort fallbacks |
|---|---:|---:|---:|
| Ordinary history, 20,000 URLs | 145.431, 113.001, 102.385 | 113.001 | 0/3 |
| After re-import, 40,000 URLs | 176.638, 168.895, 166.495 | 168.895 | 0/3 |

Both fixtures contained 20,000 URLs matching the search text. Text matching checks the URL and title of every visible URL row, so it has twice as many rows to examine in the 40,000-URL fixture. Treat the 169 ms and 113 ms medians as guest reference values for the two history sizes. Timing starts after import and includes the cutoff check for stale URL timestamps.

The host runs used Ararat `4b86fade` in arm64 Release with `engine-importvisit` on a Mac15,14 with 28 logical CPUs, 96 GiB of RAM, and macOS 27.2.1 (26B131).

| Fixture | Host first result median (range), ms | 100 ms limit | Full-sort fallbacks |
|---|---:|---|---:|
| Ordinary history, 20,000 URLs | 78.252 (76.935–78.831) | 3/3 within limit | 0/3 |
| After re-import, 40,000 URLs | 129.927 (128.691–141.283) | 3/3 over limit | 0/3 |

The 40,000-URL fixture exceeded 100 ms on the host. The `historyscale` follow-up addressed the query work that scales with the number of rows examined.

## Ordered history search

The arm64 Release bundle with `engine-historyscale` scanned URLs by last-visit time, stopped once unexamined rows could no longer change the result, and skipped word extraction for proven ASCII misses. On `ararat-test` (macOS 26.4, four vCPUs, 6 GiB RAM), each condition ran three times in fresh processes with independent copies of the synthetic profiles. The 20,000-URL fixture had 20,000 matching synthetic visits. The 40,000-URL fixture added 20,000 unrelated URLs with 40,000 visits. The one-match condition added a unique word to one title in the 40,000-URL fixture.

| Engine | Condition | Times by run (ms) | Median (ms) |
|---|---|---:|---:|
| Ordered | 20,000 URLs, first result | 39.071, 15.397, 17.934 | 17.934 |
| Ordered | 40,000 URLs, first result | 68.034, 66.409, 62.408 | 66.409 |
| Develop (`engine-importvisit`) | 40,000 URLs, no match | 139.160, 131.715, 132.265 | 132.265 |
| Ordered | 40,000 URLs, no match | 77.997, 79.866, 81.136 | 79.866 |
| Develop (`engine-importvisit`) | 40,000 URLs, one match | 135.466, 138.573, 140.738 | 138.573 |
| Ordered | 40,000 URLs, one match | 80.808, 82.408, 78.573 | 80.808 |

The no-match and one-match timings end when the command bar applies the history response. Both engines used identical Swift executable code. The ordered engine recorded zero full-sort fallbacks across its 12 runs. The first-result medians were both within 100 ms, and both comparison queries were faster than on develop. The Preview history criterion passed under the VM judging rule.

## Median and range

The earlier 320-row return took 3.53 s (2.48–3.70) on the host and 4.30 s (2.96–4.38) in the guest. The largest hitch on these returns was 2.36 s on the host and 2.82 s in the guest. The remaining tables preserve historical measurements.

Each cell shows runs / observations / median (min–max). For space switches, the median and range are over the per-run medians. Individual switch ranges and hitch data follow.

| Metric | Unit | Host | ararat-test | Engine |
|---|---|---:|---:|---|
| First usable key window | s | 3 / 3 / 2.28 (2.08–2.31) | 3 / 3 / 6.57 (3.79–9.33) | 157.0.8103.39 C1 |
| Restored page attached and rAF-marked | s | 3 / 3 / 6.11 (5.66–6.19) | 3 / 3 / 9.23 (6.19–11.70) | 157.0.8103.39 C1 |
| Restored page compositor readback | s | 3 / 3 / 6.26 (5.79–6.30) | 3 / 3 / 9.31 (6.27–12.36) | 157.0.8103.39 C1 |
| Space dock click, first pass | ms | 3 / 14 / 270 (211–297) | 3 / 14 / 327 (276–349) | 157.0.8103.39 C1 |
| Space ⌃1–⌃9, first pass | ms | 3 / 13 / 236 (205–261) | 3 / 13 / 286 (273–318) | 157.0.8103.39 C1 |
| Space dock click, revisit | ms | 3 / 13 / 182 (181–202) | 3 / 13 / 197 (193–225) | 157.0.8103.39 C1 |
| Space ⌃1–⌃9, revisit | ms | 3 / 14 / 254 (183–256) | 3 / 14 / 253 (240–266) | 157.0.8103.39 C1 |
| Select unloaded tab | ms | 3 / 3 / 125 (124–143) | 3 / 3 / 233 (231–233) | 157.0.8103.39 C1 |
| Select live tab | ms | 3 / 3 / 100 (95–104) | 3 / 3 / 91 (87–91) | 157.0.8103.39 C1 |
| ⌘T to focused editor | ms | 3 / 3 / 89 (86–95) | 3 / 3 / 45 (37–75) | 157.0.8103.39 C1 |
| ⌘T to first recent tab results | ms | 3 / 3 / 158 (152–161) | 3 / 3 / 113 (80–231) | 157.0.8103.39 C1 |
| Typed text to first history result | ms | 2 / 2 / 576 (575–577) | 3 / 3 / 695 (669–695) | 157.0.8103.39 C1 |
| 30 sidebar scroll wheel events on 320 rows | ms | 3 / 3 / 981 (970–1098) | 3 / 3 / 1022 (1017–1110) | 157.0.8103.39 C1 |
| Sidebar drag begin on 320 rows | ms | 3 / 3 / 42 (40–46) | 3 / 3 / 47 (45–48) | 157.0.8103.39 C1 |
| Sidebar drag release to idle on 320 rows | ms | 3 / 3 / 659 (651–660) | 3 / 3 / 778 (769–811) | 157.0.8103.39 C1 |
| App process RSS with 50 live tabs | MiB | 3 / 3 / 572.9 (570.3–575.8) | 3 / 3 / 517.8 (467.2–554.6) | 157.0.8103.39 C1 |
| App process physical footprint, 50 live tabs | MiB | 3 / 3 / 315.2 (313.5–315.5) | 3 / 3 / 298.3 (296.8–299.7) | 157.0.8103.39 C1 |
| Core save, 448 tabs | ms | 3 / 3 / 1.82 (1.57–1.84) | 3 / 3 / 2.12 (1.75–2.22) | Rust only |
| Core load, 448 tabs | ms | 3 / 3 / 0.91 (0.89–1.07) | 3 / 3 / 0.95 (0.90–1.07) | Rust only |
| Core store size after close, 448 tabs | KiB | 3 / 3 / 420 (416–428) | 3 / 3 / 416 (416–428) | Rust only |
| Core durable bulk save, 10,000 tabs | ms | 3 / 3 / 67.4 (66.4–67.8) | 3 / 3 / 79.7 (70.2–83.6) | Rust only |
| Core load, 10,000 tabs | ms | 3 / 3 / 11.00 (10.46–11.18) | 3 / 3 / 13.79 (13.46–14.08) | Rust only |
| Core store size after close, 10,000 tabs | MiB | 3 / 3 / 8.49 (8.48–8.52) | 3 / 3 / 8.50 (8.50–8.55) | Rust only |
| Core WAL before close, 10,000 tabs | MiB | 3 / 3 / 8.56 (8.55–8.59) | 3 / 3 / 8.57 (8.56–8.61) | Rust only |

## Main-queue hitch samples

Each cell shows runs / observations / median (min–max). Each action's maximum sampled delay is computed first, then summarized like the action timings. Zero means a delay over 8 ms was undetected.

| Action | Host max sample, ms | ararat-test max sample, ms |
|---|---:|---:|
| Space dock click, first pass | 3 / 14 / 94 (91–109) | 3 / 14 / 110 (109–111) |
| Space ⌃1–⌃9, first pass | 3 / 13 / 99 (84–107) | 3 / 13 / 123 (103–124) |
| Space dock click, revisit | 3 / 13 / 98 (94–116) | 3 / 13 / 107 (92–117) |
| Space ⌃1–⌃9, revisit | 3 / 14 / 84 (82–92) | 3 / 14 / 97 (93–138) |
| Select unloaded tab | 3 / 3 / 75 (72–93) | 3 / 3 / 107 (99–111) |
| Select live tab | 3 / 3 / 0 (0–0) | 3 / 3 / 14 (0–15) |
| 30 sidebar scroll wheel events on 320 rows | 3 / 3 / 22 (21–35) | 3 / 3 / 28 (18–29) |
| Sidebar drag begin on 320 rows | 3 / 3 / 591 (27–699) | 3 / 3 / 187 (80–805) |
| Sidebar drag release to idle on 320 rows | 3 / 3 / 484 (479–553) | 3 / 3 / 645 (637–676) |
