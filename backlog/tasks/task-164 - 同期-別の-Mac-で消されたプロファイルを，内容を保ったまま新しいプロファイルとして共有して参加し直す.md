---
id: TASK-164
title: '同期: 別の Mac で消されたプロファイルを，内容を保ったまま新しいプロファイルとして共有して参加し直す'
status: In Progress
assignee: []
created_date: '2026-12-23T21:00:19Z'
updated_date: '2026-12-26T02:43:31Z'
labels:
  - unit:kept-profile-design
dependencies: []
priority: medium
ordinal: 170000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Stable の条件**（決定 412）．削除を受け取る前にグループから外された Mac が，消されたプロファイルをまだ使っている時，参加し直すには手元のプロファイルを消すしかなく，パスワード，履歴，Cookie，拡張機能，設定を失う．案: 確認の画面で利用者が選んだ時だけ，手元のディレクトリを保ち，新しい論理 ID で Space，項目，規則，設定をまとめて共有する．記録: reports/retiredjoin-1.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 利用者が選ぶと，手元のプロファイルの内容を失わずに参加し直せる．選ぶ前に，全部の Mac に新しいプロファイルとして現れることが画面に出る
- [ ] #2 消された論理 ID は復活しない．別のプロファイルに二重に対応付かない
- [ ] #3 タブ，フォルダ，分割，規則，設定が失われず，二重にならない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 設計を子（Codex，kept-profile-design）に渡した
<!-- SECTION:NOTES:END -->
