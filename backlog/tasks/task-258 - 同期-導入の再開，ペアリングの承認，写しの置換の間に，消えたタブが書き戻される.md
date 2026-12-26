---
id: TASK-258
title: '同期: 導入の再開，ペアリングの承認，写しの置換の間に，消えたタブが書き戻される'
status: In Progress
assignee: []
created_date: '2026-12-26T09:32:00Z'
updated_date: '2026-12-26T09:59:08Z'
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
- [ ] #1 3 つの道で，消えたタブが戻らない
- [ ] #2 導入を確定する所が 1 つにまとまり，必ずメモリも入れ替わる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex）が始めた（reload-every-install）

2026-12-26: 直しが届いた（reload-every-install，b3f6a440，reports/reload-every-install-final.txt）．導入を確定する所を 1 つにし，そこで必ずメモリも入れ替える．A2 の中継の試験 2 件は合格．中継の全件（1,091 件）を流し，Claude がレビュー中（reload-review）
<!-- SECTION:NOTES:END -->
