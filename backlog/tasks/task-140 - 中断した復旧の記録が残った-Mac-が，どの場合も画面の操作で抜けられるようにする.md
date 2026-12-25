---
id: TASK-140
title: 中断した復旧の記録が残った Mac が，どの場合も画面の操作で抜けられるようにする
status: Done
assignee: []
created_date: '2026-12-23T02:41:33Z'
updated_date: '2026-12-25T12:45:25Z'
labels:
  - unit:recovery-record-exits
dependencies:
  - TASK-118
priority: low
ordinal: 146000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Stable の条件（決定 264）．審査 45（reports/syncrecover-review-45.md の 3 と 4）で見つかった，前からある狭い行き止まり 2 つ．どちらも編集は消えない．
1. （先に行う）復旧の途中で DB だけを古い時点へ戻すと，再開が「Invalid sync signature」になり，「Enter New Phrase…」が出ない．フレーズを入れ直せれば復旧する．最初に，ボタンを出す条件の直しだけで済むかと，Cancel Recovery で抜けられるかを調べる（45 では確認していない）．
2. 復旧が中断した記録が残ったまま Keychain を失うと，別のグループには参加できない．「Unknown roster revision」か「Finish the pending recovery first」が出続ける．元のグループには戻れる．記録に元のグループが書かれていないため．本番の中継では，中継の世代を変えたときにしか起きない．
注意: 保存の形を変えて SCHEMA_VERSION を上げるなら，storage.rs の reset の上限を 11 までに固定する直しを一緒に入れる．入れないと，今の版の DB の同期が初期化される（決定 254）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 2 つの場合とも，画面の操作だけで抜けられる
- [x] #2 手元のタブと未送信の編集が残る
- [x] #3 画面に内部の英語のエラーが出ない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 今も起きるかと直し方の調査を子（DeepSeek．読むだけ．recovery-deadends）に渡した

2026-12-25: 調査（DeepSeek，reports/recovery-deadends.txt）: 2 つとも今も起きる．どちらも数行で直せ，保存の形は変えない．実装を子（DeepSeek，recovery-record-exits）に渡した

2026-12-25: 実装が完了（79bf73ef，9c916acb）．中継の試験 131 件が合格．子（Claude）が Swift の試験とレビューをしている
- DeepSeek の実績（15 件目，実装）: 1 回で完了

2026-12-25: develop に統合した．レビュー（reports/recovery-exits-review.txt）で，復旧の記録を捨てて失う物は無し．Swift が build できない誤りと，画面の部品を探す試験の誤りを親が直し，SyncStatusTests 128 件が合格．中継の試験は 131 件が合格（子が流した）
- 残り: freeze の段階の記録が残る場合は，前からある別の行き止まりなので TASK-220 に分けた．中継の応答の署名が不正な時も同じ文が出る（害は案内が事実と合わないことだけ）
<!-- SECTION:NOTES:END -->
