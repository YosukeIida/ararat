---
id: TASK-245
title: 中断した導入の後，画面のワークスペースが空のままになる（最初の同期が届くまで）
status: Review
assignee: []
created_date: '2026-12-26T06:27:08Z'
updated_date: '2026-12-26T06:42:13Z'
labels:
  - unit:reload-after-install
dependencies: []
priority: medium
ordinal: 251000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-232 の調査（reports/small-screens-final.txt の 2）で見つかった．復旧やペアリングの導入の途中で強制終了すると，次の起動でディスク上の処理は完了するが，メモリ上のワークスペースは読み直されず，最初の同期が中継に届くまで空のまま．オフラインでは Space もタブも見えず，空の状態に Space を作れてしまう．画面には「Waiting for sync」と出すようにした（復旧だけ）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 導入の途中で終了した後，オフラインで開いても，Space とタブがすぐに出る（復旧，ペアリング，作成，写しの置換）
- [ ] #2 空のワークスペースへの編集が，導入した内容を上書きしない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex）が始めた

2026-12-26: 直しが届いた（reload-after-install，6a5c18c5）．ワークスペースを画面に渡す前に，保存済みの導入を完了させる．「Waiting for sync」の表示は要らなくなり消した．親が中継と Swift を流す
<!-- SECTION:NOTES:END -->
