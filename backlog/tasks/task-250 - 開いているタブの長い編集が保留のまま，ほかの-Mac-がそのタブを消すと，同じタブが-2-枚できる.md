---
id: TASK-250
title: 開いているタブの長い編集が保留のまま，ほかの Mac がそのタブを消すと，同じタブが 2 枚できる
status: Done
assignee: []
created_date: '2026-12-26T06:29:02Z'
updated_date: '2026-12-26T11:30:18Z'
labels:
  - unit:window-after-sync
dependencies: []
priority: high
ordinal: 256000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-164 の VM の確認（追加で見つかった物．画像 4-10，4-11）．B で開いているタブを 1,050,000 バイトの名前にして保留にし，B を閉じ，A で完全に消してから B を開くと，同じタブが B に 2 枚でき，3 edits waiting のまま残る．1 回だけ確認．TASK-236 の変更の影響かを確かめる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 タブは 1 枚だけ作り直される
- [ ] #2 送信待ちが残り続けない．長すぎる名前は知らせる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex，open-window-sync）が始めた

2026-12-26: 直しが届いた（open-window-sync，reports/open-window-sync-final.txt）．親が中継，Swift，core を流している

2026-12-26: 2 枚になる現象は，コアでは再現しなかった（1 枚だけ作られ，長い名前がまた保留になる）．長い名前を引き継がず，通知に残すようにした．2 枚になるかは VM で見る

2026-12-26: レビュー（reports/open-window-review-final.txt）で，統合を止める指摘は無く，develop に統合した．VM で，同じ手順を見てから閉じる

2026-12-26: 候補の VM で，まだ不合格（data/gate030-hand/result.md の 2 と 3．どちらも 2 回中 2 回）．コアと FFI の試験では再現していなかった．Claude が Swift の側の順から調べ直している（window-after-sync）

2026-12-26: 本当の原因が分かり，直しが届いた（window-after-sync，reports/window-after-sync-final.txt）．249: サイドバーが，窓の Space でなく直前に描いていた Space を優先していた．250: 受信が行を消した後も，メモリの古いワークスペースが残り，ページの読み込みの完了が消えた行を書き戻していた．245: 中継につながらないと，Retry で終わった導入が窓に伝わらなかった．Codex がロックの順をレビュー中

2026-12-26: ロックの保持時間を中継の試験（465〜718 件）で実測した．通常 10〜20 ミリ秒，最長 195 ミリ秒（大きい削除の受信）．本物の Keychain は含まない

2026-12-26: Codex のレビュー（reports/window-review-final.txt）: ロックの行き詰まりは無い．通常の受信と鍵の交代の隙間はふさがった．ほかの 3 つの道の同じ隙間は前からある物なので TASK-258 に分けた．Swift の全試験を，develop を取り込んだ形で流し直している

2026-12-26: develop に統合した．Swift 1,607 件が合格．次の VM で data/gate030-hand/result.md の 2，3，4 の順を見る

2026-12-26: 候補 d5802648 の VM（macOS 27）で合格（reports/verify-vm-gate031-final.txt）
<!-- SECTION:NOTES:END -->
