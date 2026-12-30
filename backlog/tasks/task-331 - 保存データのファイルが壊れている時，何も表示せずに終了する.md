---
id: TASK-331
title: 保存データのファイルが壊れている時，何も表示せずに終了する
status: Done
assignee: []
created_date: '2026-12-29T22:30:43Z'
updated_date: '2026-12-30T04:13:35Z'
labels: []
dependencies: []
priority: medium
ordinal: 337000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: workspace.sqlite 自体が壊れて読めないと，起動時に標準エラー出力へ書いて終了する（macos/Sources/Ararat/main.swift:25-35，12204-12212）．利用者には，開いてもすぐ消えるアプリに見える．TASK-229 の調査で code から見つけた（reports/repair-leftovers-final.txt の 2）．なぜ: 原因も，データを残したまま何をすればよいかも分からない．終わり: 起動時に，何が読めないか，データに触っていない事，次にできる事を示す画面が出る．データは変えない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 壊れた workspace.sqlite で起動すると，説明の画面が出て，選ぶと終了し，元のファイルが 1 byte も変わっていない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-30: batch-022 に入れた（21e960960，63aa53903）．起動の前に読み取り専用か写しで検査し，SQLite の破損か別の形式と分かった時だけ元のファイルを開かずに案内を出す．検査の道具の失敗は通常の起動に進む．起動時間の増加は 4,000 タブで最大 3.6 ms，15,000 タブで最大 14.8 ms（中央値，機械に負荷がある状態）．残り: Swift の試験と，実際のアプリで画面，Show in Finder，ファイルが変わらない事の確認（VM）

2026-12-30: VM の実際のアプリで合格（upgrade-0022）．途中で，フォルダを読めない時に Show in Finder を押すと，macOS が「damaged」と言って保存データのフォルダをゴミ箱に入れるよう勧める問題を見つけ，フォルダを開かずに選んで見せる形に直した（72aa36852）．直した後は 20 回とも警告なし．未確認: VoiceOver の読み上げ，mode 600 のフォルダ

2026-12-30: 全検査（gate074）に合格し，develop に統合（e88effab6）．0.0.22 Preview で公開中

2026-12-30: 0.0.22 Preview（v0.0.22-preview.1，e88effab6）で公開した
<!-- SECTION:NOTES:END -->
