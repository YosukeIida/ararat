---
id: TASK-096
title: 同期の画面に出る内部の言葉を，出ることを確かめた文から言い換える
status: To Do
assignee: []
created_date: '2026-12-18T07:01:59Z'
labels: []
dependencies: []
ordinal: 102000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
復元，置き換え，リセットの経路で core と FFI から画面に届きうる文のうち design.txt に無い 24 件（replacepins-1.md）と，前に保留した 39 件（reports/syncprogress-1/design.txt）をまとめた task．design の決定（replace-design-1.md）: 画面に出る経路で実際に出ることを確かめた文から言い換え，出ないと確かめた文は一覧から外す．静的に抜いた候補を全部は言い換えない．第 2 の更新の後の単位．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 一覧の各文に，画面に出る／出ないの確認結果と根拠（試験か再現）が付く
- [ ] #2 出ると確かめた文は，内部の言葉（pins，fence，incarnation，writer，roster，epoch など）を含まない文で表示される
- [ ] #3 出ないと確かめた文は一覧から外れている
<!-- AC:END -->
