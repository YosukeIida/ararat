---
id: TASK-040
title: 同期中の Mac の編集が送信待ちから漏れて失われないようにする
status: Done
assignee: []
created_date: '2026-12-16T08:00:26Z'
updated_date: '2026-12-16T16:39:18Z'
labels: []
dependencies: []
references:
  - backlog/tasks/task-039 - 既存の-workspace-で設定の同期の画面を使えるようにする.md
type: bug
ordinal: 46000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期グループに属する workspace の書き込みが sync_outbox に入らないことがあり，その編集は次の install で同期済みの値に上書きされる．(A) 0.0.7 と preview.20 は再起動後の store をピンなしで開くので，その間の編集が outbox に入らない．(B) 書き込み中に Keychain の読み取りが一度でも失敗すると，sync/store.rs:265 が黙ってピンなしの書き込みに切り替える．2026-12-16 の時点で本番にグループは無い（design が確認）．この修正を公開するまで，design は provisioning proof に署名しない．同期を案内する Stable には TASK-039 とこの task の両方が要る．仕様は syncopen-design-1-reply.md，再現の詳細は syncopen-review-1.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 A と B を再現する core のテストがあり，修正前は失敗する
- [x] #2 同期中の Mac の書き込みが outbox に届かないとき，黙って通常の書き込みに切り替えず，編集は失われない
- [x] #3 Keychain の読み取りが一度失敗しても，ブラウザを使い続けられる
- [x] #4 同期の再開時に，同期済みの値と outbox の合計に一致しない records は，install が上書きする前に送信待ちに入るか，確認のために保留される
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の判断（syncedits-design-3.md）で，参照待ちの編集を保留する仕組みをやめ，TASK-041 の A，C，D の検証と回収の変更をこの task に移した．修正前の版の受信が止まる変更を含むので，TASK-044 と同じ release に入れる．develop への merge は先でよい．

fix/sync-unqueued-edits の 84f8e0ed に commit した（試験は 6713d5ba）．8 回目の審査で approve（syncedits-review-8.md）．AC は core の試験とメモリ上のピンで確かめた．実際の Keychain，アプリの画面，VM では確かめていない．

develop の e0de9465 に merge され，origin/develop にも入った．統合版の試験（design の実行）: core と FFI 681 件成功，Swift Testing 1,283 件と XCTest 8 件成功． VM（macOS 27.2.1，手元の中継）で 3 つの流れに合格した: オフラインでのタブの追加，改名，移動と再起動の後に約 57 秒で B に届く．消された space を指す規則が受理され，同期が続く．削除したプロファイルのタブが B のアーカイブに出て，復元すると A にも戻る．未検証: macOS 26，本番の中継，実機 2 台，実際の Keychain の障害．
<!-- SECTION:NOTES:END -->
