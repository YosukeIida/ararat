---
id: TASK-205
title: 保留が多い時の同期の時間を，release の版で測る
status: To Do
assignee: []
created_date: '2026-12-24T23:48:45Z'
labels: []
dependencies: []
priority: low
ordinal: 211000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
保留が 400 件，タブが 5,000 件ある時，関係の無い編集 3 回の同期に 41〜54 秒かかった（debug の版，1 回の計測）．出どころは TASK-159 の決定 493．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 release の版で測り，遅ければ原因と直しの task を作っている
<!-- AC:END -->
