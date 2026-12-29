---
id: TASK-325
title: 履歴を消した後に複製したタブでも，sessionStorage を写す
status: Done
assignee: []
created_date: '2026-12-29T14:02:12Z'
updated_date: '2026-12-29T22:39:08Z'
labels: []
dependencies: []
priority: low
ordinal: 331000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-312 のレビュー（reports/duplicate-storage-review-final.txt）から．履歴を消すと，開いているタブの Writer が無効になり，そのタブを開き直すまで，複製しても sessionStorage は空のまま．履歴の URL を 1 件だけ消した時も同じ．Chrome とは違う．消した物が戻らない事を保ったまま写せるかを見る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 履歴を消した後も，開いているタブの複製で sessionStorage が読める．できない時は，その制限を docs に書く
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
直した（4ab893590）．レビュー（reports/duplicate-after-clear-review-final.txt）は止める指摘なし．前からある消し残しが 2 つ見つかり，個人のデータが残るので，統合の前に直す: 「すべてのサイト」の画面を開いた後に複製したタブ，履歴を消した後に閉じたタブのディスク上の値（cleared-storage-leftovers）

消し残し 2 つも直した（レビュー reports/cleared-storage-review-final.txt）．pstack/batch-021/work に合流．エンジンの試験を実行中

エンジンの試験: Ararat の分は全部合格（SessionStorage ほか，HistoryFiles 27）．「すべてのサイト」の画面の消去は，元の Chrome と同じく sessionStorage を対象にしない（docs/reviews/2026-12-29-session-storage.ja.md）．一覧に足す案は，消したサイトが一覧に残るので外した

実際のアプリでの確認に合格（0.0.21 の候補，reports/upgrade-0021-final.txt．321 は中継の試験で確認）

2026-12-30: 0.0.21 Preview（v0.0.21-preview.1）で公開した
<!-- SECTION:NOTES:END -->
