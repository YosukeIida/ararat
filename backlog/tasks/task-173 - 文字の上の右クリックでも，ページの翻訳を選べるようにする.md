---
id: TASK-173
title: 文字の上の右クリックでも，ページの翻訳を選べるようにする
status: Done
assignee: []
created_date: '2026-12-24T02:36:02Z'
updated_date: '2026-12-25T10:20:25Z'
labels:
  - unit:text-menu-translate-check-fix
dependencies:
  - TASK-191
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/text-menu-translate.md
priority: medium
ordinal: 179000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-152 で，何も無い所の右クリックには Translate to … が出る．文字の上を右クリックすると macOS の動作でその単語が選ばれ，選択用のメニューになって翻訳が出ない．オーナーが「右クリックをすると translate が出てこない」と報告した場面は，文字の上だった可能性がある（未確認）．VM（v13，優先する言語が英語・日本語，英語のページ）で確認した．実施は Preview の後（ロードマップの段階 2）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 文字の上を右クリックして単語が選ばれた時も，選択用のメニューにページの翻訳（Translate to …，翻訳の後は Show Original）が出て，ページ全体が翻訳される
- [x] #2 出る条件と翻訳先は，何も無い所の右クリックと同じ．リンク，画像，入力欄の上のメニューは変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 実装の子（Codex）に渡した．統合は次の Preview の後

2026-12-25: 実装が完了（904d9508）．親が差分を読み，問題なし．残りは engine の build と VM（手順は reports/text-menu-translate.txt）

2026-12-25: 検証の子が Swift の翻訳の試験 21 件を流し，全部合格．残りは engine の build と VM

2026-12-25: VM でメニューの表示条件は合格．翻訳の実行は，VM が外に届かず言語を取得できないため未実施．アプリ内の画面試験は right-click did not select body text で 2 回止まった（試験の右クリックで単語が選ばれない．手の操作では出る）．試験を直す

2026-12-25: 画面試験の直しを子（Codex）に渡した

2026-12-25: 画面試験を直した（5b4eca10）．単語の選択は contextmenu の後に更新されるのに，その前に確かめていた．製品は変えていない．次は VM

2026-12-25: macOS 27 の VM の再確認で全項目が合格（reports/verify-vm-after-preview-2.txt，画像は data/afterpreview2-hand）．残りは次の Preview の後の統合

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．翻訳の実行は試験用の翻訳器で確かめた．Apple の翻訳での実行は TASK-195 の #3 に残る．
<!-- SECTION:NOTES:END -->
