---
id: TASK-011
title: Arc の取り込みを選択から始め，完了報告を再表示する
status: Done
assignee: []
created_date: '2026-12-13T18:05:07Z'
updated_date: '2026-12-13T20:35:04Z'
labels:
  - unit:importflow
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/sq-all-recommended.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/importflow-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/importflow-2.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/importflow-review-3.md
ordinal: 17000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 入口が長く，閉じると結果を見失う．
なぜ: 取り込めた内容と対処が分からない．
終わり: 両入口を短縮し，閉じた後の報告と警告，未起動時の案内を検査する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 F-SQ-1〜4 両入口を短縮し，閉じた後の報告と警告，未起動時の案内を検査する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
取り込みの2つの入口と非表示後の報告に関する実装箇所と検査を確認中．

fix/import-flow で実装中．

実装とテスト，日英の記述をレビュー中．

fix/import-flow を今 push しました（b68e7c99，develop b72fdb8e 取り込み済み）．先ほどは検査名の先行連絡でした．判定には opener_closed_browser_data も加えました． design の確認と統合待ち．

9zzy 27 の再表示判定は一度成功し，撮影の再試行で上書きされた．撮影と再表示の段階を分け，同じ条件で再検査する．

fix/import-flow 94854797 を push 済み．検査だけ変更し phase 7 は再表示，16 は撮影．修正前失敗→修正後成功，関連29件合格．両 OS 同じ extras で hidden_done_reopen=true が1回，画像9枚を確認してください．差分の再レビューも行います． design の確認と統合待ち．

9zzy の26.4だけで profiledelete-live-restart の送信許可の事前確認が false．ProfileDeleteCheck.swift:324 は設定の Install 操作の前に CGPreflightPostEventAccess を読む．同じ回の他5件と9zzzbの両 OS で true．一時的な失敗の原因は未確定．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
確認画面の撮影と再表示を分け，9zzzb の両 OS 各33件で非表示中の処理と再表示を確認（dee6e141）．
<!-- SECTION:FINAL_SUMMARY:END -->
