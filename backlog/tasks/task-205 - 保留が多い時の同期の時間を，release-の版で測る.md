---
id: TASK-205
title: 保留が多い時の同期の時間を，release の版で測る
status: Done
assignee: []
created_date: '2026-12-24T23:48:45Z'
updated_date: '2026-12-26T21:40:15Z'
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
- [x] #1 release の版で測り，遅ければ原因と直しの task を作っている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: 閉じる．参照の一覧を 1 回だけ作る直し（7501834f）は入れた．5,000 タブで，保留 0 件は 0.45 秒，100 件は 26 秒から 11 秒，400 件は 74 秒から 63 秒．保留を確かめ直さない仕組み（data/task205-held-cache.patch．400 件で 7.9 秒，製品 +140 行）は入れない．判断を誤ると編集が送られないまま残る．名前の欄の上限（TASK-251，4,096 バイト）で，大きすぎる項目は今後ほとんど作れない
<!-- SECTION:NOTES:END -->
