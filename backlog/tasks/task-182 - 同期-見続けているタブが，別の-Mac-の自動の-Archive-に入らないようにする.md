---
id: TASK-182
title: '同期: 見続けているタブが，別の Mac の自動の Archive に入らないようにする'
status: In Progress
assignee: []
created_date: '2026-12-24T04:08:48Z'
updated_date: '2026-12-24T23:57:20Z'
labels:
  - unit:activity-pacing
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/activity-pacing.md
priority: medium
ordinal: 188000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
B で開いて見続けているタブが，別の Mac の自動の Archive に入り，B のページが閉じる（B で選んでから 13 時間後の時刻で確認）．旧方式は，見ているタブの操作時刻を 5 分ごとに更新して防いでいた．v2 に処理が無い（envelope 549 の 3，553 の B）．Archive から戻せる．Preview の後に直す．送信の回数が増えるので，TASK-177 のまとめ方と一緒に決める．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 どれかの Mac で見続けているタブは，ほかの Mac の自動の Archive に入らない
- [ ] #2 見続けているだけで増える送信の行数を測り，1 日の枠に対する割合を記録する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（573）: 自動の Archive は，ほかの Mac の直前の復元や操作を受け取る前にも働く．その後にその Mac で Clear すると，ほかの Mac で使っているタブが知らせなしに消え得る．直す時に，この順も試験する（コードの読みではなく，envelope 567 の場面からの推測．未再現）．

2026-12-25: 177 と 182 を 1 つの子（Codex）に渡した．基点は同期の組（8e872fb8）
<!-- SECTION:NOTES:END -->
