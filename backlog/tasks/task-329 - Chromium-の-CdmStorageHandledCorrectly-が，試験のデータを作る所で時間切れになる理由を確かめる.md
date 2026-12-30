---
id: TASK-329
title: Chromium の CdmStorageHandledCorrectly が，試験のデータを作る所で時間切れになる理由を確かめる
status: In Progress
assignee: []
created_date: '2026-12-29T19:58:52Z'
updated_date: '2026-12-30T09:44:57Z'
labels: []
dependencies: []
priority: low
ordinal: 335000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.21 の束で BrowsingDataModelBrowserTest を初めて流した時に見つかった．試験用の CDM（ClearKeyCdm）で MediaLicense を作る script が 30 秒で終わらない．2 回とも同じ．消去の処理より前なので TASK-325 の変更ではない．保護された音（TASK-168）の変更か，前からの build の設定かは未確認．同じ組の RestrictYouTubeCookiesDeletion は，Google のサイトの判定を常に false にする ungoogled の patch のために落ちる（意図どおり）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 止まる理由が分かり，利用者の動きに関わるなら直す．関わらないなら，流さない試験として記録する
<!-- AC:END -->
