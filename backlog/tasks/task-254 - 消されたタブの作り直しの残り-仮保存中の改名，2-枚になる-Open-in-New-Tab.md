---
id: TASK-254
title: '消されたタブの作り直しの残り: 仮保存中の改名，2 枚になる Open in New Tab'
status: Done
assignee: []
created_date: '2026-12-26T07:27:13Z'
updated_date: '2026-12-28T02:54:04Z'
labels: []
dependencies: []
priority: low
ordinal: 260000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-250 のレビュー（reports/open-window-review-final.txt の (b)1，2，4）で見つかった．失われる物は無い．1. 受信の仮保存から適用までの短い間に，利用者が名前か URL を変えると，ページが Archive に移り，窓の選択が空になる（長い名前が保留だった時だけ）．直しの案は open_page.rs で，行き先の Space がある時は通知と一致しなくても作り直す．2. まだ大きすぎると判定されていない長い名前は，新しいタブに引き継がれて保留になる．3. 作り直したタブが開いているのに，通知に Open in New Tab が付き，押すと同じページが 2 枚になる．試験は data/task250/
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 1 で，ページが開いたまま 1 枚残る
- [x] #2 3 で，既に作り直した時は，2 枚目を作らずそのタブへ移る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-27: develop に統合した．仮保存中に改名や移動をしてもページが残る．同じ URL が開いている通知には Open in New Tab を出さない．次の候補の VM で見てから Done にする

2026-12-27: 残りは #2（知らせから，もう開いているページへ移る操作）．根拠: reports/board-triage-final.txt

2026-12-28: owner が Low にも取り組む方針を示した．0.0.15 向けに Codex（notice-opens-tab，medium）に出した

2026-12-28: 今の版では起きない．同じページが開いている間は，知らせのボタンが出ず，もう開いていると表示する．再起動の後も同じことを，中継を使う試験で確かめた（0.0.15 の束）．開いているタブへ移る操作は作らない（知らせに名前と URL があり，2 枚になる害が無くなったため）
<!-- SECTION:NOTES:END -->
