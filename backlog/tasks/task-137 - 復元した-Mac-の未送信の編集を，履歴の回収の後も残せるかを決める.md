---
id: TASK-137
title: 復元した Mac の未送信の編集を，履歴の回収の後も残せるかを決める
status: To Do
assignee: []
created_date: '2026-12-22T22:45:40Z'
updated_date: '2026-12-26T19:36:17Z'
labels: []
dependencies: []
priority: medium
ordinal: 143000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Stable の条件（調べて決めるまで．実装するかは結果を見て決める）．バックアップから戻した Mac は，その間に中継の履歴が回収されると，未送信の編集を確認の後に破棄して同期する．Mac 2 台のグループでは 48 組のうち 47 組がこの扱いになった（reports/syncrecover-review-36.md）．再参加と同じ統合を使うと編集は残るが，写しの後にほかの Mac で消したタブが戻り得る（決定 229 で採らなかった理由）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 未送信の編集だけを載せ直し，ほかの Mac で消したタブを戻さない方法があるかが，試した結果と一緒に書かれている
- [ ] #2 破棄される編集の内訳（写しを取る前の未送信と，戻した後の編集）が測られている
- [ ] #3 実装するかどうかが決まっている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
手順の確認（2026-12-23，reports/syncrecover-review-37.md）: 外して参加し直すと，作成と改名は残る．復元した Mac での削除は取り消され，バックアップの後にほかの Mac で消したタブとスペースは全部戻る．移動とアーカイブは 2 つになる．止まっている間に外されても自分では気付かず，Review Replacement… をもう一度押すと再参加の案内に変わる．

直すかをこの task で決めること（決定 246）: 復元した Mac での削除が残らないこと．マージの質問で，この Mac とほかの Mac のどちらが新しいかが出ないこと．止まっている間に外されたことに，自分では気付かないこと．

Mac が 1 台だけのグループ（2026-12-23，決定 260，reports/syncbusy-review-2-45.md）: 自分の確認だけで回収の位置が進むので，多くの場合，未送信の編集を破棄する確認になる．別の Mac から外して編集を残す手順（246）も使えない．

自分が鍵を交代した後に DB だけを戻した場合も，未送信の編集は残らない（決定 266）．残すには，Keychain の pin に「どの世代から照合が続いているか」が要る（reports/syncrecover-review-46.md）．保存の形が変わるので，SCHEMA_VERSION を上げるなら storage.rs の reset の上限を 11 までに固定する直しも要る（決定 254）．

2026-12-27: 調査（同じ報告）．復元に気付いた後の編集は載せ直せる（4 組すべてで残り，消したタブは戻らない）．写しの中に元からある未送信の編集は，送った後にほかの Mac が消した物と区別できないので，全部載せ直すと消したタブが戻る（2 組中 2 組）．親の案: 復元の後の編集だけを載せ直し，写しの中の物は今どおり件数を見せて捨て，題名と URL を知らせに残す．owner の判断待ち．試験は data/task137-collected-copy-tests.patch
<!-- SECTION:NOTES:END -->
