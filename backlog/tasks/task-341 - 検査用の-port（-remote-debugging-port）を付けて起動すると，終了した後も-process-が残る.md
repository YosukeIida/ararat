---
id: TASK-341
title: 検査用の port（--remote-debugging-port）を付けて起動すると，終了した後も process が残る
status: To Do
assignee: []
created_date: '2026-12-31T09:19:11Z'
labels: []
dependencies: []
priority: low
ordinal: 347000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: --remote-debugging-port を付けて起動した Ararat は，Quit の後に窓が消えても process が残る事がある
なぜ: 普段の起動では起きていないが，port を使う利用者は，次の起動が妨げられるかもしれない
終わり: 原因が分かり，直すか，直さない理由を記録している
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 0.0.22 と比べ，前からあるかを示した
- [ ] #2 原因を直したか，直さない理由を記録した
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: voiceover-vm（2 回）と auth-no-password の worker が別々に気付いた．port 無しでは毎回終了した
<!-- SECTION:NOTES:END -->
