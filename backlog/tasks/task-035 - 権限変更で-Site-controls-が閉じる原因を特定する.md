---
id: TASK-035
title: 権限変更で Site controls が閉じる原因を特定する
status: Done
assignee: []
created_date: '2026-12-14T10:34:27Z'
updated_date: '2026-12-14T11:25:12Z'
labels:
  - unit:sitepermission
dependencies: []
references:
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/sitepermission-1.md
ordinal: 41000
---

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 権限選択後にも表示が続く仕様を確認し，閉じた経路を特定する
- [x] #2 再表示で隠さず，必要な修正と VM 検証を行う
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
TASK-035 fix/site-controls-permission 92954079 を push．検査限定の診断のみ，開き直しなし．27 の site-controls を5回お願いします．profiledelete は旧引数の版なので含めず，.err で窓番号と時刻を照合します． design の確認と統合待ち．

9zzzze: 27 で5回中 run3 だけ失敗．phase 4 の close のアニメーション中（isShown=true）に phase 9〜10 が進み，show し直さなかった検査の競合．製品の権限選択では閉じていない．検査の修正を implementation-2 に依頼した（envelopes/sitepermission-implementation-2-2.md）．

ff2c85fe（fix/site-controls-permission）で検査を修正し，review-3 で承認．design の VM（27 で site-controls を5回，両 OS で exit の22件）を待つ．

製品の仕様（design の判断）: 閉じる途中にボタンを押したときは，今のまま閉じる．開き直さない．理由: transient の popover では，開いているときにボタンを押すと，mouse-down で先に閉じ始めてからボタンの処理が走る．閉じる途中に開き直すようにすると，通常の「押すと閉じる」が「閉じて開き直す」に変わる．利用者には閉じかけの popover が見えているので，押して閉じるのは見た目どおりでもある．根拠は main.swift:3778-3781 と SiteControlsPopover.swift:126-130,159-168（reports/sitepermission-1.md，sitepermission-review-3.md）．

9zzzzf で合格した．27 は exit の22件と site-controls の5回（各回，DidClose の後に show が来る），26.4 は exit の22件．ff2c85fe を eae832f8 で develop に統合した．reports/gate007-1.md「9zzzzf」．
<!-- SECTION:NOTES:END -->
