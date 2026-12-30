---
id: TASK-336
title: 開発記録の置き場を herdr-agent-team から ~/.local/share/ararat-dev に移し，要らないデータを消す
status: Done
assignee: []
created_date: '2026-12-30T19:11:34Z'
updated_date: '2026-12-30T23:10:49Z'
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
- [x] #1 消す物と残す物の一覧（場所，大きさ，最後の更新，参照元，理由）があり，user が確認した
- [x] #2 一覧は ararat/data のほか，ararat.json と控え 10 個，cctag，cctag.json も含む．ほかに記録が無い物，ログイン情報を含む物，判断できない物は分けて書く
- [x] #3 削除と移動は user の確認の後，動いている worker がいない時に行う
- [x] #4 vm-unit.sh，webstore-check.py，今も使う docs，design の中のスクリプトが新しい場所を指す．過去の backlog の記録は書き換えない
- [x] #5 VM のテストと webstore-check が新しい場所で動き，~/.config/herdr-agent-team が無くなっている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: 一覧を作った（reports/2026-12-31-records-inventory.md と .tsv．repo の外）．まだ何も消していない．消す候補は約 39.6 GB で，うち約 28 GB はアプリの写しと ZIP．本物の個人データは見つからなかった（試験用のログインと Cookie は VM の中の 127.0.0.1 の物だけ）．cctag，cctag.json，ararat.json の控えは，別のセッションが今日ゴミ箱へ移していて対象外．owner の確認待ち

2026-12-31: owner が一覧の判断を了承した（「その判断でok すでに消えていれば、無視してok」）．消す 1,213 件（reports の 167 個を含めて実際のパスは 1,381 個，約 37 GB）と data/stable-upgrade，ararat.json を，ゴミ箱の ararat-dev-old-records-2026-12-31 に元のフォルダ構成のまま移した．残り約 3.9 GB を ~/.local/share/ararat-dev に移した（以前の ararat/ の中身をそのまま直下に置く）．design の script 209 個，指示書のひな形，docs と macos/scripts の参照を直した（fa4338926）．過去の backlog と指示書，報告の中の古いパスは記録なので直していない．残り: 短い VM の検査と webstore-check．

2026-12-31: 新しい置き場から，使い捨ての macOS 27 の VM で終了の検査 22 項目と webstore-fixture を流し，23 項目とも合格（data/records-check-vm-27-exit）．vm-unit.sh の識別子の読み取り，design の script，webstore-check.py の fixture を通る．空の ~/.config/herdr-agent-team を消した．symlink は残していない．ゴミ箱を空にするのは owner．

2026-12-31: 一覧の漏れが見つかった．「記録済み」を名前の一致だけで判断したため，消したブランチの唯一の控え（data/branches の bundle）や handoffs.md，repo に無い patch まで「消す」に入れていた．bundle は design がコピーで戻した．ゴミ箱の patch，文書，スクリプト，試験コードを中身（git の blob と追加行）で repo と比べ，同じ内容が repo に無い 2,381 個（17 MB）を元の位置へコピーで戻した（一覧: reports/2026-12-31-restored-from-trash.txt）．ばらの script 38 個を呼ぶ現役の script と手順は無かった．中身で見ていない物: log，json，txt，画像などの生の出力（data/logs を含む）．ゴミ箱の物はそのまま．
<!-- SECTION:NOTES:END -->
