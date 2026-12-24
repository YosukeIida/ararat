---
id: TASK-134
title: Rust の試験が一時の DB を残さず，プロセス番号の重なりで失敗しないようにする
status: Done
assignee: []
created_date: '2026-12-22T20:14:47Z'
updated_date: '2026-12-24T14:46:30Z'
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
- [x] #1 試験の一時の DB が，実行ごとに別のディレクトリに作られ，終わると消える
- [x] #2 前の実行のファイルが残っていても，Rust の全部の試験が成功する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: develop 982bf646 に統合した．前の実行の一時ファイルが一時フォルダに約 96,000 個残った状態で，Rust の全試験が成功 1,471，失敗 0（aaa96f3a）．残っている古いファイルの削除は，オーナーの返事を待っている．
<!-- SECTION:NOTES:END -->
