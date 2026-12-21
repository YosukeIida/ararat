---
id: TASK-093
title: Clear Archive の確認の一覧に，Tab で入ったときの焦点の枠を出す
status: Done
assignee: []
created_date: '2026-12-18T05:08:20Z'
updated_date: '2026-12-18T09:14:20Z'
labels: []
dependencies: []
ordinal: 99000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Clear Archive の確認で Tab を押すと，Cancel の青い枠が消え，一覧の周りにも枠が出ない．どこに焦点があるか見えない（design の前面の VM，bc1b8dea，data/update1-vm/bc1b/r2-z.png）．develop の版でも同じで，最初の更新での悪化ではない．TASK-088 の直しで焦点の矩形は表示域に収めたが，枠は描かれていない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 前面の窓で Tab で一覧に入ると，一覧の周りに焦点の枠が見える
- [x] #2 Tab で出ると枠が消え，次の焦点に枠が移る
- [x] #3 一覧の位置は Tab で動かない（TASK-088 の動きを保つ）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t4 が着手（focusring-implementation-2-1.md，worktree focusring，develop 4b0e95cd の上）．

直しを origin/fix/clear-focus-ring（fcfa5750，develop 4b0e95cd の上の 2 commit）に push した．審査は focusring-review-1.md（必須 1 を直した），focusring-review-2.md（受け入れ可）．orchestrator の Swift 415 件と 953 件，XCTest 8 件が成功．design の前面の VM を待つ（orch-to-design-focusring-48.md）．

design の前面の VM（fcfa5750）で不合格: 枠は出て位置も動かないが，一覧から Cancel に戻った後は Tab でも Shift-Tab でも一覧に入れない（bc1b8dea では入れた，退行）．t1t4 が Cancel→一覧→Cancel の輪の試験から直す（focusring-implementation-2-3.md）．

輪の直しを足した（068c1288）．審査 focusring-review-3.md は受け入れ可．orchestrator の Swift 415 件と 953 件，XCTest 8 件が成功．design の前面の VM を待つ（オンでの 1 往復を含む）．

design の前面の VM（068c1288）で合格: 切で Tab 6 回 3 周，Shift-Tab 4 回 2 周．途中で出入りしても位置を保つ．Dark と Light の切り替え，緑のアクセントカラー，コントラストを上げる設定で枠が合う．入のとき Tab の順は直す前と同じ（Cancel → Clear Archive → 一覧）．入のときに一覧から Tab で出ない件と Shift-Tab の輪は前からある動きで，別 task．

develop に入った（origin/develop 3ace04d3，design の merge）．
<!-- SECTION:NOTES:END -->
