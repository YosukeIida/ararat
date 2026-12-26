---
id: TASK-133
title: '同期の小さい不具合: 仮置きの写しの置換と，外れた復元の通知'
status: Done
assignee: []
created_date: '2026-12-22T17:39:45Z'
updated_date: '2026-12-26T07:47:27Z'
labels:
  - unit:copy-replace-2
dependencies: []
priority: low
ordinal: 139000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
単位 12 の審査で見つかった，まれで，編集は失われない不具合．どちらも前からある．Preview の条件ではない．
1. pin の保存に失敗した瞬間に取った写しで開くと，置換の準備が「Restored sync writer」で断られる（reports/syncrecover-review-20.md）．
2. Arc からの再 import で作った復元が期限で外れても，通知が出ない．通知の条件が Verb::Restore だけで，import は Create として積まれるため（reports/syncrecover-review-19.md の 2）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 pin の保存に失敗した瞬間の写しで開いた Mac も，確認の後に置換できる
- [x] #2 import で作った復元が期限で外れたときも，今ある通知が出る
- [x] #3 写しの置換の途中で先頭が変わったときの文が，置換の画面にある操作を案内する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
3（決定 269，reports/syncbusy-review-2-48.md の 5）: 写しの置換の途中でグループの先頭が変わり続けると，ペアリング用の「The workspace changed. Choose Review Later, …」が出る．置換の画面にはそのボタンが無い．もう一度押せば進む．前からある．

2026-12-26 の見直し（reports/open-task-audit.txt，調査は DeepSeek．★は親がコードで確認）: 3 点とも残る．2 は，replica/reset.rs の discard_restores が Verb::Restore だけを見て，同じファイルの restores() を使っていないため

2026-12-26: 子（Codex，copy-replace-small）が始めた．まず今も起きるかを確かめる

2026-12-26: 直しが届いた（copy-replace-small，reports/copy-replace-small-final.txt）．1 と 2 は今の develop でも起きた．1 は，確認が済むまで仮置きのままにし，確定と同時に反映する．3 は，押すボタンの名前を文に入れた．Claude がレビュー中（copy-replace-review）．Swift の全試験は親が実行中

2026-12-26: レビュー（reports/copy-replace-review-final.txt）で，統合を止める点が 4 件: 回収の後の写しの確定が終わらない，外された Mac の写しが再参加へ進めない，鍵の無い写しに道が出ない，Space の取り込み直しに消された通知が出る．2 と 3 は develop では起きない．直しの指示書は copy-replace-2.md．Swift の全試験は合格済み

2026-12-26: 4 件の直しを子（Codex，copy-replace-2）が始めた

2026-12-26: 4 件の直しが届いた（copy-replace-2，reports/copy-replace-2-final.txt）．Claude が中継の試験を含めて再レビュー中（copy-replace-review-2）

2026-12-26 親の決定: 1（pin の保存に失敗した瞬間の写しの置換）はやめる．2 回の直しで，そのたびに新しい行き止まりが見つかった（reports/copy-replace-review-final.txt，copy-replace-review-2-final.txt）．develop はこの写しを破損と判定し，Repair Sync… から戻れる（試験 damage_copy_of_interrupted_save_is_state）．まれな場面で，戻る道があるので，複雑な処理を足す価値が無い．branch pstack/copy-replace-2/work に作業を残す．2（通知）と 3（文）だけを取り込む（small-notices．試験中）．閲覧履歴の消し残しは TASK-212 に足す

2026-12-26: 2 と 3 を develop に統合した．中継 257 件，core 291 件，Swift 1,597 件が合格．1 は Repair Sync… で戻れるので，やらないと決めた
<!-- SECTION:NOTES:END -->
