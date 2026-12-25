---
id: TASK-214
title: '同期: 古い方式が有効な時だけ動く処理が，今のアプリから届くかを確かめ，届かない物を消す'
status: In Progress
assignee: []
created_date: '2026-12-25T01:13:14Z'
updated_date: '2026-12-25T01:41:34Z'
labels:
  - unit:old-sync-reach
dependencies:
  - TASK-172
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/old-sync-reach.md
priority: low
ordinal: 220000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-172 で古い方式の経路を消した後も，Store の sync_enabled が真の時だけ動く処理が残っている（core/ararat-core/src/sync/archive.rs:47 の snapshot_archive_view，sync/store.rs:1145，sync/store/initial_publish.rs，ararat-ffi/src/lib.rs の 367，516，1226 行の付近）．TASK-206 のレビュー（reports/review-206.txt）で，期限だけで Archive に表示する処理は新しい同期では動かないと分かった．古い版の DB を持つ Mac が更新した時の扱い（移行，停止の判定）に使う物は残す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 sync_enabled が真になる道を全部挙げ，利用者の Mac で起きるかを file:line で示している
- [ ] #2 届かない処理と，それだけを守る試験を消し，消した理由を commit log に書いている
- [ ] #3 古い版の DB から更新した Mac の動作が変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 届くかの調査を子（DeepSeek．読むだけ）に渡した
<!-- SECTION:NOTES:END -->
