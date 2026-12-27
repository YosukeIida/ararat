---
id: TASK-287
title: この Mac だけに残る物が画面で分かり，共有に戻せるようにする
status: To Do
assignee: []
created_date: '2026-12-27T14:30:38Z'
updated_date: '2026-12-27T16:41:43Z'
labels: []
dependencies: []
priority: low
ordinal: 293000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-048 のレビューで見つかった．この Mac だけのフォルダに一度入れたタブは，共有の Space に戻しても送られず，画面にも出ない．入口は大きすぎる単独のタブと，削除されたプロファイルを保つ時の大きすぎるフォルダ．TASK-048 の #1〜#3 と合わせて考える
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 この Mac だけの物が画面で分かる
- [ ] #2 共有に戻す操作がある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: 全ペインがこの Mac だけの分割に共有のタブを入れると，出した後も同期が戻らない（再現済み）．除外の理由を記録が区別しないため，保存の形から考え直す必要がある．この task で扱う
<!-- SECTION:NOTES:END -->
