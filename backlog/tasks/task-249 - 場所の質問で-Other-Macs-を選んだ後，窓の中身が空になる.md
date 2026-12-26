---
id: TASK-249
title: 場所の質問で Other Macs を選んだ後，窓の中身が空になる
status: To Do
assignee: []
created_date: '2026-12-26T06:29:00Z'
labels: []
dependencies: []
priority: high
ordinal: 255000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-164 の VM の確認（不合格 2．画像 2-09，2-10，2-13）で見つかった．B で選択中の Work のタブを，A が Default へ復元する．B が参加し直し，Share，Other Macs，Enable Sync と進むと，B の窓は Work の Space のまま，ページの部分が空になる．DB は復元先の Space とそのタブを指す．開き直すと直る．2 回中 2 回．タブは失われない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 導入の後，開き直さなくても，窓が DB の指す Space とタブを表示する
<!-- AC:END -->
