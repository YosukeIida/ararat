---
id: TASK-221
title: 参加し直しの確認が，分割を作り直した時に止まる
status: Done
assignee: []
created_date: '2026-12-25T13:07:33Z'
updated_date: '2026-12-26T21:06:23Z'
labels:
  - unit:rejoin-tree-checks
dependencies: []
priority: low
ordinal: 227000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
前からある（TASK-218 の最後のレビュー，reports/rejoin-leftovers-final.txt の (b) の 2）．外された Mac で Archive の分割 [a, b] を戻し，ほかの Mac が a と b で新しい分割を作って a を移し，元の Space を消すと，参加の確認が「Invalid record reference or membership clock at author's cut」で止まる．4 通り．画面の操作で抜けられるかは未確認
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 この形でも，画面の操作で参加を終えられる
- [x] #2 手元の編集が失われない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 再現と原因の調査を子（DeepSeek，rejoin-tree-checks）に渡した

2026-12-26: 再現した（試験 rejoin_restores_an_archived_split_after_the_other_mac_remakes_it，reports/rejoin-tree-checks.txt）．行き止まりではない: 確認の画面で Other Macs を選ぶか，手元の分割を Archive に戻すか解けば進める．画面の文もその案内になっている．直しの案（消えた Space の下の Archive の行への参照を検査で許す）は，不正な行を見逃す余地が増えるので，今は直さず優先度を下げた

2026-12-26: 再現の試験は develop に入れず data/task221/rejoin-test.patch に置いた．#[ignore] の試験も中継の試験の実行では流れるため

2026-12-27: Codex（join-review）が直し，Claude がレビューした（reports/join-review-final.txt，join-review-check-final.txt．止める指摘 0 件）．全試験の後に develop へ統合する

2026-12-27: develop に統合した．合わせた形でコア 1,297，ffi 204，中継 1,108，Swift 1,617 件が合格
<!-- SECTION:NOTES:END -->
