---
id: TASK-085
title: ネットワークが戻ったら，同期を数秒で再開する
status: Done
assignee: []
created_date: '2026-12-17T16:47:04Z'
updated_date: '2026-12-18T05:09:41Z'
labels: []
dependencies:
  - TASK-059
priority: low
ordinal: 91000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
ネットワークの復帰の通知から約 1 秒後に中継へ届くと，最初の試行が失敗し，次の試行まで約 30 秒待つ（design の VM での TASK-059 の確認，2026-12-18）．WorkspaceSync.networkRestored が失敗の回数（failures）を戻さないので，長い切断の後は最大約 3 分になり得る（コードの読解）．切断中の編集は失われず，アプリを前面に出すと 1〜2 秒で復帰する．直し方（design）: 復帰で failures を 0 に戻し，直後の 10 秒は 2〜3 秒ごとに試す．中継が 429 で求めた待ちと日次枠の待ちは短くしない．Stable の条件ではなく，固定の積み重ねには混ぜない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 長い切断の後でも，ネットワークが戻って中継に届くようになってから数秒で同期が再開する
- [x] #2 中継が求めた待ちと要求数の上限は，復帰の後も守られる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2 が開始（netreturn，802bbc9e の上の別の差分）．

実装ができた（netreturn-1.md，snapshot 2d830666，802bbc9e の上の別の差分）: 長い切断の後の次の試行が，試験の時計で 195 秒 → 2 秒．復帰後の 10 秒間だけで，短い再試行の開始は 60 秒に 1 回まで．429，日次枠，毎分 48 要求は変わらない．審査（netreturn-review-1.md）と VM は Stable の条件の後．

Stable の後に入れる 8 件の積み重ねに入った（afterstable-1.md，先頭 30c66a30，d251bb66 の上の 18 commit）．席の全試験は core 903，FFI 160，Swift 1,362 件が成功．審査は afterstable-review-1.md．

積み重ね 30c66a30 で私の側の全試験も終えた（core と FFI，Swift．結果は finalcheck の orch-core8.log と orch-serial8.log）．

審査（afterstable-review-1.md，2026-12-18）: 最初の更新に入れてよい．必須の修正なし．091 を重ねた積み重ね（d4c52cf0）に載せた．小さい指摘は stacknits で直す．

最初の更新の完成版 f22c669e（7836c371 の上の 35 commit）で orchestrator の全試験が成功: core と FFI 1,089 件（27 件は既定の対象外），Swift 415 件と 949 件，XCTest 8 件，失敗 0．審査の乱数の試験の後に push する．

審査の乱数の試験も合格（update1-review-1.md）．origin/merge/first-update（f22c669e）を push し，design に渡した（orch-to-design-update1-39.md）．merge と VM を待つ．

最初の更新が develop に入った（origin/develop 4b0e95cd，design の merge）．条件は審査（netreturn-review-1.md，afterstable-review-1.md）と試験（復帰後の次の試行 195 秒→2 秒，429，日次枠，毎分 48 要求が変わらない）で確かめた．VM では個別に見ていない．
<!-- SECTION:NOTES:END -->
