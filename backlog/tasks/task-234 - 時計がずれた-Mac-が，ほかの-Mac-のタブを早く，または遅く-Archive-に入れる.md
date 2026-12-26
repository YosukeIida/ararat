---
id: TASK-234
title: 時計がずれた Mac が，ほかの Mac のタブを早く，または遅く Archive に入れる
status: Done
assignee: []
created_date: '2026-12-25T22:48:30Z'
updated_date: '2026-12-26T03:20:11Z'
labels:
  - unit:activity-clock
dependencies: []
priority: high
ordinal: 240000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-214 の試験の移し替えで見つかった（reports/world-failures-2-final.txt の 4）．preview.1〜3 で起きる．docs/sync-protocol.md:267 は中継の時計で補正した分を記録すると定めるが，今の同期は last_selected を手元の時計のまま送り，自動の Archive の timer も手元の時計で動く（AutoArchive.swift:14）．ずれが Archive までの時間を超えると，表示中のタブが Archive に入ることがある．戻せる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 時計が 2 日進んだ，または遅れた Mac があっても，どの Mac のタブも，正しい時計の時と同じ時に Archive に入る
- [ ] #2 時計が進んだ時に選んだタブの時刻が，時計を直した後に残り続けない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 直しが届いた（activity-clock，aa292adc，2f408f57，ab3022a5．core 1329，FFI 84，中継 53，Swift 1562 が合格）．同期中の Mac は，起動後に中継の時刻を得るまで自動の Archive をしない．気になる点: Arc の取り込みの過去の利用時刻が取り込みの時刻になる．子（Claude）がレビュー中

2026-12-26: レビュー（reports/activity-clock-review-final.txt）で統合を止める点が 1 つ: Arc から取り込んだタブの過去の利用時刻が取り込みの時刻になる．2 回目の直しを子（Claude，activity-clock-2）に渡した．自動の Archive が止まったままになる場面も直す

2026-12-26: 2 回目の直しが届いた（activity-clock-2，5e76c94a〜50f2cde5）．Arc の取り込みの時刻，止まったままの timer，グループの作成と最初の参加の時のずれを直した．親の決定: 接続先が分からない Mac は，既定の中継に時刻を聞かず，自分の時計で動かす（activity-clock-3 が直している）．中継がオリジンごと無くなった時は，つながるまで自動の Archive は止まる（既知の限界）．その後に全体をレビューする

2026-12-26: 3 回目の直し（ab897055）で，接続先が分からない Mac はどこにも接続せず，自分の時計で動く．develop と合わせた 0a2bf15d を Codex がレビュー中（activity-clock-review-2）．親が全試験を流している（乱数 1098800）

2026-12-26: Codex のレビュー（reports/activity-clock-review-2-final.txt）で 2 件: 取り込み直しで，使ったばかりのタブが全部の Mac で Archive に入る．最初の参加の時の時刻の補正で，承認と違うプロファイルが導入される．親の決定: 後者の補正（dc22ecc8）は取り除く．直しは activity-clock-4．限界として残す: 12 時間以上遅れた Mac で同期を始めた直後は，使ったばかりのタブが Archive に入ることがある

2026-12-26: 3 回目までの木で中継の全試験を流し，5 件が落ちた（moved_pair，moved_cancel，moved_phrase，stage_select_late_and_navigate，retired_keeps_oversized）．develop では全部合格．4 回目の直しに含めた．乱数 40 種（1098800〜）の結果は下に記す

2026-12-26: 4 回目の直し（activity-clock-4，e3524f8f まで）で，レビューの 2 件と中継の 5 件，乱数の種 1098803 が直った．develop と合わせた候補 gate030（f0774e74）で全試験を実行中（乱数 1098900）．Codex が最後のレビュー中（activity-clock-review-3）

2026-12-26: 最後のレビュー（reports/activity-clock-review-3.txt）で，前の 2 件は直っていた．新しく見つかった 2 件（A3，A4）は，未来の時刻が共有されていた時だけで，今の develop より悪くならず，戻せるので，統合を止めない（TASK-239 に積んだ）．全試験の合格を待って統合する

2026-12-26: develop に統合した（931c3fb9）．候補の全試験は Rust 1569，中継 1084 と直した試験 1，乱数 1098900 から 40 種が合格．条件 2 の，時計を直した後に未来の時刻が残る場合は TASK-239
<!-- SECTION:NOTES:END -->
