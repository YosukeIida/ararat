---
id: TASK-109
title: '同期の作り直しの単位 6: merge の State を作り直す'
status: Done
assignee: []
created_date: '2026-12-21T08:02:43Z'
updated_date: '2026-12-21T12:53:24Z'
labels: []
dependencies:
  - TASK-106
ordinal: 115000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-redesign.md §7 の単位 6．merge.rs の State.batches，heads，checkpoint の欄と at(heads()) による再生を，Key ごとの Entry の frontier を永続化した表に替える（§5）．frontier を selected，winner，fields::rows に渡し，導いた workspace を修復する．§5 の merge と修復の場面を両方の配送順で確かめる．単位 5（統合済み）の上に乗る．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 merge.rs の State が Key ごとの frontier の表になり，batch の履歴と再生の経路が無い
- [x] #2 §5 の merge の規則（明示の削除が勝つ，復元はすべての削除を観測する，生成と存在を先に決める，(millis, counter, device, sequence) の比較，last_selected の最大，未知の版の保持）を両方の配送順で試験している
- [x] #3 §5 の修復（item_place，フォルダの循環，Today と Archive への退避，同じ fractional key，Clear Archive の再開）を両方の配送順で試験している
- [x] #4 Dot と依存（epoch，incarnation，連番）と observed_by の ≥ の比較を試験している
- [x] #5 旧経路の試験がすべて通る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: t1vc の実装ができた（syncmerge-1.md）．State を Key ごとの永続化した frontier に替え，旧ログの署名時点の検証は LogState に分けた．Rust 1,158 件と 4,000 タブの試験が成功．t1vd の審査中．

2026-12-21: 審査で差し戻し（syncmerge-review-1.md）．M-1 schema の版を上げていない（v9 の DB で最初の受信が止まる），M-2 sequence の比較の試験が効いていない．S-1 性能が基点より悪い（受信 150→216 ms，13 MB の行を毎回書き直す）ほか S-2〜S-6 も含めて t1vc が修正中．

2026-12-21: design の判断: SCHEMA_VERSION 11 で v2〜v10 の同期状態を初期化し，ワークスペースの編集だけを残して出荷してよい．条件: Settings › Sync は未設定として表示，旧い Keychain の同期の秘密を消すか参照しないことを試験，同期と無関係のデータが残ることを試験，利用者への文言は design が決める（design-to-orch-schema11.md）．

2026-12-21: 再審査 2 で差し戻し（syncmerge-review-2.md）．R2-M1: Keychain の -v9 の pins と鍵が残り，Settings › Sync が Restore sync になり新しい設定が失敗する．account を -v11 に改名し -v9 も掃除する形で t1vc が修正中．性能は受信 1 件 152〜165 ms → 105〜111 ms．

2026-12-21: design が更新後の案内を決めた（この単位に入れる）: 初期化の前に同期の設定があった DB だけに初期化と同じトランザクションで印を書き，Settings › Sync の設定のカードの上に一度だけ “Sync was turned off by this update.” / “This version of Ararat uses a new sync format. Your tabs, spaces and Archive on this Mac are unchanged.” / “To keep your Macs in sync, update Ararat on each Mac, then set up sync again.” とボタン「OK」．OK か新しい設定で消す．

2026-12-21: 再審査 3 で受理（syncmerge-review-3.md）．origin/feat/sync-state-merge 06662c66（develop 52217227 の上に試験 5d55e541，実装 06662c66）．orchestrator の確認: 規約，Rust 1,163 件，Swift 415＋965 件と XCTest 8 件が成功．受信 1 件（4,000 タブ）は基点 152〜165 ms から 105〜111 ms．positions の DB 保存は単位 7．

2026-12-21: develop に統合（d6517317）．VM での案内と Sync is off の確認は design．

2026-12-21: design の VM 確認で合格（案内，Sync is off，OK で消える，更新後の中継で再設定が成功，Restore sync は出ない．reports/schema11-fav-vm.md）．
<!-- SECTION:NOTES:END -->
