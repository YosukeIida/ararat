---
id: TASK-220
title: 復旧の freeze の返事を失い，Keychain の計画も失うと，同じグループに戻れない
status: Done
assignee: []
created_date: '2026-12-25T12:45:24Z'
updated_date: '2026-12-25T14:44:24Z'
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
- [x] #1 期限を過ぎた後，フレーズとペアリングのどちらでも同じグループに戻れる
- [x] #2 期限の前は，今のまま待つように案内する
- [x] #3 手元のタブと未送信の編集が残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 213 と 220 を 1 つの子（Codex，recovery-late-add-exits）に渡した

2026-12-25: 実装が完了（recovery-late-add-exits，1b670318）．子（Claude）がレビュー中，親が復旧の中継の試験を流している

2026-12-25: 中継の試験 219 件と core 238 件は合格．レビュー（reports/recovery-late-add-review.txt）で，develop からの後戻りが 2 件（別の Mac がフレーズを変えると新しいフレーズでも確定できない，送る前の参加をオフラインで取り消せない）．データを失う道と，他人の参加を取り違える道は無し．直しを子（DeepSeek，recovery-late-add-fix）に渡した．オフラインの取り消しは develop の動作に戻す（親の判断）

2026-12-25: 似た形がもう 1 つ残る（レビューの (b) の 2．コードを読んだだけ）: 再開で freeze の返事を受けた後，abort の返事と Keychain の計画を失うと，期限の後も「Finish the pending recovery first」になる．直しの後に，再現して一緒に直すかを決める

2026-12-25: 後戻り 2 件の直しが届いた（d45b0c1d，DeepSeek が 1 回で完了）．中継の試験 114 件が合格（子が流した）．判定の中心を守る試験も足した．子（Claude）が再確認中

2026-12-25: 再確認（reports/recovery-late-add-recheck.txt）で，前の 2 件は直っていて，新しいフレーズの確定の途中で中断すると画面から抜けられない場面が 1 つ見つかった．親が条件を 1 つ足し，中断の試験と，同じ先頭では置き換えない試験を足した（外すと失敗することを確認）．次に全試験を流す

��abort の段階で同じことが起きる場合は TASK-224 に分けた
<!-- SECTION:NOTES:END -->
