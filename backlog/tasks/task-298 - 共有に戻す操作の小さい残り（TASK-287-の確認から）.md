---
id: TASK-298
title: 共有に戻す操作の小さい残り（TASK-287 の確認から）
status: Done
assignee: []
created_date: '2026-12-28T01:50:55Z'
updated_date: '2026-12-28T15:43:17Z'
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
- [x] #1 3 つとも，直すか，直さない理由が書かれている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: owner が Low にも取り組む方針を示した．0.0.15 向けに Codex（sharing-leftovers，medium）に出した

2026-12-28: 直しが届いた（ad5264193＋親の手直し）．core 1,395 合格．0.0.15 の束（batch-015）に入れた．右クリックの待ちは，保存が重い時に 77 ms（最大 161）→ 0.3 ms．残り: Swift，中継，全 VM

2026-12-28: 0.0.15 の候補（37cdf175d）に入れ，Swift 1,671 件合格．残り: Rust と中継の全件，全 VM（gate062）

2026-12-29: 0.0.15 を Stable に公開した（abd8b0bbd）．Rust 1,623，Swift 1,672，中継 1,182（古い期待の 2 件は試験を直して合格），全 VM（gate063．27 と 26.4 が各 194），更新のデータの検査に合格
<!-- SECTION:NOTES:END -->
