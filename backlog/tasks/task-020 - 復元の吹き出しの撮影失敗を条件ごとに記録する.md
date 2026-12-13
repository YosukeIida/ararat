---
id: TASK-020
title: 復元の吹き出しの撮影失敗を条件ごとに記録する
status: Done
assignee: []
created_date: '2026-12-13T19:29:37Z'
updated_date: '2026-12-13T19:59:09Z'
labels:
  - unit:restorecapture
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../data/extgrid2-vm-27/exit/screen-keyboard-mainscope.out
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/restorecapture-1.md
ordinal: 26000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 9zzs の macOS 27 で phase 232 の失敗理由を区別できない．
なぜ: 大きさ，位置，窓の取得，撮影が同じエラーになる．
終わり: 判定を保ち，条件ごとの結果を出す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 screen-keyboard-mainscope の phase 232 で失敗した条件を .out で区別できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
検査の phase 232 の判定結果を記録する．

9zzs の27はphase 232で1回失敗．9zztは同じbundleで3回ともphase 35合格．原因未確定．

phase 232 の診断変更をレビュー中．

test/restore-capture fce18935（c3b9a7e5 追従）承認済み．screen-keyboard-mainscope の restore_bubble_capture に phase 232 各条件を記録，判定は維持．9zzsの両件はTASK-020，008にも記録済み． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
phase 232の検査で未試行と失敗を区別．9zzwで両OS各2回合格し，状態と5条件を確認．旧失敗の条件は未確定（f3258591）．
<!-- SECTION:FINAL_SUMMARY:END -->
