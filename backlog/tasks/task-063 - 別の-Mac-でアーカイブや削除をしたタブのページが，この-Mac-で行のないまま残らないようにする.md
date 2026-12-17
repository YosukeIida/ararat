---
id: TASK-063
title: 別の Mac でアーカイブや削除をしたタブのページが，この Mac で行のないまま残らないようにする
status: Done
assignee: []
created_date: '2026-12-17T04:08:12Z'
updated_date: '2026-12-17T17:22:02Z'
labels: []
dependencies: []
priority: high
ordinal: 69000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
受信でタブがアーカイブまたは削除されても，開いていたページは，同じウィンドウのエンジンが次の通知を送るまで閉じない．その間は行のないページが読み込まれたままで，音も鳴り続けうる．TASK-041 の VM の確認で見つかり，t1t2 が core と FFI の試験で確かめた．TASK-049 と 061 を入れても残る．Stable の条件にするかは design に確認中．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 別の Mac がタブ，分割，フォルダをアーカイブまたは削除すると，受信した時点で，この Mac の対応するページが閉じる
- [x] #2 音を鳴らしているページも，受信の後に鳴り続けない
- [x] #3 閉じたページのタブが，この操作でもう一度アーカイブや変更をされない
- [x] #4 同期が有効なときも，期限切れで Archive に移ったタブのページが，その時点で閉じる．どこかのウィンドウで選択中のタブは閉じない
- [x] #5 Clear Archive の確定で削除されるのは，一覧にあり，その時点でも Archive にあるタブだけである．復元したタブは，ページと共に残る．同期が無効なときも同じである
- [x] #6 見えているページは，常に選択中の行のものである（2 つのウィンドウ，分割，完全に削除されたタブの新しい行でも）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の決定（pageleak-design-1.md）: Stable の条件にする．受信した時点で閉じる．音，通話，入力途中でも同じ．担当は t1t4 で，今の載せ替えの後（pageleak-implementation-2-1.md）．自動アーカイブは保存も送信もされないので，別の Mac で選択中のタブを閉じない（コードの読解）．同期が有効な Mac では，期限切れで Archive に移ったタブのページも閉じない．これを含めるかは design に確認中（orch-to-design-pageleak-2.md）．

design の決定: 同期が有効な Mac での期限切れも，このタスクで直す．保存も送信もしない．

t1t4 が実装を始めた．

t1t4 が実装した（pageleak-1.md，snapshot 0cc71652）．試験と審査を待っている．完全に削除された選択中のタブの扱いを design に確認中（orch-to-design-pageleak-3.md）．

design の決定: 完全に削除された選択中のタブは，元のページを閉じ，新しい ID の行で読み込み直す（今の実装のまま）．sync-protocol.md §7 に日英で書き足した（snapshot b3efc7c1）．

全試験が通った．審査を待っている．

審査は要修正 2 件（pageleak-review-1.md）: Clear Archive の確定でページが残る．完全に削除された選択中のタブの新しい行が読み込まれない．t1t4 が直す（pageleak-implementation-2-2.md）．一覧を出した後に復元したタブを削除するかは design に確認中．

design の決定（pageleak-design-3.md）: Clear Archive は，確定した時点でも Archive にあるものだけを削除する．このタスクで直す．

要修正 2 件と design の決定を t1t4 が直した（pageleak-1.md の Round 2，snapshot b4c188ce）．試験と 2 回目の審査を待っている．

2 回目の審査で承認された（必須なし）．勧められた小さい修正（読み込み中にキーボードで選んだタブが無視される）は，t1t4 がまとめの branch に入れる．

まとめの branch（syncstack-1.md，snapshot 8c6461f7）に入り，席の全試験が通った（Rust 919，Swift 1,337，サーバー）．TASK-043 と 065 の最新版（b6963285）の上へ載せ替え，タスクごとの差分に分ける作業を t1t4 に渡した（stackmove）．

載せ替えた版も承認された（stackmove-review-1.md）．fix/sync-pages に commit を作り，全試験を実行中．

origin/fix/sync-pages に push した（91d35844）．この木だけの全試験が通った．design の merge と VM の確認を待つ．

VM で必須の不具合（syncpages-design-1.md）: 別の Mac がアーカイブし，続けて完全に削除したタブが，選択の残っていた Mac で作り直されて両方に戻り，選択した行と見えるページも食い違う．design は統合を止めている．直しは fix/sync-receive-pace の上に足し，063・059・066 を 1 回で統合する（pacepush-implementation-1.md）．

直しができた（pacepush-1.md，snapshot edbf20a3）．審査中（pacepush-review-1.md）．席の全試験は core と FFI 926 件，Swift 1,330 件と XCTest 8 件が成功．

直しの審査が承認で終わった（pacepush-review-1.md，d3564251，必須の指摘なし）．fix/sync-receive-pace の上の 2 commit（1c2c365c，76d31339）にした．私の側の全試験を実行中で，通ったら push する．起動時の小さい 2 点は別タスクにした．

fix/sync-receive-pace の 76d31339 を push した（063・059・066 の全部）．core と FFI 927 件，Swift 1,331 件と XCTest 8 件が成功，失敗 0．design の統合と VM の確認を待つ．

VM で合格（design）．develop との統合は手元で済み，HTTP の試験の後に push される．

develop に入った（merge 74c0d8a8）．全試験と審査に加え，VM で合格（design）．
<!-- SECTION:NOTES:END -->
