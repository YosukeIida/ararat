---
id: TASK-075
title: プロファイルにスペースがないとき，そのアーカイブのタブを見られるようにする
status: Done
assignee: []
created_date: '2026-12-17T12:24:32Z'
updated_date: '2026-12-18T05:09:41Z'
labels: []
dependencies: []
priority: low
ordinal: 81000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
プロファイルの最後のスペースが消えると，そのプロファイルの Archive のタブが，どのスペースの Library にも出ない（edit.rs の archive_visible_in）．画面にも説明がない．同期していなくても同じである．持ち主のプロファイルにスペースがない間は，退役したプロファイルと同じように，ほかのスペースの Archive に出す案を検討する（synctree-design-6.md の 2）．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 そのプロファイルに新しいスペースを作ると，Archive のタブが出るかが確かめられている
- [x] #2 スペースがない間も，オーナーがそのタブを見つけて復元できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2 に渡した（spacelessarchive）．復元先のプロファイルに選択が要るなら，先に案を出して design が決める．

条件 1 を確かめた（spacelessarchive-1.md）: 同じプロファイルに新しいスペースを作ると，Archive のタブは戻り，復元できる（同期なし，同期ありの 2 台．画面は未確認）．条件 2 の画面と操作は design の判断待ち（orch-to-design-spaceless-23.md）．

design の決定: 案 B．Library の Archive の末尾に，スペースのないプロファイルごとに 1 行（名前，件数，New Space…）．件数 0 なら出さない．New Space… はそのプロファイルを選んで開く．Clear Archive に含めない．検索中は出さない．退役したプロファイルの規則は変えない．固定の積み重ねに混ぜない．t1t2 が TASK-074 の後に行う（spacelessarchive-implementation-2.md）．

案 B ができた（spacelessarchive-1.md の Round 2，snapshot 91e34dcd，fa919921 の上の別の差分）．席の試験は Rust 996，Swift 1,336 と 8 が成功．審査（spacelessarchive-review-1.md）と VM，VoiceOver は Stable の条件の後．

Stable の後に入れる 8 件の積み重ねに入った（afterstable-1.md，先頭 30c66a30，d251bb66 の上の 18 commit）．席の全試験は core 903，FFI 160，Swift 1,362 件が成功．審査は afterstable-review-1.md．

積み重ね 30c66a30 で私の側の全試験も終えた（core と FFI，Swift．結果は finalcheck の orch-core8.log と orch-serial8.log）．

審査（afterstable-review-1.md，2026-12-18）: 最初の更新に入れてよい．必須の修正なし．091 を重ねた積み重ね（d4c52cf0）に載せた．小さい指摘は stacknits で直す．

最初の更新の完成版 f22c669e（7836c371 の上の 35 commit）で orchestrator の全試験が成功: core と FFI 1,089 件（27 件は既定の対象外），Swift 415 件と 949 件，XCTest 8 件，失敗 0．審査の乱数の試験の後に push する．

審査の乱数の試験も合格（update1-review-1.md）．origin/merge/first-update（f22c669e）を push し，design に渡した（orch-to-design-update1-39.md）．merge と VM を待つ．

design の VM（8cdf3b7e）で合格: Profile 1 の唯一のスペースを消すと，Work の Archive に「Profile 1 · 2 archived tabs」と New Space… が 1 行で出る（題名は出ない）．New Space… は Profile 1 を選んだ作成画面を開き，作ったスペースの Archive に 2 件が出た．戻したタブはそのスペースの Today に入り，3 台とも同じ．フォルダ内のタブと分割，検索，Clear Archive の後に残ること，VoiceOver は見ていない．

最初の更新が develop に入った（origin/develop 4b0e95cd，design の merge）．
<!-- SECTION:NOTES:END -->
