---
id: TASK-311
title: 復旧の途中で DB だけを古いバックアップに戻すと，グループが生きているのに「確かめられない」と出続ける
status: Done
assignee: []
created_date: '2026-12-28T16:01:32Z'
updated_date: '2026-12-29T02:44:03Z'
labels: []
dependencies: []
priority: low
ordinal: 317000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-306 のレビュー（reports/recovery-approval-review-final.txt）から．前からある．資格情報の保存後に，DB の復旧の記録だけが失われた場合，Resume を繰り返しても進めない（recovery.rs:466）．code を読んだ判断で，再現はしていない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 この状態で，続けるか取り消すかができる，または次にする事が画面で分かる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（recovery-last-exits，medium）に出した．0.0.16 には入れない

2026-12-29: 直しが届いた（recovery-last-exits，d19103a25．Rust 1,633 件合格．311 は試験で再現した）．レビュー中（recovery-last-review，Claude medium）

2026-12-29: レビュー: 鍵とデータを失う道と，ほかの Mac を巻き戻す道は無し．抜けられない道が 1 つずつ残る（前からある）→ recovery-last-exits-2（Codex medium）．さらにまれな組み合わせは表に書いて区切る

2026-12-29: レビューの 2 件の直しが届いた（recovery-last-exits-2，d51321c53．Rust 1,636 件合格）．直した差分の再レビュー中（recovery-last-review-2，Claude medium）

2026-12-29: 再レビューは統合してよい（中継の 9 件と，core・ffi の復旧の試験が合格）．0.0.17 の束に入れた．さらにまれな 1 件は TASK-313．残り: Swift の SyncStatusTests と，束の全試験・全検査

2026-12-29: ��中継の restored_approval_on_previous_member ほかで確認．退役が重なる場合は TASK-313
<!-- SECTION:NOTES:END -->
