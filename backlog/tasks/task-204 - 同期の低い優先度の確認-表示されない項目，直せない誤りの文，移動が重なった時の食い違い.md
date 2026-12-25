---
id: TASK-204
title: '同期の低い優先度の確認: 表示されない項目，直せない誤りの文，移動が重なった時の食い違い'
status: Done
assignee: []
created_date: '2026-12-24T23:48:44Z'
updated_date: '2026-12-25T01:19:50Z'
labels:
  - unit:small-sync-gaps
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/small-sync-gaps.md
priority: low
ordinal: 210000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
どれも失う物は無く，画面の操作で起きるかは未確認．TASK-193 で置き場所の処理が変わったので，まず今の版で起きるかを確かめる．出どころは TASK-159 の決定 406，440，497．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 それぞれについて，今の版で起きるかを確かめ，起きる物だけを task に分けている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 今の版でも起きるかの調査を子（DeepSeek．読むだけ）に渡した

2026-12-25: DeepSeek が今の版（8e872fb8）のコードをたどった（reports/small-sync-gaps.txt）．判断に使う 4 番は親がコードと設計書で確かめた．**直しの task は作らない．** 失う物はどれも無い．
- 1（どこにも表示されない）: その形の記録を受信すれば今も起きる．画面の操作だけで作る道は見つかっていない．
- 2（直せない誤りの文）: コードだけでは決められない．前と同じく，DB を直接書いた試験でしか起きていない．
- 3（フォルダは残り，中のタブだけ Archive に入る）: 今も起きる．行き先の Space が消えた時の動きで，タブは Archive から戻せる．
- 4（期限が来ても消えない）: 設計どおり．docs/sync-redesign.md の Archive retention に「修復と設定の変更だけでは保存期間を始めない」とある．
- 5（送り方で，残るか Archive に入るかが変わる）: 別の Mac の移動が，Space の削除の前に届いたか後に届いたかで決まる．
- DeepSeek の実績（3 件目，調査）: 1 回で完了．約 26 分．file:line は確認した範囲で正しい．4 番を不具合と判定したが，設計書の記述を見落としていた
<!-- SECTION:NOTES:END -->
