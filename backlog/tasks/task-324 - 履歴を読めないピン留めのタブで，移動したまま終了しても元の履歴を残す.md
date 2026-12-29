---
id: TASK-324
title: 履歴を読めないピン留めのタブで，移動したまま終了しても元の履歴を残す
status: Done
assignee: []
created_date: '2026-12-29T11:55:22Z'
updated_date: '2026-12-29T22:39:07Z'
labels: []
dependencies: []
priority: low
ordinal: 330000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-322 の最後のレビュー（reports/unreadable-history-review-2-final.txt）から．ピン留めのタブは移動しても行の URL が変わらない．履歴を読めない間に別の URL へ移動して終了すると，新しい履歴が元のファイルを上書きし，次に開く時に URL が合わず，どちらの履歴も残らない（0.0.19 と同じ）．案: 行の URL が移動に追従するタブだけで保護を外す．エンジンは区別を知らないので，開く時に core から渡す．読み取りの失敗が起きた時だけの，まれな場面
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ピン留めのタブで，読めない間に移動して終了しても，次に読めた時に元の履歴が戻る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
commit 48eeee170．保護中に移動が確定した時，Today のタブだけ保存を再開する（core の is_in_today を見る）．エンジンの試験を batch-021 で実行中

エンジンの試験に合格（SessionStorage ほか 65，HistoryFiles 27）．ピン留めのタブで移動して終了し，再起動すると元の「戻る」と sessionStorage が戻る事を含む．pstack/batch-021/work に合流

実際のアプリでの確認に合格（0.0.21 の候補，reports/upgrade-0021-final.txt．321 は中継の試験で確認）

2026-12-30: 0.0.21 Preview（v0.0.21-preview.1）で公開した
<!-- SECTION:NOTES:END -->
