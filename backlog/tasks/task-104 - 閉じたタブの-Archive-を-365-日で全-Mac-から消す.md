---
id: TASK-104
title: 閉じたタブの Archive を 365 日で全 Mac から消す
status: Done
assignee: []
created_date: '2026-12-21T05:36:13Z'
updated_date: '2026-12-25T00:57:51Z'
labels: []
dependencies:
  - TASK-101
ordinal: 110000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
オーナーの決定（2026-12-21，design-to-orch-archive-retention.md）．これから Archive に入るタブだけを 365 日残し，期限を過ぎたものは全 Mac から消す（復旧フレーズでも戻らない）．今ある Archive は消さない．無断では消さない: Settings で期間を示し，消す前に知らせる（文言は design が決める）．削除は回収の規則（同意済みの範囲，1 日の上限）に従い少しずつ行う．材料は reports/syncitems-2.md．単位 8 の計測で証明の本文が 2 KiB 近くなり，比較例で 365 日の前に通常枠を超えると分かったら，期間を短くする案を design に戻す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 設計書に保存期間の節（対象，期限の起点，削除の手順と 1 日の上限，表示）が日英で入っている
- [x] #2 これから Archive に入るタブだけが 365 日で全 Mac から消え，今ある Archive と期限前の Archive は消えないことを試験で確かめている
- [x] #3 Settings に期間が示され，消す前に design の文言で知らせる
- [x] #4 削除が回収の規則（同意済みの範囲，1 日の上限）に従い，日をまたいで再開できる
- [x] #5 期限切れの削除の送信が，次の編集の送信間隔を延ばさない．削除を送ると通常枠の残りが 5,000 行を下回るときは，表示を出さずに翌日の UTC 0 時まで見送る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-21: design の判断で単位 9（回収）の後の単位 9a に入れる．Settings の期間と消す前の知らせも 9a に含め，単位 13 に分けない（消す仕組みだけが知らせ無しで develop にある状態を作らないため）．文言は 9a の指示書を書く前に design に聞く．設計書の保存期間の節は 9a の前に小さい commit で足す．

2026-12-21 design の文言（画面は英語）: Settings › Sync の行は見出し “Archived tabs”，値 “Kept for 1 year”，補足 “Tabs you archive from now on are removed from all your Macs after 1 year. Tabs already in Archive are kept.”．消す 7 日前から Archive の一覧の上に帯 “n tabs will be removed from Archive within 7 days. Restore a tab to keep it.”（n = 1 は “1 tab will be removed …”）．消した後は次に Archive を開いたとき 1 回 “n tabs archived more than a year ago were removed.”．同期を使っていない Mac では期限で消さないので，行も帯も出さない．

2026-12-21: design: 設計書の節（AC #1）は単位 6 の統合後に空いた席で書く（単位 7 と並べてよい）．

2026-12-21: 設計書の節（AC #1）を t1vf が書いている（worktree archiveretention，branch docs/archive-retention）．

2026-12-21: 設計書の節（§5，§7 単位 9a，日英）を origin/docs/archive-retention 043a4703（develop 73597a91 の上）に push．design の判断: 対象は適用後に明示的に Archive に入れたものだけ（起点は中継の UTC），予告は全 Mac が共通の期限から 7 日前に出す，DO が自分の時計で期限を確かめて削除を受ける，上限 1,024 件/UTC 日（回収込み 4,176 行），単位 8・9 の後．

実装時の注意: 節は期限切れの件数を day_budget に数えると書くが，day_budget は v1 と共有の schema で charge() が位置で INSERT する（syncack-review-1.md M-1）．列を足すと旧経路と既存の DO に及ぶので，単位 9 の中継側と同じく meta の空き行を使うかを実装の単位で決める．

2026-12-21: 設計書の節を develop に統合（52fc11dd）．実装（AC #2〜#4）は単位 8・9 の後．

2026-12-22: design の判断で t1vc が中継と core の部分を始めた（syncarchive）．条件: 削除は day_budget に普通に数える，1 日 1,024 件は meta n=5 とは別の meta の行に UTC 日と件数で持つ，day_budget と v1 の schema に触れない，期限は DO の時計，予告は全 Mac 共通の期限から，配備は単位 14 の後．2 台の検証と表示は単位 8 の統合後．単位 8 の審査の直しが先．

2026-12-22: t1vc の中継と core ができた（syncarchive-1.md）．core 1,213 件，Vitest 134 件，workerd 24 件，規約が成功．2 台の確認と表示は単位 8 の統合後．t1vd の審査待ち（単位 8，13，10 の後）．

