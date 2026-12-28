---
id: TASK-252
title: 同期の画面の小さい見た目（参加の確認中の古い文，Space の並び，原因の分からない Pairing failed）
status: Done
assignee: []
created_date: '2026-12-26T06:29:06Z'
updated_date: '2026-12-27T16:38:55Z'
labels: []
dependencies: []
priority: low
ordinal: 258000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-164 の VM の確認で気になった点．1. フレーズでの参加の確認中も，上に「Sync can’t continue on this Mac」が残る（3-02）．2. 参加の後，Work の Space が並びの先頭から最後へ移った．3. ペアリングが 1 回「Pairing failed」で止まり，招待を作り直すと進んだ（2-04b）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 1 で，確認中は今の状態の文だけが出る
- [x] #2 2 が決まりどおりかが分かっている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: develop に統合した．合わせた形でコア 1,297，ffi 204，中継 1,108，Swift 1,617 件が合格

2026-12-27: 残りは #2（再参加で Work の Space が最後へ移る．align_orders と再参加の試験）．根拠: reports/board-triage-final.txt

2026-12-27: #2 を再現して直した（pstack/sync-leftovers/work，de04369d）．並び順の値が同じ Space の順を，元の ID で決める．残り: レビュー

2026-12-27: レビュー合格．0.0.12 の束に入れた．残り: 束の全試験

2026-12-28: 0.0.12 で公開した（30536293）．束の全試験（Swift 1,649，中継 1,124，Rust 1,535）と，全 VM（macOS 27 と 26.4，各 194 件）が合格
<!-- SECTION:NOTES:END -->
