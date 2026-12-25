---
id: TASK-146
title: '同期: 手元の確認用データが壊れて止まった Mac が，画面の操作で同期に戻れるようにする'
status: In Progress
assignee: []
created_date: '2026-12-23T07:39:40Z'
updated_date: '2026-12-25T16:48:24Z'
labels:
  - unit:local-damage-exits
dependencies: []
ordinal: 152000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
pin か同期の DB が 1 か所壊れると，その Mac は止まる．ほかの Mac で外してからボタンを押しても除名に気付かず，抜ける操作が無い（17r の仕上げで確認．reports/syncbusy-17r.md の 3）．止まる判断とデータの保持は正しい．Stable の条件（決定 297）．検証は弱めない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 「Invalid sync signature」が，手元の破損と中継の応答で別の種類になり，画面の文も分かれる
- [ ] #2 手元の破損（pin，DB）で止まった Mac が，未送信の編集を失わずに，画面の操作だけで参加し直せる
- [ ] #3 「Roster does not extend pinned authority」で止まった Mac が抜けられるかを確認し，抜けられなければ同じ直しに含める
- [ ] #4 破損を装った中継の応答では，除名や破棄を保存せず，検証も弱まらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23 作成（決定 297）．Preview では，外しても抜けられない種類の文に，外す案内を付けない．着手の前に design の方式の確認が要る．

2026-12-26: 今のコードでの壊れ方ごとの再現と，直し方の案を子（DeepSeek，local-damage-exits）に渡した
<!-- SECTION:NOTES:END -->
