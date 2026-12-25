---
id: TASK-187
title: プライベートの窓の新規ページで，文字が背景に埋もれて読めない
status: Done
assignee: []
created_date: '2026-12-24T12:26:48Z'
updated_date: '2026-12-25T11:47:59Z'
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
- [x] #1 明暗の両方の外観で，プライベートの新規ページの文字が読める（コントラスト比 4.5:1 以上）
- [x] #2 以前の版で起きるかを確認し，原因を記録している
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
原因の特定から，実装の子（Codex）に渡した

原因を確定し，engine の patch で直した（8298d4c1．pstack/private-new-tab/work）．本文 1.21:1 → 13.36:1（計算値）．次の engine の build で browser_tests の IncognitoContrastInLightMode と VM の画面を見る．統合の時，branch に入っている backlog のファイルは取り込まない

親が差分を読み，問題なし．残りは engine の build と，VM で明暗の表示を見ること

2026-12-25: 親の確認に加えて，Claude Opus の子がレビュー中

2026-12-25: Claude Opus のレビューで，統合を止める指摘は無し（reports/review-187.txt）．
- 原因: Ararat には BrowserView が無く，タブに窓の色の設定が渡らない．プライベートの新規ページの背景だけが macOS の外観に従って白になり，文字は明るい色のままだった．本文 1.21:1，リンク 2.11:1 → 13.36:1，7.64:1（計算値）．
- 以前の版: v0.0.10 と v0.0.11-preview.1 も同じ経路なので起きると推定．画面では見ていない．
- VM で見る: ライトとダークの両方の表示と，開く時と外観の切り替えで白く光らないか．光るなら，incognito_tab.css に背景を直接書く小さい patch に替える．

2026-12-25: macOS 27 の VM で，ライトとダークの両方で読め，白く光るコマは無い．残りは次の Preview の後の統合．補足: ライトでは，はみ出す大きさの時にスクロールバーだけが白い

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．#2 は未確認: v0.0.10 か preview.1 を macOS 27 のライトで開いて見る

2026-12-25: preview.1 と preview.2 の実物（macOS 27.2.1，ライト）で，どちらも見出しと本文がほとんど読めないことを確認した．前からある問題で，直しは develop に入っている（次の Preview から）
<!-- SECTION:NOTES:END -->
