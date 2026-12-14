---
id: TASK-001.06
title: 'F: 外観・取り込み・初回の案内の遷移'
status: Done
assignee: []
created_date: '2026-12-13T14:53:43Z'
updated_date: '2026-12-13T19:47:06Z'
labels:
  - unit:speckitf
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/e-checked.md
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/reports/../envelopes/speckitf-review-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/speckitf-review-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/speckitf-review-2.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/speckitf-1.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/speckitf-review-3.md
  - /Users/yosuke/.config/herdr-agent-team/ararat/reports/speckitf-answers-2.md
parent_task_id: TASK-001
ordinal: 10000
---

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
実装担当とレビュー担当が原案と実装を照合中．

初回案内と取り込みを含む7枚13行を照合．取り込み中に閉じたときの挙動を確認中．

初版375画面，829リンクを操作済み．日英37入口と5問を照合．

初回に取り込み先がない場合の報告と再取り込みの入口，窓を閉じた場合の遷移を修正中．

初回の取り込み先なしと再読み込み，非表示時の模擬確認を再レビュー．

レビュー承認，480画面と1018遷移を確認．design 指示で TASK-005 の CI 復旧を優先し，F の push を保留．

b2c897bb に追従して f516be75 を push．日英5問19リンク，owner の回答待ち．

12月14日決定を日英の仕様とモックへ反映中．

日英の決定と画面遷移をレビュー中．

日英の決定と画面遷移をレビュー中．

F docs/look-import-onboarding-flow 54bf41e2 承認済み．日英5件と照合表，584画面・1128クリック，再生成一致．任意ファイルは存在しないとき無視，読めないときだけ最後に報告．製品変更とVM確認は別途． design の確認と統合待ち．
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
5件の決定を日英に記録．584画面・1128遷移を検査．欠落と読込エラーを区別（95488cd2）．
<!-- SECTION:FINAL_SUMMARY:END -->