2026-12-22: review-2 の審査 1 で差し戻し（syncarchive-review-1.md）．M-1: 削除が 1 日の上限に当たると通常の同期も翌日まで止まる．M-2: 自動アーカイブの期間を短くすると期限が早まり，予告なしにタブが消える．should-fix: 生き残った mutant 11 件の試験，1 日の残りが batch より少ないと使い切れない．M-2 の起点と，単位 13 の統合の後に直す順序を design に確認中（orch-to-design-unit9a-95.md）．

2026-12-22: design の決定（design-to-orch-unit9a-96.md）．タイマーの起点は最後の活動＋30 日（ArchiveAfter の最大値）．期限切れ batch の 507 は削除だけを翌日の UTC 0 時まで待たせ，通常の同期は続ける．1 日の残りが batch より少なければ翌日に回す．件数 removed は状態を入れ直しても引き継ぐ．単位 13 の統合の後に直す（syncarchive-implementation-2.md）．

2026-12-22: 基点を単位 13 の先頭（394d0482）に移し，t1vf が競合の解消と審査の指摘の直しを開始（syncarchive-implementation-2.md）．

2026-12-22: t1vf が基点の移動と審査 1 の指摘の直しを完了（syncarchive-2.md．snapshot は refs/orch/syncarchive-2）．Rust 1,237/0/54，npm test が成功（t1vf の記録）．review-2 が審査 2 を実行中．受理の後，単位 10 が入った develop に移す．

2026-12-22: 審査 2 で差し戻し（syncarchive-review-2.md）．審査 1 の指摘は直っている．must-fix: 続けたタブの操作が 1 つの commit にまとまらない，期限切れの削除が保留の件数と上限の表示と送信間隔に出る．t1vf が単位 10 の入った develop に移して直す（syncarchive-implementation-2-3.md）．期限前のオフラインの復元が負ける件は design に確認中（orch-to-design-unit9a-105.md）．

2026-12-22: 期限前のオフラインの復元は，削除が勝つ規則を変えず，失った Mac に通知する（design-to-orch-unit9a-106.md）．この単位には入れず，統合の後に別の小さな回（TASK-117 の一部）で作る．

2026-12-22: 審査 2 の指摘を直し，単位 10 と 13 の入った develop（2435cdf1）に移した（syncarchive-3.md，refs/orch/syncarchive-3）．review-2 が審査 3 を開始．

2026-12-22: 審査 3 で差し戻し（syncarchive-review-3.md）．前回の指摘と単位 10 との統合は受理．残りの must-fix: 同期の実行をまたぐと同じタブの操作がまとまらず，残りの枠が少ない日に未送信の編集が溜まる．t1vf が TASK-122 の実装の上に重ねて直す（syncarchive-implementation-2-4.md）．削除の送信が次の編集を待たせる件は design に確認中（orch-to-design-expiry-119.md）．

2026-12-22: 削除と編集の送信間隔の決定（design-to-orch-expiry-120.md）を，t1vf の今の回に入れた．残りが毎日 5,000 行を下回ってから Mac を使う場合は削除が進まないが，許容して設計書に書く．

2026-12-22: 審査 3 の指摘と決定 120 を実装し，TASK-122 の実装の上に統合した（syncarchive-4.md，refs/orch/syncarchive-4）．審査 4 は review-2 の TASK-120 の審査の後（syncarchive-review-2-4.md）．

2026-12-22: 審査 4 の前に，TASK-122 の直した版の上へ移す（syncarchive-implementation-2-5.md，t1vf）．審査 4 は移した版で行う．保留中も期限切れの削除が進むかを確認する．

2026-12-22: 審査 4 の先行分（syncarchive-review-4a.md）: 決定 120 は問題なし．Clear Archive の送信待ちの間に届いたほかの Mac の変更が手元の DB に入らず，もう一度 Clear すると失われる（前からある）．9a で直す．期限の対象を明示的な Archive だけにするかを design に確認中（orch-to-design-archive-132.md）．

2026-12-22: 期限の対象は，Archive への移動が記録されたタブだけにする．決定 96 の 1 は取り消し（design-to-orch-archive-133.md）．

2026-12-22: t1vf が再開（syncarchive-implementation-2-5.md）．refs/orch/syncsplit-3 の上へ移した．

2026-12-22: 統合の前に，2 台の乱数の試験を新しい種で 500 本流し，失敗 0 を確認する（design-to-orch-random-139.md）．

