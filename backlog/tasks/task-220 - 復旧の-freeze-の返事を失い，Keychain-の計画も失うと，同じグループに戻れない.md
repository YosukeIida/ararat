---
id: TASK-220
title: 復旧の freeze の返事を失い，Keychain の計画も失うと，同じグループに戻れない
status: Review
assignee: []
created_date: '2026-12-25T12:45:24Z'
updated_date: '2026-12-25T13:21:51Z'
labels:
  - unit:recovery-late-add-exits
dependencies:
  - TASK-140
priority: medium
ordinal: 226000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
前からある．TASK-140 のレビュー（reports/recovery-exits-review.txt の (b) の 1）で再現した．端末を外す復旧で freeze の返事を失い，その後に Keychain の計画も失うと，期限を過ぎても，フレーズとペアリングの両方が「Finish the pending recovery first」で止まる．freeze の段階の記録は body が 2 要素で，verify_orphan の tuple::<7> が必ず誤りになるため（rotation_journal.rs）．編集は失われない．TASK-213 と同じ所を触るので，一緒に直す
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 期限を過ぎた後，フレーズとペアリングのどちらでも同じグループに戻れる
- [ ] #2 期限の前は，今のまま待つように案内する
- [ ] #3 手元のタブと未送信の編集が残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 213 と 220 を 1 つの子（Codex，recovery-late-add-exits）に渡した

2026-12-25: 実装が完了（recovery-late-add-exits，1b670318）．子（Claude）がレビュー中，親が復旧の中継の試験を流している
<!-- SECTION:NOTES:END -->
