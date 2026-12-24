---
id: TASK-183
title: '同期: ほかの Mac が戻したタブを，Archive の行の Delete が消さないようにする'
status: To Do
assignee: []
created_date: '2026-12-24T04:08:49Z'
labels: []
dependencies: []
priority: high
ordinal: 189000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
B が Archive から戻して送り終えたタブを，まだ受け取っていない A が Archive の行の Delete で消すと，B のタブが知らせなしに消える．Clear Archive は，確定した時から変わった項目を外すので起きない．旧方式と 0.0.10 にも前からある（envelope 553 の C）．行の Delete を Clear の送信の列に入れる形で小さく直せるなら Preview に入れ，無理なら既知の問題にする（決定 554）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 B が戻して送信済み，A が未受信で行を Delete した後，両方の Mac にタブが残る
- [ ] #2 普通の Delete は，両方の Mac から消える．フォルダと分割の中の項目も同じ
<!-- AC:END -->
