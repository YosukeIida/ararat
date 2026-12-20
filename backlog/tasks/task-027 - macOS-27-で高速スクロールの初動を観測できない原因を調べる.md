---
id: TASK-027
title: macOS 27 で高速スクロールの初動を観測できない原因を調べる
status: Done
assignee: []
created_date: '2026-12-14T06:40:41Z'
updated_date: '2026-12-14T08:13:35Z'
labels:
  - unit:wheel007
dependencies: []
references:
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/wheel007-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/data/../reports/wheel007-2.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/wheel007-3.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/data/../reports/wheel007-vm.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/wheel007-4.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/wheel007-5.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/data/../reports/wheel007-6.md
ordinal: 33000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 9zzzj と9zzzk の quick 2回目を両 OS の対照と比較し，初動の観測不足と描画の異常を区別する．不足する証拠と次の検査を明記する．
- [x] #2 検査のフラグ下だけで応答終了とコールバック入口の主スレッドのCPU時間とrun loop modeを記録し，判定と製品動作を保つ．
- [x] #3 応答前から主のスレッド状態を調べ，待機と実行可能を分ける．追加計測は明示した診断時だけに限る．
- [x] #4 明示した診断で自プロセスの主スレッドの待機時の呼び出し元を確認する．
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
27 の quick 2回目の最初の主 slot は34.630 / 32.463 ms．両実行とも補助標本は外側の transaction があり不採用．同じ 27 で Preview.19 と develop を比較予定．

Preview.19 はゲストの署名条件を満たさず測定0件．9zzzm の develop の各回の時刻から観測と実表示を切り分ける．

9zzzm で12切替中4件は応答後の主スレッドの記録に21.402〜30.335 msの空白があり，他8件は最長6.746 ms．画面収録の欠測があり実表示は未確定．

応答終了と主スレッドの入口で wall_s，cpu_s，run_loop_mode を記録する変更を検査中．

9zzzm は追加診断で公開ゲートには算入しない．9zzzj と9zzzk で quick が2回続けて判定不能のため不合格のまま．

TASK-027 investigate/wheel-onset-007 89d6ba79（2397f27b上）push済，承認・テスト・ビルド合格．27で screen-space-wheel-motion-quick 2回とslowをお願いします．既存の検査フラグ下だけで記録し，ゲート実行にも同フラグが付きます． design の確認と統合待ち．

9zzzo は不能5件中4件が応答後ほぼCPU外，1件は応答前のタイマー区間に12.20 ms．追加計測は +scheduler のみ．

89d6ba79 に追加する診断のレビュー．最初の70 msだけを独立に採取し，標本の間隔も記録．

TASK-027 21505d3e push済み．27 quick+scheduler 2回，slow+scheduler をお願いします．承認済み，全体テスト後に期限外の標本を除外し対象2件を再合格．通常ゲートで標本は取りません． design の確認と統合待ち．

9zzzp の長い空白4件は32標本すべて WAITING．応答前の2件は混在．最大間隔6.81 ms．通常ゲートの負荷を避けるため追加計測は +scheduler 限定で維持する．

自プロセス内の待機時スタック採取をレビュー．

TASK-027 bd5e1eef push済み．同じ27 quick+scheduler 2回とslow+scheduler をお願いします．ホスト36回で停止〜再開7.50〜64.75 µs，レビューの日英訂正済み，ビルドとテスト合格． design の確認と統合待ち．

9zzzq の不能5切替で14標本全件が NSWindow encodeRestorableStateWithCoder: 内の SLSWindowServerClientSpaceCopyName からの mach_msg2_trap．合格 slow 4 でも1件．診断は VM 枝のみ．詳細は wheel007-vm.md．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
9zzzq の14点で WindowServer の同期応答待ちを観測．9zzzr で保存した全7件は isRestorable=false の主窓．対処と再検査は TASK-029．診断は VM 専用の枝に限り develop に統合しない．
<!-- SECTION:FINAL_SUMMARY:END -->
