---
id: TASK-306
title: 復旧の承認待ちの間にグループが退役すると，続けも取り消しもできない
status: Done
assignee: []
created_date: '2026-12-28T15:11:25Z'
updated_date: '2026-12-28T21:25:21Z'
labels: []
dependencies:
  - TASK-301
priority: medium
ordinal: 312000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-301 の確認（reports/recovery-exit-check-final.txt）から．前からある．(1) 資格情報を保存した後，マージの再承認待ち（NeedsApproval）の間に退役すると，Resume も Cancel もできない．(2) 計画の保存と記録の保存の間で落ちて，その後に退役すると，別の鍵の記録は Unreadable sync record，古い計画の記録は Review のままになる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 (1) の時に，この Mac の編集を残したまま抜けられる
- [x] #2 (2) の時に，抜けられるか，次にする事が画面で分かる
- [x] #3 確定した復旧の鍵を失わない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29 保留: TASK-301 の仕上げ（recovery-exit-finish）と同じ recovery_commit.rs と SyncDeviceReview.swift を触る．301 が束に入ったら出す

2026-12-29: 301 が束に入ったので，Codex（recovery-approval-retired，medium）に出した．統合の前にレビューを付ける

2026-12-29: 直しが届いた（recovery-approval-retired，a5c680f91．Rust 1,625 件合格）．退役を確かめ，資格情報が候補と一致した時だけ，記録 → 資格情報 → 計画と鍵の順に片付ける．一致しない記録は残して案内する．レビュー中（recovery-approval-review，Claude medium）

2026-12-29: レビューは統合してよい（中継の 9 件合格．止める指摘なし）．0.0.16 の束に入れた．残り: 束の全試験と全検査

2026-12-29: 0.0.16 で公開（Stable，fc15b1366，build 202612282112，全検査 gate066 合格）
<!-- SECTION:NOTES:END -->
