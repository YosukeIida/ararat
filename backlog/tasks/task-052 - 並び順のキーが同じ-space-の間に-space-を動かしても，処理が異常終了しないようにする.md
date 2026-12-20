---
id: TASK-052
title: 並び順のキーが同じ space の間に space を動かしても，処理が異常終了しないようにする
status: Done
assignee: []
created_date: '2026-12-16T17:44:39Z'
updated_date: '2026-12-16T23:21:48Z'
labels: []
dependencies: []
type: bug
ordinal: 58000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同じ並び順のキーを持つ 2 つの space の間に別の space を動かすと，key_between が panic する（order.rs:9，syncfirst-review-2.md，core の試験）．2 台がそれぞれ最初の space を持って同期すると，この状態になる．アプリで何が起きるかは未確認．TASK-045 は新規の Mac どうしの space を 1 つにするが，使用中の Mac どうしでは起きうる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 修正前に失敗する試験がある
- [ ] #2 同じキーの項目の間へ動かせて，2 台の並びが一致する．space のほかにタブとフォルダも確かめている
- [ ] #3 アプリで panic が起きたときの動作が調べてある
- [ ] #4 アプリが落ちるのか，その操作だけが失敗するのか，再起動の後に操作できるかが報告されている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
同期を案内する Stable の条件（syncfirst-design-7.md）．まれではない．VM（e0de9465）で，新規の 2 台を同期すると両方の space の順序が V になり，Arc の取り込みで 3 つ目の V も加わった．同じキーは protocol で認められ，順は ID で決まるので，間のキーを作る側で扱う．タブ，フォルダ，分割の中，規則でも同じ処理を確かめる．

branch は fix/sync-local-tree（synclocal-implementation-2-1.md）．

直した（synclocal-1.md，未コミット，未審査）．コードからの判断では，panic の直後の移動は失敗として扱われるが，後の履歴の操作は失敗し，画面の更新でアプリが終了しうる．再起動で動くが，同じ移動でまた起きる．

2 回目の修正が届いた（synclocal-2.md）．審査待ち（synclocal-review-1.md）．

私の側の試験: core と FFI 698 件，Swift の全件が成功した．

審査で承認された（synclocal-review-1.md）．両方の Mac が同じ行を同時に動かすと，どちらのオーナーも選んでいない位置に入ることがまれにある．2 台の表示は一致し，失われるものはない．修正前より減っている．

push 済み（fix/sync-local-tree の 22097cb2）．design が preview.22 の公開後に develop へ merge する．

develop に merge された（design，22097cb2 まで）．worktree と branch は，TASK-051 が続けて使うため残す．
<!-- SECTION:NOTES:END -->
