---
id: TASK-340
title: 'VoiceOver: 回復フレーズの欄で Continue を押した時，Sync の失敗が読み上げられない'
status: Done
assignee: []
created_date: '2026-12-31T08:27:13Z'
updated_date: '2026-12-31T10:22:42Z'
labels: []
dependencies: []
priority: low
ordinal: 346000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 設定の Sync で，回復フレーズの欄に focus がある状態で Continue を押すと，画面には失敗が出るが，VoiceOver は欄だけを読む
なぜ: 失敗した事が，目で見ない利用者に伝わらない
終わり: 失敗の文も読まれる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 欄に focus がある状態の失敗が VoiceOver の字幕に出る
- [x] #2 フレーズの文字が読み上げや記録に出ない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: TASK-338 の VM の確認で見つかった（data/voiceover-vm/）．0.0.22 も同じ．focus が欄の外なら読まれる

2026-12-31: Codex（sync-failure-announce）に出した

2026-12-31: 優先度を上げるだけでは読まれず，欄が有効に戻った後（0.5 秒後）に送る形で読まれた（534757fbd．27.2.1 で 3/3，26.4 で 1/1．data/voiceover-vm/round3-README.md）．Swift の全件が合格し，develop に統合した．0.5 秒で足りない遅い Mac があるかは未確認
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
回復フレーズの欄に focus がある時も，Sync の失敗が VoiceOver で読まれる．入れた文字は読み上げに出ない
<!-- SECTION:FINAL_SUMMARY:END -->
