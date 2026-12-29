---
id: TASK-330
title: 開けない「ページの情報」の画面のための patch を外す
status: Done
assignee: []
created_date: '2026-12-29T21:08:21Z'
updated_date: '2026-12-29T22:28:37Z'
labels: []
dependencies: []
priority: low
ordinal: 336000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.21 で，Chromium の「ページの情報」の画面からサイトのデータを消した時に，複製先の sessionStorage も消す patch（duplicate-after-clear.patch の browsing_data_model.cc の部分）を入れた．実際のアプリの確認（reports/upgrade-0021-final.txt）で，Ararat にはその画面が無いと分かった．Ararat の設定のサイトのページからの消去は，この patch が無くても別の道で複製先まで消える．本当に開けない事を確かめて，patch と試験（DuplicateAfterPageInfoOpened），docs の段落を外す．開ける道があれば残す
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 開ける道の有無が code で示され，無ければ patch，試験，docs が外れている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-30: 開ける道があったので patch を残す．Document PiP のウィンドウの上のセキュリティのアイコンから，元のタブの「ページの情報」→ Cookie → サイトデータの画面へ進める（engine/ararat/ararat_main.mm:816，Chromium の document_pip_frame_view.cc:360，page_info_main_view.cc:239，page_specific_site_data_dialog.cc:282）．外すと，そこから消した時に複製先の sessionStorage が残りうる．code で読んだだけで，実際の画面では押していない．ほかの消去の道はこの patch に頼っていない．
<!-- SECTION:NOTES:END -->
