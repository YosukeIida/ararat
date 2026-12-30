---
id: TASK-328
title: 復旧の途中の別の記録か，新しい pin が残る DB でも，Cancel Recovery で抜けられるようにする
status: Done
assignee: []
created_date: '2026-12-29T18:27:12Z'
updated_date: '2026-12-30T04:13:35Z'
labels: []
dependencies: []
priority: low
ordinal: 334000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-321 のレビュー（reports/cancel-recovery-review-final.txt の「task にする物」）から．前からある，まれな行き止まり．どちらもコードを読んだ結果で，再現はしていない．1. removed を保存した後に，DB が復旧の途中の別の記録（例: Upload）へ戻ると「Recovery confirmation changed」で止まる．2. removed があり，DB より新しい pin が残る時も Cancel が失敗する．鍵とデータは失わない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 どちらの状態からも，画面の操作で抜けられるか，抜けられない理由と次の操作が画面に出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
直した（67b890948，試験 c7fe23469，branch pstack/cancel-recovery-journal-review/work）．レビュー（reports/cancel-recovery-journal-review-final.txt）合格，中継の復旧の試験 177 件と Swift の同期・復旧の試験 284 件合格．画面の文 2 点を直してから統合する

2026-12-30: 文の 2 点も直した（3026c0294）．一時的な読み取りの失敗を鍵の不一致と言わず，除外の確認の後の Resume でも案内を出す．Rust 1,658 件合格．0.0.22 の束（batch-022）に入れた

2026-12-30: 全検査（gate074）に合格し，develop に統合（e88effab6）．0.0.22 Preview で公開中

2026-12-30: 0.0.22 Preview（v0.0.22-preview.1，e88effab6）で公開した
<!-- SECTION:NOTES:END -->
