---
id: TASK-269
title: 標準の窓（BrowserView）が前提の Chromium の処理を洗い出し，落ちる物を塞ぐ
status: Done
assignee: []
created_date: '2026-12-27T02:53:38Z'
updated_date: '2026-12-27T16:38:56Z'
labels: []
dependencies: []
priority: medium
ordinal: 275000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: Chromium の一部は BrowserView があると決めて null を確かめない．Ararat の窓では null になり，その操作でアプリごと落ちる．
なぜ: Copy Image（TASK-267）と同じ型の落ち方が，ほかの操作にも残っている．
終わり: 下の一覧の各経路が，落ちないか，届かないと確かめられている．更新で増えた分も検査で見つかる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 空き容量が 2% 未満の時に保存が失敗しても，StoragePressureBubble で落ちない
- [x] #2 Cast 中の動画の remoting の確認と，外部から入れた拡張機能の確認で落ちない，または届かないと確かめる
- [x] #3 固定したタブを閉じる処理（browser_commands.cc の CHECK(browser_view)）に，拡張機能の pinned:true から届くかを確かめる
- [x] #4 BrowserView，ToolbarButtonProvider，SidePanelUI を null の確認なしで使う箇所を一覧にし，Chromium の更新で増えた分を知らせる検査がある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の調査（読んだだけで，再現は未確認）: storage_pressure_bubble_view.cc:47，media_remoting_dialog_view.cc:49，extension_dialog_utils_views.cc:107，browser_commands.cc:1526，memory_saver_bubble_controller.cc:51，browser_commands.cc:2193（リーディングリストへの追加）．落ちないと確かめた物: Cast のダイアログ，QR コード，スポイト，downloads.setUiOptions（どれも null の確認か代わりの経路がある）．企業の管理の設定，Google へのログイン，AI の機能だけが使う箇所は，深く追っていない．

2026-12-27: #1 は VM で試したが未確定（残り約 1.6% で保存は失敗し，落ちなかった．通知の経路に着いた証拠が無い）．copy-toast の調査で見つけた，一覧に無い候補は reports/copy-toast-final.txt の表

2026-12-27: Codex（browserview-gaps）に出した．0.0.12 向け

2026-12-27: 直しが届いた（pstack/browserview-gaps/work，89cb0369．docs/reviews/2026-12-27-browserview-gaps.ja.md に，着く物と着かない物の表）．親が差分を読んだ．エンジンの作り直しと VM の確認が残る．0.0.12 向け

2026-12-27: VM の手の確認は合格（0.0.11 が落ちる 2 ページで落ちない）．toasts も合格．検査 urlfield が phase 61 で時間切れ．peek-ax-redo が原因を見ている

2026-12-27: 検査 urlfield の時間切れは，検査の側を直して（6c981dcc）全項目合格．原因は，ungoogled の block-requests.patch が Google bar の取得の返事を返さず，chrome://new-tab-page/ の読み込み中の表示が終わらないこと

2026-12-28: 0.0.12 で公開した（30536293）．束の全試験（Swift 1,649，中継 1,124，Rust 1,535）と，全 VM（macOS 27 と 26.4，各 194 件）が合格

#1 はコードで直したが，空き容量が 2% 未満の実際の状態で通知が出る所までは，VM で再現できていない
<!-- SECTION:NOTES:END -->
