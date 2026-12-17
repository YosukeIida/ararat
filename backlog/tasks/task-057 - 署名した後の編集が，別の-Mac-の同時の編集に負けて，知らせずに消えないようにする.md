---
id: TASK-057
title: 署名した後の編集が，別の Mac の同時の編集に負けて，知らせずに消えないようにする
status: Done
assignee: []
created_date: '2026-12-16T21:44:55Z'
updated_date: '2026-12-17T21:47:31Z'
labels: []
dependencies: []
ordinal: 63000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
この Mac でタブの URL を変え，送信のために署名した後で接続が切れ，その間に別の Mac がそのタブを移すと，URL の変更が両方の Mac で元に戻る．オーナーには何も伝わらない．署名した行は本文を変えられず，並行する項目の書き込みは値全体を選ぶ（sync-protocol.md）ためである．まだ署名していない編集は，欄ごとに合わさるので消えない．TASK-041 の審査で見つかり，修正の前の版でも起きる（syncstall-review-2.md の p7）．
先に分析し，TASK-053 の実装の前に終える．TASK-041 は止めない．片方の Mac のふたを閉じてもう片方を使うだけで，名前，アドレス，移動，アーカイブのどれかが失われうるなら，同期を案内する Stable の条件にする．まれなことがいくつも重なったときだけなら，条件にしない（syncstall-design-5.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 署名した行が送られるまで待つ時間が，ふたを閉じる，ネットワークがない，中継サーバが混んでいる場合について報告され，接続がないときに署名するかが示されている
- [x] #2 同じ接続での受信に成功した後にだけ署名する形で，消える時間が十分に短くなるかが調べられている
- [x] #3 消えうる編集の種類が示され，ページの閲覧がそれに当たるかが報告されている
- [x] #4 別の Mac が変えていない欄だけを送り直す形について，削除された項目が戻らないこと，2 台が送り合いを続けないこと，記録の形の変更が要るかが報告されている
- [x] #5 署名の後の休止を手順に含むランダム試験で，消える割合が測られている
- [x] #6 Stable の条件にするかが design によって決まっている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t4 が分析を始めた（signedloss-implementation-2-1.md，branch は fix/sync-signed-loss，TASK-041 の snapshot 3371f31d の上）．

分析が届いた（signedloss-1.md）．署名の後，サーバーに届く前にふたを閉じると，別の Mac が同じタブの別の欄を編集したときに，先の編集が両方の Mac で黙って消える．t1t4 は Stable の条件に該当すると判断した．条件にするかと直し方は design の判断待ち（orch-to-design-signedloss-1.md）．共有する形式を変える案の要否は，TASK-053 の前に決める．

design の判断（signedloss-design-1.md）: Stable の条件にする．違う欄の編集は，届く順によらず，3 台でも，全部残ること．同じ欄の編集は，今と同じく 1 つが勝つ．欄の組ごとに合わせる形を 2 つ比べ，試作で確かめる分析を 1 回だけ行う（signedloss-implementation-2-2.md，TASK-051 の直しの後に t1t4）．編集が 1 件も消えず，配置と状態が 1 つの値のまま検査も変わらず，2 万件が上限に収まれば採る．1 つでも外れたら，消えた編集を残して知らせる形にする．

t1t4 が 2 回目の分析を始めた．

2 回目の分析が届いた（signedloss-2.md）．欄ごとに別のキーにする試作では，編集の消失が 0 件で，配置の検査も 300 万件で一致した．2 万件は上限に収まらなかったが，今の形でも同じである．design の判断待ち（orch-to-design-signedloss-2.md）．

design は，欄ごとに別のキーにする形に決めた（signedloss-design-2.md）．順序は，今の形のまま 7 つのタスクを merge し，TASK-059 を直し，その上で TASK-053 と一緒に形式を 1 回で変える．実装の前に，キーの一覧などの短い設計を design に出す．

設計は承認された（syncrecord-design-2.md）．TASK-053 と 1 つの変更として実装する．

t1t4 が始めた（synckeys，まとめの branch の snapshot 3414b48f の上）．先に鍵を分ける部分 A だけを行い，報告してから部分 B（記録の形，ラベル，前の版の同期の消去）に進む．

design の決定（synckeys-design-1.md）: スペースの持ち主は，必須の別の鍵 space_profile に分け，後から書けるようにする．持ち主を変える操作は初回同期の選択だけにする．VM では，違うプロファイルに割り当てた同じ Arc のデータで 2 台の同期を始める場面を確かめる．

部分 A が終わった（synckeys-1.md，snapshot b758f952）．席の全試験と乱数 1,000 試行が通った．審査はまとめの branch の次．

部分 A は orchestrator の側でも通った（core と FFI 943，Swift 1,329 と 8，失敗 0）．

部分 A の審査（synckeys-review-1.md）: 必須 2 件．削除を送る前に同じ ID で作り直すと消える．本文の欄名の重複を受け入れる．t1t4 が finalstack で直す（finalstack-implementation-2-2.md）．

design の決定（synckeys-design-3.md）: 同じ ID の並行した作成は今の規則のまま受け入れ，文書に書く．必須 2 件は固定の前に直し，試験を足す．

審査の必須 2 件を直し，070〜073，057，053，リセット，ラベルを 5d6be59f の上の 18 commit にした（finalstack-1.md，966d875a）．2 回目の審査は finalstack-review-1.md．受信中のロックの時間（2 万件で約 0.65 秒）を前の版と比べている．

積み重ね 966d875a で私の側の全試験が成功: core と FFI 981 件，Swift 1,334 件と XCTest 8 件，失敗 0．063・072・073 の直しを加えた最終版でもう一度実行する．

積み重ね fa919921（76d31339 の上の 22 commit）で私の側の全試験が成功: core と FFI 993 件，Swift 1,335 件と XCTest 8 件，失敗 0．

積み重ねの審査（finalstack-review-1.md）: 記録の形は可．固定の前に決める 2 件: 後の版の新しい command のショートカットで古い Mac の同期が止まる．schema 2 の記録を古い Mac で編集すると，後の編集も保存されない．design の判断を待つ（orch-to-design-final-22.md）．

design の決定（final-design-1.md）: 2 件とも Stable の条件．A: 知らない command のショートカットは形だけを検査し，保って無視する．B: 新しい版の記録への編集は送らずに保留し，手元に保存する．保留の行の形も固定する．更新後の選択の画面は後の版で作る．t1t4 が積み重ねに足す（finalstack-implementation-2-7.md）．

最終候補 34978b44（develop 9895ca76 の上の 42 commit）で私の側の全試験が成功: core と FFI 1,043 件，Swift 1,339 件と XCTest 8 件，失敗 0．HTTP は席で 13 件が成功．審査の最後の判定を待って push する．

審査が「固定してよい」と判定した（finalstack-review-3.md）．origin/merge/sync-final の 34978b44 を push し，design に渡した．統合と VM を待つ（orch-to-design-frozen-28.md）．

design の VM（2026-12-18）: 版 7 と 8 のデータからの更新は合格．続けて新しいグループの確認中．

design の VM で合格: 題名の変更とアーカイブの両方が残った（258a4564 のビルド，macOS 27.2.1，2 台，2026-12-18，vmfinal-design-1.md）．

design が develop に統合した（8df44d0d，2026-12-18）．全試験と VM は合格．調査の条件 1〜5 は signedloss-1.md と signedloss-2.md，6 は design の決定による．
<!-- SECTION:NOTES:END -->
