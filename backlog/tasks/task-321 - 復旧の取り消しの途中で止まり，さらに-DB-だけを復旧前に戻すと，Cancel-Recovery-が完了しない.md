---
id: TASK-321
title: 復旧の取り消しの途中で止まり，さらに DB だけを復旧前に戻すと，Cancel Recovery が完了しない
status: Done
assignee: []
created_date: '2026-12-29T04:31:51Z'
updated_date: '2026-12-29T22:39:07Z'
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
- [x] #1 この状態から Cancel Recovery が完了する．退役を検証できない時は鍵と計画を残す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
1 行の直し（75f9e599f）は，グループが退役済みの時しか抜けられないとレビューで分かった（reports/cancel-recovery-review-final.txt）．除外は署名済みの名簿で検証した後にだけ保存され，外された鍵は再登録できないので，条件を「除外も退役も検証できない時は，鍵と計画を残す」に改めて直し直す（cancel-recovery-removed）

直し直した（d865d84a5，試験 15c40cde0）．除外を署名済みの名簿で検証済みなら，グループが残っていても Cancel と Resume のどちらでも抜けられる．レビュー 2 回目（reports/cancel-recovery-review-2-final.txt）合格，中継の復旧の試験 175 件合格．pstack/batch-021/work に合流

実際のアプリでの確認に合格（0.0.21 の候補，reports/upgrade-0021-final.txt．321 は中継の試験で確認）

2026-12-30: 0.0.21 Preview（v0.0.21-preview.1）で公開した
<!-- SECTION:NOTES:END -->
