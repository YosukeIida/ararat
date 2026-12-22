---
id: TASK-131
title: 消したプロファイルで作った Space と規則が，保留のまま残り続けないようにする
status: To Do
assignee: []
created_date: '2026-12-22T15:10:27Z'
updated_date: '2026-12-22T15:42:01Z'
labels: []
dependencies:
  - TASK-118
priority: medium
ordinal: 137000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
プロファイルの削除が先に中継へ届き，それを知らない Mac がそのプロファイルで Space か規則を作ると，その 1 件は検査で送れず，保留され続ける．ほかの編集は送られる．保留の Space か規則を消すと，保留も消える．TASK-129 の審査で見つかった．129 の変更の前からある動作（syncrecover-review-11.md の「前からある動作」）．乱数の試験では，検査による保留は失敗と数える決まりなので，起きる組み合わせが試験に入ると失敗する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 この場合に利用者に何が見えるかを確認し，記録している
- [ ] #2 作った Space と中のタブを失わずに，保留が利用者の操作なしで終わるか，何をすればよいかが画面で分かる
- [ ] #3 乱数の試験が，プロファイルの削除と，そのプロファイルでの Space と規則の追加を同時に行う
- [ ] #4 同期済みの Space のプロファイルが消された場合と同じ結果になる: Space と規則を取り除き，中のタブは 1 件も失わずに Archive に残る．プロファイルの削除を受け取ったのと同じトランザクションで行う
- [ ] #5 取り除いたことを，今ある案内と同じ場所に Space の名前を入れて知らせ，再起動しても残る
- [ ] #6 保留が既にある DB を新しい版で開いた場合も，同じ形で終わる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23: 利用者に見えることを確認した（syncbusy-review-2-14.md．TASK-129 の途中の版 syncjoin-1c）．保留は Space の 1 件だけで増えず，中のタブは届くが，どの Mac でも Archive に出る．受信，ACK，回収，ほかの編集は進む．保留の Space は使えず，開いたタブはすぐ Archive に移る．Space を消すと直る．設定の文には，原因の Space の名前と直し方が出ない．同期を再設定すると Space は消える．直す案（未検証）: プロファイルの削除を受け取ったときに，そのプロファイルを使う未送信の Space と規則も消し，案内を出す．

2026-12-23: design の決定（design-to-orch-held-218.md）．Stable の条件とし，Preview の既知の問題に載せる．着手は単位 12 の後．別のプロファイルには付け替えない（Cookie とログインを分ける境界なので，利用者が選んでいないプロファイルでページを開くことになるため）．今の同期済みの Space の扱いがこの形と違うなら，着手の前に design に知らせる．案内の文は実装のときに design が決める．
<!-- SECTION:NOTES:END -->
