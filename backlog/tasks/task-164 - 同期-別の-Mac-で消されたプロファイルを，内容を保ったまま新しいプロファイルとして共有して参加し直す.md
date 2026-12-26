---
id: TASK-164
title: '同期: 別の Mac で消されたプロファイルを，内容を保ったまま新しいプロファイルとして共有して参加し直す'
status: Done
assignee: []
created_date: '2026-12-23T21:00:19Z'
updated_date: '2026-12-26T11:30:17Z'
labels:
  - unit:kept-profile-2
dependencies: []
priority: medium
ordinal: 170000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Stable の条件**（決定 412）．削除を受け取る前にグループから外された Mac が，消されたプロファイルをまだ使っている時，参加し直すには手元のプロファイルを消すしかなく，パスワード，履歴，Cookie，拡張機能，設定を失う．案: 確認の画面で利用者が選んだ時だけ，手元のディレクトリを保ち，新しい論理 ID で Space，項目，規則，設定をまとめて共有する．記録: reports/retiredjoin-1.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 利用者が選ぶと，手元のプロファイルの内容を失わずに参加し直せる．選ぶ前に，全部の Mac に新しいプロファイルとして現れることが画面に出る
- [ ] #2 消された論理 ID は復活しない．別のプロファイルに二重に対応付かない
- [ ] #3 タブ，フォルダ，分割，規則，設定が失われず，二重にならない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 設計を子（Codex，kept-profile-design）に渡した

2026-12-26: 設計が届いた（reports/kept-profile-design-final.txt，data/task164/prototype.patch）．親の決定: この案で進める．別の生きたプロファイルへ既に復元された同じ項目は，自動で動かさず，今ある競合の確認に出す．Rust の部分（164a〜e）を子（Codex，kept-profile）に渡した．画面（164f）は別の単位

2026-12-26: Rust の部分が届いた（kept-profile，0791b7b1．製品 225 行．preview.1〜4 の受信の試験も合格）．Claude がレビュー中（kept-profile-review）．画面を子（Claude，kept-profile-screen）が実装中

2026-12-26: 画面が届いた（kept-profile-screen，329afac0．Swift の全試験 1,577 件が合格）．VM で見る手順は reports/kept-profile-screen-final.txt．Rust のレビューの後にまとめて統合する

2026-12-26: レビュー（reports/kept-profile-review-final.txt）で，統合を止める不具合が 3 件: 実際のグループで保つ回答が必ず失敗する（依存を持つ Entry の JSON 化），場所の質問で共有側を選ぶと失敗することがある，480 個以上のタブが入ったフォルダで送信が止まったままになる．ディレクトリが消される道，消失，二重化，復活は見つからない．直しは kept-profile-2（Codex）．残る 1 件は TASK-241

2026-12-26: 直しが届いた（kept-profile-2，reports/kept-profile-2-final.txt．6 件，製品 +81/-40 行）．大きなフォルダは承認の前に止め，出す，手元に残す，後にする，を案内する．親が中継の新しい試験 13 件を流し，全部合格（300 件の試験は，見えない入れ物を数えていたので直した．大きい 2 件は release で流した）．Claude が再レビュー中（kept-profile-review-2）

2026-12-26: 再レビュー（reports/kept-profile-review-2-final.txt）で，統合を止める製品の不具合は無い．中継 230 件，core 286 件が合格．親が，Swift の古い偽の応答と，共有側を選ぶと失敗する残りの配置を直した．develop と合わせた全試験の後に統合し，VM で見る（手順は reports/kept-profile-screen-final.txt）．残りは次の task

2026-12-26: develop に統合した（e031e544）．合わせた状態で core 1,391 件，FFI 88 件，Swift 1,584 件，中継 63 件が合格．VM の確認を準備中（指示書 verify-vm-kept-profile.md）．残りは TASK-242

2026-12-26: VM の確認（reports/verify-vm-kept-profile-final.txt）．招待とフレーズでの参加，This Mac の回答，件数，文，Cookie，履歴，二重に残らないことは合格．Other Macs の後の窓が空になる不具合は，この task の変更で起きるので，直してから閉じる．長い編集がオフラインのまま消されて通知が出ない件は，削除が編集に勝つ決まりのとおりで，直さない

2026-12-26: 候補 d5802648 の VM（macOS 27）で合格（reports/verify-vm-gate031-final.txt）
<!-- SECTION:NOTES:END -->
