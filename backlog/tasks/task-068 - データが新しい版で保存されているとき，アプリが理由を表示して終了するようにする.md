---
id: TASK-068
title: データが新しい版で保存されているとき，アプリが理由を表示して終了するようにする
status: Done
assignee: []
created_date: '2026-12-17T05:42:45Z'
updated_date: '2026-12-17T21:47:32Z'
labels: []
dependencies: []
priority: low
ordinal: 74000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
データベースの版がアプリより新しいと，アプリは画面に何も出さずに終了する（標準エラーに理由を書くだけ）．戻したオーナーには起動しないと見える．1 つの警告を出す: "This data was saved by a newer version of Ararat. Update Ararat to open it."，ボタンは "Quit"．v0.0.7 は変えない．Stable の条件ではない（design の決定，freeze-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 版の新しいデータベースで起動すると警告が 1 つ出て，Quit で終了する
- [x] #2 データベースのファイルが変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の決定（synclifetime-design-2.md）: 今度の Stable に入れておく価値があるので先に行う（条件ではない）．t1t2 に渡した（newerdata）．

実装ができた（newerdata-1.md，snapshot 72ec6ab8）．版を見る処理の失敗で，前は開けたデータが開けなくなり得るので，t1t2 に直しを頼んだ（newerdata-implementation-2.md）．

2 回目の直しができた（snapshot e7656d35，newerdata-1.md の Round 2）．版を見る処理が失敗しても，通常の開き方に進む．席の全試験は core と FFI 928 件，Swift 1,331 件と XCTest 8 件が成功．審査は newerdata-review-1.md（条件の審査の後）．私の側の試験は未実行．

積み重ねに入れた（25 と 26，a47448a6．版 9 に合わせた）．版 2〜8 は更新し，版 10 は警告する．v0.0.7 に戻した場合は，前と同じく何も表示されない．審査は finalstack-review-1.md の 7．

審査は可，必須なし（finalstack-review-1.md の 7．警告の画面は未確認）．一時領域が使えないときだけ，新しい版のデータを拒む際に WAL が本体へ書き込まれる．記録は失われないので直さない．

積み重ね a47448a6（26 commit）で私の側の全試験が成功: core と FFI 998 件，Swift 1,339 件と XCTest 8 件，失敗 0．

最終候補 34978b44（develop 9895ca76 の上の 42 commit）で私の側の全試験が成功: core と FFI 1,043 件，Swift 1,339 件と XCTest 8 件，失敗 0．HTTP は席で 13 件が成功．審査の最後の判定を待って push する．

審査が「固定してよい」と判定した（finalstack-review-3.md）．origin/merge/sync-final の 34978b44 を push し，design に渡した．統合と VM を待つ（orch-to-design-frozen-28.md）．

design の VM（2026-12-18）: 版 7 と 8 のデータからの更新は合格．続けて新しいグループの確認中．

design の VM で合格（2026-12-18，macOS 27.2.1，2 台）: 版 10 のデータで警告が 1 つ出て，ファイルは変わらない．

design が develop に統合した（8df44d0d，2026-12-18）．全試験と VM は合格．
<!-- SECTION:NOTES:END -->
