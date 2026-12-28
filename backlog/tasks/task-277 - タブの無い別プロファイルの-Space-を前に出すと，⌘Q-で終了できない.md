---
id: TASK-277
title: タブの無い別プロファイルの Space を前に出すと，⌘Q で終了できない
status: In Progress
assignee: []
created_date: '2026-12-27T10:23:13Z'
updated_date: '2026-12-28T02:47:05Z'
labels: []
dependencies: []
priority: low
ordinal: 283000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.11 からある（それより前は未確認）．窓 2 つで，タブの無い別のプロファイルの Space を前に出して ⌘Q を押すと，終了の確認が出ず，終わらない．⌘T は動き，メニューの Quit Ararat では終わる．再現の順と記録は data/gate038-hand/result.md の 115 行，7-emptyq-*，db/keep/U1-emptyq
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 その場面で ⌘Q が，ほかの場面と同じに動く
- [ ] #2 同じ理由で効かないほかのショートカットが無い
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 原因: empty-browser-menu-commands.patch の，タブの無い時に許すコマンドの一覧に IDC_EXIT が無く，⌘Q のキーだけが消費される（メニューは terminate: を直接呼ぶので動く）．1 行の直しと検査を quit-empty-space（Codex）が作っている．エンジンの build が要る

2026-12-27: 直しが届き（c3ab49e9），親が差分を読んで 0.0.12 の束に入れた．残り: エンジンの build，VM（--ararat-screen=quit --ararat-quit-confirm-check=empty-profile）

��#2（ほかに効かないショートカットが無いか）は，まだ一覧で確かめていないので残す

2026-12-28: owner が Low にも取り組む方針を示した．0.0.15 向けに Codex（empty-space-keys，medium）に出した
<!-- SECTION:NOTES:END -->
