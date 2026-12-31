---
id: TASK-050
title: ほかの Mac で削除されたプロファイルを，手元のデータを残したまま新しい共有プロファイルとして同期できるようにする
status: In Progress
assignee: []
created_date: '2026-12-16T17:32:41Z'
updated_date: '2026-12-31T05:03:10Z'
labels: []
dependencies:
  - TASK-045
  - TASK-049
type: enhancement
ordinal: 56000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期中の Mac をプロファイルを消す前のバックアップから戻し，その間にほかの Mac でそのプロファイルが消されていると，初回同期の確認が進めなくなる（syncfirst-4.md）．手元のデータを残したまま同期を始める方法はなく，今の画面は Review Later を案内する．オーナーが確認した場合だけ，手元のプロファイルを新しい共有 ID で登録する．同期を案内する Stable の条件ではない（syncfirst-design-6.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 オーナーが確認すると，手元のサインイン，space，タブ，アーカイブ，規則，設定を保ったまま同期を始められる
- [ ] #2 削除された共有プロファイルは復活せず，その削除の記録と共有側のアーカイブは残る
- [ ] #3 承認の途中で止まっても，再試行で同じ新しい ID が使われる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: kept-profile-sync（Codex，medium）に出した．規約や schema を変えないとできない時は止まる．同期に関わるので別の系統がレビューする
<!-- SECTION:NOTES:END -->
