---
id: TASK-179
title: 'Little Window: 拡張機能の一覧を，読み込みが終わった時に更新する'
status: To Do
assignee: []
created_date: '2026-12-24T03:56:21Z'
labels: []
dependencies: []
priority: low
ordinal: 185000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
プロファイルを切り替えた直後に Extensions を押すと，空の一覧が出たまま埋まらない見込み．閉じてもう一度押すと出る見込み（未確認）．原因: LittleWindowController.showExtensions が，押した瞬間の extensionActions だけで一覧を作り，後の変化を受け取らない．実際に起きるかは未確認（コードを読んだ判断）．gate024 と gate025 の流し直しの phase 34 の失敗は根拠にならない．`@windows` を付けずに流し，試験用の拡張機能が無かったためで，付けて流すと 2 回とも合格した（2026-12-24）．コードは preview.23 から変わっていない．着手の前に再現を確認する．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 切り替えの直後に開いた一覧に，拡張機能の読み込みの後で項目が出る
- [ ] #2 拡張機能が無いプロファイルでは，無いことが分かる表示が出る
<!-- AC:END -->
