---
id: TASK-216
title: C2 の描画方式で Peek を開くと，アクセシビリティの一覧が空になる
status: Done
assignee: []
created_date: '2026-12-25T04:00:42Z'
updated_date: '2026-12-27T16:38:55Z'
labels:
  - unit:peek-c2-accessibility
dependencies: []
priority: low
ordinal: 222000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-215 の VM の確認（reports/verify-vm-after-sync-3.txt の手順 6）で見つかった．起動の引数 --ararat-compositor=c2 で動かし，Peek を開いている間，窓の直下の AXGroup の子が空になり，Peek とサイドバーのボタンが抜ける．Peek を閉じると戻る．TASK-215 の変更の前からある．C1 では起きない．画像は data/as3-hand/215-6-c2-*．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 C2 で Peek を開いている間も，Peek のボタンがアクセシビリティの一覧に出る
- [x] #2 Peek の後ろの操作できない部分は，一覧に出ないか，操作できないと分かる
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 原因の調査を子（DeepSeek．読むだけ）に渡した

2026-12-25: 原因の調査（DeepSeek，reports/peek-c2-accessibility.txt）．C2 は起動の引数 --ararat-compositor=c2 だけで使え，今の利用者は使えない（ararat_main.mm:130，415）．C2 を既定にする前に直す
- 一番ありそうな原因: C2 では Peek のカードとサイドバーを window.contentView の直下に移す（SidebarContainerView.swift:64-83）．Chromium の root が，直下の AppKit の view を一覧に出していない見込み．root の実装は Chromium の本体なので，VM で root の class と子を見るまで断定できない
- 別に分かったこと: C2 で隠しているのは枠だけで，後ろの実際のページは一覧から隠れていない（PeekController.swift:136）
- DeepSeek の実績（10 件目，調査）: 1 回で完了

2026-12-27: Codex（peek-c2-ax）に出した．0.0.12 向け

2026-12-27: 直しが届いた（pstack/peek-c2-ax/work，cbc14f53）．Swift の試験と VM の確認が残る．0.0.12 向け

2026-12-27: VM で不合格（C1 と C2 で一覧が空．0.0.11 の C1 より悪い）．0.0.12 の束から外した．peek-ax-redo が，空になる理由から調べ直している

2026-12-27: やり直した直し（4da05c80）が VM の C1，C2，分割の上で合格し，0.0.12 の束に入れた．前の直しが失敗した理由: 一覧を返す途中で isAccessibilityHidden() を読むと，別のプロセスからの要求が失敗する（data/gate039-peek/result.md）．残り: 公開前の全 VM

2026-12-28: 0.0.12 で公開した（30536293）．束の全試験（Swift 1,649，中継 1,124，Rust 1,535）と，全 VM（macOS 27 と 26.4，各 194 件）が合格
<!-- SECTION:NOTES:END -->
