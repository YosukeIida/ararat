---
id: TASK-039
title: 既存の workspace で設定の同期の画面を使えるようにする
status: Done
assignee: []
created_date: '2026-12-16T07:37:17Z'
updated_date: '2026-12-16T16:39:17Z'
labels: []
dependencies: []
type: bug
ordinal: 45000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
既存の workspace があると，起動時に ProfileDeletion.init が通常の WorkspaceStore.open で開いた store を session に入れる．そのため main.swift の openRegularStore が呼ばれず，syncPlatform と workspaceSync が nil のままになる．設定の同期の画面には Sync is unavailable for this workspace. と出て，既存の利用者は同期を始められない（Stable 0.0.7 で確認）．仕様は syncopen-design-1.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 既存の workspace で起動するたびに，通常の session が sync platform と WorkspaceSync を持ち，store はピン付きの経路で一度だけ開かれる
- [x] #2 同期したことがなくピンも無い既存の workspace は，データをすべて保ち，復旧や復元されたコピーの状態に入らない
- [x] #3 同期グループに属する workspace は，再起動のあと同期を再開する
- [x] #4 プロファイルの削除は従来どおり動き，ブロック対象，保留中の削除，fallback はエンジンがプロファイルを開く前に読まれ，起動時のエラーは従来どおり起動を止める．Keychain の確認画面や起動の停止が起きない
- [x] #5 enableInitialShortcut の既定のショートカットは，新規の Stable の workspace だけに入る
- [x] #6 プライベートウインドウは同期を持たない
- [x] #7 クラッシュ後の再起動，最後のウインドウを閉じたあとの再表示，オンボーディングと Arc の取り込みに同じ抜けが無い
- [x] #8 既存の workspace で実際のアプリを起動し，同期の画面に設定の操作が出ることを調べる検査があり，914b528e では失敗する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
実装とレビューは完了し，fix/sync-existing-workspace に push した（5db923d4 が検査，eaa06ea7 が修正）．VM での relaunch-sync と merge は design が行う．既知の制限: (1) 0.0.7 か preview.20 でグループに入り，再起動後に編集した Mac では，その編集が修正版の最初の同期で失われる．2026-12-16 の時点で本番にグループは無く，TASK-040 を公開するまで作らせない．(2) 0 バイトの DB の横に中身のある -wal があると，SQLite が最初の読み取りで -wal を消す．同梱の 3.54.1 で，修正前と修正後の開き方で失うデータが同じことを確かめた．修正後は新規の workspace の既定のレコードが入る．未検証: 署名済みの app での Keychain の確認画面と待ち時間，再起動したグループの Mac の実際の送受信．

VM の検査（design，2026-12-16）: eaa06ea7 は macOS 27 と 26.4 の両方で relaunch-sync，relaunch，crash，profiledelete を含めて合格した．5db923d4 は 27 で relaunch-sync が終了コード 1（setup と create が false）になり，不具合を再現した．merge は preview.21 の公開の後に design が行う．

develop の e0de9465 に merge され，origin/develop にも入った．統合版の試験（design の実行）: core と FFI 681 件成功，Swift Testing 1,283 件と XCTest 8 件成功． AC の根拠: 1，2，5，8 は試験と VM の relaunch-sync（914b528e に検査だけを当てると失敗する）．3 は VM で，オフラインで編集した A を再起動し，オンラインに戻すと編集が B に届いた．6，7 はレビューでのコードの確認と VM の relaunch，crash．4 は試験と VM の profiledelete，起動時に Keychain を読まないことはコードで確かめた．公証済みの app での Keychain の確認画面は未検証．グループの Mac では，プロファイルの登録や削除の変更を書くときに Keychain の応答を待つことがある．
<!-- SECTION:NOTES:END -->
