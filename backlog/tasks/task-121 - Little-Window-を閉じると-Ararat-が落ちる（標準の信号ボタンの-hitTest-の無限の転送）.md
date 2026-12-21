---
id: TASK-121
title: Little Window を閉じると Ararat が落ちる（標準の信号ボタンの hitTest の無限の転送）
status: Done
assignee: []
created_date: '2026-12-21T21:47:51Z'
updated_date: '2026-12-21T22:19:44Z'
labels: []
dependencies: []
priority: high
ordinal: 127000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
オーナーの報告（2026-12-22，Stable 0.0.8）．Little Window の上のバー（PopupBarView）とサイドバーの container が，信号ボタンの位置の hitTest に標準のボタン自身を返す．ボタンが処理しないイベントを AppKit のタイトルバーが下の content の hitTest の結果に転送し，同じボタンが返るので無限に繰り返してスタックが尽きる．Little Window には 0ec5cbb4 で入り，サイドバー側は以前からある．修正は design（worktree buttonloop，branch fix/window-button-loop，73bf77d7，基点 origin/main af4985ba）．統合先は main，その後 main を develop へ．main への merge と公開は，オーナーの承認を得てから design が行う（design-to-orch-buttonloop-99.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Little Window を閉じても，信号ボタンの上で cursorUpdate・drag・無効なボタンの press が起きても落ちない
- [x] #2 標準のボタンやタイトルバー側の view を content の hitTest から返す所がほかに無い
- [ ] #3 無効なボタンと sheet の表示中のクリックの動作が変わらない
- [x] #4 design の VM 確認で，実際のアプリが落ちない
- [x] #5 main に入り，main が develop に統合されている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-22: design の VM 確認（macOS 27.2.1）．実際のポインタで Little Window を開閉すると，配布版 0.0.8 は 2 回とも落ち，スタックはオーナーの報告と同じ．修正版（73bf77d7）は 10 回続けて落ちず，zoom ボタンも動いた（reports/buttonloop-vm/）．審査は review-2 が実行中．

2026-12-22: review-2 が承認（buttonloop-review-1.md），must-fix なし．標準のボタンを hitTest から返す所はほかに無い．should-fix: SidebarContainerView の pressButton を外しても試験が失敗しない（同じ試験を両方の view で流す）．sheet の表示中，ホバー，AXPress，押したまま外で離す操作は未確認で，VM で見る．

2026-12-22: 審査の should-fix 1 を直した（27baa424，試験だけ）．VM の追加の確認（macOS 27.2.1）: 下端 1 pt と 2 pt のクリック，背面の 1 クリック（3 回中 3 回），押したまま外で離す，⌘W，ホバー，緑のボタンの長押し，全画面に入る操作が正常で，クラッシュは 0 件．未確認: sheet の表示中，AXPress，プライベートのポップアップ，macOS 15．main への統合と Stable 0.0.9 はオーナーの承認待ち．

2026-12-22: オーナーが Stable 0.0.9 の公開を承認．main に統合（33fb1243）．design が release.sh を実行中．公開の確認と，main から develop への統合の後に Done にする．

2026-12-22: Stable 0.0.9 を公開（v0.0.9 = 33fb1243）．develop に取り込み済み（28870eba）．#3 は，無効なボタンは probe と試験で確認したが，sheet の表示中の操作は VM で確認できていないため，チェックを付けていない．AXPress，プライベートのポップアップ，macOS 15 も未確認．
<!-- SECTION:NOTES:END -->
