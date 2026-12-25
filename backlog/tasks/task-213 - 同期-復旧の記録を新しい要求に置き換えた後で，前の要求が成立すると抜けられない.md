---
id: TASK-213
title: '同期: 復旧の記録を新しい要求に置き換えた後で，前の要求が成立すると抜けられない'
status: Done
assignee: []
created_date: '2026-12-25T01:01:45Z'
updated_date: '2026-12-25T14:44:24Z'
labels:
  - unit:recovery-late-add-exits
dependencies:
  - TASK-138
priority: low
ordinal: 219000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
前からある．TASK-138 のレビュー（reports/review-138.txt の 3）で core の試験で再現した．(1) 新しい要求も参加だけの時: 再開のたびに need a new preview approval で失敗し，取り消しもできない．(2) 端末を外す要求で，freeze の前に成立した時: 中継が 403 を返し，再開も取り消しも失敗する．前の要求が後から成立できるのは，署名の時刻から 120 秒以内だけ．編集は失われない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 2 つの場合とも，画面の操作だけで同期に戻れる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 今も起きるかと直し方の調査を子（DeepSeek．読むだけ．recovery-deadends）に渡した

2026-12-25: 調査（DeepSeek，reports/recovery-deadends.txt）: 2 つとも今も起きる．直しの案: 候補が前の要求で既に名簿にいることを検出し，署名済みの名簿から復旧の結果を組み立てて，TASK-138 の再確認（NeedsApproval，not_removed）へ進める共通の処理を作る（30〜50 行の見込み）．(1) は recovery_commit.rs の confirmed の不一致，(2) は freeze の前か 403 の時に呼ぶ．取り消しだけを通す案は，余分な端末が残るので採らない．TASK-140 の後に行う
- DeepSeek の実績（14 件目，調査）: 1 回で完了

2026-12-25: 213 と 220 を 1 つの子（Codex，recovery-late-add-exits）に渡した

2026-12-25: 実装が完了（recovery-late-add-exits，1b670318）．子（Claude）がレビュー中，親が復旧の中継の試験を流している

2026-12-25: 中継の試験 219 件と core 238 件は合格．レビュー（reports/recovery-late-add-review.txt）で，develop からの後戻りが 2 件（別の Mac がフレーズを変えると新しいフレーズでも確定できない，送る前の参加をオフラインで取り消せない）．データを失う道と，他人の参加を取り違える道は無し．直しを子（DeepSeek，recovery-late-add-fix）に渡した．オフラインの取り消しは develop の動作に戻す（親の判断）

2026-12-25: 後戻り 2 件の直しが届いた（d45b0c1d，DeepSeek が 1 回で完了）．中継の試験 114 件が合格（子が流した）．判定の中心を守る試験も足した．子（Claude）が再確認中

2026-12-25: 再確認（reports/recovery-late-add-recheck.txt）で，前の 2 件は直っていて，新しいフレーズの確定の途中で中断すると画面から抜けられない場面が 1 つ見つかった．親が条件を 1 つ足し，中断の試験と，同じ先頭では置き換えない試験を足した（外すと失敗することを確認）．次に全試験を流す

��残る小さい点: 前の要求が遅れている 120 秒の間に端末を外す復旧へ替えて取り消すと，余分な端末が残ることがある（前からある．Devices から外せる）
<!-- SECTION:NOTES:END -->
