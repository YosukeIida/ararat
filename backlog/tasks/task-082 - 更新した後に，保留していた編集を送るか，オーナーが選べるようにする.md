---
id: TASK-082
title: 更新した後に，保留していた編集を送るか，オーナーが選べるようにする
status: Done
assignee: []
created_date: '2026-12-17T16:10:33Z'
updated_date: '2026-12-27T06:35:54Z'
labels: []
dependencies: []
priority: medium
ordinal: 88000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
新しい版の記録（schema 2 以上）を古い版の Mac で編集すると，その編集は送らずに保留する（final-design-1.md の B）．その Mac が新しい版になった後，オーナーが送るか，共有側の値を使うかを選ぶ画面を作る（TASK-042 と同じ形）．ページの移動だけの保留は聞かず，共有側の値を使う．schema 2 の記録を初めて書く版より前，または同じ版で必要になる．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 更新した後，保留していた編集ごとに，送るか共有側の値を使うかを選べる
- [ ] #2 ページの移動だけの保留は聞かれず，共有側の値になる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26 の見直し（reports/open-task-audit.txt，調査は DeepSeek．★は親がコードで確認）: 今の方式には，新しい形式の編集を保留する仕組みが無い．形式 2 を書く版を作る時に，今の方式の設計として考え直す

2026-12-27: 閉じる（作らない）．今の規約は同じグループの中で行の形を固定し，形を変える時は新しい世代にするので，保留した編集を後から選ぶ場面が起きない．根拠: reports/board-triage-final.txt
<!-- SECTION:NOTES:END -->
