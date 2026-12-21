---
id: TASK-088
title: 同期中の Clear Archive で，確定した行をすぐ一覧から外す
status: Done
assignee: []
created_date: '2026-12-17T18:56:29Z'
updated_date: '2026-12-18T05:09:41Z'
labels: []
dependencies: []
priority: medium
ordinal: 94000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
design の VM（2026-12-18，3,116 行，分割 20 組）で見つかった．同期中の Clear Archive は 64 件ずつ 12 秒から 15 秒ごとに消すので，3,000 行で約 10 分かかる．その間，待っている行が Library に残り，進んでいる表示も無いので，失敗したと思われる．確定した時点で，待ち行列にある行を一覧と検索から外す．待ち行列から外れた行は今の規則どおり戻す．記録と削除の順番は変えない．あわせて，確認の一覧の 2 点（左端の文字が欠ける，行が多いと途中から表示される）を直す．Stable の条件ではない．公開までに審査が通れば入れる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 同期中に Clear Archive を確定すると，対象の行がすぐ一覧と検索から消え，再起動しても戻らない
- [x] #2 別の Mac や手元の復元で待ち行列から外れた行は，一覧に戻る
- [x] #3 確認の一覧が先頭から表示され，左端の文字が欠けない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
design の VM の実測では，3,116 行が消え終わるまで約 14 分かかった．

t1t4 の直しができた（clearshown-1.md，snapshot 6d187f04，d251bb66 の上）: 確定した行がすぐ一覧と検索から消え，再起動しても戻らない．席の Rust 1,046 件と Swift 1,357 件が成功．私の確認で 1 点を戻した: SQLite の update_hook は WHERE の無い DELETE で呼ばれないので，古い待機の集合が残るおそれがある（clearshown-implementation-2-2.md）．審査は clearshown-review-1.md．

第 2 版（2eabe266，Round 2）: 私が気にした 2 点はどちらも実際に起き，直った（全件の削除の後に再びアーカイブした行が隠れる，読み取りの失敗の後に読み直さない）．席の Rust 1,048 件が成功．DB の接続に authorizer を付けるので，Stable に入れずに次の更新に回す案を審査に聞いている．

審査（clearshown-review-1.md）: 第 2 版に必須の修正なし，小さい点が 3 件．Stable には入れず，次の更新に回すことを審査と私が勧めた．hook と authorizer を外し，total_changes() で読み直す簡単な形に直してから，Stable の後の積み重ねに載せる．

design の決定（2026-12-18）: 確認の一覧の 2 点も含めて，すべて次の更新に回す．リリースノートの案に，同期中の Clear Archive は 64 件ずつ消えることを足した（knownlimit-1.md）．

第 3 版（clearshown-3.md，snapshot ac656f1e，TASK-090 の上）: hook と authorizer を外し，審査の 3 点も直した．席の core 916 件，FFI 165 件，Swift 1,366 件が成功．審査待ち．

審査（orderkeys-review-1.md）: 第 3 版は可．必須の修正なし．

最初の更新の完成版 f22c669e（7836c371 の上の 35 commit）で orchestrator の全試験が成功: core と FFI 1,089 件（27 件は既定の対象外），Swift 415 件と 949 件，XCTest 8 件，失敗 0．審査の乱数の試験の後に push する．

審査の乱数の試験も合格（update1-review-1.md）．origin/merge/first-update（f22c669e）を push し，design に渡した（orch-to-design-update1-39.md）．merge と VM を待つ．

design の VM（8cdf3b7e）: 確定した行はすぐ一覧から消え，検索と再起動でも出ず，次の確認は新しい 1 件だけ．左端の欠けは直った．確認の一覧は今も途中（mix-034 あたり）から開く．前の試験は窓なしで，実際のシートを見ていなかった．t1t4 が直す（clearshown-implementation-2-4.md）．

design の VM で合格（一覧が途中から開く点を除く）: オフラインで確定してもすぐ消え，Clear Archive は無効になり，検索でも再起動でも出ない．次の確認は新しい 1 件だけ．別の Mac が送信待ちのタブを戻すと両方に残り，もう一度アーカイブすると一覧に出る．3,000 件以上の一覧と VoiceOver は見ていない．

design の画像（data/update1-vm/b1-clear2.png）: 確認の一覧は Archive と同じ並びのまま途中（mix-033 あたり）までスクロールして開く．データは clear-fixture-mixed.json の Mixed フォルダ（120 件）の削除．あわせて core の sync_clear_preview が ID の順に並べ替えている点も，Archive と同じ順に直す（design の希望）．

