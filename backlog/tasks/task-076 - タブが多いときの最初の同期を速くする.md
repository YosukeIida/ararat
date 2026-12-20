---
id: TASK-076
title: タブが多いときの最初の同期を速くする
status: To Do
assignee: []
created_date: '2026-12-17T12:24:53Z'
labels: []
dependencies: []
priority: medium
ordinal: 82000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
最初の同期（初回の公開）は，2,000 タブで 68 秒，5,000 タブで 135 秒，20,000 タブで 915 秒かかる（試験の時計，synckeys-1.md の Part B）．ログを 1 本送るたびに，前に読んだものを名前で取り直すためで，20,000 タブでは 112 MB になる．初回の公開の間だけ，中身の変わらない暗号文を名前ごとに使い回す案がある．端末の中だけの変更である．Stable の条件ではない（synckeys-design-2.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 20,000 タブの最初の同期で，同じ暗号文を 2 回取得しない
- [ ] #2 2,000，5,000，20,000 タブの時間と取得量が，前と比べて報告されている
- [ ] #3 古い一覧や改ざんされた応答を使わないことが試験で確かめられている
<!-- AC:END -->
