---
id: TASK-199
title: 失ったタブの知らせを，設定を開かなくても気付けるようにする
status: Done
assignee: []
created_date: '2026-12-24T23:48:35Z'
updated_date: '2026-12-28T02:50:40Z'
labels: []
dependencies: []
priority: low
ordinal: 205000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
ほかの Mac の削除でタブを失った時の知らせは，Settings の Sync にしか出ない．設定を開かない利用者は気付けない．

owner に聞いていること: A. 今のまま（設定を開いた時だけ）か，B. 普段の窓にも，失ったタブがあると出す（推奨）か
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 決めたとおりに知らせが出て，全部閉じると消える
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25 owner の決定: A（今のまま，Settings の Sync だけ）．普段の窓に出す仕組みは，今は作らない．
- 理由: この件だけのために窓の表示をデザインするのは割に合わない．題名と URL は OK を押すまで残るので，後からつなげる．
- 着手する条件: 窓に知らせを出す仕組みを別の目的で作る時か，失ったタブに気付けず困る事が実際に起きた時．それまでは着手しない

2026-12-28: owner の決定（A．今のまま）で，することが無いので閉じる．作らないと決めた物で，実装はしていない
<!-- SECTION:NOTES:END -->
