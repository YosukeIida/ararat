---
id: TASK-163
title: '同期: プロファイルを消したグループから外された Mac が，参加し直せるようにする'
status: Done
assignee: []
created_date: '2026-12-23T20:57:57Z'
updated_date: '2026-12-24T02:55:20Z'
labels: []
dependencies: []
priority: high
ordinal: 169000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 410）．A がプロファイルを消し，B が受け取った後，B を外して参加し直すと，確認の画面が「Default was deleted from sync. Choose Review Later to keep your local data.」で止まり，抜ける操作が無い．手元のデータは残る．0.0.10 もコードは同じ．箇所: core/ararat-core/src/sync/initial.rs の retired_binding．記録: reports/syncbusy-review-2-78b.md．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 削除を受け取った後に外された Mac が，招待でもフレーズでも，画面の操作だけで参加し直せる
- [x] #2 削除を受け取る前に外され，そのプロファイルをまだ使っている Mac は，手元に残すか，失う物の警告を読んで消してから参加するかを選べる．別のプロファイルに Space が無い時も，参加までの手順が画面に出て，そのとおりに進める（決定 412）
- [x] #3 使用中のプロファイルを，消された ID に結び付けることは，今と同じく断る
- [x] #4 消したプロファイルのタブが，二重にならず，失われない
- [x] #5 手元のプロファイルを消してから参加した Mac が，参加した後の編集を送れる．消されたプロファイルを行き先にする規則と既定の行き先でも同じ（決定 415，423）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24: develop に統合（730a6f07，be39f101）．根拠は ~/.config/herdr-agent-team/ararat/reports の syncrecover-review-80，83，87，syncbusy-review-2-80．#2 は，案内の文を design が VM で見てから付ける．

2026-12-24: VM（v14）: Profile 1 だけを使う Mac を，プロファイルの削除を受け取る前に外した．確認画面に案内が出て，Review Later で手元が残り同期は始まらない．Settings → Profiles の New Space… で Default に Space を作り，案内のとおりに Space とプロファイルを消すと参加でき，参加後の編集も届いた．名前が「Profile」に丸められる件は TASK-174．
<!-- SECTION:NOTES:END -->
