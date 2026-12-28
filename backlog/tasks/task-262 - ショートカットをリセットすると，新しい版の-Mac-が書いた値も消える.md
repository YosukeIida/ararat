---
id: TASK-262
title: ショートカットをリセットすると，新しい版の Mac が書いた値も消える
status: Done
assignee: []
created_date: '2026-12-26T14:29:59Z'
updated_date: '2026-12-28T00:34:13Z'
labels: []
dependencies: []
priority: low
ordinal: 268000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 の 4-7 の監査（reports/old-log-4-7-audit-final.txt）で見つかった．schema 2 の行がある時，ショートカットのリセットで同じ行の schema 2 の値も消える（replica/send.rs:602 付近．実測）．docs/sync-protocol.md:211 の「受け取ったまま残す」と食い違う．今の版は schema 2 を書かないので，今の利用者には起きない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 仕様書と実装が合う
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 直し（data/task262-reset.patch）は外した．混ざった版の行に削除の記録が残り，鍵の交代が Rotation deletion mismatch で必ず失敗する（再現は data/task262-rotation-test.patch．reports/stale-edits-review-final.txt の指摘 2）．rotation.rs と base.rs の判定も一緒に揃える必要がある．schema 2 を書く版を出す前に，全部の Mac がその直しを持つこと．今の利用者には起きない

2026-12-27: Codex（sync-rules-small）に出した．0.0.13 向け

2026-12-27: リセットで，知らない版の値を残すように直した（5aec8126）．Rust 1,322 件合格．親が差分を読んだ．残り: sync-setup-fix と合わせたレビュー，中継，Swift，VM．0.0.13 向け

2026-12-27: レビュー合格（reports/sync-013-review-final.txt）．0.0.13 の束（pstack/no-download-pings/work）に入れた．残り: 束の全試験，VM

2026-12-28: 0.0.13 を Stable に公開した（c685e9506）．Rust 1,581，Swift 1,664，中継 1,178，全 VM（27 と 26.4 が各 194）に合格
<!-- SECTION:NOTES:END -->
