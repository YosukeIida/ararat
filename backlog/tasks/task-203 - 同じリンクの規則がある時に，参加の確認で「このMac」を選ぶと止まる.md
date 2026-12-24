---
id: TASK-203
title: 同じリンクの規則がある時に，参加の確認で「このMac」を選ぶと止まる
status: To Do
assignee: []
created_date: '2026-12-24T23:48:42Z'
labels: []
dependencies: []
priority: low
ordinal: 209000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
グループと手元に同じ行き先の規則があり，持ち主のプロファイルだけが違うと起きる．「共有」を選べば参加できる．試験は DB に直接書いて起こしており，画面の操作で起きるかは未確認（initial.rs:661）．直しの案は reports/syncbusy-review-2-87/suggest.patch．出どころは TASK-159 の決定 491．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 どちらを選んでも参加できる
<!-- AC:END -->
