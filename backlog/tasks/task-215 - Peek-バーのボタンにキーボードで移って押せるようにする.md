---
id: TASK-215
title: 'Peek: バーのボタンにキーボードで移って押せるようにする'
status: To Do
assignee: []
created_date: '2026-12-25T02:48:13Z'
labels: []
dependencies: []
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
