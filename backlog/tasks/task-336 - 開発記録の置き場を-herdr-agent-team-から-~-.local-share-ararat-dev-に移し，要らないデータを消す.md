---
id: TASK-336
title: 開発記録の置き場を herdr-agent-team から ~/.local/share/ararat-dev に移し，要らないデータを消す
status: In Progress
assignee: []
created_date: '2026-12-30T19:11:34Z'
labels: []
dependencies: []
priority: medium
ordinal: 342000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
以前のチームの仕組み（skill の herdr-agent-team）は使わなくなったが，~/.config/herdr-agent-team/ararat は今も pstack の記録の置き場として使われている．全体で約 40GB あり，ほとんどが過去のテストの出力（data，約 1,350 件）である．使わない物を消し，使う物を ~/.local/share/ararat-dev に移す．最初の段階は一覧の作成だけで，削除と移動は user が一覧を確認した後に始める．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 消す物と残す物の一覧（場所，大きさ，最後の更新，参照元，理由）があり，user が確認した
- [ ] #2 一覧は ararat/data のほか，ararat.json と控え 10 個，cctag，cctag.json も含む．ほかに記録が無い物，ログイン情報を含む物，判断できない物は分けて書く
- [ ] #3 削除と移動は user の確認の後，動いている worker がいない時に行う
- [ ] #4 vm-unit.sh，webstore-check.py，今も使う docs，design の中のスクリプトが新しい場所を指す．過去の backlog の記録は書き換えない
- [ ] #5 VM のテストと webstore-check が新しい場所で動き，~/.config/herdr-agent-team が無くなっている
<!-- AC:END -->
