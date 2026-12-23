---
id: TASK-162
title: '同期: プロファイルを変えたフォルダの子があると，新しい Mac の参加と，参加済みの Mac の受信が失敗し続ける'
status: To Do
assignee: []
created_date: '2026-12-23T19:14:52Z'
labels: []
dependencies: []
priority: high
ordinal: 168000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 375）．フォルダのプロファイルを変えた後，ある条件で，新しい Mac の参加とフレーズの復旧が Unverified item reference で失敗する．参加済みの 3 台目の受信も失敗し続け，31 日後の作り直しでも戻らない．未送信が 0 でも，Space の削除が無くても起きる．プロファイルを変えたフォルダの子を別の場所へ移すと，同じ招待で参加できた．原因と，develop で起きるかは調査中．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 同じ手順で，新しい Mac の参加とフレーズの復旧が成功し，参加済みの Mac の受信も止まらない
- [ ] #2 全部の Mac の木，プロファイル，タブの内容が一致し，タブが失われない
- [ ] #3 すでにこの状態になったグループも，直した版で回復する．できない時は，回復の手順を画面か既知の問題で示す
- [ ] #4 署名と参照の検証を緩めていない．偽の参照を拒む試験が通る
- [ ] #5 乱数の試験の操作に，フォルダのプロファイルの変更と，途中での新しい Mac の参加を含めている
<!-- AC:END -->
