---
id: TASK-170
title: 'Little Window: アドレスをクリックして入力できるようにする'
status: Done
assignee: []
created_date: '2026-12-24T00:22:27Z'
updated_date: '2026-12-25T00:05:22Z'
labels: []
dependencies: []
priority: high
ordinal: 176000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の指摘（2026-12-24）．Arc の Little Arc は，アドレスのクリックか ⌘L で窓の中のコマンドバーが開き，別のアドレスや検索語を入力できた（Cra の LittleWindowController+Toolbar.swift の記録）．Compass と OpenArch も，クリックで入力できる．Ararat は ⌘L だけに対応し，アドレスをクリックしても何も起きず，ドラッグでは窓が動く．直す所: macos/Sources/AraratUI/LittleWindowBar.swift（PopupBarView の hitTest と mouseDown/mouseUp），macos/Sources/Ararat/LittleWindowController.swift（openCommandBar），docs/architecture.md:217．次の Preview には入れず，TASK-160 とバーの変更をまとめる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 アドレスかその左の記号をクリックすると，⌘L と同じコマンドバーが今の URL を選択した状態で開き，入力したアドレスや検索を同じ Little Window で開く
- [x] #2 アドレスの上から始めたドラッグでは今までどおり窓が動き，コマンドバーは開かない
- [x] #3 ポインタを重ねると，押せることが分かる表示になる
- [x] #4 VoiceOver でアドレスをボタンとして読み上げ，押して入力欄を開ける
- [x] #5 http のページに錠の記号を出さない（今は https かどうかに関係なく錠を出す）
- [x] #6 プライベートのポップアップのアドレスは，今までどおり読み取り専用のまま
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: develop 982bf646 に統合した．実画面は macOS 27 の明るい外観で確認した．#6 の根拠は，PrivatePopupBarView が押せないラベルのままで，差分も無いこと（コードでの確認．gate の項目ではない）．残り: #4 の VoiceOver．ページからバーへの Tab の移動は TASK-188．

残りは画面の確認だけ．画面の確認をまとめる task で見る

実装済み．レビューの子は動いていない．残りは VM での画面の確認で，TASK-195 でまとめて行う（未着手）

2026-12-25: 統合は済み．画面の確認だけが残り，誰も担当していなかった．097・173・197 の VM の確認で一緒に見る

2026-12-25: VM（macOS 27）で，アクセシビリティの役割がボタン，名前が「Address, …」で，押すと入力欄が開くことを確認した．実際の読み上げは聞いていない
<!-- SECTION:NOTES:END -->
