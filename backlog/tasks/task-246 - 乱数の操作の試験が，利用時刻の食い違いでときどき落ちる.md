---
id: TASK-246
title: 乱数の操作の試験が，利用時刻の食い違いでときどき落ちる
status: Done
assignee: []
created_date: '2026-12-26T06:27:10Z'
updated_date: '2026-12-26T16:41:47Z'
labels:
  - unit:activity-real-time-2
dependencies: []
priority: medium
ordinal: 252000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-143 のレビュー（reports/floor-rotation-review-final.txt の (b)3）で見つかった．last_selected が 2 台で食い違い，develop でも種 2000100〜2000119 の 20 種中 4 種で起きる（1099000〜1099039 の 40 種では起きない）．食い違いの片方は，試験の時計でなく今日の実時刻．製品は keep_open_pages に渡す時刻などに，中継の時刻でなく Mac の実時刻を使う（replica.rs:519，store.rs:1028，edit.rs:1135）．Mac の時計がずれている利用者で，TASK-234 と同じ問題が残っていないかも確かめる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 食い違いを書いた経路が分かっている
- [x] #2 時計の進んだ Mac で，その経路が未来の時刻を共有しない
- [x] #3 同じ 20 種が合格する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: 子（Codex）が始めた

2026-12-26: 原因が分かり，直しが届いた（reports/activity-real-time-final.txt）．Mac の時刻をそのまま保存し，補正の前に差分を判定していたので，2 日遅れた Mac で使い直した記録が共有されないことがあった．中継の時刻が分かる時は，保存の前に補正する．Claude がレビュー中，乱数 60 種は親が実行中（1099040〜1099079，2000100〜2000119）

2026-12-26: 乱数 60 種のうち 48 種が失敗した．共有された値に，補正前の Mac の時刻が入る．統合しない．レビューの子に原因を調べさせている

2026-12-26: レビュー（reports/activity-real-time-review-final.txt）で，乱数 48 種と中継 3 件の失敗は，試験の照合の側と分かった（data/task246/same_contents.patch の 1 行で全部合格）．製品の補正は正しい．ただし，この直しで増える不具合が 2 件: (1) グループから外された，時計の進んだ Mac で，使ったばかりのタブが再起動の後に Archive に入る．(2) 中継の時刻を得る前は，同じ分の選択 1 回ごとに送信待ちが 1 件増える．親の決定: preview.5 には入れない．前からあるまれな問題なので，2 件を直してから次の版に入れる．作業は branch pstack/activity-real-time/work，足す試験は data/task246/

2026-12-26: 乱数の照合の 1 行は lost-restore の branch（ceefcfc5）に入れた．別に，収束の後に利用時刻だけの未送信の編集が 1 件残る失敗がある（種 2000219 は直す前でも 15 回中 7 回．2000214 は 82 回中 1 回）．タブは失われない

2026-12-26: gate031（d5802648）の乱数 40 種は 39 種が合格．照合の問題は 0 件になった．残る 1 種（1099138．6 回中 3 回）は，利用時刻だけの未送信の編集が 1 件残る形（29933371 → 29933381 分．60 分未満の進みは最大 5 分ためて送る仕組みの所）．DB は data/gate031/db-1099138，中身は data/queue-dump.py で見られる．タブは失われない

2026-12-26: 残り 2 件と，利用時刻だけが残る原因を activity-real-time-2（Codex）が始めた．preview.5 の後に統合する

2026-12-26: 残り 2 件の直しが届いた（activity-real-time-2，418099fb，reports/activity-real-time-2-final.txt）．利用時刻だけが 1 件残るのは，60 分未満の進みを最大 5 分ためる仕様どおりの動作で，試験の側を直した．Claude がレビュー中（activity-review-2）．中継の試験は VM の後に親が流す

2026-12-26: レビューは止める指摘 0 件（reports/activity-review-2-final.txt）．グループから外された Mac だけ時計を切り替える特別扱いは，別のまれな早すぎる Archive を生むので外した（6ee5896a）．残る制限: 外された Mac の時計が 12 時間以上進んでいると，再起動の後に使ったばかりのタブが Archive に入る．戻せる．中継の全件と乱数は VM の後に流す

2026-12-26: 6ee5896a で，種 1099138 と 2000219 が各 20 回，2000214 が 10 回，すべて合格．中継 1,097 件，コア 1,278 件が合格．preview.5 の公開の後に統合する

2026-12-27: develop に統合した（8b416eb8）．統合した形で種 2000100〜2000119 の 20 種がすべて合格
<!-- SECTION:NOTES:END -->
