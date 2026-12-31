---
id: TASK-338
title: 'VoiceOver: 検索の件数などの知らせが読み上げられない'
status: Done
assignee: []
created_date: '2026-12-31T05:43:51Z'
updated_date: '2026-12-31T09:18:28Z'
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
- [x] #1 検索の件数，次と前の位置，Not found が VoiceOver の字幕に出る
- [x] #2 翻訳の状態，コマンドバーのエラー，履歴の警告，トーストの知らせも字幕に出る
- [x] #3 同じ知らせが二重に読まれない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: TASK-195 の確認で見つかった（data/screens-195/）．送り先が view だと無言，window だと読まれる．Codex（voiceover-announce）に出した

2026-12-31: 直し（9344d1849）は Swift の全件が合格．VM（27.2.1 と 26.4）の VoiceOver で，検索，トースト，Little Window のコピー，履歴の警告，コマンドバーのエラー，翻訳の取り消しが読まれた（data/voiceover-vm/）．翻訳の成功は，画面収録の確認に遮られて見ていない．Little Window の失敗 2 つは読み上げを呼んでいなかったので足す

2026-12-31: develop に統合した．残り: 翻訳の成功と Little Window の失敗 2 つの読み上げは VM で見られていない（同じ関数と同じ窓を使う他の知らせは読まれる）
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
検索の件数，Not found，トースト，翻訳，コマンドバーと履歴の失敗の知らせを window に送り，VoiceOver が読むようになった．翻訳の成功と Little Window の失敗は，送る所の試験だけで VM では未確認
<!-- SECTION:FINAL_SUMMARY:END -->
