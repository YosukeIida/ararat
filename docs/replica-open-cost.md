# Opening a replica with a large Archive

TASK-192 measures the wait to queue one deletion in a synced workspace.
The 300 ms target applies to the entire call to `WorkspaceStore::delete_archive_row`.
It includes the snapshot returned to the caller and excludes delivery to the relay.

## Result

With 10,000 tabs, deletion took 380 ms with a warm tree, 80 ms over budget.
The first open still constructs the tree. Timings below use release binaries
without profiling counters. The First open, Later opens and Delete one rows
alternated between 14435586 and e3692d56 five times, with five alternating
pairs of sizes per run. The rows after a map change compare a23e2b1f and
e9e60c29 in one alternating pair with five samples per size; later pairs ran
under heavy load from other work. Each cell gives the median and range in
milliseconds. Other work continued on the Mac.

| Tabs | Operation | Samples per build | Before | After |
| ---: | --- | ---: | ---: | ---: |
| 2,000 | First open | 5 | 291.7 (290.1 to 298.2) | 293.1 (290.8 to 296.6) |
| 2,000 | Later opens | 20 | 292.4 (289.8 to 413.7) | 63.0 (62.1 to 68.2) |
| 2,000 | Delete one | 25 | 305.8 (299.5 to 365.9) | 76.6 (74.1 to 93.2) |
| 2,000 | Delete one after map change | 5 | 300.9 (298.3 to 342.8) | 74.3 (73.6 to 75.6) |
| 10,000 | First open | 5 | 1455.6 (1437.1 to 1471.0) | 1461.2 (1448.8 to 1503.1) |
| 10,000 | Later opens | 20 | 1459.2 (1441.1 to 2194.0) | 316.3 (312.2 to 343.2) |
| 10,000 | Delete one | 25 | 1529.8 (1507.6 to 2617.4) | 379.7 (371.6 to 407.1) |
| 10,000 | Delete one after map change | 5 | 1488.4 (1477.7 to 1495.3) | 369.0 (364.0 to 370.0) |

The 25 Delete one values are each after the open immediately preceding that
sample, so the tree was warm. The Delete one after map change rows do not
open first: each sample follows a saved receive that changed the map. A
temporary extension of the reproduction fixture changed one map descriptor
through that saved `Change::Receive`.

Even the fastest later open exceeded 300 ms at 10,000 tabs. The original row
load and anchor check alone took 314 ms. Further work would need to save
at least 80 ms at the median. One candidate for a separate experiment is
to reuse decoded frontier entries only after comparing their complete key
and value bytes, while still checking the journal root on every load.
The memory cost and time saved remain unmeasured.

## Why opening the journal takes time

On December 25, 2026, a release build of 8e872fb8 with the local fixture and temporary
counters produced the following times in milliseconds. Each cell gives the median
and range of five runs, alternating between Archive sizes on a busy Mac.

| Stage | 2,000 tabs | 10,000 tabs |
| --- | ---: | ---: |
| Replica::open | 292.0 (287.6 to 292.5) | 1453.1 (1448.1 to 1461.8) |
| Rows::load and anchor check | 63.0 (60.6 to 64.1) | 313.6 (310.7 to 315.2) |
| Image::cache | 228.3 (226.7 to 229.2) | 1140.3 (1135.9 to 1146.6) |
| Tree construction within Image::cache | 227.9 (226.3 to 228.8) | 1139.6 (1135.1 to 1145.9) |
| Rest of open | 0.3 (0.3 to 0.4) | 0.3 (0.2 to 0.3) |

The loop over map items in `verify_epoch_with_pin` took 78% of the larger open.
Each insertion hashes the path through a 256-bit sparse Merkle tree.
The counters below cover one open. Bytes count the blobs returned by SQLite,
excluding page overhead. Local rows contain serialized state, so this path never
calls `ItemKeys::open`.

| Work | 2,000 tabs | 10,000 tabs |
| --- | ---: | ---: |
| sync_rows entries and row hashes | 12,012 | 60,012 |
| Key and value bytes | 5,903,046 | 29,502,781 |
| Frontier rows | 10,007 | 50,007 |
| Tree insertions | 2,002 | 10,002 |
| Calls to pair | 753,760 | 3,758,741 |
| Signature checks | 3 | 3 |
| Item decryptions | 0 | 0 |

## What the store can reuse

Each store retains one verified map and its tree. Each open and each deletion
reads the journal in its transaction, decodes every row, checks duplicate keys,
recomputes the journal root and checks the anchor. Only an exact match of all
item IDs, descriptors and bitmap bytes allows `Source::Cached`. A match avoids
the tree insertions. Verification still checks the current signed manifest,
directory, deletion evidence, unmasked base entries and state root.

After a receive or own commit saves and activates a changed map, the replica
shares its verified map and tree with the store, so the next open reuses the
new tree. A failed save or a cache that does not match the saved map leaves
the stored cache unchanged. A map changed by another connection or a write
on another connection forces full construction on the next load. If only
other fields changed, the caller uses those fields from the current transaction.
The cache contains no queue, frontier, credentials or independent pin. A concurrent
replacement of the cache can cost a miss, but cannot change the inputs that
matched. Activation of an interrupted write, independent pin checks and pending
imports keep their original order. Closing the store drops its cache.
Standalone calls to `Replica::open` without a store still rebuild the tree.

## Reproduction

Run from the repository root with Rust 1.95.0.

```sh
CARGO_TARGET_DIR="$PWD/.scratch/target" cargo test --manifest-path core/Cargo.toml \
  -j 3 --release -p ararat-ffi --lib archive_open_cost -- --ignored --nocapture
```

The fixture archives all tabs in a local workspace and installs a synthetic
signed map with one writer and no relay. Each sample prints the Archive size,
the time to open and drop the writer via `Store::with_replica`, and the deletion
time in microseconds. It checks that the requested ID entered the queue.
The open immediately before each deletion warms the cache. Each subsequent
sample deletes a different tab, leaving earlier deletions queued.

## Peak memory when a Mac joins

Measured on 2026-12-30 (release build, one process per run, three runs each, local base, no network). The time covers decoding, decryption and verification.

| Base | Encoded size | Peak resident memory | Time |
| --- | --- | --- | --- |
| 15,000 tabs | — | 182 MB | 0.51–0.54 s |
| 100,000 items (the limit) | 257 MB | 1,173–1,176 MB | 2.24–2.25 s |

`Download::open` in `core/ararat-core/src/sync/replica/base.rs` needs three things at once: the received ciphertext, the decoded rows and the state built from them. The ciphertext stays so an interrupted or repeated review need not download it again. Decoded rows are released one by one, but the whole body is decoded first because that step also checks the encoding. Decoding row by row should save up to about one copy of the body, but it would rewrite a check that rejects malformed data from the relay. Real groups are far below the limit, so the code stays as it is.
