---
id: TASK-145
title: 履歴の不一致で止まった Mac が，外してペアリングし直すかフレーズで，同期に戻れるようにする
status: Done
assignee: []
created_date: '2026-12-23T06:32:23Z'
updated_date: '2026-12-23T09:56:41Z'
labels: []
dependencies:
  - TASK-118
priority: high
ordinal: 151000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 293）．

「history conflicts」で止まった Mac は，次の同期で名簿を確認する前に終わるので，ほかの Mac から外されても気付かない．ペアリングもフレーズでの復旧も始められず，Retry も出ない．中継が嘘の回収の位置を返した後の鍵の交代で起き，中継が正しく戻っても戻れない．交代した Mac に未送信の編集があると「Invalid collection floor」で止まり，全部の Mac が止まる．編集は端末に残る．止まらないようにする直しは TASK-143．

案: reports/syncrecover-review-55/notice-removal.patch（+11/−1）．根拠: reports/syncrecover-review-55.md，決定 293．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 止まった Mac を動く Mac から外すと，Retry かアプリの再起動の後に除名の案内になり，ペアリングとフレーズの両方で戻れる．未送信の編集は全部の Mac に 1 回だけ届く
- [x] #2 除名と置換を保存するのは，pin の権限から続く名簿で署名を確認できた時だけ．古い名簿，分かれた名簿，別のグループ，404，通信の失敗では止まったまま何も保存しない
- [x] #3 履歴の検査と送信を止める動作は変わらない．名簿の取得は Retry を押した時とアプリを開いた時だけ
- [x] #4 2 つの停止の文が，決定 293 の文で画面に出る．ほかの原因には使わない
- [x] #5 中継の DB を過去の時点に戻さず，戻すしかない事故では新しい世代で作り直すことを，server の README の日英と配備の手順に書いている
- [x] #6 design の VM の確認で，止まった Mac が画面の操作で戻る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23: develop に統合した（bfe997bb）．審査: reports/syncbusy-review-2-57.md（偽の応答 399 通りで，保存した状態の変化は 0）．乱数 500 seed は失敗 0．参加し直すと，止まった Mac がまだ受け取っていなかった削除のタブが，全部の Mac に戻ることがある（決定 293 の既知の問題）．残り: #6（VM）．

2026-12-23（VM，決定 306，bfe997bb）: 古い位置を返す中継で止まった Mac が，外す → Retry → ペアリングで戻り，未送信のタブが両方に 1 つだけ届いた．外す前の Retry では止まったまま．開き直しても見出しは変わらない．
<!-- SECTION:NOTES:END -->
