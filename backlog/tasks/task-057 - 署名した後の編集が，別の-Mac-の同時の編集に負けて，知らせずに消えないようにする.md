---
id: TASK-057
title: 署名した後の編集が，別の Mac の同時の編集に負けて，知らせずに消えないようにする
status: In Progress
assignee: []
created_date: '2026-12-16T21:44:55Z'
updated_date: '2026-12-16T23:16:27Z'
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
<!-- SECTION:NOTES:END -->
