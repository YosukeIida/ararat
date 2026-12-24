---
id: TASK-198
title: 65 件以上の Clear Archive で，分割のペインが Today に戻る
status: To Do
assignee: []
created_date: '2026-12-24T20:42:34Z'
labels: []
dependencies:
  - TASK-194
priority: medium
ordinal: 204000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Archive に 62〜63 件のタブと 2 ペインの分割を 1 つ置き，まとめて Clear Archive をすると，ペインが 1〜2 枚 Today に戻る．TASK-193 の前からある問題．

確認済み
- core の再現で，65 件なら 1 枚，66 件なら 2 枚が戻る（reports/review-193.txt の指摘 3）．
- 64 件ごとに分けて送る時（replica.rs:486），分割の本体がペインより先に消えるため．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 65 件，66 件，129 件の Clear Archive で，消した分割のペインがどの Mac でも戻らない
<!-- AC:END -->
