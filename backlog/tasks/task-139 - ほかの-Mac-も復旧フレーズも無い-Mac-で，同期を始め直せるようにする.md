---
id: TASK-139
title: ほかの Mac も復旧フレーズも無い Mac で，同期を始め直せるようにする
status: To Do
assignee: []
created_date: '2026-12-23T00:31:40Z'
updated_date: '2026-12-23T02:25:54Z'
labels: []
dependencies: []
priority: medium
ordinal: 145000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
Stable の条件（決定 252）．別の Mac へデータを移して同期の鍵が無くなり，グループにほかの Mac が無く，フレーズも控えていないと，ペアリングも復旧もできず，グループを作り直す操作も出ない．タブと編集は手元で使える．元の Mac が残っていれば，そこでフレーズを表示するか，ペアリングすれば避けられる．中継は 1 つの世代に v2 のグループを 1 つしか作れないので，画面の操作を足すだけでは済まず，中継の世代を変える手順（運用者の作業）も要る．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 ほかの Mac もフレーズも無い Mac から，新しいグループで同期を始められる
- [ ] #2 中継の世代を変える手順が，運用者向けの docs に書かれている
- [ ] #3 手元のタブと未送信の編集が残る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
置換の検証に失敗した Mac（決定 260）: 1 台だけのグループでは「別の Mac で外す」が実行できない．フレーズでの復旧で自分の古い行を外せるかを，17r で確認する．
<!-- SECTION:NOTES:END -->
