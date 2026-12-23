---
id: TASK-158
title: '同期: 入れ子の大きいフォルダを移した後に Space を消しても，ほかの Mac でアーカイブに入れない'
status: To Do
assignee: []
created_date: '2026-12-23T17:22:04Z'
updated_date: '2026-12-23T17:36:01Z'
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
- [ ] #1 入れ子から移した保留中のフォルダは，保留が解けるまで，ほかの Mac でアーカイブに入らない
- [ ] #2 待つのは，その Space の削除と，外側のフォルダのアーカイブと，依存する編集だけ．ほかの編集は送られ続ける
- [ ] #3 フォルダを小さくするか消すと，再起動の後でも進み，後から参加した Mac も含めて一致する
- [ ] #4 保留がアーカイブの保存期間を越えて続いても，フォルダとタブがどの Mac からも消えない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（決定 350，352，調査 73 の途中）: 入れ子の場面で，保留が 1 年を越えると，期限の削除で元の Mac を含む全部の Mac からタブが消える（試験で 500 個）．元の Mac が先に同期した時も 128 個消す．利用者の操作は要らない．直下の場面では消えない．Stable の前に必ず直す．Preview の前に繰り上げる条件は決定 352．

2026-12-24（決定 354，355）: **Preview の条件に繰り上げる．** 保留の間にほかの Mac で Clear Archive をすると，1 年を待たず，元の Mac で開いているタブも知らせ無しに全部の Mac から消える（試験で 500 個）．期限の直前に戻したタブが送れないまま期限を越えて消える動作は，設計書のとおりなので Preview の前は変えない．
<!-- SECTION:NOTES:END -->
