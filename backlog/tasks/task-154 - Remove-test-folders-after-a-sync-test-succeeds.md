---
id: TASK-154
title: Remove test folders after a sync test succeeds
status: Done
assignee: []
created_date: '2026-12-23T14:48:23Z'
updated_date: '2026-12-23T16:41:43Z'
labels: []
dependencies: []
priority: high
ordinal: 160000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
The sync tests in cycle_test.rs create .scratch/review-<pid>-<random> for every run and never delete it. Thousands of folders filled the disk on 2026-12-23.
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A successful test removes the folder it created
- [x] #2 A failed test keeps its folder and prints the path
- [x] #3 Tests that restart in another process still find their data
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: develop に統合（7a21d7e5）．Rust 1445，npm 6+169+424，失敗 0．審査 71 で，失敗した試験のフォルダが残り場所が出ることを確認．残り: Swift の ProfileCheckSeedTests の 2 本が一時フォルダに SQLite を残す．
<!-- SECTION:NOTES:END -->
