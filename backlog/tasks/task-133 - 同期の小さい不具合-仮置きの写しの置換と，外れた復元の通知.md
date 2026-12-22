---
id: TASK-133
title: '同期の小さい不具合: 仮置きの写しの置換と，外れた復元の通知'
status: To Do
assignee: []
created_date: '2026-12-22T17:39:45Z'
labels: []
dependencies: []
priority: low
ordinal: 139000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
単位 12 の審査で見つかった，まれで，編集は失われない不具合．どちらも前からある．Preview の条件ではない．
1. pin の保存に失敗した瞬間に取った写しで開くと，置換の準備が「Restored sync writer」で断られる（reports/syncrecover-review-20.md）．
2. Arc からの再 import で作った復元が期限で外れても，通知が出ない．通知の条件が Verb::Restore だけで，import は Create として積まれるため（reports/syncrecover-review-19.md の 2）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 pin の保存に失敗した瞬間の写しで開いた Mac も，確認の後に置換できる
- [ ] #2 import で作った復元が期限で外れたときも，今ある通知が出る
<!-- AC:END -->
