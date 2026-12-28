---
id: TASK-301
title: 戻った鍵の記録が保存済みの物より新しい時，フレーズの復旧を続けも取り消しもできない
status: Done
assignee: []
created_date: '2026-12-28T03:24:58Z'
updated_date: '2026-12-28T21:25:21Z'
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
- [x] #1 続けるか取り消すかのどちらかで進める，または次にすることが画面で分かる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: TASK-284 の確認（reports/recovery-cancel-check-final.txt）から足す: 鍵の無い移行先で復旧を始めた後，(1) 退役の通知なしで中継の世代が変わった時，(2) 中継が通知なしで消えた時は，取り消せない．どちらもまれ．0.0.14 までは取り消せたが，確定済みの候補を取り消した事にする道があった

2026-12-28: owner の承認で Medium．Codex（recovery-newer-pin，medium）に出した．統合の前に別の系統のレビューを付ける．0.0.15 には入れない

2026-12-28: 直しが届いた（recovery-newer-pin，315bd5bb1．Rust 1,621 件合格）．安全に取り消せる証拠が無い時は取り消しを許さず，次にする事を案内する．親が差分を読んだ．「contact support」は窓口が無いので直す．別の系統のレビュー中（recovery-newer-pin-review，Claude medium）

2026-12-28: レビューの止める指摘 2 件: 正しい退役通知が出ても復旧から抜けられない段階がある，窓口の無い「contact support」．Codex（recovery-retired-exit，medium）が直している．鍵とデータを失う変更は無し，中継の 5 件と recovery_commit の 17 件は合格．新しい pin から取り消す道は TASK-304 に分けた

2026-12-28: 2 件の直しが届いた（recovery-retired-exit，f76d73293．Rust 1,622 件合格）．正しい退役の通知で，どの段階からも抜けられる．案内先は GitHub の issue．短い確認と中継の 7 件を recovery-exit-check（Claude medium）が見ている

2026-12-29: 確認（recovery-exit-check）: 鍵とデータを失う変更は無し，前の指摘 2 件は閉じた，moved_* の 6 件は合格．残り: 古い期待の試験 1 件，退役の後の案内の文，拒否の試験 2 つ → recovery-exit-finish（Codex medium）．承認待ちの間の退役は TASK-306 に分けた

2026-12-29: 仕上げ（ad5546118）を 0.0.16 の束に入れた．中継の 7 件と Swift 全件を流している

2026-12-29: 0.0.16 の束（9bdaa0d76）で Swift 1,676 件と，中継の 7 件（moved_* と orphan_phrase_lost_plan_conflict）が合格．残り: 0.0.16 の全検査

2026-12-29: 0.0.16 で公開（Stable，fc15b1366，build 202612282112，全検査 gate066 合格）
<!-- SECTION:NOTES:END -->
