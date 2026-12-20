---
id: TASK-030
title: スペース切替の初動と窓の題名の更新を切り分ける
status: Done
assignee: []
created_date: '2026-12-14T08:36:30Z'
updated_date: '2026-12-14T10:51:35Z'
labels:
  - unit:wheeltitle
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/data/../reports/norestoration-vm.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/wheeltitle-1.md
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/data/../reports/wheeltitle-vm.md
ordinal: 36000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 同じタイトルの再設定が NSWindow に届く経路と既存の重複除去を照合する．
- [x] #2 変更時の初回描画後への延期を検討し，最新の題名と切替操作を保つ．
- [x] #3 27 の quick と slow で題名変更に伴う初動の判定不能を再確認し，公開ゲートの結果を記録する．
- [x] #4 確定後の窓の題名，Window メニューと Mission Control の参照元に古い値を残さない．27 で初回描画までの setTitle の fence を確認する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
9zzzs quick 1-1 の応答前4点で Runtime.updatePageVisibility → NSWindow _dosetTitle → _WMWindow setTitle → _CASCreateFencePort．WidgetDelegate::SetTitle と NativeWidgetMacNSWindowHost::SetWindowTitle は同一値を除外済み．ゲートの結果を見て design が優先度を決める．

製品 fix/defer-space-window-title dedd2556，診断専用 400a983f push済み．レビュー必須なし，直列・ビルド合格．27で quick+scheduler 2回と slow+scheduler をお願いします．.out の window_title と .err の title-refresh も照合します． design の確認と統合待ち．

9zzzu で全8切替の初回 slot 前に setTitle の待ちなし．終了時の題名は WindowServer と Window メニューも一致．初回 quick は AppKit の flush 待ちで判定不能，再実行と slow は合格．製品の9zzzy待ち．

9zzzy 製品 dedd2556 は両 OS の24件すべて初回合格．4実行で窓名と Window メニューと WindowServer が一致．全検査は統合後に確認する．

製品 dedd2556 は a826fffb で develop に統合．残る確認はフルゲート．

9zzzzc（develop 3a16ac66，a826fffb を含む）の全検査で，27 と 26.4 の wheel quick，slow が初回合格．判定不能なし．題名は4実行とも native，server，menu，space が一致．ゲート全体は commandbar などで不合格だが wheel は無関係．reports/wheeltitle-vm.md
<!-- SECTION:NOTES:END -->
