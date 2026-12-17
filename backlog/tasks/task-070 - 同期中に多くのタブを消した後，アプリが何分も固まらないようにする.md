---
id: TASK-070
title: 同期中に多くのタブを消した後，アプリが何分も固まらないようにする
status: In Progress
assignee: []
created_date: '2026-12-17T07:56:52Z'
updated_date: '2026-12-17T15:58:40Z'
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
- [ ] #1 端末だけの記録（history_purge など）の書き込みが，ワークスペースも同期の状態も読み込まない
- [ ] #2 一緒に終わった履歴の削除が，1 回の書き込みで記録される
- [ ] #3 4,000 件で同期中のとき，タブの選択などの普通の書き込み 1 回の時間が報告され，16 ms を超えるなら下げ方が示されている
- [ ] #4 4,000 件で同期中に 3,000 タブのスペースを削除しても，Clear Archive をしても，片づけが画面の処理を 250 ms より長く止めない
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
<!-- SECTION:NOTES:END -->
