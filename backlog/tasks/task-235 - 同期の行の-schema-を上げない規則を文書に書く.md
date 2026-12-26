---
id: TASK-235
title: 同期の行の schema を上げない規則を文書に書く
status: Done
assignee: []
created_date: '2026-12-25T22:48:32Z'
updated_date: '2026-12-26T05:56:08Z'
labels:
  - unit:schema-rule
dependencies: []
priority: medium
ordinal: 241000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
docs/sync-protocol.md:211-215 は新しい schema の行への編集を保留すると定めるが，今の同期に実装は無い（reports/world-failures-2-final.txt の 1）．schema 2 の行を書く版は無いので，今は起きない．親の決定（2026-12-26）: 同じグループの中では schema を上げない．任意の欄は ext_ で足し，意味の変更は新しい世代で行う
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 日英の仕様書が今の動作と合う
- [x] #2 ext_ の欄が，古い版の改名，移動，削除で正しく扱われる試験がある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（DeepSeek，schema-rule）が始めた

2026-12-26: develop に統合した．日英の仕様書を今の動作に直し，意味の変更は新しいデプロイ世代で行うと書いた．ext_item_ の行が，改名，移動，Archive，復元で保たれ，削除と作り直しで消える試験を足した．Settings の「Update Ararat」（新しい schema を待つ編集）の説明とコードは残っている．TASK-214 の後の単位で，古い保留と一緒に見直す
<!-- SECTION:NOTES:END -->
