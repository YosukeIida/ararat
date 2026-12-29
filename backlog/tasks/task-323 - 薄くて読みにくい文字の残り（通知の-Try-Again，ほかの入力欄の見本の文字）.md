---
id: TASK-323
title: 薄くて読みにくい文字の残り（通知の Try Again，ほかの入力欄の見本の文字）
status: In Progress
assignee: []
created_date: '2026-12-29T08:03:32Z'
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
- [ ] #1 利用者が見る入力欄と通知の文字が，明暗とも描いた画素で 4.5 以上
<!-- AC:END -->
