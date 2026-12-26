---
id: TASK-243
title: 消されて作り直されたタブに，古い未送信の改名が付くことがある
status: Done
assignee: []
created_date: '2026-12-26T05:40:37Z'
updated_date: '2026-12-26T21:06:24Z'
labels: []
dependencies: []
priority: low
ordinal: 249000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 の監査（reports/old-log-audit-final.txt の「仕様と食い違う場面」1）で見つかった．Mac A が共有タブを改名し（未送信），Mac B がそのタブを完全に削除して，同じ ID で作り直す（Arc の取り込み直しなど）．A が両方を 1 回の受信で受け取ると，作り直したタブの題名が，古い改名になる．失われる物は無い．仕様書（sync-protocol.md:78，:201）は編集を捨てると定める．再現は data/task214/rename-on-recreated-tab.patch．TASK-236 では，生きた項目を同じ ID で取り込んだ時に編集を捨てないために，条件を狭くしてある（Create だけでは，削除を経たかが分からない）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 2 つを分けて受信した時と，まとめて受信した時の結果が同じ
- [x] #2 生きた項目の取り込み直しで，未送信の編集が捨てられない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: develop に統合した．合わせた形でコア 1,297，ffi 204，中継 1,108，Swift 1,617 件が合格
<!-- SECTION:NOTES:END -->
