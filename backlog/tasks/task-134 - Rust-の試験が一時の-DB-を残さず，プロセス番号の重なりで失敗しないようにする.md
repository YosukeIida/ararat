---
id: TASK-134
title: Rust の試験が一時の DB を残さず，プロセス番号の重なりで失敗しないようにする
status: To Do
assignee: []
created_date: '2026-12-22T20:14:47Z'
labels: []
dependencies: []
priority: low
ordinal: 140000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Rust の試験の多くが，一時の DB の名前にプロセス番号だけを使い，終わっても消さない．番号が前の実行と重なると，残ったファイルのために失敗する（2026-12-23，matrix_review の 4 件．新しい一時ディレクトリで流し直すと 175 件すべて成功）．システムの一時ディレクトリに残ったファイルも増え続ける．製品の問題ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 試験の一時の DB が，実行ごとに別のディレクトリに作られ，終わると消える
- [ ] #2 前の実行のファイルが残っていても，Rust の全部の試験が成功する
<!-- AC:END -->
