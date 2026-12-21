---
id: TASK-106
title: '同期の作り直しの単位 5: Rust で証明と pin を検証する'
status: Done
assignee: []
created_date: '2026-12-21T05:36:15Z'
updated_date: '2026-12-21T08:02:29Z'
labels: []
dependencies:
  - TASK-103
ordinal: 112000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 5．§3 の検証（pin からの manifest の連鎖，各 revision の権限，他の書き手の位置が親の manifest と合うこと，葉の変更から root を再計算）を Rust の core に作る．TASK-077 の d2（Keychain の世代を進め，戻した DB の写しを拒む）もここに入る．単位 2 の試験ベクトルの上に乗る．旧経路は単位 14 まで残す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 pin から新しい状態までの連鎖を検証し，一覧の欠落，改変，分岐，巻き戻しを拒否する試験がある
- [x] #2 通常の確定ごとに，他の書き手の位置が親の manifest と合うことを確かめている
- [x] #3 最大の状態（10 万項目）での root の計算時間を測っている
- [x] #4 d2: Keychain の世代を進め，戻した DB の写しを拒むことが試験で確かめられている（TASK-077 AC #3）
- [x] #5 旧経路の試験がすべて通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: 再審査（syncverify-review-2.md）で差し戻し．M-1 は直った．新しい must-fix M-2（名簿で外した・置き換えた世代への依存が pin の作り方で結果が変わる）は design の判断待ち．S-6，S-7 を t1vc が修正中．S-8（回収位置の検証）は単位 9 に引き継ぐ．

2026-12-21: 3 回目の再審査で受理（syncverify-review-3.md）．M-2 は design の案 2（外した世代の最後の位置を次の epoch まで署名付き manifest に残す，中継も旧世代の行と受領記録を残す）．origin/feat/sync-state-verify 717f6b8b（develop 7d0db5a6 の上に試験 18d87ceb，実装 43544142，§5 の docs 717f6b8b）．orchestrator の確認: 規約，Rust 1,152 件，Vitest 73 件，HTTP 試験が成功．AC #3 は 10 万項目のキャッシュつき検証で中央値 80〜91 ms，AC #4 は advancing_generation_fences_restored_sqlite_even_at_same_revision．単位 7，9，11 への引き継ぎ（S-6 のキャッシュ保持，S-8 の回収位置，S-9 の ack 行，trigger の順序）は控えにあり各指示書に書く．

2026-12-21: develop に統合（fdd02a12）．
<!-- SECTION:NOTES:END -->
