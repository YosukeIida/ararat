---
id: TASK-320
title: 異常終了した直後の起動で，macOS の「窓を開き直しますか」の画面が出ている間に終了すると，process が残る
status: Done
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
- [x] #1 この画面が出ている間に⌘Q か Dock の終了を選んだ時，Ararat が終わる（起きない事が分かれば，その根拠）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->

2026-12-29: 原因: 「開き直しますか」の画面は nesting を深くしないので，Chromium の DoQuit が modal を見分けられず，終了の合図が modal に消費される．⌘Q と Dock も同じ道．5 行の patch を pstack/batch-020/work に合流．残り: VM での確認（macos/scripts/vm-reopen-quit.sh）

2026-12-29: VM で確認した（reports/reopen-dialog-vm-final.txt，data/reopen-dialog-vm/）．利用者の操作では，この不具合は起きない: ⌘Q はメニューの Quit が無効で届かず，Dock の終了とログアウトは AppKit が取り消す．画面に答えれば，普通に起動する．届くのは検査の終了だけなので，Chromium の patch は入れない（更新の負担が増えるだけ）．検査でこの画面が邪魔になる時は，起動の引数に -ApplePersistenceIgnoreState YES を付ける．試した patch は 8fe100e8d（DoQuit で modal を先に止める 5 行．検査では残りが 6 回中 0 回になった）
<!-- SECTION:NOTES:END -->
