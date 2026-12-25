---
id: TASK-215
title: 'Peek: バーのボタンにキーボードで移って押せるようにする'
status: Done
assignee: []
created_date: '2026-12-25T02:48:13Z'
updated_date: '2026-12-25T10:06:58Z'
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
- [x] #1 macOS の設定のキーボードナビゲーションが入の時，Tab で Peek のバーのボタンに移り，枠が見え，スペースで 1 回だけ動く
- [x] #2 Open as Tab が，アクセシビリティのボタンとして名前付きで出る
- [x] #3 ページの中の入力と，Escape で閉じる動きが変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 子（Codex）に渡した

2026-12-25: 原因: Peek のページの端で Tab を押した時に，Chromium から Swift のバーへフォーカスを渡す処理が無い（PeekContentsDelegate に TakeFocus が無い）．ボタンもスペースの処理を持たない．engine/ararat の自前のコードを変える案で進める（Chromium 本体の patch は足さない）．engine の build と VM が要る

2026-12-25: 実装が完了（c1efad0f）．Tab の移動とスペースの処理を Little Window と共通にした．親が差分を読み，問題なし．残りは Swift，engine の build，VM（Open as Tab が AX の一覧に出るかを含む）

2026-12-25: after-sync-3 に統合．Swift の全試験 1529 件のうち，不合格はこの単位の新しい試験 1 件だけ．AppKit は NSButton の cell をアクセシビリティの要素として出すのに，試験がボタン本体を見ていた（標準の NSButton でも同じ値）．試験を直し，関係する 18 件が合格（c2b5d5c6）．engine の build は，中継の全試験の後に始まる（design/as3-engine.sh）．その後に VM

2026-12-25: engine の build が完了（after-sync-3，b707ec57）．子（Claude，VM g44）が画面を確認中

2026-12-25: VM（g44）で確認が終わった（reports/verify-vm-after-sync-3.txt）．Tab の移動，枠，スペース 1 回，Escape，⌘O，分割，全画面が C1 と C2 で合格．Open as Tab は，直前の版でも一覧に出ていた．前の回の『出ない』は，名前の調べ方の誤り．自動の検査 10 件が合格，クラッシュ 0．C2 で一覧が空になる件は前からあるので別の task．残りは統合

2026-12-25: 全試験と VM の確認に合格した版（b707ec57）を develop に統合した（c84d9171）
<!-- SECTION:NOTES:END -->
