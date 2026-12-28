---
id: TASK-214
title: '同期: 古い方式が有効な時だけ動く処理が，今のアプリから届くかを確かめ，届かない物を消す'
status: Done
assignee: []
created_date: '2026-12-25T01:13:14Z'
updated_date: '2026-12-28T21:25:20Z'
labels:
  - unit:old-log-4-5
dependencies:
  - TASK-172
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/old-sync-removal.md
priority: medium
ordinal: 220000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-172 で古い方式の経路を消した後も，Store の sync_enabled が真の時だけ動く処理が残っている（core/ararat-core/src/sync/archive.rs:47 の snapshot_archive_view，sync/store.rs:1145，sync/store/initial_publish.rs，ararat-ffi/src/lib.rs の 367，516，1226 行の付近）．TASK-206 のレビュー（reports/review-206.txt）で，期限だけで Archive に表示する処理は新しい同期では動かないと分かった．古い版の DB を持つ Mac が更新した時の扱い（移行，停止の判定）に使う物は残す．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 sync_enabled が真になる道を全部挙げ，利用者の Mac で起きるかを file:line で示している
- [x] #2 届かない処理と，それだけを守る試験を消し，消した理由を commit log に書いている
- [x] #3 古い版の DB から更新した Mac の動作が変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 届くかの調査を子（DeepSeek．読むだけ）に渡した

2026-12-25: DeepSeek の調査（reports/old-sync-reach.txt）．製品の入口から sync_configuration の行を書く処理は無く，0.0.9 と 0.0.10 の DB は移行で行が消える．sync_enabled が真の枝は，どれも製品から届かない．消す時は，旧 DB の移行とローカルのデータの保持を守る試験（legacy_tree_test，t4_old_database など）を残す．実装は，まとめている同期の仕事を統合した後に Codex へ出す（initial.rs，creator.rs が重なるため）
- DeepSeek の実績（6 件目，調査）: 1 回で完了．約 13 分

2026-12-25: まとまりを after-sync-4 に合わせられたので，統合を待たずに，それを土台にして子（Codex）に渡した

2026-12-25: 子が，古い方式を有効にする公開の入口を 1 つ見つけて止まった（sync_check.rs:83 の open_sync_pins_fixture）．使うのは LegacyCleanupTests だけで，製品からの呼び出しは無い．古い DB を作る試験の入口として残し，続けてもらった．DeepSeek の調査の『Swift からの呼び出し無し』は，この点で不正確だった

2026-12-25: 最初のまとまりが届いた（old-sync-removal，957ef431 と dc506dd4．製品で約 120 行の削除）．古い方式の Archive の表示とその控えを消した．画面に返す内容は，古い方式が無効な時の道と同じ．親が差分を読んだ．全試験を流している
- 残りの切り方（子の提案．reports/old-sync-removal-2.txt）: (1) sync_archive_view，sync_clear_preview と古い Clear の待ち行列，(2) 古い初回の公開と再登録，(3) 古い送受信とチェックポイント，(4) sync_enabled と残りの分岐．Codex の週の残りが少ないので，次の週の枠で続ける

2026-12-25: 最初のまとまりを含む版で，Rust 1526 件と Swift 1535 件が合格．after-sync-4 に加えた

2026-12-25: 2 番目のまとまり（古い Clear の待ち行列）を子（DeepSeek，old-clear-removal）に渡した．土台は 151 の直しの上（9bea28e4）

2026-12-25: 2 番目のまとまりが届いた（old-clear-removal，dd5a15c9．製品で約 140 行，試験で約 1,270 行の削除）．親が製品の差分を読んだ．同期なしの Clear の処理は同じ．消した試験 23 件が今の方式でも守られているかを，子（Claude）が照合している
- DeepSeek の実績（13 件目，実装）: 1 回で完了．約 55 分

2026-12-25: 2 番目のまとまりのレビュー（reports/old-clear-review.txt）: 統合を止める指摘は無し．消した試験 25 件のうち，今の方式で守る試験が無かった 4 つの動作の試験を，親が足した（0de426dc．移行の DELETE を外すと失敗することを確認）

2026-12-25: 2 番目のまとまりを develop に統合した．残りは，古い初回の公開と再登録，古い送受信とチェックポイント，sync_enabled と残りの分岐

2026-12-25: 3 番目のまとまり（古い初回の公開と再登録）を子（DeepSeek，old-publication-removal）に渡した

2026-12-25: 3 番目は，製品の削除が 685 行で上限（600 行）を超えると分かり，変更せずに止まった（reports/old-publication-removal.txt に呼び出しの一覧）．親が上限を 800 行にし，新しい子（DeepSeek，old-publication-removal-2）に続きを渡した．write_local と store.rs の分岐は次に回す

