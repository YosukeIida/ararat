---
id: TASK-287
title: この Mac だけに残る物が画面で分かり，共有に戻せるようにする
status: In Progress
assignee: []
created_date: '2026-12-27T14:30:38Z'
updated_date: '2026-12-27T23:57:53Z'
labels: []
dependencies:
  - TASK-289
priority: medium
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

2026-12-28: owner の承認で Medium に上げた．2 台で同期を始める前後に当たりうる，「この Mac だけ」の扱いの問題

2026-12-28: 保留: TASK-289 と同じ除外の記録を書き換えるので，289 の後

2026-12-28: TASK-289 のレビューから足す範囲: 非共有に倒した後，1 つずつでなくまとめて共有に戻す操作．新しいグループの作り直しの時に，この Mac だけの物を確認する画面

2026-12-28: Codex（local-only-screen，medium）に出した．保存の形を変える必要がある時は，止まって報告させる
<!-- SECTION:NOTES:END -->
