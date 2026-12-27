---
id: TASK-296
title: 裏で音や通話が続いているタブを自動アーカイブしない
status: In Progress
assignee: []
created_date: '2026-12-27T22:59:59Z'
updated_date: '2026-12-27T23:00:25Z'
labels: []
dependencies: []
priority: medium
ordinal: 302000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-064 の決定の実装．使用中とみなすのは，音を再生しているタブと，マイク，カメラ，画面共有を使っているタブ（相手が黙っている通話も含む）．Ararat でミュートしたタブは，通話中でなければ守らない．使用中の間は TASK-182 と同じ仕組みで利用時刻を更新し，別の Mac の自動アーカイブからも守る
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 期限を過ぎても，音の再生中または通話中のタブは自動アーカイブされず，ページも閉じない
- [ ] #2 再生や通話が終わると，その時から設定の時間が過ぎた後に自動アーカイブされる
- [ ] #3 同期中の別の Mac でも，使用中のタブは自動の Archive に入らない
- [ ] #4 使用中のタブで増える送信の行数を測り，1 日の枠に対する割合を記録している
- [ ] #5 明示して閉じる操作，Clear Today，削除の動きは変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-28: Codex（keep-playing-tabs，medium）に出した．0.0.14 向け
<!-- SECTION:NOTES:END -->
