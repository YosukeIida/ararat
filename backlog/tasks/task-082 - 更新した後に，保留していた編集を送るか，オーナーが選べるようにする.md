---
id: TASK-082
title: 更新した後に，保留していた編集を送るか，オーナーが選べるようにする
status: To Do
assignee: []
created_date: '2026-12-17T16:10:33Z'
labels: []
dependencies: []
priority: medium
ordinal: 88000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
新しい版の記録（schema 2 以上）を古い版の Mac で編集すると，その編集は送らずに保留する（final-design-1.md の B）．その Mac が新しい版になった後，オーナーが送るか，共有側の値を使うかを選ぶ画面を作る（TASK-042 と同じ形）．ページの移動だけの保留は聞かず，共有側の値を使う．schema 2 の記録を初めて書く版より前，または同じ版で必要になる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 更新した後，保留していた編集ごとに，送るか共有側の値を使うかを選べる
- [ ] #2 ページの移動だけの保留は聞かれず，共有側の値になる
<!-- AC:END -->
