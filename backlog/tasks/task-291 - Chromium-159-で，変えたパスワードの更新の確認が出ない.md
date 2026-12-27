---
id: TASK-291
title: Chromium 159 で，変えたパスワードの更新の確認が出ない
status: Done
assignee: []
created_date: '2026-12-27T18:28:38Z'
updated_date: '2026-12-27T20:30:03Z'
labels: []
dependencies: []
priority: high
ordinal: 297000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.13 の候補（159.0.8154.113）の VM の検査 screen-password-prompt が，update の段で 5 回中 5 回落ちた（26.4 で 4 回，27 で 1 回）．保存済みの利用者名で別のパスワードを送ると，ログイン成功の後の判定が ask=0 update=0 になり，確認が出ない．158（0.0.12）では出る．最初の保存の確認は出る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 原因が分かっている
- [x] #2 変えたパスワードで，更新の確認が出る（C1，C2，26.4，27）
- [x] #3 保存済みと同じパスワードでは出ない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Claude（password-update-159）に出した．0.0.13 の公開を止める

2026-12-28: 製品の問題ではなかった．検査が execCommand で文字を入れていて，159 はそれを利用者の入力として扱わない（上流の意図した変更）．キーで入れた時の更新の確認は 158 と 159 で同じ（headless の実物で比較）．検査の入れ方を直した（c204d7f2）．残り: VM の password-prompt（26.4，27，C1，C2）

2026-12-28: 直した検査が VM で合格（26.4 と 27，C1 と C2）．製品の動きは 158 と同じ
<!-- SECTION:NOTES:END -->
