---
id: TASK-064
title: 裏で音や通話が続いているタブを，自動アーカイブと Clear Archive から守るかを決める
status: Done
assignee: []
created_date: '2026-12-17T04:09:47Z'
updated_date: '2026-12-27T23:00:25Z'
labels: []
dependencies: []
priority: low
ordinal: 70000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
選択していないタブは，裏で音が鳴っていても通話中でも，設定の時間（既定は 12 時間）を過ぎると自動でアーカイブされ，ページが閉じる．同期が有効なときは，別の Mac でも期限切れとして Archive に見え，そこで Clear Archive をすると削除が届き，鳴っているページが閉じる．Stable の条件ではない（design の決定，2026-12-17）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 音や通話が続くタブを自動アーカイブから守るかを，Arc の動作を調べて design が決めている
- [x] #2 別の Mac の Clear Archive が，使用中のページを閉じてよいかを design が決めている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: 決定（owner が承認）: 裏で音の再生や通話が続くタブは自動アーカイブしない．止まったら，その時から数えて通常の対象に戻す．Arc も，再生中のタブをアーカイブしない（YARC の docs/arc-reference.md §2.3 が公式の記述として挙げている．原文は未確認）．
#2 の design の決定: 使用中の間は，見ているタブと同じ仕組み（TASK-182 の 1 時間ごとの時刻の更新）で利用時刻を更新する．別の Mac でも期限切れにならず，そこの Archive に入らないので，Clear Archive の対象にもならない．利用者が明示して閉じる，Clear Today，削除の動きは変えない．実装は別の task
<!-- SECTION:NOTES:END -->
