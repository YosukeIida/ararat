---
id: TASK-158
title: '同期: 入れ子の大きいフォルダを移した後に Space を消しても，ほかの Mac でアーカイブに入れない'
status: To Do
assignee: []
created_date: '2026-12-23T17:22:04Z'
labels: []
dependencies: []
priority: medium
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
