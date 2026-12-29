---
id: TASK-309
title: 大きすぎる分割の一覧に，中のタブの活動時刻が「Workspace change」として余分に並ぶ
status: Done
assignee: []
created_date: '2026-12-28T15:41:15Z'
updated_date: '2026-12-29T02:44:03Z'
labels: []
dependencies: []
priority: low
ordinal: 315000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 のレビュー（reports/old-log-final-review-final.txt）から．前からある．大きすぎる Split を確認の画面で外す時，3 件のほかに活動時刻の 2 件が Workspace change と出て，利用者には意味が分からない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 大きすぎる分割の一覧に，利用者が知っている物の名前だけが出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（oversized-names，medium）に出した．0.0.16 には入れない

2026-12-29: 直しが届いた（2a2be748b）．大きすぎる分割は，分割とペインの 3 行だけを見せ，外す記録（5 件）は変えない．活動時刻だけが大きすぎる時は，属するタブの名前で出す．親が差分を読み，core 1,415 件が合格．0.0.17 の束（pstack/batch-017/work）に入れた．残り: Swift の画面の試験と全検査

2026-12-29: 0.0.17 で公開（Stable，17a2ac507，build 202612290232，全検査 gate067 合格）
<!-- SECTION:NOTES:END -->
