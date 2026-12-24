---
id: TASK-158
title: '同期: 入れ子の大きいフォルダを移した後に Space を消しても，ほかの Mac でアーカイブに入れない'
status: Done
assignee: []
created_date: '2026-12-23T17:22:04Z'
updated_date: '2026-12-24T02:07:07Z'
labels: []
dependencies: []
priority: high
ordinal: 164000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Stable の条件**（決定 348，349）．消す Space の中の別のフォルダから，送れない大きさのフォルダを移した後に Space を消すと，Space の削除は待たずに送られる．保留が解けるまで，ほかの Mac ではそのフォルダがアーカイブに見える．小さくすると元に戻り，一致する．develop でも前から同じ．直すには，外側のフォルダのアーカイブも待たせる必要がある（reports/syncrecover-review-72.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 入れ子から移した保留中のフォルダは，保留が解けるまで，ほかの Mac でアーカイブに入らない
- [x] #2 待つのは，その Space の削除と，外側のフォルダのアーカイブと，依存する編集だけ．ほかの編集は送られ続ける
- [x] #3 フォルダを小さくするか消すと，再起動の後でも進み，後から参加した Mac も含めて一致する
- [x] #4 保留がアーカイブの保存期間を越えて続いても，フォルダとタブがどの Mac からも消えない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（決定 350，352，調査 73 の途中）: 入れ子の場面で，保留が 1 年を越えると，期限の削除で元の Mac を含む全部の Mac からタブが消える（試験で 500 個）．元の Mac が先に同期した時も 128 個消す．利用者の操作は要らない．直下の場面では消えない．Stable の前に必ず直す．Preview の前に繰り上げる条件は決定 352．

2026-12-24（決定 354，355）: **Preview の条件に繰り上げる．** 保留の間にほかの Mac で Clear Archive をすると，1 年を待たず，元の Mac で開いているタブも知らせ無しに全部の Mac から消える（試験で 500 個）．期限の直前に戻したタブが送れないまま期限を越えて消える動作は，設計書のとおりなので Preview の前は変えない．

2026-12-24（決定 381）: 審査 76 の 2 点を足す．同じ外側のフォルダの中での移動と循環して「大きすぎる」が残る問題と，別の Mac が同じ時に新しいフォルダで包んだ場合に消える問題．

2026-12-24: develop に統合（730a6f07，be39f101）．根拠は ~/.config/herdr-agent-team/ararat/reports の nestedfinish-1，syncrecover-review-72，syncrecover-review-86，syncbusy-review-2-88．

2026-12-24: 前に失敗した 5 種を 10 回ずつ繰り返し，50 回とも成功（stack-26）．
<!-- SECTION:NOTES:END -->
