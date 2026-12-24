---
id: TASK-190
title: 終了の途中に，まれにクラッシュする（c2-quit-multiple で 1 回）
status: Done
assignee: []
created_date: '2026-12-24T14:40:47Z'
updated_date: '2026-12-24T20:28:48Z'
labels: []
dependencies: []
priority: high
ordinal: 196000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
複数の窓の終了の確認に 3 つとも答えた後，終了の処理の途中で止まった（SIGTRAP）．2026-12-24，gate026（91eda417，macOS 27）の c2-quit-multiple で 1 回．

- スタックは残っていない．
- 直前に「Must be called on Chrome_UIThread」の記録がある．同じ記録は 0.0.11-preview.1 の gate025 の同じ項目にもあり，その時は正常に終わった．
- 再現しない: 単独 60 回，新しい VM でのマトリクス 3 回，CPU 負荷の下で c1 と c2 を 60 回ずつ．
- 021802a4 からの engine の差分に，停止への直接の経路は見つからない．候補の関数は reports/quit-trap-1.md．
- 今後の VM の試験は，design/vm-crash.sh がクラッシュレポートを自動で回収する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 止まった関数を，クラッシュレポートのスタックで特定している
- [x] #2 原因を直し，再現の条件で起きないことを確かめている．再現できない時は，次の Preview の前に，それまでの gate の結果で扱いを決めている
- [ ] #3 止まった時に，直前の編集が DB に残ることを確かめている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: スタックを取得（reports/quit-trap-2，exit 133）．
- 窓の EngineAdapter の最後の参照が，保存用のキュー Ararat.workspace で解放された．
- その中で画面の部品（ARWindowHost の view）が壊され，メインスレッドの検査で止まった．
- 最後の参照を持つ block は未特定．直しは，解放が必ずメインスレッドで起きるようにする．

負荷の下の c2 の不合格 2 件は製品の不具合ではない（1 件はキーチェーンの許可の画面，1 件は closing の通知の重複）．次は VM で負荷 120 回，終了時間，private の手の確認

負荷 120 回のうち 25 回が不合格．最初の不合格は，親がホストで別の build を始めた直後．条件が壊れたので判定に使わず，ホストを静かにして流し直している（data/quitstay-load2，quitstay-time2）

2026-12-25: develop に統合した（617b9a0b）．
- VM 27 と 26 で 57 項目ずつ合格．負荷の下で 120 回，不合格もクラッシュレポートも 0．
- private の窓が開いている時，閉じた直後，private だけの時の終了も手で確認した．
- #3 は未確認: 原因を直したため，止まる状態を作れない．
<!-- SECTION:NOTES:END -->
