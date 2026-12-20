---
id: TASK-075
title: プロファイルにスペースがないとき，そのアーカイブのタブを見られるようにする
status: In Progress
assignee: []
created_date: '2026-12-17T12:24:32Z'
updated_date: '2026-12-17T17:15:58Z'
labels: []
dependencies: []
priority: low
ordinal: 81000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
プロファイルの最後のスペースが消えると，そのプロファイルの Archive のタブが，どのスペースの Library にも出ない（edit.rs の archive_visible_in）．画面にも説明がない．同期していなくても同じである．持ち主のプロファイルにスペースがない間は，退役したプロファイルと同じように，ほかのスペースの Archive に出す案を検討する（synctree-design-6.md の 2）．Stable の条件ではない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 そのプロファイルに新しいスペースを作ると，Archive のタブが出るかが確かめられている
- [ ] #2 スペースがない間も，オーナーがそのタブを見つけて復元できる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t2 に渡した（spacelessarchive）．復元先のプロファイルに選択が要るなら，先に案を出して design が決める．

条件 1 を確かめた（spacelessarchive-1.md）: 同じプロファイルに新しいスペースを作ると，Archive のタブは戻り，復元できる（同期なし，同期ありの 2 台．画面は未確認）．条件 2 の画面と操作は design の判断待ち（orch-to-design-spaceless-23.md）．

design の決定: 案 B．Library の Archive の末尾に，スペースのないプロファイルごとに 1 行（名前，件数，New Space…）．件数 0 なら出さない．New Space… はそのプロファイルを選んで開く．Clear Archive に含めない．検索中は出さない．退役したプロファイルの規則は変えない．固定の積み重ねに混ぜない．t1t2 が TASK-074 の後に行う（spacelessarchive-implementation-2.md）．

案 B ができた（spacelessarchive-1.md の Round 2，snapshot 91e34dcd，fa919921 の上の別の差分）．席の試験は Rust 996，Swift 1,336 と 8 が成功．審査（spacelessarchive-review-1.md）と VM，VoiceOver は Stable の条件の後．
<!-- SECTION:NOTES:END -->
