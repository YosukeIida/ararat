---
id: TASK-123
title: 同期の受信にかかる時間を，タブの数に比例させない
status: In Progress
assignee: []
created_date: '2026-12-22T05:38:59Z'
updated_date: '2026-12-22T08:57:19Z'
labels: []
dependencies: []
priority: high
ordinal: 129000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
変更が無い受信でも，1,000 タブで約 220 ms，5,000 タブで約 800 ms かかる（手元の中継との往復，保存，ACK を含む）．前面では 15 秒ごとに走る．次の Preview の前に終える．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 変更が無い受信の実時間と CPU 時間の内訳（中継との往復，手元の状態の読み込み，検証，保存，ACK）を，1,000 と 5,000 タブで測っている
- [ ] #2 Rust 全体，npm test，乱数の試験 500 本が，変更の後も成功している
- [ ] #3 変更が無い 15 秒ごとの受信が，5,000 タブで CPU 10 ms 以下，通信を除く実時間 20 ms 以下（中央値）である
- [ ] #4 未送信の操作が 15,000 件あるとき，受信が書き込み権を 1 回で持つ時間が，5,000 タブで中央値 200 ms 未満である
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: 計測が済んだ（syncperf-1.md）．変更が無い受信の CPU 時間は 1,000 タブで 156 ms，5,000 タブで 772 ms．約 7 割は，毎回，状態ツリーを最初から作る処理．目標と直し方を design に確認中（orch-to-design-perf-152.md）．

2026-12-22: design の決定（design-to-orch-perf-153.md）．変更が無いことを，全行を読む前に確認して終える短い経路を作る．sync_replica の 1 行の anchor を Keychain のピンと照合し，page の応答が空で先頭の manifest の hash がピンと一致すれば Current を返す．一致しなければ，取得した応答を渡して今の経路で検証する．短い経路に入れる条件は 153 のとおり．目標は 5,000 タブで，変更が無い 15 秒ごとの受信の CPU 10 ms 以下，往復を除く実時間 20 ms 以下，1,000 タブとの差は計測のばらつきの範囲．ACK の回と 1 件の送受信には目標を置かず，直した後に測り直す．相手が編集を続けた場合の CPU の割合を計算し，1 コアの 2% を超えたら，ツリーの再利用か状態の保持を design が決める．全行を読まずに済まない依存が見つかったら，作り込まずに design に知らせる．始めるのは syncnotice，TASK-116，TASK-104 の統合の後．

2026-12-22: syncnotice の審査 3 の should-fix 2 をここで直す（design の了解済み）．未送信 15,000 件で約 260〜290 ms．通知の判定と行の書き込みが件数とともに伸びる．案は，受信で item の削除が増えたときだけ未送信の操作を調べること．行の書き込みの分は別に減らす必要がある．

2026-12-22: TASK-104 を積んだ版の上で実装を始めた（syncperf-implementation-2-2.md）．目標の判定と乱数の 500 本は，104 の統合の後に develop へ載せ替えた版で行う．

2026-12-22: 直す前（積んだ版，5,000 タブ）は CPU 846 ms．全行を読まずに判定できない条件が 2 つ（TASK-104 の期限，基底）．扱いを design に確認中（orch-to-design-perf-164.md）．

2026-12-22: design の決定（design-to-orch-perf-165.md）: Archive の期限は ACK の回など今の経路だけで調べる（遅れは約 5 分）．基底は image に保存し，行からは外す．v2 の開発版の DB は開けなくなる．

2026-12-22: 短い経路ができた（syncperf-3.md）．変更が無い受信は，5,000 タブで CPU 846 → 0.7 ms．書き込み権は中央値 297 → 166 ms（最大 228 ms）．連続編集時の受信は 1 コアの約 7.6%．この 2 つの扱いを design に確認中（orch-to-design-perf-168.md）．通知の回の上へ載せ替えてから審査に出す．

2026-12-22: design の判断（design-to-orch-perf-169.md）: 書き込み権の時間は「中央値で 200 ms 未満」と読み替えて受け入れる（166 ms．3 回中 1 回は 228 ms）．変更があるときの送信と受信の CPU は TASK-124 に分けた．載せ替え，審査，乱数の 500 本に進む．
<!-- SECTION:NOTES:END -->
