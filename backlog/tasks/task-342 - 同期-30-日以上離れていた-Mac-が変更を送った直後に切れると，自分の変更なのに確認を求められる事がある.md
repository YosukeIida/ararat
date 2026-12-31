---
id: TASK-342
title: '同期: 30 日以上離れていた Mac が変更を送った直後に切れると，自分の変更なのに確認を求められる事がある'
status: In Progress
assignee: []
created_date: '2026-12-31T11:25:54Z'
updated_date: '2026-12-31T13:17:22Z'
labels:
  - unit:long-absence-lost-reply
dependencies: []
priority: low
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
- [ ] #1 定期の同期（受信確認を先に送る）と，それ以外の同期の両方で，起きるかを試験で示した
- [ ] #2 起きる場合，自分が送った変更だと確かめられる時は確認を求めない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: replica_pairing_after_collection が 12/31 の 9:53 から必ず失敗するようになって見つかった．試験の時計が実際より遅れると，中継の整理のタイマー（書き込みの 60 秒後）がすぐ動くため．試験の時計を直した（relay-test-clock）．本番では 60 秒空くので，切断が重なった時だけの見込み（code を読んだ判断で，本番の順番では未確認）．データが消える道は見つけていない．場所: receive.rs の rejected_page，server/src/collection.ts の advance

保留: VM の全検査（gate076）の間は host で重い build と試験を流せないので，その後に出す

gate076 が終わったので再開．担当 long-absence-lost-reply．試験と案だけで，製品の code は変えない
<!-- SECTION:NOTES:END -->
