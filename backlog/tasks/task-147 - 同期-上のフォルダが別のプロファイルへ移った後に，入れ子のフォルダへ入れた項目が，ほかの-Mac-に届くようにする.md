---
id: TASK-147
title: '同期: 上のフォルダが別のプロファイルへ移った後に，入れ子のフォルダへ入れた項目が，ほかの Mac に届くようにする'
status: Done
assignee: []
created_date: '2026-12-23T08:28:28Z'
updated_date: '2026-12-24T02:07:06Z'
labels: []
dependencies:
  - TASK-142
priority: high
ordinal: 153000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 299）．前からある不具合で，乱数の seed 86604 で見つかった．

1. フォルダの中に，入れ子のフォルダがある．
2. A が Arc の再取り込みで，上のフォルダを別のプロファイルの Space へ移す．
3. B が受け取った後，入れ子のフォルダの中へ項目を入れる．
4. B の編集が検証の保留のまま残り，ほかの Mac に届かない．

原因: 画面では入れ子のフォルダを Today へ直して見せるが，共有の記録は前のプロファイルのまま残り，新しい項目の検証が拒まれる．TASK-142 とは別の原因．記録: reports/seed86604/ と reports/syncbusy-review-2-59.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 上のフォルダが別のプロファイルへ移った後，入れ子のフォルダの中への追加と移動が，全部の Mac に同じ内容で届く
- [x] #2 届く順序を入れ替えても，全部の Mac の内容が一致する
- [x] #3 既に保留で残っている編集も，更新の後に操作なしで解ける
- [x] #4 本当に検証に通らない編集は，これまでどおり保留になる
- [x] #5 86604 の操作の並びを決まった手順の試験にし，直す前の版で失敗する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23 作成．原因は t1vg の途中報告による．方針は最終の報告を見て決める．

2026-12-23（決定 301）: 上のフォルダとプロファイルが合わない時も，消えた時と同じに，画面に出ている場所（元のプロファイルの Today）を一緒に送る．上のフォルダには付いて行かせない（中のタブのプロファイルが，操作なしに変わるため）．検証は変えない．TASK-142 の後に積む．回帰試験は決まった手順で入れる（乱数の手順が TASK-142 で変わり，86604 は直っていなくても通る）．17r の前後で結果は同じ．

2026-12-24: develop に統合（730a6f07，be39f101）．根拠は ~/.config/herdr-agent-team/ararat/reports の syncbusy-review-2-78，syncrecover-review-79，syncjoinref-2（旧版の保留を開く bridge.log）．86604 の 10 回の繰り返しは実行中．

2026-12-24: 前に失敗した 5 種を 10 回ずつ繰り返し，50 回とも成功（stack-26）．
<!-- SECTION:NOTES:END -->
