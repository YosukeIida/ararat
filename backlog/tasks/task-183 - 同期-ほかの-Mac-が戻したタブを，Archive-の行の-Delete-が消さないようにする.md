---
id: TASK-183
title: '同期: ほかの Mac が戻したタブを，Archive の行の Delete が消さないようにする'
status: Done
assignee: []
created_date: '2026-12-24T04:08:49Z'
updated_date: '2026-12-24T07:46:45Z'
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
- [x] #1 B が戻して送信済み，A が未受信で行を Delete した後，両方の Mac にタブが残る
- [x] #2 普通の Delete は，両方の Mac から消える．フォルダと分割の中の項目も同じ
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: 審査で受理（refs/orch/rowdelete-5 = 12c5fc55，未統合）．大きすぎるか項目が多すぎて送れない保留の中の行だけは，待ちに入れると Delete が終わらないので，前と同じ即時の削除にする．この行では，受信する前の別の Mac の復元も消える．docs と既知の問題に書いた．

2026-12-24: develop 47399bee に統合．試験は row_delete_*，held_*，at_once_*，by_count_row，whole_folder_row．
<!-- SECTION:NOTES:END -->
