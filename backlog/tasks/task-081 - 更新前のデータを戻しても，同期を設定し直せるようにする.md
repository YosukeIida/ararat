---
id: TASK-081
title: 更新前のデータを戻しても，同期を設定し直せるようにする
status: Done
assignee: []
created_date: '2026-12-17T16:09:21Z'
updated_date: '2026-12-28T10:57:47Z'
labels: []
dependencies: []
priority: medium
ordinal: 87000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期を設定し直した Mac で，更新前（版 8 以前）または同期を始める前のデータベースを Time Machine などから戻すと，同期は無効になるが，Keychain には今の資格情報が残る．そのため，作成，参加，復旧のどれも already has sync credentials で断られ，同期を設定できない（finalstack-review-1.md の nit 4．コードの読解と一部の試験．画面では未確認）．リセットの直後に落ちた場合に残る古い Keychain の項目と，最初の公開のバックアップの片付け（nit 5）も含める．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 更新前または同期を始める前のデータを戻した Mac で，オーナーが同期を設定し直せる
- [x] #2 使われない古い資格情報とバックアップが残らない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2 が開始（syncagain，最終候補の上の別の差分）．

t1t2 の直しができた（syncagain-1.md，snapshot ab47ed2e，34978b44 の上）: 更新前と同期開始前のデータの両方で，既存の Restore sync から端末を交換できる．席の試験は core 887，FFI 157，Swift 1,349 件が成功（実際の Keychain の一覧を読む 1 件は除外）．審査は syncagain-review-1.md．TASK-086 と WorkspaceSync.swift が衝突するので，086 の後に重ね直す．消し残しを次の起動で消す部分は，データを作り直す版に一緒に入らないと効かない．

design の決定（2026-12-18）: Stable の条件にしない．更新の途中で落ちて旧項目が残った Mac が，固定の版でも後の版でも同期を設定し直せることを，審査で動かして確かめる（syncagain-review-1.md の 6）．コードの読解では妨げにならない（旧項目と -v9 の項目は別の名前）．

審査が通った（syncagain-review-1.md，必須なし）．更新がリセットの直後に落ちた Mac は，固定の版でも後の版でも作成と参加を最後まで進められた．別の行き止まり（作成した Mac の最初の公開が終わる前に同期前の DB を戻すか，書き込みの一瞬に落ちた場合と，外された Mac に同期前の DB を戻した場合）は design に聞いている（orch-to-design-deadend-32.md）．

design の決定（deadend-32）: 見つかった行き止まりは Stable の条件にせず，TASK-089 で直す．

Stable の後に入れる 8 件の積み重ねに入った（afterstable-1.md，先頭 30c66a30，d251bb66 の上の 18 commit）．席の全試験は core 903，FFI 160，Swift 1,362 件が成功．審査は afterstable-review-1.md．

積み重ね 30c66a30 で私の側の全試験も終えた（core と FFI，Swift．結果は finalcheck の orch-core8.log と orch-serial8.log）．

審査（afterstable-review-1.md，2026-12-18）: 最初の更新に入れてよい．必須の修正なし．091 を重ねた積み重ね（d4c52cf0）に載せた．小さい指摘は stacknits で直す．

最初の更新の完成版 f22c669e（7836c371 の上の 35 commit）で orchestrator の全試験が成功: core と FFI 1,089 件（27 件は既定の対象外），Swift 415 件と 949 件，XCTest 8 件，失敗 0．審査の乱数の試験の後に push する．

審査の乱数の試験も合格（update1-review-1.md）．origin/merge/first-update（f22c669e）を push し，design に渡した（orch-to-design-update1-39.md）．merge と VM を待つ．

design の VM（8cdf3b7e）手順 1〜2 で合格: Trip（親，空，タブ入りのフォルダ）を消すと，確認一覧にフォルダ 3 件とタブが出て，別プロファイルのタブは出ない．確定直後に再起動しても，両方の Mac で 4 件と開閉状態が消え，残すタブは残った．手順 3〜5（オフラインの移動，B の並べ替え）は確認中．

design の VM 手順 3（削除が先に届く順）で合格: B1 をオフラインにしてタブを Trip2 のフォルダへ移し，A1 で Trip2 を消して Clear Archive（フォルダ 3 件とタブ）を確定．B1 を戻すと，両方でタブは同じ Space の Today に残り，Trip2 の 4 件は両方から消えた．逆順と手順 4〜5 は確認中．

訂正: 2026-12-18 にこのタスクへ書いた「design の VM 手順 1〜3」の 2 件は，フォルダの Clear Archive（TASK-083）と TASK-067 の結果である（design が 081 と呼んだ）．このタスク（同期の設定し直し）の VM は，版 8 のビルドが要り，まだ行っていない．

最初の更新が develop に入った（4b0e95cd）．版 8 のビルドでの確認（syncagain）が残るので In Progress のまま．

2026-12-25: 今は子に渡していないので To Do に戻した．残りは受け入れ条件のとおり

2026-12-26 の見直し（reports/open-task-audit.txt，調査は DeepSeek．★は親がコードで確認）: 古い版（schema 8 以下）の片付けは入っている．残るのは，今の版で同期を始める前の DB を戻した時に，Keychain に残った鍵のために作成も参加も断られる場合（WorkspaceSync.swift の checkDisabled と already has sync credentials）．TASK-146 の調査と一緒に見る

2026-12-27: Codex（sync-setup-restored）に出した．0.0.13 向け

2026-12-27: 直しが届いた（pstack/sync-setup-restored/work，a65ed287）．081 は今の版で修復の道があり，製品の変更なし．141 は 2 件とも再現して直した．鍵の消し方に触るのでレビュー中（sync-setup-review）．0.0.13 向け

2026-12-28: 0.0.13 で公開済み（a65ed287）．#1: 版 8 と版 12 の，同期の前の DB を戻した後に，Repair Sync から作成の申請までを通す試験が合格（sync-setup-review．0c45e8bf）．#2: 古い資格情報とバックアップは移行の後の起動で消し，失敗したら次の起動で試し直す（LegacyCleanupTests）．未確認: 実際の Keychain で，項目がいつ戻るか
<!-- SECTION:NOTES:END -->
