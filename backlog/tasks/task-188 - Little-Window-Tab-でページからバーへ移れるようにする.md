---
id: TASK-188
title: 'Little Window: Tab でページからバーへ移れるようにする'
status: Done
assignee: []
created_date: '2026-12-24T13:02:48Z'
updated_date: '2026-12-25T10:06:57Z'
labels:
  - unit:little-window-tab-key
  - unit:little-window-press-key
dependencies:
  - TASK-160
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/little-window-press-key.md
priority: low
ordinal: 194000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
macOS のキーボードナビゲーションを入れても，Tab と Shift-Tab ではページの中を回るだけで，Little Window のバーに移れない．ページからネイティブの部品へフォーカスを渡す処理が無い（コードを検索した判断．前からの動作で，メインウィンドウは未確認）．⌘L，⌘[，⌘O は使える．91eda417 の画面確認で見つけた（2026-12-24）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 ページの最後の要素で Tab，最初の要素で Shift-Tab を押すと，バーのボタンに移り，続けるとページに戻る
- [x] #2 隠れているボタンと無効なボタンには止まらない
- [x] #3 メインウィンドウでの動作を確認し，同じ問題があれば記録している
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した．基点は TASK-160 の版

2026-12-25: 実装が完了（20ae2878）．検証の子が Swift の試験を流している．残りは engine の build と VM．本体の窓にも同じ問題がある（直していない）

2026-12-25: 検証の子が Swift 65 件を流して合格（20ae2878）．残りは engine の build と VM（docs/vm-checks.md の Little Window keyboard navigation）

2026-12-25: VM で，Tab の移動は合格．**不合格が 2 件**: バーのボタンをスペースで押せない．鍵のボタンのフォーカスの枠が見えない．続けて直す（envelopes/pstack/little-window-press-key.md．書く枠が空いたら Codex に出す．--worktree pstack/after-preview/work）

2026-12-25: ボタンをキーで押せない件の直しを子（Codex）に渡した

2026-12-25: ボタンをキーで押す直しが完了（7efb954d）．本体のサイドバーと同じスペースの処理を使い，鍵のボタンの枠もほかと同じにした．原因は推定なので，VM での確認が要る．Swift を流している

2026-12-25: Swift 133 件が合格．アプリを作り直し，VM（g43）で，前に不合格だった操作を確かめている

2026-12-25: VM（g43）で，前に不合格だった操作は全部合格: 3 つのボタンがスペースで 1 回だけ動く，長押しでも 1 回，鍵の枠が見える，入力欄のスペースは取られない．自動の検査 8 件も合格．本体の窓と Peek の確認の途中

2026-12-25: VM（g43）の確認が終わった（reports/verify-vm-press-key.txt）．バーのボタンはスペースで 1 回だけ動き，鍵の枠も見える．自動の検査 8 件が合格，クラッシュ 0．Return で動かないのは macOS の標準のボタンと同じで，対象にしない．残りは統合

2026-12-25: 全試験と VM の確認に合格した版（b707ec57）を develop に統合した（c84d9171）
<!-- SECTION:NOTES:END -->
