---
id: TASK-150
title: フォルダを消した後に，その Mac の編集と同期が止まらないようにする
status: Done
assignee: []
created_date: '2026-12-23T12:28:36Z'
updated_date: '2026-12-24T02:07:06Z'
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
- [x] #1 再現の 2 つの手順の後も，編集と同期が続き，中のタブは URL と題名を保って Archive に入り，全部の Mac の内容が一致する
- [x] #2 分割のタブと，2 段以上の入れ子でも成り立つ
- [x] #3 Space の削除，Archive の消去，期限の削除など，親を外す他の処理でも，親の無い開いた項目を保存しない
- [x] #4 フォルダの削除の結果が正しい木でなければ，保存せずにその操作だけが失敗する．検証は緩めない
- [x] #5 固定の試験が直す前の版で失敗し，乱数 87130 の 10 回と新しい 500 個の乱数で，木の破損が 0
- [x] #6 同期なしの 0.0.9 で Arc の再取り込みの後に起きる 2 つの手順を固定の試験にし，直す前に失敗する
- [x] #7 壊れたデータを直した版で開くと，タブの URL と題名を保って編集を再開する．正常なデータは 1 行も変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23（決定 319）: 0.0.9 も同期ありで起き，開き直すと Store を開けなくなる（コアの試験で確認．実アプリの画面は未確認）．グループの作成には運用者の鍵が要り，本番の中継のグループは 0 個（2026-12-23 21:32）なので，壊れたデータの回復と 0.0.10 は作らない．0.0.9 でグループが 1 つでも作られたら，この判断をやり直す．

2026-12-23（決定 321．319 を取り消し）: 同期なしの 0.0.9 でも，取り込んだ Space を消した後に Arc を取り込み直すと起き得る（FFI の試験で再現．画面は未確認）．既存の repair_tree を，木が壊れている時だけ同期なしでも起動時に流す．修正は main から切った branch に置き，先に develop へ入れる．0.0.10 はオーナーの承認の後．

2026-12-23: 0.0.10 として公開した（v0.0.10 = f023230d．main からの修正は fix/folder-delete-orphan）．Rust 1051，npm 44，Swift 1358，失敗 0．0.0.9 で壊れたデータを，自動更新した 0.0.10 で開くと直ることを VM で確認した．develop 側の修正（部分 2）はこの後に入れ，続けて main を develop へ戻す（決定 338）．

2026-12-24: develop に統合（730a6f07，be39f101）．根拠は ~/.config/herdr-agent-team/ararat/reports の syncfolder-1，syncbusy-review-2-73，syncexempt-2．

2026-12-24: #3 は，乱数の各操作と同期の後の木の検査（syncfolder-1）と syncrecover-review-64．#4 は，delete_folder が検査に通った写しだけを採用すること（folderfix-main-1，コードで確認．検査に失敗する入力は作れていない）．

2026-12-24: 前に失敗した 5 種を 10 回ずつ繰り返し，50 回とも成功（stack-26）．
<!-- SECTION:NOTES:END -->
