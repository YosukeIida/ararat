---
id: TASK-289
title: 同期データの破損を直すと，この Mac だけに残す記録も消える
status: To Do
assignee: []
created_date: '2026-12-27T17:04:54Z'
labels: []
dependencies: []
priority: low
ordinal: 295000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-286 のレビューで見つかった．前からの動きで，コードの確認だけ（damage.rs:106）．次の参加で，この Mac だけだったタブが既定で共有になる．確認の画面には Share with other Macs と出る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 破損を直した後も，除外が残る
<!-- AC:END -->
