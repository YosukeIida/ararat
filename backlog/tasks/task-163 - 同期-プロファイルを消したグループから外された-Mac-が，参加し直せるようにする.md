---
id: TASK-163
title: '同期: プロファイルを消したグループから外された Mac が，参加し直せるようにする'
status: To Do
assignee: []
created_date: '2026-12-23T20:57:57Z'
updated_date: '2026-12-23T21:18:17Z'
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
- [ ] #1 削除を受け取った後に外された Mac が，招待でもフレーズでも，画面の操作だけで参加し直せる
- [ ] #2 削除を受け取る前に外され，そのプロファイルをまだ使っている Mac は，手元に残すか，失う物の警告を読んで消してから参加するかを選べる．別のプロファイルに Space が無い時も，参加までの手順が画面に出て，そのとおりに進める（決定 412）
- [ ] #3 使用中のプロファイルを，消された ID に結び付けることは，今と同じく断る
- [ ] #4 消したプロファイルのタブが，二重にならず，失われない
- [ ] #5 手元のプロファイルを消してから参加した Mac が，参加した後の編集を送れる．消されたプロファイルを行き先にする規則と既定の行き先でも同じ（決定 415，423）
<!-- AC:END -->
