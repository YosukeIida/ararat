---
id: TASK-320
title: 異常終了した直後の起動で，macOS の「窓を開き直しますか」の画面が出ている間に終了すると，process が残る
status: In Progress
assignee: []
created_date: '2026-12-29T03:34:15Z'
labels: []
dependencies: []
priority: low
ordinal: 326000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-168 の VM の確認（reports/protected-media-vm-2-final.txt の 2）で見つかった．Chromium の message_pump_apple.mm:823 が，この画面を modal として見分けられず，終了の合図が届かない．前からある．利用者の⌘Q で起きるかは未確認．検査では，落とした直後の 13 回中 6 回
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 この画面が出ている間に⌘Q か Dock の終了を選んだ時，Ararat が終わる（起きない事が分かれば，その根拠）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->

2026-12-29: 原因: 「開き直しますか」の画面は nesting を深くしないので，Chromium の DoQuit が modal を見分けられず，終了の合図が modal に消費される．⌘Q と Dock も同じ道．5 行の patch を pstack/batch-020/work に合流．残り: VM での確認（macos/scripts/vm-reopen-quit.sh）
<!-- SECTION:NOTES:END -->
