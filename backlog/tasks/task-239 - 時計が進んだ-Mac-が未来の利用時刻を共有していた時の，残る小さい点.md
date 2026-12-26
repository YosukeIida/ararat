---
id: TASK-239
title: 時計が進んだ Mac が未来の利用時刻を共有していた時の，残る小さい点
status: Done
assignee: []
created_date: '2026-12-26T02:44:46Z'
updated_date: '2026-12-26T05:42:14Z'
labels:
  - unit:future-activity
dependencies: []
priority: medium
ordinal: 245000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-234 の最後のレビュー（reports/activity-clock-review-3.txt の A3，A4，B1，B2）で見つかった．どれも，以前に時計の進んだ Mac が未来の時刻を共有していた場合だけ．1. 起動の直後，中継の時刻を得る前に，古い Arc のデータを取り込み直すと，1 時間前に使ったタブが 25 時間前の扱いになり，Archive に入る（戻せる）．2. 共有の未来の時刻が過去になっても，手元の表示の値を見直さない．仕様書 271，277 行の文とずれるが，Archive に入るのは実際に最後に使った時刻のとおり．仕様書の文を直すか，見直すかを決める．3. 中継の試験の same_contents（split_test.rs:778）は，未来だった共有値の時に，手元の値が古いことを広く認めている．今の中継の時刻以下の最大の値と一致することを求める形に狭める
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 1 の再現で，取り込み直した後も Today に残る
- [x] #2 2 の仕様書の文と動作が合う
- [x] #3 3 の照合が狭まり，1 の食い違いを検出できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex，future-activity）が始めた．2 は，20 行以内で見直せなければ仕様書の文を直す

2026-12-26: develop に統合した．core 1,379 件，中継 99 件，乱数 40 種（1099000〜）が合格．2 は製品を直した（15 行．タイマーの前に，今の中継の時刻以下の共有値を見直す．5,000 タブの見込みで 1 分に約 25 ms）
<!-- SECTION:NOTES:END -->
