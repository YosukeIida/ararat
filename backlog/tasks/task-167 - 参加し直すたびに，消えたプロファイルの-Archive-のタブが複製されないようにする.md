---
id: TASK-167
title: 参加し直すたびに，消えたプロファイルの Archive のタブが複製されないようにする
status: To Do
assignee: []
created_date: '2026-12-23T23:53:02Z'
labels: []
dependencies: []
priority: medium
ordinal: 173000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
プロファイルの削除と，別の Mac でのそのプロファイルへの追加が重なると，タブはどの Mac でも Archive に入るが，共有側の記録は live のまま残る．その Mac がグループから外れて参加し直すと，参加の確認が手元の Archive と共有側の live を比べて別の物と判断し，タブを複製する．参加し直すたびに増える．失われるタブと停止は無い．TASK-131 の乱数の試験で見つかった（40 種中 19 種）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 この形で何度参加し直しても，タブの数が増えない
- [ ] #2 元のタブと，手元だけの編集が失われない
- [ ] #3 乱数の試験の合格の条件を，タブの数の一致に戻す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: design の決定（design-to-orch-484.md）．Stable の条件．直す案（未実装，15〜25 行）: 比べる時の共有側だけを，修復した後の配置にする（initial.rs の参加の確認）．全部の参加が通る所なので，Preview の直前には変えない．Preview の既知の問題に載せる．
<!-- SECTION:NOTES:END -->
