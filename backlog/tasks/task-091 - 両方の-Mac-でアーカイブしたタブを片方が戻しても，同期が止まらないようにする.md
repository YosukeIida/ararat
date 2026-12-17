---
id: TASK-091
title: 両方の Mac でアーカイブしたタブを片方が戻しても，同期が止まらないようにする
status: Done
assignee: []
created_date: '2026-12-17T19:31:57Z'
updated_date: '2026-12-17T21:47:32Z'
labels: []
dependencies: []
priority: high
ordinal: 97000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-088 の審査中に t1t3 が見つけた（固定の版 d251bb66）．2 台が互いを受け取る前に同じタブをアーカイブ（または同じスペースを削除）し，片方が未送信のまま相手のアーカイブを受信した後，相手がそのタブを戻すと，未送信側の受信が「Invalid schema-1 item membership」で毎回失敗する．再起動しても直らず，それ以後は受信も送信もできない．原因は records.rs の Edit::reapply が，state が live の記録に archived_at を付けること．証拠は reports/clearshown-review-1/ の frozen-red.log と frozen-green.log．Stable の条件に足すことを design に勧めた（orch-to-design-stop-35.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 上の手順の 4 通りで同期が止まらず，両方の Mac が同じ状態になる
- [x] #2 タブの状態の組み合わせを総当たりしても，載せ直した記録が常に正しい形になる
- [x] #3 記録の形，通信，データベースの版が変わらない
- [x] #4 アーカイブ，復元，削除，移動，スペースとプロファイルの削除を 2 台で組み合わせ，再起動を挟んでも，同期が止まらず両方が同じになる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の決定（2026-12-18）: Stable の条件に足す．固定の版（d251bb66）の上に試験と直しの 2 commit を足す．1 件の失敗で全体が止まらない守りがあるかは，読んで報告し，足すかは別に決める．t1t2 が進めている（syncstop-implementation-1.md）．

途中の結果（syncstop-1.md）: 4 通りとも直った．タブ，フォルダ，分割の状態の総当たり 226,981 通りで，失敗が 3,780 通りから 0 になった．スペースの記録で，2 つの場所の ID が同じになる 192 通りを検出し，ふつうの操作で起きるかを確かめている．

t1t2 の結果（syncstop-1.md，snapshot fecdd3e3）: 2 台の操作 8,131 列がすべて収束し，記録 240,808 通りで失敗 0．席の core 888 件と FFI 156 件が成功．Stable には日時の 3 行だけを入れ，スペースの ID の変更を拒否する 3 行は，ふつうの操作では起きないので次の更新に分ける（syncstop-implementation-2.md）．1 件の失敗だけを保留する仕組みは無い．審査は syncstop-review-1.md．

審査（syncstop-review-1.md）: Stable に入れてよい．必須の修正なし．直した条件の乱数 3,200 列で停止 0 件，直す前の条件で止まった 26 組は更新した版で全部回復した．私の全試験: Rust 1,044 件，Swift 1,356 件が成功．fix/sync-stop（7836c371，2 commit）を push し，design に VM の手順と渡した．記録の総当たりで残る 192 通りは，ふつうの操作では起きないスペースの ID の変更で，拒否する 3 行は次の更新に入れる．design の VM と merge の後に Done にする．

design が develop に統合した（8df44d0d，2026-12-18）．VM で合格: 止まった Mac の回復，再起動あり・なし，スペースの削除．
<!-- SECTION:NOTES:END -->
