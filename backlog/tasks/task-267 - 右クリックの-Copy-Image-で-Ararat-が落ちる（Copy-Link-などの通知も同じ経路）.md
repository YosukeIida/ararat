---
id: TASK-267
title: 右クリックの Copy Image で Ararat が落ちる（Copy Link などの通知も同じ経路）
status: Done
assignee: []
created_date: '2026-12-27T02:49:03Z'
updated_date: '2026-12-27T07:56:40Z'
labels: []
dependencies: []
priority: high
ordinal: 273000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 画像の右クリックで Copy Image を選ぶとアプリ全体が落ちる（0.0.10，macOS 27.2.1，2026-12-27 11:46）．Chromium がコピー完了の通知を出そうとし，Ararat の窓には表示先の View が無いため CHECK で止まる．
なぜ: 日常の操作で全部の窓が落ちる．修正の patch は develop にも無い．
終わり: 右クリックのコピー操作で落ちず，コピーもできる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Copy Image を選んでも落ちず，画像を別のアプリに貼り付けられる
- [x] #2 Copy Link，Copy Video Frame，Copy Link to Highlight でも落ちず，続けて 2 回選んでも動く
- [x] #3 通常の窓，プライベートの窓，Little Window，Peek で上の操作を試す検査がある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の調査: 落ちた場所は RenderViewContextMenu::ExecCopyImageAt（render_view_context_menu.cc:5503）→ ToastController::MaybeShowToast → ShowToast → CreateToast（toast_controller.cc:340）の CHECK_IS_TEST．GetAnchorView が null．行番号は，配布版の命令列を今の build の dSYM と照合して得た．Copy Image 以外はコードを読んだ推定で，再現は未確認．直しは呼び出し元ごとではなく ToastController の入口で，表示先が無ければ状態を変えずに false を返すのが候補（CreateToast だけで return すると currently_showing_toast_id_ が残り，次の通知が待ち行列に溜まる）．

2026-12-27: 今の Chromium の toast_controller.cc で，MaybeShowToast から CreateToast の CHECK_IS_TEST まで，記録どおりの経路を確認した．直しは Codex（copy-toast）．265 とエンジンの build をまとめ，次の Preview（preview.7）と 0.0.11 に入れる

2026-12-27: 自動サインインの通知（OnAutoSignin → ShowAutoSignInToast → MaybeShowToast）も範囲に加えた

2026-12-27: preview.6 の候補で再現した（data/crash-repro/result.md）．通常，プライベート，Peek で 4 つのコピーが全部落ちる．Little Window では落ちない．直しは 6db167fa

2026-12-27: VM で 4 種 × 4 窓 × 2 回とも落ちず，貼り付けできた（data/gate035-hand/result.md の 2）．最終候補（pstack/easy-sync-review/work）に入っている．Swift 1,629 件合格．中継の全件と VM の確認中で，合格したら 0.0.11-preview.7 と 0.0.11 に入る

2026-12-27: 自動の検査 copy-menu（33 件，C1/C2）と全 VM に合格し，develop に統合した
<!-- SECTION:NOTES:END -->
