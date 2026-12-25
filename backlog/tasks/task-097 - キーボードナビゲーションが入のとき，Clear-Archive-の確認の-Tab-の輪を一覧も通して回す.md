---
id: TASK-097
title: キーボードナビゲーションが入のとき，Clear Archive の確認の Tab の輪を一覧も通して回す
status: Done
assignee: []
created_date: '2026-12-18T09:13:35Z'
updated_date: '2026-12-25T10:20:24Z'
labels:
  - unit:clear-archive-tab-loop-fix
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/clear-archive-tab-loop.md
ordinal: 103000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
design の前面の VM（focusring-design-2.md）: キーボードナビゲーションが入のとき，bc1b8dea と 068c1288 の両方で，(1) 一覧に入った後の Tab で一覧から出ない（4 回押しても一覧のまま），(2) Cancel から Shift-Tab で一覧ではなく Clear Archive に移り，Shift-Tab の輪が Clear Archive ⇄ Cancel だけになる．切のときは輪が正しく回る．第 2 の更新の後の単位．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 入のとき Tab で Cancel → Clear Archive → 一覧 → Cancel と何周でも回る
- [x] #2 入のとき Shift-Tab で逆回りに何周でも回る
- [x] #3 切のときの輪，枠，TASK-088 の位置の動きは変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
実装の子（Codex）に渡した．統合は次の Preview の後

2026-12-25: 実装が完了（08a63098）．親が差分を読み，設定が切の状態で Swift の 24 件が合格．残りは，入の状態の VM での確認

2026-12-25: VM で，設定が入の時は直っていない（一覧から出られない）．切の時と，枠とスクロールは合格．新しい子（Codex）が直している

2026-12-25: 直し直した（3f77cbc5）．AppKit のキーの順に頼らず，このシートの Tab だけを受け取って次の部品へ移す．親が差分を読み，問題なし．検証の子が Swift の試験を流している．次は VM

2026-12-25: 検証の子が Swift 41 件を流して合格（3f77cbc5）．次は VM

直しと Swift の試験は済み．engine の build の後，検証の子が VM で見直す

2026-12-25: macOS 27 の VM の再確認で全項目が合格（reports/verify-vm-after-preview-2.txt，画像は data/afterpreview2-hand）．残りは次の Preview の後の統合

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．
<!-- SECTION:NOTES:END -->
