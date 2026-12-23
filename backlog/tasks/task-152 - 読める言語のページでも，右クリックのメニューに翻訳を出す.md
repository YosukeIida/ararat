---
id: TASK-152
title: 読める言語のページでも，右クリックのメニューに翻訳を出す
status: To Do
assignee: []
created_date: '2026-12-23T13:49:15Z'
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
- [ ] #1 優先する言語が英語，日本語の順の Mac で，英語のページの右クリックに「Translate to 日本語」（システムの言語での言語名）が出て，選ぶと翻訳される．URL 欄の提案は出ない
- [ ] #2 翻訳した後は，右クリックに Show Original が出て，元に戻せる
- [ ] #3 翻訳先は，優先する言語のうち，ページの言語と違い，翻訳に対応する最初のもの．コマンドバーの Translate Page と同じ翻訳先になる
- [ ] #4 「Never offer for this site」にしたサイトでも，右クリックには出る
- [ ] #5 言語を判定できないページ，notranslate のページ，対応する言語が無いページ，プライベートウィンドウで未導入の言語では出ない
- [ ] #6 読めない言語のページでの URL 欄，右クリック，コマンドバーの動作は変わらない
<!-- AC:END -->
