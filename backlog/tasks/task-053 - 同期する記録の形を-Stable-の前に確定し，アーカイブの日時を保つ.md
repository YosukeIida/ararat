---
id: TASK-053
title: 同期する記録の形を Stable の前に確定し，アーカイブの日時を保つ
status: In Progress
assignee: []
created_date: '2026-12-16T18:27:14Z'
updated_date: '2026-12-16T21:44:55Z'
labels: []
dependencies:
  - TASK-041
  - TASK-045
  - TASK-049
  - TASK-051
type: enhancement
ordinal: 59000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期する記録にアーカイブした日時の欄がなく，受け取った Mac では同期した日時に置き換わる（synclocal-2.md，core の試験）．グループがまだない今なら，記録の形の変更は参加の label を 1 回変えるだけで済み，後からでは移行が要る．そこで，足りない項目をまとめて調べ，変更を 1 回で済ませてから，Stable 用に形を固定する（synclocal-design-2.md）．同期を案内する Stable の条件とする．分析を先に行い，足す項目は design が決める．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 手元の記録の全ての項目について，同期で失われるか置き換わるものと，オーナーがもう 1 台で気づくことが一覧になり，足すか残すかを design が決めている
- [x] #2 検証や記録の形を変えないために受け入れた既知の制限（space のないプロファイルの，アーカイブの分割など）も，その一覧で判断されている
- [ ] #3 アーカイブの日時は，アーカイブした Mac が決め，受け取った側でそのまま表示される．復元や再度のアーカイブで新しくなる
- [ ] #4 2 台のアーカイブが同じ順に並び，未来の日時の項目も一番上に表示される
- [ ] #5 参加の label，golden vectors，sync-protocol.md の両言語版が更新され，前の版は参加の前に断られる
- [ ] #6 期限で自動的にアーカイブされたタブの日時が，最後の活動と期限から計算され，2 台で同じになる
- [ ] #7 space を失ったアーカイブの分割が，分割のまま同期され，まとめて復元できる．検証が新しく認めるのは，同じプロファイルの，親のないアーカイブ済みの項目で終わる経路だけである
- [ ] #8 欄を足して同期を忘れると失敗する比較の試験が repo にある
- [ ] #9 後から欄を足すときは別の種類の記録を使うという規則と，その限界が sync-protocol.md に書かれている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
分析を始めた（syncrecord-implementation-2-1.md，branch は feat/sync-record-fields）．

分析が届いた（syncrecord-1.md）．足す欄はアーカイブの日時だけでよい．自動アーカイブの日時の計算と，space を失った分割をまとめて送る検証の変更も勧めた．design の判断待ち（orch-to-design-syncrecord-1.md）．

design の判断（syncrecord-design-1.md）．5 点とも勧めた案．初回同期で同じ項目が両方でアーカイブ済みのとき，日時の違いは尋ねず，遅いほうを使う．表示する日時は競合の勝ち負けに使わない．検証の変更に，審査 2 回の後も must-fix が残ったら外し，TASK-051 の制限を残して日時だけ進め，design に知らせる．label は pair-3 と capsule-3．全ての部分をまとめて merge し，間に Preview も Stable も出さない．この後，記録の形は固定する．

実装は TASK-057 の分析が終わってから始める．記録の形を変える必要が出る場合があるため（syncstall-design-5.md）．
<!-- SECTION:NOTES:END -->
