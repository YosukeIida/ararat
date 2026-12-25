---
id: TASK-215
title: 'Peek: バーのボタンにキーボードで移って押せるようにする'
status: Review
assignee: []
created_date: '2026-12-25T02:48:13Z'
updated_date: '2026-12-25T03:02:46Z'
labels:
  - unit:peek-bar-keys
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/peek-bar-keys.md
priority: low
ordinal: 221000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-188 の VM の確認（reports/verify-vm-press-key.txt）で見つかった．前からある．Peek では，ページの外へ Tab で 1 回止まるが，枠が出ず，スペースも効かない．閉じるボタンは，フォーカスを置いて枠が出てもスペースで閉じない．Open as Tab はアクセシビリティのボタンの一覧に出ない．Peek は Escape で閉じられ，マウスでは全部動く．Little Window のバーは TASK-188 で直した（SpacePressButton）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 macOS の設定のキーボードナビゲーションが入の時，Tab で Peek のバーのボタンに移り，枠が見え，スペースで 1 回だけ動く
- [ ] #2 Open as Tab が，アクセシビリティのボタンとして名前付きで出る
- [ ] #3 ページの中の入力と，Escape で閉じる動きが変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した

2026-12-25: 原因: Peek のページの端で Tab を押した時に，Chromium から Swift のバーへフォーカスを渡す処理が無い（PeekContentsDelegate に TakeFocus が無い）．ボタンもスペースの処理を持たない．engine/ararat の自前のコードを変える案で進める（Chromium 本体の patch は足さない）．engine の build と VM が要る

2026-12-25: 実装が完了（c1efad0f）．Tab の移動とスペースの処理を Little Window と共通にした．親が差分を読み，問題なし．残りは Swift，engine の build，VM（Open as Tab が AX の一覧に出るかを含む）
<!-- SECTION:NOTES:END -->