2026-12-25: 続きの子も，表の食い違い（残す sync_initial_needs_cut が Publish::save を呼ぶ）で変更せずに止まった．親が save を残すと決め，小さい食い違いでは止まらない指示にして，新しい子（old-publication-removal-3）に渡した
- DeepSeek の実績（16〜18 件目）: 調査は正確だが，指示書の条件に厳しく従って 2 回止まった．上限と，食い違いの時の扱いを，先に指示書に書く

2026-12-25: 3 番目のまとまりが届いた（old-publication-removal-3，1e32289b．製品 696 行，試験で約 3,600 行の削除）．消した試験 46 件は今の試験との対応の表付きで，対応の無かった 7 件は今の入口に書き換えた．子（Claude）が照合している

2026-12-25: 3 番目のレビュー（reports/old-publication-review.txt）: 製品を止める指摘は無し．対応表には誤りが多く，両方の Mac が同じ ID の行を持つ初回の参加を見る試験が失われていた．照合した子が書いた 9 件を足し，消したプロファイルの場合も加えた．前からある問題は TASK-222 と 223 に分けた．設計書の古い記述は子（DeepSeek，old-protocol-docs）が直している

3 番目のまとまり）．残りは，古い送受信とチェックポイント，write_local と store.rs の分岐，enable_sync と sync_enabled

2026-12-25: 設計書の古い記述を消した（DeepSeek が 1 回で完了）．まだコードに残る古い処理の記述の一覧は reports/old-protocol-docs.txt

2026-12-26: 4 番目（古い送受信とチェックポイント）は，先に読むだけの調査で単位の切り方と試験の対応を決める（DeepSeek，old-log-survey）

2026-12-26: 残りの調査が終わった（reports/old-log-survey.txt）．約 8,000 行あり，17 の単位に分けて順に消す（4-1〜4-8 が送受信とチェックポイント，5-1〜5-8 が store.rs と共通の型，6-1 が enable_sync）．親の決定: SCHEMA_VERSION は 12 のままにし，移行が読む表と空の古い表は残す．古い World の試験が一度に消える 4-3 の前に，代わりの試験が無い動作（同書の 3-C と未読の分）の試験を今の入口で先に足す．4-1 を子（DeepSeek，old-checkpoint-removal）に渡した

2026-12-26: 4-1（チェックポイント）が届いた（old-checkpoint-removal，6ae4e491，製品 481 行の純減．試験の削除は無し）．親が差分を読み，問題なし．TASK-225 と合わせて統合する．4-3 の前の準備として，古い試験の土台（sync_world）を今の同期に差し替え，本文を変えずに動かす作業を子（DeepSeek，world-on-replica）に渡した

4-1 チェックポイント）

2026-12-26: 古い試験の土台を今の同期に差し替える試みの結果（reports/world-on-replica.txt）: sync_tree，sync_no_space，sync_shortcuts の 50 件のうち，24 件は本文のまま通る，14 件は古い仕組みだけを見る，12 件は落ちる．製品の修復の 1 行を外すと 3 件が落ちる．落ちた 12 件とほかの file で試した 8 件が，仕様の違いか今の同期の不具合かを，子（Claude，world-failures）が判定している

2026-12-26: 落ちた 20 件の判定（reports/world-failures-final.txt）: 今の同期の不具合が 2 つ（TASK-227 並べ替えが移動を取り消す，TASK-228 入れ物の入れ替えで同期が止まる），仕様の違いが 15 件（期待を直して戻した），土台の作り方が 2 件

2026-12-26: 今の同期で動くようにした古い試験（sync_tree 37，sync_no_space 1，sync_shortcuts 2，古い仕組みだけを見る 14）を develop に統合した

2026-12-26: 4-2（古い復旧，鍵の交代，v1 の要求）を develop に統合した（071720f7，製品 583 行の削除）．消した試験 7 件の対応は親が確認した．次の全試験のまとまりで中継と乱数を流す．次は 4-3．その前に，残りの古い試験の file（sync_reorder は TASK-227 で移している）を今の同期の土台へ移す

2026-12-26: 残りの古い試験 256 件を移し終えた（world-port-2，DeepSeek）．今の同期で動く物 62，古い仕組みだけの物 182（tests/legacy/），判定待ち 12（data/task214/failing-2.patch）．判定は子（Claude，world-failures-2）．develop との統合は試験の後

2026-12-26: 古い試験の移し替えを develop に統合した（core の試験 1318 件が合格．製品の変更なし）．次は判定待ち 12 件と，4-3（reports/old-log-survey.txt）

2026-12-26: 判定待ち 12 件の結果（reports/world-failures-2-final.txt）: 不具合 2 件（TASK-233，234），文書の食い違い（TASK-235），直し済み 1，意図どおり 2（空の分割．試験の台帳を直す）．抜き取りで，legacy に入れた 17 件以上が今も起こる場面と分かった．誤って書き換えた期待も 2 件ある（TASK-233）．戻し終わるまで 4-3 で legacy を消さない（world-port-3，DeepSeek）

