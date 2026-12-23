---
id: TASK-150
title: フォルダを消した後に，その Mac の編集と同期が止まらないようにする
status: To Do
assignee: []
created_date: '2026-12-23T12:28:36Z'
labels: []
dependencies: []
priority: high
ordinal: 156000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 315，317）．TASK-142 と同じ branch で直し，同じ版で両方の項目を確認する．

開いたフォルダの中に Archive のフォルダがあり，その中に開いたタブがある状態で外側のフォルダを消すと，中のタブが親なしで開いたまま保存される．以後，その Mac の編集が「is cut off at」で断られ，同期も「Invalid schema-1 item membership」で止まる．この入れ子は，同期の受信でできる．

原因: delete_folder（edit.rs）は，先祖が Archive ならタブ自身も Archive とみなして Archive へ移す処理を飛ばし，その後で親だけを外す．

再現（develop bfe997bb で毎回）: B が Space X のフォルダ F に新しいタブを入れ，F を残る Space のフォルダ P へ移す．同時に A が X を消す．同期の後に P を消す．TASK-142 の版では，新しいタブが無くても，B が P の中の F を X へ移し，A が X を消して先に同期すると起きる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 再現の 2 つの手順の後も，編集と同期が続き，中のタブは URL と題名を保って Archive に入り，全部の Mac の内容が一致する
- [ ] #2 分割のタブと，2 段以上の入れ子でも成り立つ
- [ ] #3 Space の削除，Archive の消去，期限の削除など，親を外す他の処理でも，親の無い開いた項目を保存しない
- [ ] #4 フォルダの削除の結果が正しい木でなければ，保存せずにその操作だけが失敗する．検証は緩めない
- [ ] #5 固定の試験が直す前の版で失敗し，乱数 87130 の 10 回と新しい 500 個の乱数で，木の破損が 0
- [ ] #6 公開した版（0.0.9）で起きるかを確認し，起きるなら，壊れたデータも更新の後にタブを失わず編集と同期を再開する
<!-- AC:END -->
