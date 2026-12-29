---
id: TASK-323
title: 薄くて読みにくい文字の残り（通知の Try Again，ほかの入力欄の見本の文字）
status: Done
assignee: []
created_date: '2026-12-29T08:03:32Z'
updated_date: '2026-12-29T18:06:11Z'
labels: []
dependencies: []
priority: low
ordinal: 329000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-319 の続き（reports/small-screens-2-final.txt）．閉じたタブの履歴を消せない時の通知のボタン「Try Again」は，暗い表示でコントラスト約 3.3．パスワードの検索や同期のリンクの欄も，標準の prompt を使うので薄い可能性がある（未測定）．原因の背景: アプリは SDK 15.0 でリンクされ，この条件では SwiftUI が prompt の色の指定を無視する．Swift の試験は SDK 27 で動くので，色は AraratHarness の settings-shot のように，アプリと同じ条件で描いた画素で測る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 利用者が見る入力欄と通知の文字が，明暗とも描いた画素で 4.5 以上
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 入力欄と通知の文字は，直す前は多くが 1.63（明）と 3.10（暗）．直した後は 4.8 以上，閉じるアイコンは 3.0．pstack/batch-020/work に合流．赤と黄色の画素の試験 3 件は，直す前の code でも HDR を入れた画面で落ちる → HDR を戻した後に流し直す

2026-12-30: 実際のアプリの確認で，この直しの後退が 1 件: 同期の「Paste pairing link」と「8-digit code」の欄が accessibility で名前の無い欄になった．公開の前に直す．青い Space の検索欄の約 3.3 は別の task

2026-12-30: 欄の名前の後退を直した（4116d40b1）．名前の無い欄があると落ちる確認を，アプリと同じ条件の Harness に足した（直す前に落ちる）．束は gate071 で全検査中

欄の名前の後退は 4116d40b1 で直した．色の 3 件は，HDR の画面で colorAt が画素を読み違える試験側の問題だった（6e76354c2）．0.0.20-preview.1 で公開（2026-12-30）．色のある Space の検索欄は TASK-326
<!-- SECTION:NOTES:END -->
