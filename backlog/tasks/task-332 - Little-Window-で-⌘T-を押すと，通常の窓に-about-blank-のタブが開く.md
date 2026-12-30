---
id: TASK-332
title: Little Window で ⌘T を押すと，通常の窓に about:blank のタブが開く
status: Done
assignee: []
created_date: '2026-12-29T23:22:39Z'
updated_date: '2026-12-30T04:13:35Z'
labels:
  - little-window
dependencies: []
references:
  - macos/Sources/Ararat/LittleWindowController.swift
  - engine/ararat/ararat_window_host.mm
  - macos/Sources/Ararat/main.swift
  - docs/stray-newtab.ja.md
priority: medium
type: bug
ordinal: 338000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の報告と承認（2026-12-30）: Little Window で ⌘T を押すと，通常の窓に about:blank のタブが開く．

決めた動き: Little Window の中に，空の欄のコマンドバーを開く（幅と候補は ⌘L と同じ）．入力したアドレスや検索は，同じ Little Window で開く．前のページには ⌘[ で戻れる．⌘L は今のまま，今の URL が入った状態で開く．Arc でも ⌘L と ⌘T の両方で窓の中にコマンドバーが出る（docs/research/arc-dia-components.md の Little Arc の行）．

原因（コードを読んだ結果．再現はしていない）:
- LittleWindowController.filterKeyDown は，⌘L と ⌘O などだけを受け取り，⌘T を通す
- ararat_window_host.mm の dispatchWorkspaceCommand は，popup では IDC_FOCUS_LOCATION と IDC_FOCUS_SEARCH だけを止める．IDC_NEW_TAB は Chromium の処理に進み，通常の窓にタブを足す
- main.swift の coreMenuCommand も，popup が key の時は Chromium の元のメニュー項目に渡す
- 開いた空のタブは，explicit-new-tab-page.patch が about:blank に置き換える（TASK-294）．TASK-294 で未確定だった道の 1 つの可能性がある

キーだけでなく，メニューの New Tab と，割り当てを変えたキーも同じ動きにする．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Little Window で ⌘T を押すと，その窓の中に空の欄のコマンドバーが開き，通常の窓のタブの数と選択が変わらない
- [x] #2 ⌘T から入力したアドレスと検索は同じ Little Window で開き，⌘[ で前のページに戻れる．Esc で閉じるとページは変わらない
- [x] #3 メニューの New Tab と，割り当てを変えた New Tab のキーでも同じ動きになる
- [x] #4 ⌘L は今までどおり，今の URL が選択された状態で開く
- [x] #5 Little Window ではない popup と，プライベートの popup で New Tab を選んでも，通常の窓に about:blank のタブができない
- [x] #6 直す前に落ちる検査を little-window の検査に足し，docs/architecture.md と architecture.ja.md の Little Window のキーの説明を直す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-30: worker little-window-new-tab に出した．0.0.22 Preview に入れる予定（エンジンの build が要る）

2026-12-30: 87175dbfc を batch-022（c0ff75bae）に入れた．原因は Chromium の IDC_NEW_TAB が popup からタブ付きの窓へ転送されていた事．coreMenuCommand は通らない．プライベートと拡張機能の popup では New Tab を無効にした（コマンドバーが無く，別の窓に開くとプライベートの操作が漏れるため）．Swift 1,696 件，Rust 1,666 件合格．残り: VM の画面の確認（upgrade-0022）と全検査

2026-12-30: VM の実際のアプリで合格（upgrade-0022）．開いた元の窓を閉じると ⌘T と ⌘L で Return が効かない問題（⌘L は 0.0.17 から）も直した（a1b433d66）．残り: 全検査（gate073）

2026-12-30: 全検査（gate074）に合格し，develop に統合（e88effab6）．0.0.22 Preview で公開中

2026-12-30: 0.0.22 Preview（v0.0.22-preview.1，e88effab6）で公開した
<!-- SECTION:NOTES:END -->
