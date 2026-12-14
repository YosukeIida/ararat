---
id: TASK-007
title: 未確認のダウンロード結果を Library ボタンに表示する
status: Done
assignee: []
created_date: '2026-12-13T18:05:06Z'
updated_date: '2026-12-13T19:02:49Z'
labels:
  - unit:downloadresults
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/sq-all-recommended.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/downloadresults-1.md
ordinal: 13000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 完了，失敗，ブロックの印がない．
なぜ: 結果を見逃す．
終わり: 一覧を開くまで未確認の印が残り，開くと消える．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 C-SQ-6 一覧を開くまで未確認の印が残り，開くと消える．
- [x] #2 同じプロファイルの全窓で既読を共有し，別プロファイルと通常と非公開の間では分ける．再起動後は印を表示しない．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
fix/download-results で実装中．

既読の範囲をdesignが承認，複数窓の挙動を検査中．

実装とテスト，日英の記述をレビュー中．

fix/download-results 0610d3b4 レビュー承認，Swift 1248件成功．両 OS の screen-downloads+png，private-downloads をお願いします．completion_mark，failure_mark，profile_return と2枚の印を確認．phase 10 で印が無ければ一覧の閉鎖と競合の可能性あり． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
9zzp 両OS24件合格．完了・中断と一覧表示での消灯，プロファイル分離を確認．ブロックは合成入力のみ（94d52d92）．
<!-- SECTION:FINAL_SUMMARY:END -->
