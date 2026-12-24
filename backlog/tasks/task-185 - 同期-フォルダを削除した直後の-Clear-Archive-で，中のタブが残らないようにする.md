---
id: TASK-185
title: '同期: フォルダを削除した直後の Clear Archive で，中のタブが残らないようにする'
status: To Do
assignee: []
created_date: '2026-12-24T05:51:28Z'
labels: []
dependencies: []
priority: high
ordinal: 191000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Mac 1 台だけで起きる．フォルダの中のタブを Archive に入れて同期を終え，そのフォルダを削除し，次の送信の前に Clear Archive すると，そのタブが両方の Mac の Archive に残る．もう一度 Clear すれば消える．フォルダの削除で書き直した行に，送信の時に保存期限の時刻が入り，Clear が覚えた内容と違うと判定されるため．db7b5aa4 にもある（種 93158）．直し方は envelope 570．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 上の手順で，タブが両方の Mac から消える
- [ ] #2 別の Mac が期限を延ばすか名前を変えた項目は，Clear の後も残る
- [ ] #3 送信の応答を失って送り直した時も同じ
<!-- AC:END -->
