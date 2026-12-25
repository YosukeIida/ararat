---
id: TASK-209
title: 'Little Window: Space の名前が長いと，Open in のボタンの文字が消える'
status: Done
assignee: []
created_date: '2026-12-25T00:05:07Z'
updated_date: '2026-12-25T20:31:36Z'
labels:
  - unit:little-window-domain
dependencies: []
priority: low
ordinal: 215000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Open in のボタンが消えて矢印だけになり，どこに開くかが分からない．2026-12-25 の VM の確認で見つけた．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 長い名前は省略して出し，ボタンは残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 207 と 209 を 1 つの子（Codex）に渡した

2026-12-25: 実装が完了（5567edb1）．登録ドメインの幅を必ず残し，狭い窓では二段にする．検証の子が Swift の試験を流している．見た目が変わるので，VM の画像を owner に見せる

2026-12-25: 検証の子が Swift 124 件を流して合格（5567edb1）．残りは engine の build と VM，owner に見た目を見せること

2026-12-25: macOS 27 の VM で確かめた（reports/verify-vm-after-preview-3.txt）．幅 800，640，480，400，320，240 でドメインと Space 名の先頭が見え，ボタンは重ならない．画像を owner に送った．見た目の返事待ち

2026-12-25: 全試験と VM の確認に合格した版（b707ec57）を develop に統合した（c84d9171）

2026-12-26: owner の返事: 見た目は暫定で今の形のまま進める
<!-- SECTION:NOTES:END -->
