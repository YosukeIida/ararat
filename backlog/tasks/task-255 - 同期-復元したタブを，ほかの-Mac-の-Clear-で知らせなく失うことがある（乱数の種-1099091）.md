---
id: TASK-255
title: '同期: 復元したタブを，ほかの Mac の Clear で知らせなく失うことがある（乱数の種 1099091）'
status: In Progress
assignee: []
created_date: '2026-12-26T08:16:22Z'
updated_date: '2026-12-26T08:16:25Z'
labels:
  - unit:lost-restore
dependencies: []
priority: high
ordinal: 261000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
preview.5 の候補（4a79fd50）の乱数の試験で見つかった．Mac A が Archive のタブを開いて復元し，それを知らない Mac B が Clear で消した後，A がタブを失い，通知も作り直しも無い（split_test.rs:1621）．同じ種で 6 回中 2 回起きる．記録は data/lost-restore/．preview.4 でも起きるかは未確認．preview.5 の公開を止める
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 原因が分かり，いつの変更から起きるかが分かっている
- [ ] #2 復元したタブが，残るか，通知されるか，作り直される
- [ ] #3 種 1099091 を 40 回流して 0 回の失敗
<!-- AC:END -->
