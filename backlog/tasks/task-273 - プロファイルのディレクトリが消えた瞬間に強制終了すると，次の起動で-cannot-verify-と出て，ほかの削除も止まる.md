---
id: TASK-273
title: プロファイルのディレクトリが消えた瞬間に強制終了すると，次の起動で cannot verify と出て，ほかの削除も止まる
status: In Progress
assignee: []
created_date: '2026-12-27T05:41:23Z'
updated_date: '2026-12-27T06:30:31Z'
labels: []
dependencies: []
priority: low
ordinal: 279000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
data/gate035-hand/result.md の 4 の B．3 回中 2 回．Cancel Deletion で抜けられる．作り直された空のディレクトリが残る．あわせて A（確認の 0.15 秒以内の強制終了で，説明なしに残る）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 その瞬間に終了しても，次の起動で自動で終わる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: Codex（deletion-instant）に出した．0.0.12 向け
<!-- SECTION:NOTES:END -->
