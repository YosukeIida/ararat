---
id: TASK-074
title: 多くのタブがあるとき，同期中の書き込みと画面の更新を速くする
status: Done
assignee: []
created_date: '2026-12-17T11:06:33Z'
updated_date: '2026-12-18T05:09:41Z'
labels: []
dependencies: []
priority: medium
ordinal: 80000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期中，4,000 タブのとき，タブの選択やタイトルの書き込み 1 回に約 31 ms かかる（同期なしは 0.2 ms）．書き込みのたびに全体を 2 回読み，同期用の記録を作り直すためである．別のスレッドで行うので，操作は待たない．読み込みを 1 回減らす試作で 25 ms だった．TASK-057 の後に行う．Stable の条件ではない（syncfreeze-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 サムネイルの整理が，タブの切り替えのたびに全部のタブを調べない．同期中に余分に動かない
- [x] #2 同期中の表示の計算（sync_archive_view）が，変わっていないときに結果を使い回す
- [x] #3 4,000 タブ，同期ありで，1 クリックの表示の照合が約 22 ms（archiveview-1.md の条件）に収まり，書き込み（同期済みで約 34 ms）を測った条件が，後のタスクの出発点として残っている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
表示の計算も，同期中は 1 回約 20 ms かかり，1 回の操作で数回走る（syncfreeze-1.md の Round 2）．design が VM で，500 と 4,000 タブ，同期のありとなしでクリックの反応を測る．差が 50 ms を超えれば，この部分は Stable の前に直す．

design の計測（synctree-design-6.md の 3，673d4c26）: クリック 1 回でメインスレッドが動くか待つ時間は，500 タブで同期なし 52〜58 ms，同期あり 77〜85 ms，4,000 タブで 234〜242 ms と 349〜438 ms．切り替えの経路で増えた分は約 20 ms で，Stable の条件にしない．残りはサムネイルの整理（reconcileSwitcherThumbnails）である．設定の Sync の画面を開いたままだと，500 タブで約 150 ms になる．

受信中のロック: design の基準は，4,000 タブで 1 件だけ変わる受信のときのメインスレッドの待ち時間．5d6be59f より 50 ms 以上長ければ Stable の前に直し，それ未満ならこのタスクで扱う．2 万件は記録だけ（積み重ねでロックの保持は 634〜676 ms）．

受信のロックの計測（finalstack-1.md の Lock，4,000 タブ，5d6be59f → 966d875a）: 1 件の受信 107.6 → 117.4 ms，変更なし 105.5 → 121.1 ms，受信と送信 165.4 → 234.4 ms．基準の受信は差 9.7 ms なのでこのタスクで扱う．順番の案: 1) 変更がなく送るものもない確認では適用を飛ばす，2) 署名の前の行の組み立て直しをなくす（約 44 ms），3) 差分をロックの外で作り，ロックの中で照合する．

design の決定（lock-18 への返事）: 送信を伴う場合の 69 ms も Stable の条件にせず，このタスクで扱う．変更のない確認で適用を飛ばす変更を最初に行う．固定の積み重ねには混ぜず，別の差分にする．VM で 4,000 タブの同期中にクリックし，止まりを感じるかを design が見る．

最初の部分（変更のない確認で適用を飛ばす）ができた: syncidle-1.md，snapshot 61b8f858．画面側の待ちの中央値は 4,000 タブで 150 → 1.6 ms．審査は syncidle-review-1.md（Stable の条件の後）．サムネイルの整理は t1t2 が thumbprune で開始．

サムネイルの整理が同期中に多く動く理由（t1t2 の診断，4,000 タブ，12 クリックの sample）: 整理が画面側から直列キューを同期的に待つ時間が 174 → 1,534 標本に増えた．実行そのものは 156 → 265 標本．整理は sync_archive_view を呼ばない．キューの先にある処理が何かは，sample では断定できない．

サムネイルの整理の直しができた（thumbprune-1.md，snapshot 04eca088）: 4,000 タブで整理 1 回が約 22 ms → 0.02 ms．同期中に増える分は直列キューの待ちで，1 クリック 23.0 → 127.8 ms（速報を訂正）．変更後の実際のクリックは測っていない．次に大きいのは snapshot（4,000 タブ，同期ありで約 29 ms）．審査は thumbprune-review-1.md（Stable の条件の後）．

残り（表示の計算の使い回しと，同期中の書き込み）を t1t2 が archiveview で開始（a47448a6 の上の別の差分）．

表示の計算の使い回しができた（archiveview-1.md，snapshot d2c6bcbf，a47448a6 の上）: 4,000 タブ，同期ありの計測で，1 クリックのメインスレッドの照合 86.7 → 22.0 ms，直列キュー 353 → 153 ms．同期なしは変わらない．実際のクリックは測っていない．条件 1（書き込み 16 ms 以内）は未達で，同期済みの状態で約 34 ms．2 回目の読み込みを省く試作で約 25 ms．16 ms には，編集の取り込みを選択だけの差分にする変更が要る．審査は archiveview-review-1.md．

design の決定: 書き込み 16 ms 以内の条件は，Stable の後の別タスクに分けた．今の差分（syncidle，thumbprune，archiveview）は，Stable の条件が片付いてから審査して統合する．

Stable の後に入れる 8 件の積み重ねに入った（afterstable-1.md，先頭 30c66a30，d251bb66 の上の 18 commit）．席の全試験は core 903，FFI 160，Swift 1,362 件が成功．審査は afterstable-review-1.md．

積み重ね 30c66a30 で私の側の全試験も終えた（core と FFI，Swift．結果は finalcheck の orch-core8.log と orch-serial8.log）．

審査（afterstable-review-1.md，2026-12-18）: 最初の更新に入れてよい．必須の修正なし．091 を重ねた積み重ね（d4c52cf0）に載せた．小さい指摘は stacknits で直す．

最初の更新の完成版 f22c669e（7836c371 の上の 35 commit）で orchestrator の全試験が成功: core と FFI 1,089 件（27 件は既定の対象外），Swift 415 件と 949 件，XCTest 8 件，失敗 0．審査の乱数の試験の後に push する．

審査の乱数の試験も合格（update1-review-1.md）．origin/merge/first-update（f22c669e）を push し，design に渡した（orch-to-design-update1-39.md）．merge と VM を待つ．

design の VM（8cdf3b7e）: 075 と合わせて合格．

最初の更新が develop に入った（origin/develop 4b0e95cd，design の merge）．条件 3 は archiveview-1.md の計測（照合 86.72→22.00 ms），1 と 2 は審査と design の VM（8cdf3b7e）で確かめた．
<!-- SECTION:NOTES:END -->
