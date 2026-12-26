---
id: TASK-248
title: 同期で届いたプロファイルを，一度も開かずに Delete Profile すると失敗する
status: Done
assignee: []
created_date: '2026-12-26T06:28:59Z'
updated_date: '2026-12-26T11:30:18Z'
labels:
  - unit:delete-unopened-2
dependencies: []
priority: high
ordinal: 254000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-164 の VM の確認（reports/verify-vm-kept-profile-final.txt の不合格 1．画像 data/kept-profile-hand/1-05b）で見つかった．同期で届いた Work を一度も表示しないまま，Delete Space，Delete Profile と進むと，「Files remain in a directory Chromium does not recognize.」で失敗し，再試行も同じ．一度表示した後は消せる．エンジンの側の検査（engine/ararat/ararat_profile_deletion.mm:574）が，登録の無いディレクトリがディスクにある時に断る．消した後の表示が「Sync-B82CE3B8-… Profile deleted.」と，内部のフォルダ名になる点も直す
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 一度も開いていない，同期で届いたプロファイルを消せる．ディレクトリも残らない
- [ ] #2 Chromium が知らない，利用者のファイルがあるディレクトリは，今までどおり消さない
- [ ] #3 消した後の表示が，プロファイルの名前になる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex）が始めた

2026-12-26: 直しが届いた（9d47945c）．エンジンは変えず，同期が作った空のディレクトリだけを，確認の時に取り除く．完了の表示は名前になる．Claude がレビュー中

2026-12-26: レビュー（reports/delete-unopened-review-final.txt）で 2 件: タブのある Space を消すと，履歴の後片付けがディレクトリにファイルを作り，今も失敗する．ディレクトリを消した後に止まると，同期が止まる．親が形を変えた: ディレクトリを消さず，エンジンの今ある入口でプロファイルを登録させてから，いつもの削除に進む（指示書 delete-unopened-2.md）．利用者のデータを消す道は見つからなかった

2026-12-26: 別のレビュー（reports/delete-unopened-review-2-final.txt）で，統合を止める指摘は無く，develop に統合した（c23c2a1b）．実機のエンジンでの登録から削除までは，次の VM で見る（手順は reports/delete-unopened-2-final.txt）

2026-12-26: VM で，指示の順と Cancel は合格．ほかの未表示のプロファイルが直近に届いていると，代わりを確かめられずに失敗する．直しを fallback-and-rows（Claude）が始めた

2026-12-26: 代わりの選び方の直しが届いた（fallback-and-rows，7400e6a1．Chromium に登録のある物を優先する）．削除の流れを変えるので Codex がレビュー中（fallback-review）．サイドバーの行の直し（03815bbf）も同じ branch

2026-12-26: 代わりの選び方を develop に統合した．レビュー 2 回（reports/fallback-review-final.txt，fallback-review-2-final.txt）．1 回目で見つかった，再開の失敗の後に起動できなくなる経路は親が直した．Swift 1,605 件が合格．次の VM で，3 つのプロファイルを受け取った形を見る

2026-12-26: 候補 d5802648 の VM（macOS 27）で合格（reports/verify-vm-gate031-final.txt）
<!-- SECTION:NOTES:END -->
