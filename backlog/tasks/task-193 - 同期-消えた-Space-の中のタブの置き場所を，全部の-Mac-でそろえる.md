---
id: TASK-193
title: '同期: 消えた Space の中のタブの置き場所を，全部の Mac でそろえる'
status: To Do
assignee: []
created_date: '2026-12-24T19:06:16Z'
labels: []
dependencies: []
priority: high
ordinal: 199000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
ある Mac がタブを移してからその Space を削除し，別の Mac が未送信の「Archive から戻す」を後から送ると，共有のデータではタブが「消えた Space の中」に残る．

- 元の 2 台では Archive，後から参加した Mac と復旧フレーズの Mac では Today に出る．同期を重ねてもそろわない．
- 同期は止まらず，タブも消えない．1 年の期限は，どの Mac でも付かない．
- v0.0.11-preview.1 でも同じ．TASK-172，185 が原因ではない．
- 見つけたのは乱数の 1097353．固定の試験で再現する．
- 直し: 消えた Space の入れ物を知っている Mac が，同期の時に共有の行を 1 回だけ Archive に直す．送る側は，消えた Space の中に開いたままの行を書かない．
- 限界: 公開済みの Preview の Mac 自身の見え方は，更新するまで直らない．
- 限界: 入れ物を知っている Mac が次に同期するまで，知らない Mac では Today に出る．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 1097353 の順で，入れ物を知っている新しい版の Mac が 1 回同期した後，元の 2 台，後から参加した Mac，復旧フレーズの Mac，手元を作り直した Mac の全部で，タブが Archive に出る
- [ ] #2 Preview の Mac が書いた行と，既にある行でも，#1 と同じようにそろう．Arc から取り込んだ Space でも同じ
- [ ] #3 そろえたタブの復元，削除，Clear Archive が普通に動き，戻したタブはまた Archive に入らない．1 年の期限は，直した時から 365 日より早く来ない
- [ ] #4 Preview の Mac と混ざっても，行の書き直しが往復せず，同期が止まらない
<!-- AC:END -->
