---
id: TASK-151
title: 外された Mac が再参加した時に，ほかの Mac で消した Space とタブが戻らないようにする
status: In Progress
assignee: []
created_date: '2026-12-23T13:01:43Z'
updated_date: '2026-12-25T03:03:52Z'
labels:
  - unit:rejoin-deleted-items-3
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/rejoin-deleted-items-3.md
priority: medium
ordinal: 157000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Stable の条件**（決定 326）．Preview では既知の問題として載せる．

削除を受け取る前にグループから外された Mac が再参加すると，未送信の編集が無くても，ほかの Mac で消した Space とタブが，全部の Mac に開いた状態で戻る．元のタブは Archive に残り，同じ URL の新しいタブが増える．削除の記録が残っている間でも起きる．develop でも同じで，TASK-142 で変わったものではない．

根拠: reports/syncrecover-review-65.md，決定 315 の 4．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 削除の記録が残っている間は，外された Mac で変えていない Space，フォルダ，タブが，再参加で戻らず，同じ URL のタブも増えない
- [ ] #2 外された Mac の未送信の編集（新しいタブ，Archive から戻したタブ，名前の変更）は失われない．消えた Space のタブは Archive に入る
- [ ] #3 削除の記録が回収された後は今の動作のままとし，文書に 1 文で書く
- [ ] #4 ペアリングとフレーズの両方の再参加で，全部の Mac の内容が一致する
- [ ] #5 外された Mac の未送信の「Archive から戻す」編集が，再参加で失われない．戻したタブは，古い保存期限で消えない（Space を消していない場合も）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23（決定 328）: 再参加で，未送信の「Archive から戻す」編集が失われ，タブが古い期限のまま Archive に戻る件（審査 2-64）も，ここで直す．原因は同じく，再参加で手元の内容を加え直す処理．Preview では既知の問題として載せる．

2026-12-25: 子（Codex）に渡した．土台は次のまとまり（after-sync-2）

2026-12-25: 今の版でも起きることを試験で確かめた（3d081801）．外された Mac で Archive から戻したタブは，元のタブを 1 件だけ戻し，古い保存期限を解く（合格の条件 1 と 5 のとおり．前の決まりは，元を Archive に残して別のタブを開く形だった）．同じ子が続けて実装中

2026-12-25: 実装が完了（c6726ea6）．前回の記録と一致する，変えていない物だけに削除を反映し，戻したタブは元の 1 件だけを戻す．確認の画面の要約に，除く件数と Archive に移す件数を足した．子（Claude）がレビュー中．中継の試験は親が流す

2026-12-25: 中継の試験で，ペアリングで参加し直すと，消したフォルダがまだ戻ると分かった（rejoin_restore_by_pairing，rejoin_deleted_space_by_pairing）．フレーズの経路では戻らない．レビューの結果と一緒に直しに戻す

2026-12-25: レビュー（reports/review-151.txt）で，消しすぎは 0 件．統合を止める指摘: (1) 戻したタブがあると，参加の確認がエラーで止まる組み合わせが 14 通り，(2) 削除の記録は，残った Mac が受け取り終えると数分で回収され，その後に参加し直すと，この直しはほとんど効かない．子（Codex）が (1) と件数と試験を直している
- **owner に聞いている**: 合格の条件 3（回収された後は今の動作のまま）を変え，前回の記録にあって今のグループに無い，変えていない項目を「消された」と扱うか（親の推奨: 変える）

2026-12-25: 直しが届いた（rejoin-deleted-items-3，6fb75c31．reports/rejoin-deleted-items-3.txt）．子の報告: 組み合わせ 4,578 通りで，参加の確認が止まる物 0 件（前は 14），件数のずれ 0 件（前は 325）．親が製品の差分を読んだ．中継の rejoin の試験は親が流している．ペアリングの 2 件は，owner の判断が出るまで失敗のままの見込み
- 別の子のレビューは，owner の判断（回収された後の扱い）を反映した後に 1 回で行う．それまで統合しない
- 残る点: 新しい Space に戻したタブの重複，停止が直った 12 通りで古い保存期限が残る（失効するかは未確認）
<!-- SECTION:NOTES:END -->
