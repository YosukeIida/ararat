---
id: TASK-148
title: '同期: 置き換えの画面に，次の操作が分かる文だけを出す'
status: Done
assignee: []
created_date: '2026-12-23T09:28:02Z'
updated_date: '2026-12-23T16:09:43Z'
labels: []
dependencies: []
priority: high
ordinal: 154000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
**Preview の条件**（決定 299，303）．

1. 復元した写しを置き換える画面に，内部の英語のエラーがそのまま出る場合がある（Invalid reset root など）．
2. 置き換えは 1 グループで 1 日（UTC）2 回まで．3 回目は「The sync server is busy. Ararat will retry automatically.」と出るが，再試行は起きない．Resume Replacement を押せば進む．VM で確認した（決定 303）．データの問題は無い．
3. 止まった Mac の文が「click Retry here」なのに，ボタンが Resume の場合がある．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 置き換えの画面に，内部の英語のエラーが出ない．ディスクの空き不足，HTTP，通信の失敗の文は今のまま
- [x] #2 ほかの Mac で外せば抜けられる種類だけに，外す案内が付く
- [x] #3 復元した写しがある間は，自動で再試行すると書かず，ボタンを押せる
- [x] #4 3 回目の置き換えの応答に，UTC の翌日 0 時までの Retry-After が付き，画面に再開できる時刻が端末の時間帯で出る．回数の上限は変えない
- [x] #5 上限の後，翌日にボタンで完了し，未送信の編集が残る
- [x] #6 0.0.9 の Mac の動作が，応答のヘッダーが増えても変わらない
- [x] #7 止まった Mac の文のボタン名が，画面のボタンと一致する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23（審査 65 と決定 326）: 差し戻し 2 点．(1) 上限の拒否の Retry-After が中継の全部の要求への待ちになり，翌日 0 時（UTC）まで通信が止まる → 置き換えだけを待たせる．待ちの間も，除名に気付き，同じ日にペアリングで戻れること．(2) プロファイルのフォルダが無い時などの案内が，汎用の文に替わる → 元の案内を出す．時刻を出すしきい値は 3600 秒から 60 秒に替えた（303 を取り消し）．0.0.9 の再試行の間隔の変化は受け入れ．

2026-12-24: develop に統合した（fix/sync-replacement，審査 67 と 69）．task を Done にするのは，VM で上限の文と時刻，通常の同期の継続，除名の後の再参加を確認した後にする．

2026-12-24: develop に統合（19f61e64，8cc2e2a4）．Rust 1444，npm 6+169+424，Swift 1487，失敗 0．審査 67 と 69．0.0.9 では置き換えの成否は同じで，3 回目の拒否の文だけが変わる．画面の確認は design が VM で行う．

2026-12-24（VM，決定 342，962e732c）: 3 回目で「This sync group can’t replace more Macs today. … Try again after 3:59 PM.」（UTC 0 時の 1 分前の表示．切り上げは 341 の直しに含める）．その間も別の Mac の編集は送信できた．外した後は，ボタンで外されたことに気付き，同じ日にペアリングで戻れた．60 秒以下の文は試験だけで確認した．
<!-- SECTION:NOTES:END -->
