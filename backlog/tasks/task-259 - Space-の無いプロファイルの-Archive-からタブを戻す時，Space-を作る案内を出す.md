---
id: TASK-259
title: Space の無いプロファイルの Archive からタブを戻す時，Space を作る案内を出す
status: To Do
assignee: []
created_date: '2026-12-26T09:36:26Z'
labels: []
dependencies: []
priority: low
ordinal: 265000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-257 のレビュー（reports/keep-archived-review-final.txt の b1，b2）で見つかった．Share した直後の Archive だけのプロファイルでは，復元が No eligible space to restore into. で断られる．Space を作れば戻せるので，データは失われない．画面でこの文がどう出るかは未確認．あわせて，Archive だけのプロファイルと Space のあるプロファイルを同時に Share して，導入まで通す試験を残す（今は preview までの試験だけ）
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Space の無いプロファイルで復元すると，次に何をすればよいかが分かる
- [ ] #2 2 つのプロファイルを同時に Share して導入まで通す試験がある
<!-- AC:END -->
