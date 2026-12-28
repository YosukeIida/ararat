---
id: TASK-298
title: 共有に戻す操作の小さい残り（TASK-287 の確認から）
status: In Progress
assignee: []
created_date: '2026-12-28T01:50:55Z'
updated_date: '2026-12-28T02:47:04Z'
labels: []
dependencies:
  - TASK-287
priority: low
ordinal: 304000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-287 の確認（reports/local-only-check-final.txt）で見つかった，急がない 2 件．(1) Little Window の行き先を既定値に戻すと，設定が Only on This Mac の一覧から消えるのに除外は残り，画面から戻せない．(2) ほかの Mac が変えた名前を，共有に戻す操作が上書きすることが，確認の画面に出ない．ほかに，行の右クリックの keptHere が保存の処理の完了をメインスレッドで待つ遅れを測っていない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 3 つとも，直すか，直さない理由が書かれている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner が Low にも取り組む方針を示した．0.0.15 向けに Codex（sharing-leftovers，medium）に出した
<!-- SECTION:NOTES:END -->
