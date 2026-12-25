---
id: TASK-207
title: 'Little Window: 長いホスト名で，ドメインの部分が見えない'
status: Done
assignee: []
created_date: '2026-12-25T00:04:59Z'
updated_date: '2026-12-25T20:31:36Z'
labels:
  - unit:little-window-domain
dependencies:
  - TASK-188
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/little-window-domain.md
priority: high
ordinal: 213000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Little Window のバーは，長いホスト名の末尾を省略するので，本当のドメインが隠れる．偽のサイトを見分けられない．Peek とプライベートのポップアップは先頭を省略し，末尾を残す．2026-12-25 の VM の確認で見つけた（data/afterpreview2-hand の s-*-little）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 長いホスト名でも，登録ドメインの部分が必ず見える．Peek と同じ省略の仕方になる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
209 と一緒に 1 つの子に渡す．土台は 188 の版．枠が空いたら始める

2026-12-25: 207 と 209 を 1 つの子（Codex）に渡した

2026-12-25: 実装が完了（5567edb1）．登録ドメインの幅を必ず残し，狭い窓では二段にする．検証の子が Swift の試験を流している．見た目が変わるので，VM の画像を owner に見せる

2026-12-25: 検証の子が Swift 124 件を流して合格（5567edb1）．残りは engine の build と VM，owner に見た目を見せること

2026-12-25: macOS 27 の VM で確かめた（reports/verify-vm-after-preview-3.txt）．幅 800，640，480，400，320，240 でドメインと Space 名の先頭が見え，ボタンは重ならない．画像を owner に送った．見た目の返事待ち

2026-12-25: 全試験と VM の確認に合格した版（b707ec57）を develop に統合した（c84d9171）

2026-12-26: owner の返事: 見た目は暫定で今の形のまま進める
<!-- SECTION:NOTES:END -->
