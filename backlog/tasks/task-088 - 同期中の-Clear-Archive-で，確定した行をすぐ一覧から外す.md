---
id: TASK-088
title: 同期中の Clear Archive で，確定した行をすぐ一覧から外す
status: In Progress
assignee: []
created_date: '2026-12-17T18:56:29Z'
updated_date: '2026-12-17T21:17:22Z'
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
- [ ] #1 同期中に Clear Archive を確定すると，対象の行がすぐ一覧と検索から消え，再起動しても戻らない
- [ ] #2 別の Mac や手元の復元で待ち行列から外れた行は，一覧に戻る
- [ ] #3 確認の一覧が先頭から表示され，左端の文字が欠けない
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
<!-- SECTION:NOTES:END -->
