---
id: TASK-311
title: 復旧の途中で DB だけを古いバックアップに戻すと，グループが生きているのに「確かめられない」と出続ける
status: In Progress
assignee: []
created_date: '2026-12-28T16:01:32Z'
updated_date: '2026-12-28T17:25:33Z'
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
- [ ] #1 この状態で，続けるか取り消すかができる，または次にする事が画面で分かる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（recovery-last-exits，medium）に出した．0.0.16 には入れない

2026-12-29: 直しが届いた（recovery-last-exits，d19103a25．Rust 1,633 件合格．311 は試験で再現した）．レビュー中（recovery-last-review，Claude medium）

2026-12-29: レビュー: 鍵とデータを失う道と，ほかの Mac を巻き戻す道は無し．抜けられない道が 1 つずつ残る（前からある）→ recovery-last-exits-2（Codex medium）．さらにまれな組み合わせは表に書いて区切る

2026-12-29: レビューの 2 件の直しが届いた（recovery-last-exits-2，d51321c53．Rust 1,636 件合格）．直した差分の再レビュー中（recovery-last-review-2，Claude medium）
<!-- SECTION:NOTES:END -->