2026-12-26: 今も起こる場面の試験 28 件を legacy から戻して develop に統合した（world-port-3）．sync_batches は 400 行で 1 本 5 分以上かかったので 100 行にした（主な送信は 2 回以上に分かれる）．保留が残る不具合は TASK-236．legacy に残るのは古い仕組みだけの物で，次は 4-3（TASK-230，233，234 の統合の後）

2026-12-26: 4-3 と 4-4 を子（DeepSeek，old-log-4-3）に渡した

2026-12-26: 4-3 と 4-4 が届いた（製品 -825 行，試験 約 -15,200 行）．sync_merge の 17 件は，元の調査が本文を読まずに古いと書いた物で，今も使う records::parse の試験が混ざっていた．Claude が 1 件ずつ監査し，今も起こる場面を今の土台へ戻す（old-log-audit）．その後に統合する

2026-12-26: 監査（reports/old-log-audit-final.txt）で，今も起こる場面を見ていた試験を 21 件戻した．どれも，対応する条件を外すと落ちる．仕様と食い違う 2 点は別の task．develop と合わせた試験の後に統合する

2026-12-26: 4-3 と 4-4 を develop に統合した（20108012．製品 -825 行，試験は 21 件戻して約 -15,000 行．core 1,252 件が合格）．4-5 と 4-6 を子（DeepSeek，old-log-4-5）が始めた．試験を消す時は本文を読んで理由を書く決まりにした

2026-12-26: 仕様書の 89 行と 95 行（日本語版）に，古い保留（blocked），journal の番号の説明が残る．最後の単位で，コードと一緒に消す

2026-12-26: 4-5 と 4-6 を develop に統合した（製品 -650 行．試験は変えていない．core 1,254 件が合格）．FFI の sync_check_progress は，書き手がもう無いので常に None．Swift の表示と一緒に最後の単位で消す．次は 4-7（store.rs の古い送受信）と 4-8（古い導入）

2026-12-26: 4-7 を子（DeepSeek，old-log-4-7）が始めた．土台は 246 と 260 を合わせた branch

2026-12-26: 4-7 が届いた（old-log-4-7，製品 約 -700 行．試験は 9 件削除，ほかは今の入口へ書き換え．core 1,269 件が合格）．Claude が消した試験と書き換えを監査中（old-log-4-7-audit）

2026-12-26: 4-7 の監査が終わった．消した 9 件のうち 6 件に，今も必要な期待が混ざっていたので戻した（367c7f28．core 1,274 件が合格）．246 と 260 と 4-7 を合わせた branch は preview.5 の公開の後に統合する．次は 4-8

2026-12-27: 4-7 を develop に統合した（8b416eb8）．4-8 を子（DeepSeek，old-log-4-8）が始めた

2026-12-27: 4-8 を develop に統合した（製品 -733 行，試験は減っていない．core 1,274 件が合格）．5-1 を子（DeepSeek，old-log-5-1）が始めた

2026-12-27: 5-1 と 5-2 を develop に統合した（製品 約 -2,000 行．試験は減っていない）．5-3 と 5-4 は試験中，次は 5-5

2026-12-27: 5-3，5-4，5-6 と 5-7 の一部を develop に統合した．残り: 5-5，5-7 の残り，5-8，6-1

2026-12-28: owner の承認で Medium．残り（5-5，5-7 の残り，5-8，6-1）を Codex（old-log-final，medium）に出した．0.0.15 には入れない

2026-12-28: merge.rs の advance_checkpoint は，今も使われないと rustc が警告する（5-8 で消す）

2026-12-29: 5-5，5-7 の残り，5-8，6-1 の大部分が届いた（old-log-final，d7e020ba4．差し引き -1,956 行．core 1,403 と ffi 217 が合格．試験の削除は 0 件）．残りは recovery_commit.rs の sync_enabled の呼び出し 1 つと，それが使う読み取り（301 の統合の時に消す）．old-log-final-review（Claude medium）

2026-12-29: レビュー（old-log-final-review）: 製品に止める指摘なし．版 2〜12 の移行は同じ．試験の fixture の 1 行（交代ごとに違う base）を親が直した．301 と合わせて，最後の sync_enabled，sync_active，sync_configured も消し，0.0.16 の束に入れた．sync_configuration の表は，0.0.9 と 0.0.10 からの更新に要るので残す．全試験を流している

2026-12-29: ��#3: 0.0.14 と 0.0.15 で作ったデータを候補で開き，DB の全レコードが一致（upgrade-0016）
<!-- SECTION:NOTES:END -->
