---
id: TASK-112
title: '同期の作り直しの単位 7: transport と store をつなぐ'
status: Done
assignee: []
created_date: '2026-12-21T11:09:46Z'
updated_date: '2026-12-21T15:15:44Z'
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
- [x] #1 §2 の予約から確定まで（slot，検証，署名，SQLite と Keychain への保存，送信，受領記録との照合）を Rust で行い，§2 の失敗の表の各行を試験している
- [x] #2 §3 のページ取得（同じ revision のページまたぎ，取得中の上書き，読み取りリース，base の交換での再開）と，候補の journal → Keychain → activation を試験している
- [x] #3 Keychain の書き込みの前と後でのクラッシュから再開して，送信の重複も取りこぼしも無いことを試験している
- [x] #4 Clear Archive が衝突・クラッシュ・枠の回復の後に再開することを試験している
- [x] #5 旧経路の試験がすべて通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: t1vc の実装ができた（synctransport-1.md）．Rust 1,173 件，署名保存の前後の中断の試験，v2 の双方向の HTTP 試験が成功．回収位置が予約後に進んだ場合は 409 に変えた．t1vd の審査中．

2026-12-21: 審査で差し戻し（synctransport-review-1.md）．must-fix: change_roster を通る試験が無く base の交換での再開が未確認．交代の後に [409, null] で確定済みの attempt を捨てる問題と，receipt が残った NewBase で同期が止まる問題も同じ箇所．should-fix 7 件（freeze の拒否を使い切り扱い，受領記録の照合・Clear の内容変更・同期中の Keychain 不一致の試験が無い ほか）．t1vc が修正中．

2026-12-21: t1vc の修正ができた（synctransport-2.md）．must-fix と should-fix 7 件を直し，審査の mutant 17 件をすべて検出．Rust 1,187 件が成功．10 万項目で Store の編集 934 ms，Replica の保存 726 ms，WAL 約 80 MB．t1vd の再審査中（性能を基点と比べる）．

2026-12-21: 再審査 2 で受理（synctransport-review-2.md）．単位 8 の前に決めること: N1 保存のたびに Image 全体（10 万項目で 39.7 MB）を書き，1 件の編集に約 4.7 秒・WAL 約 400 MB（基点 v1 は 3.5 秒・33 KB），N2 同じ epoch の名簿変更の前に他の端末の確定があると同期が止まる．design に確認中．

2026-12-21: design の判断: N1・N2 とも branch の中で直してから統合する．N1 の条件: 変わった Key だけを書き保存を 1 回に，10 万項目で 1 件の編集が 3.5 秒以下，1,000 と 10 万項目の WAL の差が 10% 以内．N2 の条件: scope が変わる直前の proof まで適用してから名簿変更，手元の workerd で 2 本の試験．t1vc が修正中．

2026-12-21: t1vc の 3 回目ができた（synctransport-3.md）．10 万項目の編集の中央値 v1 3,271.5 ms → v2 587.2 ms，編集の WAL は 1 千・10 万項目とも 16,512 B，activation 292 ms．名簿変更の前後と上書きの workerd の試験 3 件，mutant 29 件，Rust 1,192 件が成功．t1vd の再審査中．

2026-12-21: 再審査 3 で差し戻し（synctransport-review-3.md）．N1 は条件を満たす（10 万項目で編集 586 ms，編集の WAL 16.5 KB）．新しい must-fix: 同じ epoch の名簿変更 2 回と間の上書きで受信が止まる（workerd で再現）．pin の書き込みが確定 1 件で 2 回の点は design に確認中．t1vc が修正中．

2026-12-21: design が承認: N1 の保存 1 回は編集ごとの SQLite の保存の条件で，確定ごとの Keychain の pin は対象外．pin の 2 回（送信前は §2 の手順 3，照合後は確定状態）は設計どおり．確定 1 件に 2 回で編集数・項目数に依らないことを試験か計測の表に残す．

2026-12-21: t1vc の 4 回目ができた（synctransport-4.md）．名簿変更 2 回・3 回と上書きの失敗を再現して直し，N2 を含む 6 本が成功．pin は編集 1・2・16・64 件と項目 1 千・10 万で確定ごとに 2 回．Rust 1,193 件，HTTP 24 件，mutant 29 件．t1vd の再審査中．

2026-12-21: 再審査 4 で受理（synctransport-review-4.md）．orchestrator が commit して feat/sync-state-transport に push（37961b24 試験，efb955d7 実装，8565621b 設計書）．orchestrator の確認: 規約 OK，Rust 1,193 件成功・失敗 0，server の npm test 終了コード 0（Node 2，Vitest 106，HTTP 24）．FFI と macOS は変えていないので Swift は走らせていない．統合後の引き継ぎ: 計測の道具（TASK-113）の driver は回収位置が進んだ commit の拒否を 400 から 409 に替える．

2026-12-21: design の統合で中継の 500（meta の列が 5 なのに INSERT が 2 値）．develop と合わせた木で sync_http の state 7 件が失敗．統合は取り消し済み．t1vc が develop を branch に merge して INSERT を直している（rebase せず）．

2026-12-21: t1vc の 5 回目（synctransport-5.md）．develop c93aaafa を衝突なしで merge．原因は試験用 Worker の /seed-state が meta に 2 値で INSERT していたこと（本番の中継は無関係）．meta(n,b) に直し，4 行目を [revision, manifest] にした．npm test（Vitest 131，HTTP 24，state-rotation 21），Rust 1,193 件が成功．orchestrator が merge 49405730 と修正 6fa0abb0 を用意（未 push）．t1vd の審査中．

2026-12-22: 審査 5 で受理（synctransport-review-5.md）．orchestrator が merge 49405730 と修正 6fa0abb0 を push．orchestrator の確認: 規約 OK，Rust 1,193 件，npm test 終了 0（Vitest 131，HTTP 24）．design の統合待ち．

2026-12-22: design が develop に統合（merge 6ccb2140，task のファイル 94e9b12a）．
<!-- SECTION:NOTES:END -->
