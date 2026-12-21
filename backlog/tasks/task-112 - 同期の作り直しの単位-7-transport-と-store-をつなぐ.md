---
id: TASK-112
title: '同期の作り直しの単位 7: transport と store をつなぐ'
status: In Progress
assignee: []
created_date: '2026-12-21T11:09:46Z'
labels: []
dependencies:
  - TASK-109
  - TASK-108
ordinal: 118000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 7．Mac の transport（slot，commit，ページ取得，hint）と store（outbox，検証した状態，Keychain の pin，activation の journal）を v2 の中継につなぐ．§2 の予約から確定までと失敗の扱い，§3 の取得・検証・activation を Rust で行う．Keychain の書き込みの前後でのクラッシュと Clear Archive の再開を試験する．単位 4，5，6 の上に乗る．FFI と macOS（単位 8）と ACK の送信（単位 9 の Mac 側）は範囲の外．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 §2 の予約から確定まで（slot，検証，署名，SQLite と Keychain への保存，送信，受領記録との照合）を Rust で行い，§2 の失敗の表の各行を試験している
- [ ] #2 §3 のページ取得（同じ revision のページまたぎ，取得中の上書き，読み取りリース，base の交換での再開）と，候補の journal → Keychain → activation を試験している
- [ ] #3 Keychain の書き込みの前と後でのクラッシュから再開して，送信の重複も取りこぼしも無いことを試験している
- [ ] #4 Clear Archive が衝突・クラッシュ・枠の回復の後に再開することを試験している
- [ ] #5 旧経路の試験がすべて通る
<!-- AC:END -->
