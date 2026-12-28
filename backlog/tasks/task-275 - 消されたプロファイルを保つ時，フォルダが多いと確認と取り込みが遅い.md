---
id: TASK-275
title: 消されたプロファイルを保つ時，フォルダが多いと確認と取り込みが遅い
status: In Progress
assignee: []
created_date: '2026-12-27T06:35:56Z'
updated_date: '2026-12-28T02:51:08Z'
labels: []
dependencies: []
priority: low
ordinal: 281000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
フォルダ 1,500 個で，確認が 2.7 秒から 7.0 秒，取り込みが 3.8 秒から 14.9 秒になった．replica/send.rs の initial_folder_size が，フォルダごとに全部の項目を走査する．TASK-242 から分けた
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 フォルダ 1,500 個で，確認が 3 秒以内
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（folder-size-scan，medium）に出した．0.0.15 向け
<!-- SECTION:NOTES:END -->
