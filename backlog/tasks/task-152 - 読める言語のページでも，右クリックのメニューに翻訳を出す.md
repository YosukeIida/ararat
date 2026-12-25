---
id: TASK-152
title: 読める言語のページでも，右クリックのメニューに翻訳を出す
status: Done
assignee: []
created_date: '2026-12-23T13:49:15Z'
updated_date: '2026-12-25T10:20:24Z'
labels: []
dependencies: []
priority: medium
ordinal: 158000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
2026-12-23，オーナーの報告．英語のページの右クリックのメニューに翻訳の項目が無い．

原因: macOS の優先する言語が英語と日本語（en-JP，ja-JP）なので，英語は「読める言語」と判定され，URL 欄の翻訳の提案が隠れる（Runtime.readableLanguage）．右クリックの項目は URL 欄のボタンが見えている時だけ出る作り（SidebarView.pageTranslationItem）なので，一緒に消える．コマンドバーの Translate Page はこの判定を使わないので，使える．この Mac の英語から日本語への翻訳は導入済み．

方針: 自動の提案（URL 欄）は，読める言語では今までどおり出さない．利用者が自分で開く右クリックのメニューには，翻訳できるページなら出す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 優先する言語が英語，日本語の順の Mac で，英語のページの右クリックに「Translate to 日本語」（システムの言語での言語名）が出て，選ぶと翻訳される．URL 欄の提案は出ない
- [x] #2 翻訳した後は，右クリックに Show Original が出て，元に戻せる
- [x] #3 翻訳先は，優先する言語のうち，ページの言語と違い，翻訳に対応する最初のもの．コマンドバーの Translate Page と同じ翻訳先になる
- [x] #4 「Never offer for this site」にしたサイトでも，右クリックには出る
- [x] #5 言語を判定できないページ，notranslate のページ，対応する言語が無いページ，プライベートウィンドウで未導入の言語では出ない
- [x] #6 読めない言語のページでの URL 欄，右クリック，コマンドバーの動作は変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: 実装と審査（68，72）が済み，fix/page-menu-translation（505ed7ca）で統合を依頼．Swift の全試験は失敗 0．AC は統合の後，design の VM の確認で印を付ける．

2026-12-24: develop に統合（33bbe8b6）．統合した木で Swift の全試験: XCTest 8，Swift Testing 423 + 1064，失敗 0，skip 1．審査 68 と 72 で受理．残り: VM で画面を確認する（右クリックからの翻訳，提案を止めたサイト，読めない言語のページ，拡張機能の管理）．

2026-12-24 VM（v13，優先する言語 en-US・ja-JP）: 英語のページの右クリックに Translate to Japanese が出て，URL 欄の提案は出ない．フランス語のページは URL 欄にも右クリックにも出る．Never offer for this site の後は URL 欄から消え，右クリックには残る（#4）．notranslate のページと，数字だけのページには出ない．翻訳の実行と Show Original は，VM に言語のデータと外部接続が無いため未確認．文字の上の右クリックに出ない件は TASK-173．

残りは画面の確認だけ．画面の確認をまとめる task で見る

実装済み．レビューの子は動いていない．残りは VM での画面の確認で，TASK-195 でまとめて行う（未着手）

2026-12-25: 統合は済み．画面の確認だけが残り，誰も担当していなかった．097・173・197 の VM の確認で一緒に見る

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．翻訳の実行は試験用の翻訳器で確かめた．Apple の翻訳での実行は TASK-195 の #3 に残る．
<!-- SECTION:NOTES:END -->
