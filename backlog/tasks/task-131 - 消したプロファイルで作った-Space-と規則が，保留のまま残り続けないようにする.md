---
id: TASK-131
title: 消したプロファイルで作った Space と規則が，保留のまま残り続けないようにする
status: To Do
assignee: []
created_date: '2026-12-22T15:10:27Z'
labels: []
dependencies: []
priority: medium
ordinal: 137000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
プロファイルの削除が先に中継へ届き，それを知らない Mac がそのプロファイルで Space か規則を作ると，その 1 件は検査で送れず，保留され続ける．ほかの編集は送られる．保留の Space か規則を消すと，保留も消える．TASK-129 の審査で見つかった．129 の変更の前からある動作（syncrecover-review-11.md の「前からある動作」）．乱数の試験では，検査による保留は失敗と数える決まりなので，起きる組み合わせが試験に入ると失敗する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 この場合に利用者に何が見えるかを確認し，記録している
- [ ] #2 作った Space と中のタブを失わずに，保留が利用者の操作なしで終わるか，何をすればよいかが画面で分かる
- [ ] #3 乱数の試験が，プロファイルの削除と，そのプロファイルでの Space と規則の追加を同時に行う
<!-- AC:END -->
