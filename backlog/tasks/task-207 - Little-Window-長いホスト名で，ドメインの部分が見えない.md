---
id: TASK-207
title: 'Little Window: 長いホスト名で，ドメインの部分が見えない'
status: In Progress
assignee: []
created_date: '2026-12-25T00:04:59Z'
updated_date: '2026-12-25T00:15:58Z'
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
- [ ] #1 長いホスト名でも，登録ドメインの部分が必ず見える．Peek と同じ省略の仕方になる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
209 と一緒に 1 つの子に渡す．土台は 188 の版．枠が空いたら始める

2026-12-25: 207 と 209 を 1 つの子（Codex）に渡した
<!-- SECTION:NOTES:END -->
