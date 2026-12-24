---
id: TASK-187
title: プライベートの窓の新規ページで，文字が背景に埋もれて読めない
status: Review
assignee: []
created_date: '2026-12-24T12:26:48Z'
updated_date: '2026-12-24T20:23:13Z'
labels:
  - unit:private-new-tab
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/private-new-tab.md
priority: medium
ordinal: 193000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
明るい外観の macOS 27 で，プライベートの窓を開くと，新規ページ（You've gone Incognito）の背景が白く，文字が薄い灰色になり，ほとんど読めない．暗い配色の文字に，暗い背景が付いていない見込み（未確認）．int/after-preview-1 の画面確認で見つけた（2026-12-24）．この版の差分は新規ページに触れていないので前からある見込みだが，以前の版では確かめていない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 明暗の両方の外観で，プライベートの新規ページの文字が読める（コントラスト比 4.5:1 以上）
- [ ] #2 以前の版で起きるかを確認し，原因を記録している
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
原因の特定から，実装の子（Codex）に渡した

原因を確定し，engine の patch で直した（8298d4c1．pstack/private-new-tab/work）．本文 1.21:1 → 13.36:1（計算値）．次の engine の build で browser_tests の IncognitoContrastInLightMode と VM の画面を見る．統合の時，branch に入っている backlog のファイルは取り込まない

親が差分を読み，問題なし．残りは engine の build と，VM で明暗の表示を見ること
<!-- SECTION:NOTES:END -->
