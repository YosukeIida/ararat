---
id: TASK-259
title: Space の無いプロファイルの Archive からタブを戻す時，Space を作る案内を出す
status: Done
assignee: []
created_date: '2026-12-26T09:36:26Z'
updated_date: '2026-12-26T22:49:26Z'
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
- [x] #1 Space の無いプロファイルで復元すると，次に何をすればよいかが分かる
- [x] #2 2 つのプロファイルを同時に Share して導入まで通す試験がある
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: VM では断る文は出ず，Archive に「Fay / 2 archived tabs / New Space…」の行が出て，Space を作ると復元できた（gate031-hand，5-04，5-09，5-11）．案内は既にあるので，残りは 2 つのプロファイルを同時に Share する試験だけ

2026-12-27: develop に統合した．行に「To restore tabs, choose New Space… first.」を出す．Share から導入，Space を作った後の復元までの試験を足した．次の候補の VM で，行の収まりを見る

2026-12-27: VM で案内が収まる事を見た
<!-- SECTION:NOTES:END -->
