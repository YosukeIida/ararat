---
id: TASK-245
title: 中断した導入の後，画面のワークスペースが空のままになる（最初の同期が届くまで）
status: Done
assignee: []
created_date: '2026-12-26T06:27:08Z'
updated_date: '2026-12-26T11:30:17Z'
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
- [x] #1 導入の途中で終了した後，オフラインで開いても，Space とタブがすぐに出る（復旧，ペアリング，作成，写しの置換）
- [x] #2 空のワークスペースへの編集が，導入した内容を上書きしない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex）が始めた

2026-12-26: 直しが届いた（reload-after-install，6a5c18c5）．ワークスペースを画面に渡す前に，保存済みの導入を完了させる．「Waiting for sync」の表示は要らなくなり消した．親が中継と Swift を流す

2026-12-26: develop に統合した．中継 295 件と Swift の全試験が合格．Keychain が使えない時も，今までどおり開くように親が直した．VM では，次の全検査で復旧の途中の強制終了を見る

2026-12-26: VM で，フレーズと，pin の保存の後のペアリングは合格．pin の保存の前に終了した時は，Retry の後も窓が空．window-after-sync が直す

2026-12-26: 本当の原因が分かり，直しが届いた（window-after-sync，reports/window-after-sync-final.txt）．249: サイドバーが，窓の Space でなく直前に描いていた Space を優先していた．250: 受信が行を消した後も，メモリの古いワークスペースが残り，ページの読み込みの完了が消えた行を書き戻していた．245: 中継につながらないと，Retry で終わった導入が窓に伝わらなかった．Codex がロックの順をレビュー中

2026-12-26: develop に統合した．Swift 1,607 件が合格．次の VM で data/gate030-hand/result.md の 2，3，4 の順を見る

2026-12-26: 候補 d5802648 の VM（macOS 27）で合格（reports/verify-vm-gate031-final.txt）
<!-- SECTION:NOTES:END -->
