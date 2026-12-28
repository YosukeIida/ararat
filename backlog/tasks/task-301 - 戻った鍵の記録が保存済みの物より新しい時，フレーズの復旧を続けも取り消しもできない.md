---
id: TASK-301
title: 戻った鍵の記録が保存済みの物より新しい時，フレーズの復旧を続けも取り消しもできない
status: In Progress
assignee: []
created_date: '2026-12-28T03:24:58Z'
updated_date: '2026-12-28T11:41:54Z'
labels: []
dependencies:
  - TASK-284
priority: medium
ordinal: 307000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-284 のレビュー（reports/recovery-pin-review-final.txt）で見つかった．前からある．戻った pin が，保存済みの anchor より新しい時に行き止まりになる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 続けるか取り消すかのどちらかで進める，または次にすることが画面で分かる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: TASK-284 の確認（reports/recovery-cancel-check-final.txt）から足す: 鍵の無い移行先で復旧を始めた後，(1) 退役の通知なしで中継の世代が変わった時，(2) 中継が通知なしで消えた時は，取り消せない．どちらもまれ．0.0.14 までは取り消せたが，確定済みの候補を取り消した事にする道があった

2026-12-28: owner の承認で Medium．Codex（recovery-newer-pin，medium）に出した．統合の前に別の系統のレビューを付ける．0.0.15 には入れない

2026-12-28: 直しが届いた（recovery-newer-pin，315bd5bb1．Rust 1,621 件合格）．安全に取り消せる証拠が無い時は取り消しを許さず，次にする事を案内する．親が差分を読んだ．「contact support」は窓口が無いので直す．別の系統のレビュー中（recovery-newer-pin-review，Claude medium）
<!-- SECTION:NOTES:END -->
