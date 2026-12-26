---
id: TASK-258
title: '同期: 導入の再開，ペアリングの承認，写しの置換の間に，消えたタブが書き戻される'
status: Done
assignee: []
created_date: '2026-12-26T09:32:00Z'
updated_date: '2026-12-26T10:21:06Z'
labels:
  - unit:reload-every-install
dependencies: []
priority: high
ordinal: 264000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-250 の直しのレビュー（reports/window-review-final.txt の A1〜A3）で見つかった．通常の受信と鍵の交代は直したが，ほかの道では，DB から行が消えてからメモリを読み直すまでの間に，ページの読み込みの完了が古い行を書き戻せる．A1: slot 1 が残る時，状態を問い合わせるだけの関数（replica_retired，replica_rotation_status）が導入を終わらせ，メモリは古いまま．一時の試験で再現．A2: admit_replica と install_replica_replacement．コード上だけ．A3: 導入の確定の直後に Keychain の読み取りが失敗すると，メモリの読み直しを飛ばす．一時の試験で再現．どれも前からある．タブは失われず，消したタブが戻る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 3 つの道で，消えたタブが戻らない
- [x] #2 導入を確定する所が 1 つにまとまり，必ずメモリも入れ替わる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex）が始めた（reload-every-install）

2026-12-26: 直しが届いた（reload-every-install，b3f6a440，reports/reload-every-install-final.txt）．導入を確定する所を 1 つにし，そこで必ずメモリも入れ替える．A2 の中継の試験 2 件は合格．中継の全件（1,091 件）を流し，Claude がレビュー中（reload-review）

2026-12-26: develop に統合した．Claude のレビューは止める指摘 0 件（reports/reload-review-final.txt）．レビューが見つけた，問い合わせの途中で導入が終わると窓に知らせが届かない漏れは，親が直した（a69764a9）．中継 1,091 件，Swift 1,608 件が合格（中継の 2 件は既知の照合の問題で落ち，流し直して合格）．残り: 初回の参加の直後のごく短い間，Archive の消去が同期前の道を通る（消失は無い）
<!-- SECTION:NOTES:END -->
