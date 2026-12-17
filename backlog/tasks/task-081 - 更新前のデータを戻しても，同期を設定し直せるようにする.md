---
id: TASK-081
title: 更新前のデータを戻しても，同期を設定し直せるようにする
status: In Progress
assignee: []
created_date: '2026-12-17T16:09:21Z'
updated_date: '2026-12-17T21:06:17Z'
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
- [ ] #1 更新前または同期を始める前のデータを戻した Mac で，オーナーが同期を設定し直せる
- [ ] #2 使われない古い資格情報とバックアップが残らない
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
<!-- SECTION:NOTES:END -->
