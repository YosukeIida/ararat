---
id: TASK-160
title: 'Little Window: 新しいタブで開くリンクを同じ Little Window で開き，戻れるようにする'
status: To Do
assignee: []
created_date: '2026-12-23T18:33:05Z'
labels: []
dependencies: []
priority: high
ordinal: 166000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の決定（2026-12-24）．target=_blank のリンクは本体のタブに開く設計だった．Little Window と本体が表示中の Space のプロファイルが違うと，タブは隠れた Space に開き，本体が手前に出るだけになる（962e732c の VM で再現）．直す所: core/ararat-core/src/live.rs の adopt()，engine/ararat/ararat_window_host.mm，Little Window のバー，docs/architecture.md:217-220，docs/research/peek.md:54．次の Preview には入れない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Little Window で，元のページと連携しない target=_blank のリンクを押すと，同じ Little Window で開き，Back で元のページに戻れる
- [ ] #2 バーに Back と Forward があり，履歴が無い時は無効になる．キーボードと VoiceOver で使える
- [ ] #3 window.open，rel=opener，フォームの送信（target=_blank）は別の Little Window で開き，opener と送信内容が失われない
- [ ] #4 ⌘クリックは本体のタブに開き，本体がそのタブの Space に切り替わる．プロファイルが違う時と，そのプロファイルの Space が無い時も，何も開かないまま本体だけが手前に出ることは無い
- [ ] #5 設計書と調査の文が，新しい動作に変わっている
<!-- AC:END -->