一覧の直し（clearshown-4.md）: 検索欄からのクリックで最初の焦点は Cancel，Tab で一覧へ，選択と表示は先頭，並びは Archive の順．Swift 52 件，FFI 23 件が成功．真ん中まで動く現象は画面外のホストでは直す前も再現しないので，design に前面の VM で確かめてもらう．審査を待つ．

一覧の直しの審査（clearshown-review-4.md）: 必須 1 件．並び順の変更で，確定の記録（ordinal と 64 件ずつの順）まで表示の順になり，既存の試験が失敗する．表示だけを Archive の順にし，記録は ID の順のままにする（t1t4）．Tab と Return，Escape は確認済み，VoiceOver の音声は未確認．

一覧の 2 回目の直し（clearshown-4 の 03，04）: 表示は Archive の順，確定は ID の順．sync_catchup 全 109 件を含む core 232 件，FFI 25 件，Swift 52 件が成功．審査を待つ．

直しを merge/first-update に足した（854a7507，f22c669e の上の 8 commit）．orchestrator の全試験が成功: core と FFI 1,091 件，Swift 415 件と 953 件，XCTest 8 件，失敗 0．design の VM を待つ（orch-to-design-update1-42.md）．

design の VM（854a7507）: 開いたときは先頭（mix-000）で焦点は Cancel になった．Tab を 1 回押すと一覧に焦点が移り，真ん中（mix-074 あたり）までスクロールし，焦点の枠も見えない（data/update1-vm/c3-tab.png）．前の「途中から開く」もこれだった可能性が高い．t1t4 が直す（clearshown-implementation-2-6.md）．merge はこの直しの後．

3 回目の直し（clearshown-4 の 05，06）: Tab で一覧に入ると選択行を見せ，焦点の枠を表示域の中に描く．Swift 全 1,376 件が成功．中央へ動かす呼び出し元は特定できていない．短い審査と design の前面の VM を待つ．

probe（作り直し）の画面外の試験: 一覧の becomeFirstResponder の直後に，AppKit の NSFocusController._tryToScrollForUpdateContext: が中央（y=364＝(908−180)/2）へのスクロールを求めた．焦点の矩形（文書全体）を中央へ寄せる動きとみる．design が前面の VM で確かめる．

原因が確定した（clearprobe-design-2.md，前面の VM）: Tab で一覧が最初の応答者になった後，AppKit の NSFocusController._tryToScrollForUpdateContext: が焦点の矩形（文書全体）を中央（y=1036＝(2252−180)/2）へ寄せる．焦点の矩形を表示域に収める直しだけを残し，becomeFirstResponder で戻す部分は外す（t1t4，clearshown-implementation-2-9.md）．

4 回目の直しの審査（clearshown-review-7.md）: 受け入れ可．NSFocusController からの中央への要求を Tab の処理中だけ打ち消す，原因の場所の直し．確認シートの一覧だけで，Archive のホイール，検索，更新には及ばない．VoiceOver の移動は未確認（VM の手順に足す）．Tab で入った時に選んだ行へは動かさず，今の表示を保つ（design に確かめる）．

Tab の直しを merge/first-update に足した（bc1b8dea，854a7507 の上の 2 commit）．orchestrator の全試験が成功: core と FFI 1,091 件，Swift 415 件と 953 件，XCTest 8 件，失敗 0．design の前面の VM を待つ（orch-to-design-update1-44.md）．

design の判断: Tab で一覧に入ったときは選んだ行まで動かさず，今の表示を保つ．確認の一覧は読むだけで，選んだ行に意味がないため．先頭から開くので，ふつうは先頭が見える．

design の前面の VM（bc1b8dea を merge した c664f757，new3）: 先頭から開き焦点は Cancel，Tab で一覧に入っても先頭のまま，クリックで位置は変わらず，下矢印で末尾近くまで動かして入り直してもその位置のまま．中央へ飛ぶ不具合は直った．焦点の枠は見えない（develop の今の版でも同じで悪化ではない．別の task）．VoiceOver の音声，ホイールとつまみは VM で試せなかった．

最初の更新が develop に入った（origin/develop 4b0e95cd，design の merge）．条件 3 は design の VM の画面（data/update1-vm/c3-clear.png: 先頭の mix-000 から，左端の文字が欠けない）で確かめた．焦点の枠は TASK-093．
<!-- SECTION:NOTES:END -->
