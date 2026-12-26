---
id: TASK-076
title: タブが多いときの最初の同期を速くする
status: To Do
assignee: []
created_date: '2026-12-17T12:24:53Z'
updated_date: '2026-12-26T21:40:15Z'
labels: []
dependencies: []
priority: medium
ordinal: 82000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
最初の同期（初回の公開）は，2,000 タブで 68 秒，5,000 タブで 135 秒，20,000 タブで 915 秒かかる（試験の時計，synckeys-1.md の Part B）．ログを 1 本送るたびに，前に読んだものを名前で取り直すためで，20,000 タブでは 112 MB になる．初回の公開の間だけ，中身の変わらない暗号文を名前ごとに使い回す案がある．端末の中だけの変更である．Stable の条件ではない（synckeys-design-2.md）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 20,000 タブの最初の同期で，同じ暗号文を 2 回取得しない
- [ ] #2 2,000，5,000，20,000 タブの時間と取得量が，前と比べて報告されている
- [ ] #3 古い一覧や改ざんされた応答を使わないことが試験で確かめられている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26 の見直し（reports/open-task-audit.txt，調査は DeepSeek．★は親がコードで確認）: 原因は古い．暗号文を使い回す案は不要（今は各項目を 1 回しか取らない）．今の遅さの候補は，確認の画面のたびの全件の走査と，送信 1 本ごとの State 全体の複製と検査．着手の時に #1 を書き換え，#2 を測り直す

2026-12-27: 今の版で測った（docs/sync-speed.ja.md）．作る側は 2,000 タブで 2〜7 秒，5,000 で 7 秒，20,000 で 54 秒．参加する側は 20,000 で 13 秒．前の記録（68，135，915 秒）より十分速い．#1 の案は不要．20,000 タブの作る側は，送信ごとの State の複製で，件数の 2 乗に比例する
<!-- SECTION:NOTES:END -->
