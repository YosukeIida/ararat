---
id: TASK-185
title: '同期: フォルダを削除した直後の Clear Archive で，中のタブが残らないようにする'
status: To Do
assignee: []
created_date: '2026-12-24T05:51:28Z'
updated_date: '2026-12-24T06:06:59Z'
labels: []
dependencies: []
priority: high
ordinal: 191000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Mac 1 台だけで起きる．フォルダの中のタブを Archive に入れて同期を終え，そのフォルダを削除し，次の送信の前に Clear Archive すると，そのタブが両方の Mac の Archive に残る．もう一度 Clear すれば消える．フォルダの削除で書き直した行に，送信の時に保存期限の時刻が入り，Clear が覚えた内容と違うと判定されるため．db7b5aa4 にもある（種 93158）．直し方は envelope 570．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 上の手順で，タブが両方の Mac から消える
- [ ] #2 別の Mac が期限を延ばすか名前を変えた項目は，Clear の後も残る
- [ ] #3 送信の応答を失って送り直した時も同じ
- [ ] #4 A がフォルダを削除して Clear を確認した後，B が中のタブを復元して送ると，そのタブは消えずに残る（Archive に入るのは可）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（572）: 上の消失は t1vc が発見．フォルダの削除がタブをもう一度 Archive に入れ，Clear の期待値が hlc だけ引き継がれて通るため．相手の変更がある行では引き継がない．分割の形（93143）と置き場所が食い違う形（93061）は，Mac 1 台では起きず，もう一度の Clear で消えるので TASK-159 に残す．

2026-12-24: B が復元したタブが消える件は db7b5aa4 でも再現（前からの物）．B が復元だけした時も，Today へ移動した時も，両方の Mac から消え，B に通知は出ない．A がフォルダの削除だけなら，両方の Archive に残る．
<!-- SECTION:NOTES:END -->
