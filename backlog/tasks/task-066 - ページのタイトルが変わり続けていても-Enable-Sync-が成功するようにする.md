---
id: TASK-066
title: ページのタイトルが変わり続けていても Enable Sync が成功するようにする
status: Done
assignee: []
created_date: '2026-12-17T04:45:16Z'
updated_date: '2026-12-17T17:22:02Z'
labels: []
dependencies: []
priority: high
ordinal: 72000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
確認画面を見ている間にページの題名が変わると，承認が「The workspace changed」で取り消され，何度やり直しても同期を始められない．音楽の再生，チャット，未読の件数，タイマーのページで起きる．049/061 の VM の確認で見つかった（毎秒題名を変えるページで 3 回中 3 回）．core が，題名や今のページも含めた保存内容の要約の一致を求めるためである（core/ararat-core/src/sync/initial.rs の local_version）．Stable の条件（design の決定，pageleak-design-2.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 確認から承認までの間に題名，今表示しているページ，最後に使った時刻，選択，読み込みの状態が変わっても，承認が取り消されない．承認した時点の値が共有される
- [x] #2 項目の追加，削除，移動，プロファイル，オーナーが付けた名前の変更は，今までどおり承認を取り消す
- [x] #3 Which pages should these tabs keep? で尋ねたタブは，題名が変わっても取り消さず，URL が変わると取り消す
- [x] #4 公開の途中や再起動の後に題名が変わり続けても，公開が終わる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t4 が f55abf61 の上で実装を始めた（titlechange-implementation-2-1.md）．

t1t4 が実装した（titlechange-1.md，snapshot c0296738）．試験と審査を待っている．

まとめの branch（syncstack-1.md，snapshot 8c6461f7）に入り，席の全試験が通った（Rust 919，Swift 1,337，サーバー）．TASK-043 と 065 の最新版（b6963285）の上へ載せ替え，タスクごとの差分に分ける作業を t1t4 に渡した（stackmove）．

載せ替えた版が承認された（stackmove-review-1.md）．公開中の題名の変更を 1 件ずつ送る点を，t1t2 が一緒に直す．

審査の指摘を t1t2 が直した（stackmove-2.md，snapshot cc8e780f）．2 回目の審査は TASK-057 の部分 A の次．

2 回目の審査が終わった（stackmove-review-1.md の Round 2）．066 は承認．059 はリースの待ちを最長 60 秒にする 1 行で承認（審査の案のとおり入れた）．fix/sync-receive-pace の 5d6be59f にまとめ，全試験を実行中．通ったら push する．

fix/sync-receive-pace の 5d6be59f を push した．core と FFI 924 件，Swift 1,330 件と XCTest 8 件が成功，失敗 0．design の統合と VM の確認を待つ．

TASK-063 の VM の不具合の直しを待って，3 つを 1 回で統合する．

fix/sync-receive-pace の 76d31339 を push した（063・059・066 の全部）．core と FFI 927 件，Swift 1,331 件と XCTest 8 件が成功，失敗 0．design の統合と VM の確認を待つ．

VM で合格（design）．develop との統合は手元で済み，HTTP の試験の後に push される．

develop に入った（merge 74c0d8a8）．全試験と審査に加え，VM で合格（design）．
<!-- SECTION:NOTES:END -->
