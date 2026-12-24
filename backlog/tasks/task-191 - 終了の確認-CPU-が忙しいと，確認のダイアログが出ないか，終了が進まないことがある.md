---
id: TASK-191
title: '終了の確認: CPU が忙しいと，確認のダイアログが出ないか，終了が進まないことがある'
status: To Do
assignee: []
created_date: '2026-12-24T14:40:48Z'
labels: []
dependencies: []
priority: high
ordinal: 197000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
CPU が忙しい時に終了を試すと，離脱の確認のダイアログが期待より少ないか，時間切れになる．保存データの変化とクラッシュは無い．

- 91eda417，macOS 27 の VM で，CPU の数の 2 倍の処理を走らせ，quit-multiple を c1 と c2 で 60 回ずつ: 12 回が不合格．
- 内訳: ダイアログの不足が 9 回（うち時間切れ 7 回），closing の通知の順だけの違いが 3 回．
- 負荷の無い gate026 でも，c2-quit-empty-same-profile で 2 回目のダイアログが出なかったことが 1 回ある．
- 未確認: 製品で終了が止まるのか，試験の時間の上限が短いだけか．Preview でも同じか．
- 結果: data/gate026-quit-load．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 離脱の確認で Stay を選んだら，ページの返事が 500 ms より遅れても，窓とタブが残り，もう一度の終了でまた確認が出る
- [ ] #2 Leave を選んだ時と，ページが応答しない時は，今までどおり閉じる
- [ ] #3 ページの alert，confirm，prompt を閉じた時の動作は変わらない
- [ ] #4 どちらの道で許可が決まったかを記録する版で，直す前の失敗の原因を確かめている
- [ ] #5 同じ負荷の quit-multiple で，Stay の後に窓が無くなる失敗が 0 回になる
- [ ] #6 試験は，closing の false の重複を許し，復帰の回数で判定する．Stay の後に窓が無くなった時は，時間切れを待たずに失敗にする
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（607）: 原因の候補をコードで確認した（reports/quit-dialog-1.md．Chromium の元の動作）．RenderFrameHostImpl::JavaScriptDialogClosed は，Stay の後にも 500 ms の計測を始め直す．ページの「中止」の返事が遅れると，BeforeUnloadTimeout が「閉じてよい」と決める．今回の失敗でこの道を通ったかは，記録を足した版で確かめる．
確認が出る前の 500 ms は変えない: 応答しないページを閉じるための Chromium の仕様のため．忙しい Mac では，確認が出ずに閉じることが残る．
残す道（608，609 で条件を訂正）: 別プロセスの iframe が 2 つ以上あるページで，Stay の直後にもう一度終了すると，1 回目の iframe の遅れた「許可」が 2 回目の答えに数えられ，その iframe の入力が確認なしに失われうる．前からある入力でも起きる（確認は 1 回の試みで 1 つだけで，2 つ目の frame には出さずに「許可」を返すため）．条件は，その返事が 2 回目の開始より遅れることと，2 回目に最初の frame が確認を出さないこと．Chromium の元の動作でまれなため，残す．返事に試みの番号を持たせれば無くせるが，Chromium の更新で衝突しやすい差分になる．
変わる動作: 確認を出している間にページのプロセスが落ちると，終了は続かず取り消される．次の終了では閉じる．
<!-- SECTION:NOTES:END -->
