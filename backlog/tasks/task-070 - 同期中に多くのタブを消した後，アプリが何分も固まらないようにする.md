---
id: TASK-070
title: 同期中に多くのタブを消した後，アプリが何分も固まらないようにする
status: Done
assignee: []
created_date: '2026-12-17T07:56:52Z'
updated_date: '2026-12-17T21:47:32Z'
labels: []
dependencies: []
priority: high
ordinal: 76000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期中にタブの多いスペースを削除すると，片づけが終わるまで画面が固まる（約 3,400 件で約 5 分，CPU 99%）．042/056/046 の VM の確認で見つかり，その前の develop でも起きる．履歴の削除の完了（history_purge）を 1 件ずつ書き込み，同期中は書き込みのたびに capture（core/ararat-core/src/sync/store.rs）がワークスペース全体を 2 回，同期の状態を 1 回読むためである（3,900 件で 1 回約 0.1 秒）．画面の処理も同じ待ち行列を待つ（EngineAdapter.takeRemoteSelection）．Stable の条件（design の決定，held-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 端末だけの記録（history_purge など）の書き込みが，ワークスペースも同期の状態も読み込まない
- [x] #2 一緒に終わった履歴の削除が，1 回の書き込みで記録される
- [x] #3 4,000 件で同期中のとき，タブの選択などの普通の書き込み 1 回の時間が報告され，16 ms を超えるなら下げ方が示されている
- [x] #4 4,000 件で同期中に 3,000 タブのスペースを削除しても，Clear Archive をしても，片づけが画面の処理を 250 ms より長く止めない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2（Codex に戻した）に渡した（syncfreeze，まとめの branch の snapshot 3414b48f の上）．

実装が終わった（syncfreeze-1.md，snapshot e2acdf9d，席の全試験が通った）．t1t2 が追加の計測と確認を行っている．審査は TASK-063・059・066 の後．

design の決定（syncfreeze-design-1.md）: 普通の書き込み 31 ms は Stable の前には変えない．スペースの削除そのものの 250〜264 ms は条件の外．VM では，削除から次のクリックが効くまで 1 秒以内を見る．

2 回目が終わった（syncfreeze-1.md の Round 2，snapshot 5078d2a6）．071 に別の Mac から届く削除が入った．

審査で承認（syncfreeze-review-1.md）．finalstack の積み重ねに入っている．

積み重ね 966d875a で私の側の全試験が成功: core と FFI 981 件，Swift 1,334 件と XCTest 8 件，失敗 0．063・072・073 の直しを加えた最終版でもう一度実行する．

積み重ね fa919921（76d31339 の上の 22 commit）で私の側の全試験が成功: core と FFI 993 件，Swift 1,335 件と XCTest 8 件，失敗 0．

最終候補 34978b44（develop 9895ca76 の上の 42 commit）で私の側の全試験が成功: core と FFI 1,043 件，Swift 1,339 件と XCTest 8 件，失敗 0．HTTP は席で 13 件が成功．審査の最後の判定を待って push する．

審査が「固定してよい」と判定した（finalstack-review-3.md）．origin/merge/sync-final の 34978b44 を push し，design に渡した．統合と VM を待つ（orch-to-design-frozen-28.md）．

design の VM で途中まで合格: 2,992 タブのフォルダの削除が両方に届いた．3,116 行の Clear Archive は確認中（258a4564 のビルド，macOS 27.2.1，2 台，2026-12-18，vmfinal-design-1.md）．

design の VM で合格（2026-12-18，macOS 27.2.1，2 台）: 3,116 行の Clear Archive の間，画面の停止は最長 45 ms．3,000 タブのスペースの削除の後の片付けは最長 246 ms（条件は 250 ms）．

design が develop に統合した（8df44d0d，2026-12-18）．条件 4 の 2 つの場面は VM で合格（スペースの削除の後は最長 246 ms，Clear Archive は最長 45 ms）．条件に無いフォルダの削除の確定時の停止は VM で測っていない．
<!-- SECTION:NOTES:END -->
