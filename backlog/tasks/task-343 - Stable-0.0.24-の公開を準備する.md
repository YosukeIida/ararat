---
id: TASK-343
title: Stable 0.0.24 の公開を準備する
status: In Progress
assignee: []
created_date: '2027-01-01T00:40:09Z'
labels:
  - unit:stable-0024
dependencies: []
priority: high
ordinal: 349000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.23-preview.1 と 0.0.24-preview.1 の修正（TASK-342 のデータ損失を含む）をまとめて Stable にする．準備と検査は owner の了承済み（t27t の画面で確認）．公開（tag，release，main への push，feed，Homebrew の ZIP）は，owner がこの端末に直接了承を書いた後に行う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 0.0.22 からの更新で保存データが失われない
- [ ] #2 Rust，Swift，サーバーの全件と，VM の全検査が Stable 用の build で合格
- [ ] #3 リリースノートに，TASK-342 の残る穴と，ログインパスワードが空の Mac で保存したパスワードを見られない事を書いた
- [ ] #4 owner が公開と main への push をこの端末で了承した
<!-- AC:END -->
