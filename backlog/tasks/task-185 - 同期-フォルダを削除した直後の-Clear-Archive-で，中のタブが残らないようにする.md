---
id: TASK-185
title: '同期: フォルダを削除した直後の Clear Archive で，中のタブが残らないようにする'
status: To Do
assignee: []
created_date: '2026-12-24T05:51:28Z'
updated_date: '2026-12-24T13:03:06Z'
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
- [ ] #5 3 枚の分割で，1 枚を Close Pane で閉じて同期し，残りを Separate Tab from Split で外してすぐ Clear Archive すると，閉じたタブが両方の Mac から消える
- [ ] #6 フォルダの中の分割を Archive に入れて同期し，フォルダを削除してすぐ Clear すると，分割の行も DB から消える．すでに残っている中身の無い分割の行も片付く
- [ ] #7 乱数の検査が，Clear の後に残った物が両方の Mac の一覧に見えて，もう一度の Clear で消えることを実際に試す．185-kept-* の例外は全部消す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（572）: 上の消失は t1vc が発見．フォルダの削除がタブをもう一度 Archive に入れ，Clear の期待値が hlc だけ引き継がれて通るため．相手の変更がある行では引き継がない．分割の形（93143）と置き場所が食い違う形（93061）は，Mac 1 台では起きず，もう一度の Clear で消えるので TASK-159 に残す．

2026-12-24: B が復元したタブが消える件は db7b5aa4 でも再現（前からの物）．B が復元だけした時も，Today へ移動した時も，両方の Mac から消え，B に通知は出ない．A がフォルダの削除だけなら，両方の Archive に残る．

2026-12-24（575，576）: Preview から外した．2 回目の版でも，普通の Clear の退行が 1 件残ったため（delayed_clear_renamed_after_split: 1,500 件の Archive が分けて送られ，最後のタブの名前を変えて Clear すると残る）．差分と報告は残してある．Preview の後に，この試験を最初の合格の条件にして再開する．既知の問題には，残る件と消える件の両方を書いた．

2026-12-24: 途中の差分は refs/orch/clearleft-1（基点 refs/orch/clearlock-1 = f4a26253）．core 1,282 件成功，1 件失敗．次の案は ararat チームの reports/clearleft-1.md．

2026-12-24（571，582）: 種 1093201 の原因．分割が消えると，Archive にあるペインの親が書き換わり，自分の送信で retention と membership.hlc が変わって Clear から外れる．Mac 1 台で 3 回中 3 回起きる．一覧に見えていて，2 回目の Clear で 3 回中 3 回消えた．

2026-12-24（573，586）: 種 1094135．上の手順で，ペインは消えるが，中身の無い分割の行だけが DB に残る．一覧に出ず，次の Clear の対象にもならない．利用者のタブは残らない．前の版での再現と，期限切れ，同期，削除への影響は確認中．

2026-12-24（574，588）: 種 1094026（9 回中 6 回）と 1094135（5 回中 1 回）．A が分割を Archive に入れて Clear し，送る．B が知らずに同じ分割へペインを足し，それを Archive に入れて，送る前に Clear すると，タブが残る．消失ではない．前からの物か，一覧に見えるか，もう一度で消えるかは確認中．項目の ID が毎回変わるので，同じ種でも結果は回ごとに変わる．

2026-12-24（575）: 種 1094026 は前からの物．残ったタブは両方の Mac の Archive に見え，どちらからでも，もう一度の Clear で両方から消えた．Clear から外れた差は，B 自身の membership.parent と previous_parent だけで，ほかの形（retention と hlc）と欄が違う．直す時は両方を見る．率は 1094026 が 9 回中 6 回，1094135 が 8 回中 1 回（後者が同じ形かは未確認）．Preview には入れず，統合は 47399bee．

乱数（a1109c72，seed 1094326 と 1094412）で消え残りを 2 件確認した．どちらも Preview（89db42e0）で同じ操作の順で起き，両方の Mac の Archive に見え，2 度目の Clear で消える．ほかのタブは消えていない．
型 1（新しい）: 未送信の新しいペインを分割に足し，分割を Archive に入れて Clear する．その間に，ほかの Mac が Space を削除していると，送信の時の親の修復でペインが独立した Archive の行になり，確認した内容と一致しないので削除の対象から外れる．retention は関係しない．
型 2（1094026 と同じ）: 共有側の親は削除済みの分割，手元の親は Today．
固定した試験は refs/orch/kept-1094326 の clear_unsent_pane_after_peer_deletes_its_space と clear_pane_after_peer_clears_its_split（今の版では失敗する）．直しと一緒に入れる．
<!-- SECTION:NOTES:END -->
