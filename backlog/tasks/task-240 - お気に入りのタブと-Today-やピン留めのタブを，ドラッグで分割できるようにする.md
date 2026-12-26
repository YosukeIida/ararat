---
id: TASK-240
title: お気に入りのタブと Today やピン留めのタブを，ドラッグで分割できるようにする
status: Done
assignee: []
created_date: '2026-12-26T03:05:08Z'
updated_date: '2026-12-26T03:59:23Z'
labels:
  - unit:favorite-mixed-split
dependencies: []
priority: medium
ordinal: 246000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-231 の確認で分かった．お気に入りを表示中に Today の行をページの半分へ落とすと，印は出るのに，core が別の一覧どうしの分割を断る（edit.rs:183）．owner の決定（2026-12-26）: 分割する．分割は同じ Space のピン留めの最後に入り，お気に入りのタブはお気に入りから外れる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 お気に入りと，同じ Space の Today かピン留めの行を，どちら向きに落としても分割でき，ピン留めの最後に入る
- [x] #2 2 台で同じ場所になり，Archive と復元ができる
- [x] #3 VM のドラッグで確かめている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: develop に統合した（f20f6b4c，DeepSeek が 1 回で完了）．既に分割の中にある行との組は，今までどおり断る．VM で確認中（verify-vm-app-check）

2026-12-26: VM で，向きと一覧の組み合わせ 8 通り，画面の外，2 台目，Archive と復元が合格
<!-- SECTION:NOTES:END -->
