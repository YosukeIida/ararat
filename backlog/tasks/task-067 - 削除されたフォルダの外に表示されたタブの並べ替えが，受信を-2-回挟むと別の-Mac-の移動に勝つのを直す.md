---
id: TASK-067
title: 削除されたフォルダの外に表示されたタブの並べ替えが，受信を 2 回挟むと別の Mac の移動に勝つのを直す
status: Done
assignee: []
created_date: '2026-12-17T04:57:31Z'
updated_date: '2026-12-18T05:09:41Z'
labels: []
dependencies: []
priority: medium
ordinal: 73000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
共有の親が消えて Today に出ているタブを並べ替え，送る前に受信が 2 回あり，その間に別の Mac がそのタブを移すと，移した先が失われ，Today に戻る．1 回の同期で送るのは 1 行なので，並べ替えの前に未送信の編集が 1 件あるだけで受信が 2 回になる（treemerge-review-1.md の T1）．フォルダの削除のほか，分割が相手側で終わった場合にも起きる．1 回目の受信で，並べ替えが見えている位置への移動として保存されるためである．直すには，並べ替えだけだったことを送信待ちの編集に残す（端末の中だけの形なので，記録の形を固定した後でも直せる）．タブは失われず，両方の Mac は一致する．Stable の条件ではない（design の決定，synctree-design-5.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 この場面で，タブが別の Mac の移した先に残り，両方の Mac が一致する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
審査（treemerge-review-1.md の T1）: 記録より起きやすい．並べ替えの前に未送信の編集が 1 件あるだけで，受信が 2 回になって起きる．優先度を design に確認中．

sync-protocol.md §4 に，この例外を 1 文足す（まとめの branch）．

例外の 1 文を sync-protocol.md（日英）に入れた（fix/sync-pages の 91d35844）．

t1t2 が着手（foldersleft-implementation-1.md，34978b44 の上）．記録の形を変えずに直せない場合は止めて報告する．

t1t2 が固定の版で再現し，直した（foldersleft-1.md の B，snapshot 99fcac13）．端末の中の送信待ちの編集に並べ替えだけの印を残す．記録の形，通信，データベースの版は変えない．プロトコル文書の第 4 節の例外の記載を，日英とも直す．審査は積み重ねの上で行う．

Stable の後に入れる 8 件の積み重ねに入った（afterstable-1.md，先頭 30c66a30，d251bb66 の上の 18 commit）．席の全試験は core 903，FFI 160，Swift 1,362 件が成功．審査は afterstable-review-1.md．

積み重ね 30c66a30 で私の側の全試験も終えた（core と FFI，Swift．結果は finalcheck の orch-core8.log と orch-serial8.log）．

審査（afterstable-review-1.md，2026-12-18）: 最初の更新に入れてよい．必須の修正なし．091 を重ねた積み重ね（d4c52cf0）に載せた．小さい指摘は stacknits で直す．

最初の更新の完成版 f22c669e（7836c371 の上の 35 commit）で orchestrator の全試験が成功: core と FFI 1,089 件（27 件は既定の対象外），Swift 415 件と 949 件，XCTest 8 件，失敗 0．審査の乱数の試験の後に push する．

審査の乱数の試験も合格（update1-review-1.md）．origin/merge/first-update（f22c669e）を push し，design に渡した（orch-to-design-update1-39.md）．merge と VM を待つ．

design の VM（8cdf3b7e）で合格: 改名だけが届き並べ替えが送信待ちのまま，受信を挟んで再起動し，別の Mac が Work の Pinned へ移してから同期すると，両方で Pinned の同じ位置（Jzzz）に残り，送信待ちは 0．逆の順は試していない．

最初の更新が develop に入った（origin/develop 4b0e95cd，design の merge）．
<!-- SECTION:NOTES:END -->
