---
id: TASK-247
title: '同期の小さい残り: 再開の途中の通信失敗の文，押す前の件数'
status: Done
assignee: []
created_date: '2026-12-26T06:27:11Z'
updated_date: '2026-12-27T16:38:55Z'
labels: []
dependencies: []
priority: low
ordinal: 253000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
1. 鍵の交代で止まった Mac の再開の途中で通信に失敗すると，原因によらず history conflicts と出て，もう一度 Retry か起動が要る（session.rs:436．reports/floor-rotation-review-final.txt の (b)2）．2. 古い写しの Review Replacement… を押す前は，使った時刻だけの変更も数えた件数が出る（replica_pending に，それを除いた件数を足す案．reports/small-screens-final.txt）．3. 先の回収の位置を聞いた Mac が，まだ回収されていない削除済みの項目を同じ ID で取り込み直すと，中継が HTTP 400 を返して送信が止まる．位置が追い付くと再開する
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 1 で，通信の失敗は通信の失敗として出て，自動でやり直す
- [x] #2 2 で，押す前と後の件数が同じ
- [x] #3 3 で，送信が止まらない，または待っている理由が出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: develop に統合した．合わせた形でコア 1,297，ffi 204，中継 1,108，Swift 1,617 件が合格

2026-12-27: 残りは #3（回収前の同じ ID の取り込み直しで，理由の分からないまま送信が止まる）．根拠: reports/board-triage-final.txt

2026-12-27: #3 の直しが届いた（pstack/sync-leftovers/work，fc655359）．中継に削除の記録が残る間は，理由を表示して自動で送り直す．親が差分を読んだ．残り: Swift の試験，レビュー

2026-12-27: レビュー合格．0.0.12 の束に入れた．残り: 束の全試験

2026-12-28: 0.0.12 で公開した（30536293）．束の全試験（Swift 1,649，中継 1,124，Rust 1,535）と，全 VM（macOS 27 と 26.4，各 194 件）が合格
<!-- SECTION:NOTES:END -->
