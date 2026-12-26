---
id: TASK-250
title: 開いているタブの長い編集が保留のまま，ほかの Mac がそのタブを消すと，同じタブが 2 枚できる
status: To Do
assignee: []
created_date: '2026-12-26T06:29:02Z'
labels: []
dependencies: []
priority: high
ordinal: 256000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-164 の VM の確認（追加で見つかった物．画像 4-10，4-11）．B で開いているタブを 1,050,000 バイトの名前にして保留にし，B を閉じ，A で完全に消してから B を開くと，同じタブが B に 2 枚でき，3 edits waiting のまま残る．1 回だけ確認．TASK-236 の変更の影響かを確かめる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 タブは 1 枚だけ作り直される
- [ ] #2 送信待ちが残り続けない．長すぎる名前は知らせる
<!-- AC:END -->