2026-12-22: 直し 5 ができた（syncarchive-5.md，refs/orch/syncarchive-5，親 syncsplit-3）．t1vf の試験は Rust 1,338 件，npm（HTTP 65 件）が成功．最初の実行で失敗した sync_tree の 1 件は，負荷で 200 ms の待ちを超えたときの試験側の問題と確認し，synclock で直す．審査 4 は review-2（syncresetui の審査の後）．

2026-12-22: 審査 4 は差し戻し（syncarchive-review-4.md）．保留に依存する編集か Clear が残ると，その Mac は期限切れの削除を送らない．データの喪失と誤削除は無い．t1vf が直す（syncarchive-implementation-2-6.md）．

2026-12-22: 審査 4 の 3 件を直した（syncarchive-6.md，refs/orch/syncarchive-6）．t1vf の試験は Rust 1,347 件，npm（HTTP 65 件）が成功．審査 5 待ち（syncarchive-review-2-5.md）．

2026-12-22: 審査 5 も差し戻し（syncarchive-review-5.md）．送信待ちや分割を挟むと Clear が効かず，タブが残る．誤って消す問題は無い．t1vf が直し，保存し忘れを検出する確認も試験に入れる（syncarchive-implementation-2-7.md）．

2026-12-22: 審査 5 の 2 件を直した（syncarchive-7.md，refs/orch/syncarchive-7）．送信待ちの保存し忘れを試験のビルドで毎回検出する．審査 6 待ち（syncarchive-review-2-6.md）．

2026-12-22: 審査 6 で受理（syncarchive-review-6.md，指摘なし）．syncnotice が develop に入ったら refs/orch/syncarchive-7 を載せ替え，乱数の試験 500 本を流して統合を頼む．

2026-12-22: syncnotice の上に載せ替えた（syncarchive-8.md，refs/orch/syncarchive-8）．載せ替えの審査と，orchestrator の試験を進めている．

2026-12-22: TASK-120，116，117 の画面の上に載せ替えた（syncarchive-10.md，refs/orch/syncarchive-10）．期限の判定を中継から取り直した時刻で行う直しと試験が入った．載せ替えの審査（syncarchive-review-8.md）と，orchestrator の試験を進めている．

2026-12-22: 最後の載せ替えは審査で受理（syncarchive-review-8.md，必須なし）．Rust 1,408 件，npm 148 と HTTP 108 が成功．残りは乱数の 500 本と，TASK-116，117 の画面の後の統合．

2026-12-22: 乱数の試験 500 本（63000〜63499．うち 250 本は期限切れの削除が起きる条件）は失敗 0．統合は TASK-117 の画面の次．

2026-12-22: develop aa6ccd43 の上に載せ替えて feat/sync-archive-retention を push し，統合を依頼した（orch-to-design-archive-167.md）．

2026-12-22: develop に統合（adc1c610）．macOS 1,402 件と XCTest 8 件が成功．残るのは #3 の Settings の表示．

2026-12-25: 期限の表示（Settings の行，7 日前の帯，消した後の通知）が，3 つとも画面に無いとわかった．
- core の関数はあるが，呼ぶのは試験だけ．
- v0.0.11-preview.1 の変更点には「7 日前に帯を出す」と書いてあり，事実と違う．
- 次の Preview に入れる．最も早い削除は約 1 年後なので，今消えるタブは無い．

2026-12-25: #3 は未完のまま，どの席にも渡っていなかった．Settings の行，7 日前の帯，消した後の通知の 3 つとも画面に無い（021802a4 の macos/Sources に文言が無く，archive_retention と archive_removals を呼ぶのは試験だけ）．design の決定（624）: 次の Preview に入れる．文言は docs/sync-redesign.md:328〜331 のまま．順番は空の分割の直しと TASK-190 の後．審査では，製品の画面から core の関数が呼ばれていることを見る．時計を進めた VM での画面の確認は design．

#3 は実装と審査が済み．同期の組の task で統合と VM の確認をする

2026-12-25: 実装と審査は済み，全試験も合格（8e872fb8）．乱数 500 種（TASK-194）の後に統合する

2026-12-25: macOS 27 の VM（8e872fb8）で，実際に Archive を開いて確かめた（reports/verify-vm-sync-set.txt，data/syncset-hand）．保存期間は同期が入の時だけ出る．8 日前は出ず，7 日前から帯が出る．消えた後の知らせは，次に Archive を開いた時に 1 回だけ出る（設計書のとおり．OK のボタンは無い）．同期の前から Archive にあったタブと，戻したタブは残る．残りは統合

2026-12-25: develop に統合した（caf4416e）
<!-- SECTION:NOTES:END -->
