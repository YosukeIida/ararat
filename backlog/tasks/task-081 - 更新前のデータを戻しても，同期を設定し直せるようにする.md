---
id: TASK-081
title: 更新前のデータを戻しても，同期を設定し直せるようにする
status: To Do
assignee: []
created_date: '2026-12-17T16:09:21Z'
labels: []
dependencies: []
priority: medium
ordinal: 87000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期を設定し直した Mac で，更新前（版 8 以前）または同期を始める前のデータベースを Time Machine などから戻すと，同期は無効になるが，Keychain には今の資格情報が残る．そのため，作成，参加，復旧のどれも already has sync credentials で断られ，同期を設定できない（finalstack-review-1.md の nit 4．コードの読解と一部の試験．画面では未確認）．リセットの直後に落ちた場合に残る古い Keychain の項目と，最初の公開のバックアップの片付け（nit 5）も含める．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 更新前または同期を始める前のデータを戻した Mac で，オーナーが同期を設定し直せる
- [ ] #2 使われない古い資格情報とバックアップが残らない
<!-- AC:END -->
