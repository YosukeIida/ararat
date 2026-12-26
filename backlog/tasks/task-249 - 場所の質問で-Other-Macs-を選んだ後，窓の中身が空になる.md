---
id: TASK-249
title: 場所の質問で Other Macs を選んだ後，窓の中身が空になる
status: Done
assignee: []
created_date: '2026-12-26T06:29:00Z'
updated_date: '2026-12-26T11:30:18Z'
labels:
  - unit:window-after-sync
dependencies: []
priority: high
ordinal: 255000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-164 の VM の確認（不合格 2．画像 2-09，2-10，2-13）で見つかった．B で選択中の Work のタブを，A が Default へ復元する．B が参加し直し，Share，Other Macs，Enable Sync と進むと，B の窓は Work の Space のまま，ページの部分が空になる．DB は復元先の Space とそのタブを指す．開き直すと直る．2 回中 2 回．タブは失われない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 導入の後，開き直さなくても，窓が DB の指す Space とタブを表示する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex，open-window-sync）が始めた

2026-12-26: 直しが届いた（open-window-sync，reports/open-window-sync-final.txt）．親が中継，Swift，core を流している

2026-12-26: レビュー（reports/open-window-review-final.txt）で，統合を止める指摘は無く，develop に統合した．VM で，同じ手順を見てから閉じる

2026-12-26: 候補の VM で，まだ不合格（data/gate030-hand/result.md の 2 と 3．どちらも 2 回中 2 回）．コアと FFI の試験では再現していなかった．Claude が Swift の側の順から調べ直している（window-after-sync）

2026-12-26: 本当の原因が分かり，直しが届いた（window-after-sync，reports/window-after-sync-final.txt）．249: サイドバーが，窓の Space でなく直前に描いていた Space を優先していた．250: 受信が行を消した後も，メモリの古いワークスペースが残り，ページの読み込みの完了が消えた行を書き戻していた．245: 中継につながらないと，Retry で終わった導入が窓に伝わらなかった．Codex がロックの順をレビュー中

2026-12-26: develop に統合した．Swift 1,607 件が合格．次の VM で data/gate030-hand/result.md の 2，3，4 の順を見る

2026-12-26: 候補 d5802648 の VM（macOS 27）で合格（reports/verify-vm-gate031-final.txt）
<!-- SECTION:NOTES:END -->
