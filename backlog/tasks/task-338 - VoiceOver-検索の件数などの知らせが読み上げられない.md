---
id: TASK-338
title: 'VoiceOver: 検索の件数などの知らせが読み上げられない'
status: In Progress
assignee: []
created_date: '2026-12-31T05:43:51Z'
labels:
  - unit:voiceover-announce
dependencies: []
priority: medium
ordinal: 344000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: ページ内検索の件数と Not found，翻訳の状態，コマンドバーのエラー，履歴の警告の知らせが，VoiceOver で読まれない
なぜ: 目で画面を見ない利用者に，検索の結果や失敗が伝わらない
終わり: 知らせの送り先を直し，VM の VoiceOver の字幕に出る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 検索の件数，次と前の位置，Not found が VoiceOver の字幕に出る
- [ ] #2 翻訳の状態，コマンドバーのエラー，履歴の警告，トーストの知らせも字幕に出る
- [ ] #3 同じ知らせが二重に読まれない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: TASK-195 の確認で見つかった（data/screens-195/）．送り先が view だと無言，window だと読まれる．Codex（voiceover-announce）に出した
<!-- SECTION:NOTES:END -->
