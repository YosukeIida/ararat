---
id: TASK-008
title: サイトの操作から全拡張機能の操作を開けるようにする
status: Done
assignee: []
created_date: '2026-12-13T18:05:07Z'
updated_date: '2026-12-13T19:41:12Z'
labels:
  - unit:extgrid
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/sq-all-recommended.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/extgrid-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/extgrid-2.md
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../data/extgrid2-lw-vm-264/run.log
ordinal: 14000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 固定していない拡張機能を呼び出せない．
なぜ: 新たに入れた機能をページから操作できない．
終わり: 全拡張機能のグリッドとインストール通知からの案内を確認する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 C-SQ-7 全拡張機能のグリッドとインストール通知からの案内を確認する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
先に現行の拡張機能の入口と権限の扱いを静的に照合．

feat/extension-grid で実装中．

実装とテスト，日英の記述をレビュー中．

実装とテスト，日英の記述をレビュー中．

feat/extension-grid 6949caa8．fb01e756 上に Swift ff2b4b8d，develop 87c75487 の C 取り込み済み．M2 承認済み．screen-ext-actions+png@windows,urlfield-one,urlfield-two screen-site-controls+png webstore-fixture をお願いします．capture_grid_popup と post_install_text も確認対象です． design の確認と統合待ち．

9zzq は両 OS 25 件合格．popup の描画待ちとフッターの重なりを修正中．

9zzq は各25件成功．画像とフッターの問題を 8fbbc4b6 で修正．manifest と VM 再検査待ち．

9zzsの26.4でscreen-little-window+png@windowsがphase 28，key=falseで1回失敗．9zzuの同じbundleで3回ともphase 40成功．偶発で原因は未確定．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
拡張機能グリッドとインストール案内を実装，両OSで本文と2色を確認．9zzs の別検査の失敗は9zztと9zzuで各3回再現せず（b545ea99）．
<!-- SECTION:FINAL_SUMMARY:END -->
