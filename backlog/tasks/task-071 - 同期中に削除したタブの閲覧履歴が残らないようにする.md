---
id: TASK-071
title: 同期中に削除したタブの閲覧履歴が残らないようにする
status: Done
assignee: []
created_date: '2026-12-17T08:33:31Z'
updated_date: '2026-12-17T22:29:22Z'
labels: []
dependencies: []
priority: high
ordinal: 77000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期中に，期限切れだけで Archive に表示されたタブを削除しても，履歴の削除（history_purge）が記録されず，閲覧履歴がディスクに残る．同期していないときは消える．Archive のタブの多くは期限切れで入るので，普通に起きる．アプリは失敗を知らせない（TASK-063 の審査，pageleak-review-1.md の Round 2）．Stable の条件（design の決定，clearhistory-design-1.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 同期中も，この Mac で削除したすべてのタブ（行からの 1 件，Clear Archive，期限切れだけで Archive に出たもの，フォルダや分割の中のもの）に，同期していないときと同じ履歴の削除が記録される
- [x] #2 同じ削除の一覧を両方の状態で実行し，履歴の削除の記録が一致する試験がある
- [x] #3 別の Mac から届いた削除が，この Mac の履歴に何をするかが報告されている（動作は変えない）
- [x] #4 別の Mac で完全に削除されたタブの，戻る・進むを復元するファイルも，検証済みの削除を受信してページを閉じた後に消える．アーカイブ，移動，修復，読めない記録，行がないだけの場合，ID の付け替えでは消えない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
TASK-070 と同じ席で，別の commit にする．

t1t2（Codex に戻した）に渡した（syncfreeze，まとめの branch の snapshot 3414b48f の上）．

実装が終わった（syncfreeze-1.md，snapshot e2acdf9d，席の全試験が通った）．t1t2 が追加の計測と確認を行っている．審査は TASK-063・059・066 の後．

design の決定（syncfreeze-design-1.md）: 別の Mac から届いた削除でも履歴を消す．このタスクに含める．条件は同じ文書の 4．

2 回目が終わった（syncfreeze-1.md の Round 2，snapshot 5078d2a6）．071 に別の Mac から届く削除が入った．

審査で承認（syncfreeze-review-1.md）．finalstack の積み重ねに入っている．

積み重ね 966d875a で私の側の全試験が成功: core と FFI 981 件，Swift 1,334 件と XCTest 8 件，失敗 0．063・072・073 の直しを加えた最終版でもう一度実行する．

積み重ね fa919921（76d31339 の上の 22 commit）で私の側の全試験が成功: core と FFI 993 件，Swift 1,335 件と XCTest 8 件，失敗 0．

最終候補 34978b44（develop 9895ca76 の上の 42 commit）で私の側の全試験が成功: core と FFI 1,043 件，Swift 1,339 件と XCTest 8 件，失敗 0．HTTP は席で 13 件が成功．審査の最後の判定を待って push する．

審査が「固定してよい」と判定した（finalstack-review-3.md）．origin/merge/sync-final の 34978b44 を push し，design に渡した．統合と VM を待つ（orch-to-design-frozen-28.md）．

design が develop に統合した（8df44d0d，2026-12-18）．自動の試験は模擬のホストを使い，実際の Chromium の履歴と，戻る・進むのファイルが消えることは確かめていない（syncfreeze-1.md の未検証）．design に短い VM の確認を頼み，その後に条件を確かめて Done にする．

design: 両方の OS の全体の確認で history-purge の検査が走る（8df44d0d）．合格したら条件を確かめて Done にする．

design の全体確認（8df44d0d，2026-12-18）: history-purge の検査が macOS 26 と 27 の両方で合格した．
<!-- SECTION:NOTES:END -->
