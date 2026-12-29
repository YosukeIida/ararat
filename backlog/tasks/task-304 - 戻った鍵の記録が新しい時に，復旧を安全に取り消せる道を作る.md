---
id: TASK-304
title: 戻った鍵の記録が新しい時に，復旧を安全に取り消せる道を作る
status: Done
assignee: []
created_date: '2026-12-28T11:52:19Z'
updated_date: '2026-12-29T02:44:03Z'
labels: []
dependencies: []
priority: low
ordinal: 310000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-301 のレビュー（reports/recovery-newer-pin-review-final.txt）から．今は，続けも取り消しもできず，GitHub の issue を案内するだけ．作れる見込みの条件: pin の端末が保存済みの端末と同じで，候補が未参加だと署名済みの名簿で示せる時，pin を書き換えずに復旧だけを消し，既存の Review Replacement に渡す．候補が参加済みの時に続ける道は別に設計する
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 条件を満たす時，画面から復旧を取り消して，次の手順に進める
- [x] #2 条件を示せない時は，今と同じく取り消さず，鍵とデータを失わない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（recovery-last-exits，medium）に出した．0.0.16 には入れない

2026-12-29: 直しが届いた（recovery-last-exits，d19103a25．Rust 1,633 件合格．311 は試験で再現した）．レビュー中（recovery-last-review，Claude medium）

2026-12-29: レビュー: 鍵とデータを失う道と，ほかの Mac を巻き戻す道は無し．抜けられない道が 1 つずつ残る（前からある）→ recovery-last-exits-2（Codex medium）．さらにまれな組み合わせは表に書いて区切る

2026-12-29: レビューの 2 件の直しが届いた（recovery-last-exits-2，d51321c53．Rust 1,636 件合格）．直した差分の再レビュー中（recovery-last-review-2，Claude medium）

2026-12-29: 再レビューは統合してよい（中継の 9 件と，core・ffi の復旧の試験が合格）．0.0.17 の束に入れた．さらにまれな 1 件は TASK-313．残り: Swift の SyncStatusTests と，束の全試験・全検査

2026-12-29: ��中継の moved_newer_pin_phrase，moved_newer_pin_interrupted_cancel と，SyncStatusTests の cancelledRecoveryWithNewerPinOffersReplacement で確認
<!-- SECTION:NOTES:END -->
