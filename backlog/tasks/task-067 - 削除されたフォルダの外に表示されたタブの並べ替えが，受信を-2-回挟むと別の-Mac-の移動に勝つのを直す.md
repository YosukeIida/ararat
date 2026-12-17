---
id: TASK-067
title: 削除されたフォルダの外に表示されたタブの並べ替えが，受信を 2 回挟むと別の Mac の移動に勝つのを直す
status: To Do
assignee: []
created_date: '2026-12-17T04:57:31Z'
updated_date: '2026-12-17T11:54:53Z'
labels: []
dependencies: []
priority: medium
ordinal: 73000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
共有の親が消えて Today に出ているタブを並べ替え，送る前に受信が 2 回あり，その間に別の Mac がそのタブを移すと，移した先が失われ，Today に戻る．1 回の同期で送るのは 1 行なので，並べ替えの前に未送信の編集が 1 件あるだけで受信が 2 回になる（treemerge-review-1.md の T1）．フォルダの削除のほか，分割が相手側で終わった場合にも起きる．1 回目の受信で，並べ替えが見えている位置への移動として保存されるためである．直すには，並べ替えだけだったことを送信待ちの編集に残す（端末の中だけの形なので，記録の形を固定した後でも直せる）．タブは失われず，両方の Mac は一致する．Stable の条件ではない（design の決定，synctree-design-5.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 この場面で，タブが別の Mac の移した先に残り，両方の Mac が一致する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
審査（treemerge-review-1.md の T1）: 記録より起きやすい．並べ替えの前に未送信の編集が 1 件あるだけで，受信が 2 回になって起きる．優先度を design に確認中．

sync-protocol.md §4 に，この例外を 1 文足す（まとめの branch）．

例外の 1 文を sync-protocol.md（日英）に入れた（fix/sync-pages の 91d35844）．
<!-- SECTION:NOTES:END -->
