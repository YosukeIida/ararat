---
id: TASK-321
title: 復旧の取り消しの途中で止まり，さらに DB だけを復旧前に戻すと，Cancel Recovery が完了しない
status: In Progress
assignee: []
created_date: '2026-12-29T04:31:51Z'
updated_date: '2026-12-29T18:07:06Z'
labels: []
dependencies: []
priority: low
ordinal: 327000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-313 の最後のレビュー（reports/low-fixes-final-review-final.txt）で見つかった，前からある行き止まり．計画に removed を保存した直後に止まり，DB だけを戻すと，finish_removal が Recovery already installed で失敗する（recovery_commit.rs:567，session/recovery.rs:420）．鍵とデータは失わない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 この状態から Cancel Recovery が完了する．退役を検証できない時は鍵と計画を残す
<!-- AC:END -->
