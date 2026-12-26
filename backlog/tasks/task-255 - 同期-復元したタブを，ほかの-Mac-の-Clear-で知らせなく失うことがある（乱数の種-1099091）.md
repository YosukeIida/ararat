---
id: TASK-255
title: '同期: 復元したタブを，ほかの Mac の Clear で知らせなく失うことがある（乱数の種 1099091）'
status: Done
assignee: []
created_date: '2026-12-26T08:16:22Z'
updated_date: '2026-12-26T10:27:31Z'
labels:
  - unit:lost-restore
dependencies: []
priority: high
ordinal: 261000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
preview.5 の候補（4a79fd50）の乱数の試験で見つかった．Mac A が Archive のタブを開いて復元し，それを知らない Mac B が Clear で消した後，A がタブを失い，通知も作り直しも無い（split_test.rs:1621）．同じ種で 6 回中 2 回起きる．記録は data/lost-restore/．preview.4 でも起きるかは未確認．preview.5 の公開を止める
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 原因が分かり，いつの変更から起きるかが分かっている
- [x] #2 復元したタブが，残るか，通知されるか，作り直される
- [x] #3 種 1099091 を 40 回流して 0 回の失敗
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 原因と直しが届いた（lost-restore，17f96fac，reports/lost-restore-final.txt）．送信前の「しまう」と「戻す」が打ち消し合い，復元が送られないか，送信が Clear に負けても通知されない．公開中の preview.4 でも，操作を固定した試験で起きる．種 1099091 は 40 回中 0 回の失敗．Codex がレビュー中

2026-12-26: レビューで止まった（reports/lost-restore-review-final.txt）．改名して元に戻しただけのタブも復元と誤認し，ほかの Mac の Clear と 1 件削除から外れて残る．印の付け方を lost-restore-2（Claude）が直す

2026-12-26: 直し直しが届いた（lost-restore-2，f9d99efe，reports/lost-restore-2-final.txt）．復元の操作そのものを待ち行列に残す形．製品は +22/-6 行．中継 305 件と乱数 80 回が合格．Codex がレビュー中（lost-restore-2-review）

2026-12-26: develop に統合した．2 回目のレビューは止める指摘 0 件（reports/lost-restore-2-review-final.txt）．種 1099091 は 40 回中 0 回の失敗．残り（低い）: Mac の時計が 1970 年の最初の 1 分を指す時だけ，復元の印と実際の利用時刻が混ざり，誤った通知か，通知なしの消失が起きる．前からある動作: 復元して再びしまったタブは，ほかの Mac の未送信の Clear から外れて残る
<!-- SECTION:NOTES:END -->
