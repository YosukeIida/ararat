---
id: TASK-057
title: 署名した後の編集が，別の Mac の同時の編集に負けて，知らせずに消えないようにする
status: In Progress
assignee: []
created_date: '2026-12-16T21:44:55Z'
updated_date: '2026-12-17T00:11:44Z'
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
- [ ] #1 署名した行が送られるまで待つ時間が，ふたを閉じる，ネットワークがない，中継サーバが混んでいる場合について報告され，接続がないときに署名するかが示されている
- [ ] #2 同じ接続での受信に成功した後にだけ署名する形で，消える時間が十分に短くなるかが調べられている
- [ ] #3 消えうる編集の種類が示され，ページの閲覧がそれに当たるかが報告されている
- [ ] #4 別の Mac が変えていない欄だけを送り直す形について，削除された項目が戻らないこと，2 台が送り合いを続けないこと，記録の形の変更が要るかが報告されている
- [ ] #5 署名の後の休止を手順に含むランダム試験で，消える割合が測られている
- [ ] #6 Stable の条件にするかが design によって決まっている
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
<!-- SECTION:NOTES:END -->
