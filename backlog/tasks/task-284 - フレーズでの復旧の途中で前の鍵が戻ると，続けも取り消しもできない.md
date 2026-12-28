---
id: TASK-284
title: フレーズでの復旧の途中で前の鍵が戻ると，続けも取り消しもできない
status: Done
assignee: []
created_date: '2026-12-27T13:06:29Z'
updated_date: '2026-12-28T15:43:17Z'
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
- [x] #1 続けるか取り消すかのどちらかで進める
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner が Low にも取り組む方針を示した．0.0.15 向けに Codex（recovery-pin-return，medium）に出した．鍵に触るのでレビューを通す

2026-12-28: 直しが届いた（54cb2f853．core 1,393，ffi 217 合格）．Claude（recovery-pin-review，medium）がレビュー中．中継の試験と Swift は親が流す．0.0.15 向け

2026-12-28: 中継を使う復旧の試験 292 件のうち 1 件が不合格（new_group_recovery_after_a_cancelled_rejoin_resumes_after_a_relaunch．取り消した参加の後の，新しいグループへの復旧で，前は断られていた続きが進むようになった）．期待が古いのか後退かを，レビューで見ている

2026-12-28: レビューで止める 1 件（中継の世代かフレーズが変わると，参加していない復旧を取り消せなくなる．前の版ではできた）．鍵，編集，Archive を失う道は無し．落ちた試験は期待が古いだけ．recovery-cancel（Codex medium）が直している

2026-12-28: 取り消しの直しが届いた（dd4285d72．core 1,395，ffi 217 合格）．署名で未参加と分かる時だけ取り消す．確認中（recovery-cancel-check，medium）．中継と Swift は，公開前の検査の後に親が流す

2026-12-28: 確認で止める 1 件（運用者の退役の通知のハッシュが null か不一致だと取り消せない）．recovery-retired（Codex medium）が直している

2026-12-28: 署名つきの退役の通知があれば，参加していない復旧を必ず取り消せる形にした（9e3bfc0b6．core 1,395，ffi 217 合格．確認の案どおりで，親が差分を読んだ）．0.0.15 の束に入れた．残り: 中継の試験（moved_cancel_* ほか），Swift，全 VM

2026-12-28: 0.0.15 の候補（37cdf175d）に入れ，Swift 1,671 件合格．残り: Rust と中継の全件，全 VM（gate062）

2026-12-29: 0.0.15 を Stable に公開した（abd8b0bbd）．Rust 1,623，Swift 1,672，中継 1,182（古い期待の 2 件は試験を直して合格），全 VM（gate063．27 と 26.4 が各 194），更新のデータの検査に合格
<!-- SECTION:NOTES:END -->
