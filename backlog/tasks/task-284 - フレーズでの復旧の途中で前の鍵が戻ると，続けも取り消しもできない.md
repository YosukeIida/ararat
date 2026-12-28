---
id: TASK-284
title: フレーズでの復旧の途中で前の鍵が戻ると，続けも取り消しもできない
status: In Progress
assignee: []
created_date: '2026-12-27T13:06:29Z'
updated_date: '2026-12-28T03:12:01Z'
labels: []
dependencies: []
priority: low
ordinal: 290000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-141 のレビューで見つかった．前からある．鍵と編集は消えない．pin が戻ると resume_recovery が導入済みと判定し，取り消しも拒否される．直すには，復旧の候補が中継で確定したかを確かめて，取り消せるかを決める必要がある（reports/sync-setup-review-final.txt，sync-setup-fix-final.txt）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 続けるか取り消すかのどちらかで進める
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner が Low にも取り組む方針を示した．0.0.15 向けに Codex（recovery-pin-return，medium）に出した．鍵に触るのでレビューを通す

2026-12-28: 直しが届いた（54cb2f853．core 1,393，ffi 217 合格）．Claude（recovery-pin-review，medium）がレビュー中．中継の試験と Swift は親が流す．0.0.15 向け
<!-- SECTION:NOTES:END -->
