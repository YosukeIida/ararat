---
id: TASK-342
title: '同期: 30 日以上離れていた Mac が変更を送った直後に切れると，後から加えた変更が消えるか，確認で止まる'
status: Done
assignee: []
created_date: '2026-12-31T11:25:54Z'
updated_date: '2026-12-31T15:08:14Z'
labels:
  - unit:ack-before-send
dependencies: []
priority: high
ordinal: 348000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: 30 日以上受信確認を送っていない Mac が変更を送り，結果を受け取る前に 60 秒以上切れると，中継の回収がその変更の位置まで進む．次の同期で自分の変更より古いと扱われ，「Ararat can’t confirm when this Mac last synced.」の確認で止まる
なぜ: 変更は中継に届いているのに，利用者が捨てるか残すかを尋ねられ，同期が止まる
終わり: 本番の時刻の順番で起きるかを試験で示し，起きるなら確認なしで続くようにする
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 定期の同期（受信確認を先に送る）と，それ以外の同期の両方で，起きるかを試験で示した
- [x] #2 起きる場合，自分が送った変更だと確かめられる時は確認を求めない
- [x] #3 受信確認が届くまで変更を送らず，後から加えた変更が残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: replica_pairing_after_collection が 12/31 の 9:53 から必ず失敗するようになって見つかった．試験の時計が実際より遅れると，中継の整理のタイマー（書き込みの 60 秒後）がすぐ動くため．試験の時計を直した（relay-test-clock）．本番では 60 秒空くので，切断が重なった時だけの見込み（code を読んだ判断で，本番の順番では未確認）．データが消える道は見つけていない．場所: receive.rs の rejected_page，server/src/collection.ts の advance

保留: VM の全検査（gate076）の間は host で重い build と試験を流せないので，その後に出す

gate076 が終わったので再開．担当 long-absence-lost-reply．試験と案だけで，製品の code は変えない

12-31 本番の順番でも起きると試験で確認（133229d65）．起動し続けて 30 日を証明できる Mac では，後から加えた変更が確認なしに消える．0.0.22 も同じ．原因: 受信確認より先に送れるので，中継の整理が自分の変更まで進む．直し: 確認が古い時は，確認が通るまで送らない（保存の形も規約も変えない）．担当 ack-before-send（Codex），レビューは Claude．残る穴: 送った直後に切れて，そのまま 30 日以上離れた時

12-31 1 回目の直し（6b4c1ab08）はレビューで差し戻し: 中継の整理が ack_limit を越えた Mac で，受信確認が毎回失敗し，同期が止まったままになる．2 回目を ack-before-send-2 に出した

1-1 統合．確認が 28 日以上古いか不明なら，受信確認が通るまで送らない．レビュー 2 回（1 回目で止まる道を見つけて直した），中継 1,204 件と通常 1,667 件が合格．製品の code は send.rs と ack.rs だけ．残る穴: 送った返事を失ったまま 30 日以上離れた時．VM と画面のタブは，次の Preview の全検査で通常の同期だけを見る
<!-- SECTION:NOTES:END -->
