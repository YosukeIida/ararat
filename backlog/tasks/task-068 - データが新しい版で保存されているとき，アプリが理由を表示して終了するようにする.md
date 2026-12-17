---
id: TASK-068
title: データが新しい版で保存されているとき，アプリが理由を表示して終了するようにする
status: To Do
assignee: []
created_date: '2026-12-17T05:42:45Z'
labels: []
dependencies: []
priority: low
ordinal: 74000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
データベースの版がアプリより新しいと，アプリは画面に何も出さずに終了する（標準エラーに理由を書くだけ）．戻したオーナーには起動しないと見える．1 つの警告を出す: "This data was saved by a newer version of Ararat. Update Ararat to open it."，ボタンは "Quit"．v0.0.7 は変えない．Stable の条件ではない（design の決定，freeze-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 版の新しいデータベースで起動すると警告が 1 つ出て，Quit で終了する
- [ ] #2 データベースのファイルが変わらない
<!-- AC:END -->
