---
id: TASK-029
title: Ararat の各窓で AppKit の状態復元を無効にし，独自の復元を確かめる
status: Done
assignee: []
created_date: '2026-12-14T07:48:15Z'
updated_date: '2026-12-14T08:42:12Z'
labels:
  - unit:norestoration
dependencies: []
references:
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/norestoration-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/norestoration-vm.md
ordinal: 35000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 通常窓，設定，Little Window，popup の isRestorable が false であることを検査する．
- [x] #2 27 の両速度で復元の待ちが消え，両 OS で終了と独自復元の検査が通る．別経路の題名の待ちは TASK-030 に記録する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
製品 fix/no-appkit-restoration d5ff6a95（77ca1cce上），VM専用 investigate/wheel-onset-007 8c8e1427 を push 済み．27 の +scheduler は後者で scheduler.window_encodes を記録．両OSの exit と独自復元もお願いします．レビュー必須なし． design の確認と統合待ち．

9zzzr は7回の保存すべてで NativeWidgetMacNSWindow の番号が host と主窓に一致し，isRestorable=false．直接保存を抑える patch を design が承認．

fix/no-appkit-restoration e03c8cb5 push済み．予約と実行と遅延の3か所で false なら保存せず，原本に適用確認・レビュー合格．manifest の SHA が届き次第 8c8e1427 と合わせます． design の確認と統合待ち．

Swift のみ d5ff6a95 は両 OS で終了・復元24件合格．engine 変更 e03c8cb5 の再検証待ち．

9zzzs で製品5e9db54c は両 OS 各24件に合格．診断15fa07aa は全8切替で保存0．quick 1回目の先頭のみ題名変更の fence で判定不能，2回目と slow は合格．残件は TASK-030．

design が 36f7b849 に統合し，題名更新の待ちを別単位に指定したため，旧条件2の初動判定は TASK-030 に移した．ゲート条件は変更していない．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
36f7b849 で統合．復元の保存待ちは消え，両 OS 各24件合格．題名の待ちによる判定不能1件は TASK-030 へ．
<!-- SECTION:FINAL_SUMMARY:END -->
