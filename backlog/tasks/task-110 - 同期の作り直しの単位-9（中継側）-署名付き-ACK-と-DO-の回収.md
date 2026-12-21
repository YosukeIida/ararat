---
id: TASK-110
title: '同期の作り直しの単位 9（中継側）: 署名付き ACK と DO の回収'
status: Done
assignee: []
created_date: '2026-12-21T08:34:12Z'
updated_date: '2026-12-21T10:57:16Z'
labels: []
dependencies:
  - TASK-108
ordinal: 116000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 9 のうち中継側．§4 の署名付き ACK（不在からの復帰の報告と受理時刻を含む）の受け付けと保存，回収位置（collection floor）の決定と永続化，証明と tombstone の上限つきの回収，alarm を作る．単位 3 の上に乗り，単位 7 を待たない．Mac 側（ACK を送る，回収位置を pin と照合する）は単位 7 の後に単位 9 の残りとして扱う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 署名付き ACK を受け付け，重複と古い再送を拒否し，ACK の行に受理時刻（署名した時刻と受信時刻の早い方）を保存する試験がある
- [x] #2 回収位置を，期限内の ACK の最小（全員が期限切れなら先頭）から決め，下げないことと，受理時刻から 30 日の期限切れを試験している
- [x] #3 回収で消した行が復活しない（masked rows）ことと，証明の削除を確定時の課金と二重に数えないことを試験している
- [x] #4 交代の trigger が ack の行を受領記録と一緒に消すことを試験している（S-9）
- [x] #5 旧経路の試験がすべて通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: t1vf の実装ができた（syncack-1.md）．Vitest 99，HTTP 17 件が成功．重複と古い正当な ACK は保存済みの行を返し書き込み 0 行．t1vd の審査待ち（単位 6 の審査の後）．

2026-12-21: 審査で差し戻し（syncack-review-1.md）．M-1 証明の回収が 1 日の書き込みの上限の外で進む（期限切れの後に 10 万行を超えうる）．回収の速さの上限 C を design に確認中．S-1，S-3 を t1vf が修正中．

2026-12-21: design の判断: 証明の回収は 1 UTC 日 6,400 件まで，meta の空き行（n = 5）に UTC 日と件数を持つ形．上限で翌 UTC 日 0 時に alarm．§6 に内訳と期限切れ後の回収の日数を書く．証明の無い最初の head の boundary の初期化は単位 11．

2026-12-21: t1vf の修正ができた（syncack-2.md）．証明の回収を 1 UTC 日 6,400 件に制限，slot の応答に floor．審査の mutant 28 個をすべて検出，Vitest 106，HTTP 17 件が成功．t1vd の再審査待ち（単位 6 の後）．

2026-12-21: 再審査 2 で受理（syncack-review-2.md），S-A（C = 6,400 を固定する試験）を足した．origin/feat/sync-state-ack 1c84c9de（develop f5a10528 の上に試験 d0a9f3ad，実装 01b7765b，§6 の docs 1c84c9de）．orchestrator の確認: 規約，Vitest 106 件，HTTP 試験が成功．Mac 側（ACK の送信，slot の応答の floor，回収位置と pin の照合）と単位 11 への引き継ぎは控えにある．

2026-12-21: develop に統合（7d73c715）．
<!-- SECTION:NOTES:END -->
