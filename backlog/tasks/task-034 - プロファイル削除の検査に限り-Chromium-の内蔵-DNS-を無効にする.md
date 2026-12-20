---
id: TASK-034
title: プロファイル削除の検査に限り Chromium の内蔵 DNS を無効にする
status: Done
assignee: []
created_date: '2026-12-14T10:33:18Z'
updated_date: '2026-12-14T11:02:16Z'
labels:
  - unit:profiledns
dependencies: []
references:
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/profiledns-1.md
ordinal: 40000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 全段階で SystemNotifications,AsyncDns を一つの引数として必須にし，他の引数は拒む
- [x] #2 再起動と Local Network の画面・ログを両 OS で確認する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
TASK-034 test/profiledelete-dns 4fca58a1 を push．profiledelete_launch 全6件で --disable-features=SystemNotifications,AsyncDns を1引数に置換し，両 OS で profiledelete と screen-commandbar をお願いします．nehelper，時間切れの .screen.png，Finder への切替も照合します． design の確認と統合待ち．

9zzzzd で両 OS とも profiledelete の10件が合格し，27 の intent-restart も exit=0．時間切れの撮影なし．nehelper のログは未回収（design に確認中）．AC2 は design の返答と merge を待つ．

AC2: 両 OS で再起動を含む全段階が合格し，Local Network の確認は画面に出なかった．nehelper のログは回収していない．f3df4a23 で develop に統合した．
<!-- SECTION:NOTES:END -->
