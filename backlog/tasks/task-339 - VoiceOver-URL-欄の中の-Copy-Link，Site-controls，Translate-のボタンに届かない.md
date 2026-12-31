---
id: TASK-339
title: 'VoiceOver: URL 欄の中の Copy Link，Site controls，Translate のボタンに届かない'
status: Done
assignee: []
created_date: '2026-12-31T05:43:53Z'
updated_date: '2026-12-31T09:18:28Z'
labels:
  - unit:urlfield-buttons
dependencies: []
priority: medium
ordinal: 345000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: URL 欄の中のボタンが，accessibility の一覧に出ない
なぜ: VoiceOver の利用者が，リンクのコピー，サイトの権限，翻訳を URL 欄から使えない
終わり: ボタンが 1 つずつ読まれて押せ，URL 欄自体も今までどおり開ける
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 3 つのボタンと拡張機能のボタンに VoiceOver で移れて，押せる
- [x] #2 URL 欄は今までどおり，アドレスを読み，押すと入力欄が開く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: TASK-195 の確認で見つかった．原因の見込みは，URL 欄自体がボタンで，その中にボタンがある事．Codex（urlfield-buttons）に出した

2026-12-31: 直し（3135b493d）は VM の VoiceOver で 27.2.1 と 26.4 とも，各ボタンに 1 回ずつ移れて押せた．見つけた不具合: Edit URL が自分自身を子に持つ．直している

2026-12-31: 入れ子は，ボタンを Edit URL の隣に並べて直した（707e08716）．VM の 27.2.1 と 26.4 で合格（data/voiceover-vm/round2-README.md）．develop に統合した
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Copy Link，Site controls，Translate，固定した拡張機能に VoiceOver で 1 回ずつ移れて押せる．URL 欄は今までどおり
<!-- SECTION:FINAL_SUMMARY:END -->
