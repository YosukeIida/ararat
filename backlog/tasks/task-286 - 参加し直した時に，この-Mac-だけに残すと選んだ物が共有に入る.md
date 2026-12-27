---
id: TASK-286
title: 参加し直した時に，この Mac だけに残すと選んだ物が共有に入る
status: To Do
assignee: []
created_date: '2026-12-27T14:30:36Z'
labels: []
dependencies: []
priority: medium
ordinal: 292000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-048 のレビューで見つかった，前からある問題．creator.rs:288 が除外の記録を消し，確認画面の計算も記録を読まない．既定の選択では，除外したタブと Space が送る側に入った．大きすぎる物は再び聞かれるが，短くなったタブや外へ移したタブは，聞かれずに共有される見込み
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 参加し直しの確認で，前に除外した物が分かり，選び直せる
- [ ] #2 聞かれずに共有に入らない
<!-- AC:END -->
