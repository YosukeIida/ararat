---
id: TASK-238
title: 乱数の試験で，未送信の編集が残る場面と，Invalid or expired ticket の失敗の原因を決める
status: In Progress
assignee: []
created_date: '2026-12-26T02:34:26Z'
updated_date: '2026-12-26T02:36:15Z'
labels:
  - unit:random-leftovers
dependencies: []
priority: high
ordinal: 244000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-237 のレビュー（reports/pending-moves-review-final.txt の (b)）で見つかった．develop でも同じ頻度で出る．1. 未送信の編集が 1〜2 件残り続ける（混合の乱数の種 130 で，60 回中 6〜8 回）．2. 同期が Invalid or expired ticket で失敗する（種 1014 で，20 回中 7〜10 回）．次の同期で回復するかは未確認．3. まとめ送りの要求か返事を失った後に，動かしたタブを元へ戻すと，相手の移動が消える．道具は data/task214/review-237-mix-fuzz.rs
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 1 と 2 が，製品の不具合か，試験の土台の問題かが決まり，不具合なら直っている
- [ ] #2 3 で相手の移動が残る
<!-- AC:END -->
