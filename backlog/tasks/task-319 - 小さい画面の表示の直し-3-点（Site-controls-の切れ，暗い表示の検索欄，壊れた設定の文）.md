---
id: TASK-319
title: 小さい画面の表示の直し 3 点（Site controls の切れ，暗い表示の検索欄，壊れた設定の文）
status: Done
assignee: []
created_date: '2026-12-29T00:07:08Z'
updated_date: '2026-12-29T09:01:13Z'
labels: []
dependencies: []
priority: low
ordinal: 325000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-168 の VM の確認（data/protected-vm/shots/）で見つかった．前からある．(1) Site controls の「Automatic picture-in-picture」が「Automatic pi…」と切れて，何の許可か分からない．(2) 暗い表示で，設定の検索欄の「Search」がほとんど見えない．(3) 設定ファイルが壊れた時の dialog に「Chromium」と出る（Ararat の名前にする）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 3 点を直し，明るい表示と暗い表示の写しで確かめる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: owner の「Low のものについても取り組み始めて良い」に基づき，Codex（small-screens，medium）に出した．0.0.18 の Preview には入れない

2026-12-29: 直しが届いた（e89ebcc14）．差分は確認済み．試験の期待 2 か所を親が直し，Swift の全件を流し直し中．画面とエンジンの文字列の確認は 0.0.19 の束で

2026-12-29: 0.0.19 の束の Swift 全件 1,699 件合格．残り: 画面の写し

2026-12-29: 実際のアプリの確認で 2 点が不合格（upgrade-0019）: 暗い表示の設定の「Search」は直っていない（コントラスト 1.10．試験は定数の比だけを見ていた），Site controls の高さが 206pt で popover_geometry に落ちる．合格: 許可の名前，壊れた設定の dialog．閉じたタブの履歴を消せない時の通知が白地に白（前から）も合わせて → small-screens-2（Claude medium）

2026-12-29: 2 回目の直しが届き，0.0.19 の束に合流（828b928dc，3c0bad4f4．Swift 1,703 件のうち失敗 0，skip 1）．Search が効かなかった原因は，アプリが SDK 15.0 でリンクされ，SwiftUI が prompt の色を無視するため（試験は SDK 27）．欄の上に自前で描き，アプリと同じ条件で描いた画素で試験する．残り: 実際のアプリでの確認．続きは TASK-323

2026-12-29: 実際のアプリで合格（upgrade-0019b）: Search は明暗と 2 つの欄で 6.0〜7.1，画面 10 個とも合格，日本語の変換中も重ならない．残り: gate069 と公開

2026-12-29 20:31: v0.0.19-preview.1（dcb095274）で Preview に公開．全検査（gate070）と公開の確認に合格
<!-- SECTION:NOTES:END -->
