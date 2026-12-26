---
id: TASK-260
title: 起動の直後に同期で作り直された選択中のタブのページが，灰色のまま出ない
status: Done
assignee: []
created_date: '2026-12-26T11:30:14Z'
updated_date: '2026-12-26T21:07:34Z'
labels:
  - unit:blank-after-launch
dependencies: []
priority: medium
ordinal: 266000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
preview.5 の候補の VM（data/gate031-hand/result.md の不具合 1，画像 2-04，2-05，2-10）で 2 回中 2 回．B で開いているタブを保留の編集つきで残して B を閉じ，A で完全に消し，B を開く．タブは 1 枚に作り直されるが，ページ部分が灰色のまま（AXWebArea が無い）．⌘R でも出ない．行を 1 回クリックすると出る．データは失われない．TASK-250 の直しの後に見えるようになった．長い名前でなくても，起動の直後に選択中のタブが作り直される時に起きるかを最初に確かめる
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 起動の直後に選択中のタブが作り直されても，クリックせずにページが出る
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: blank-after-launch（Claude）が始めた．preview.5 の後に統合する

2026-12-26: 原因と直しが届いた（blank-after-launch，e409caf0，reports/blank-after-launch-final.txt）．ページを開いている途中に，選択中のタブが作り直されると，新しいページを開く合図が捨てられる．長い名前や保留の編集は要らない．製品 +11/-2 行．公開の後に，全試験を流して統合し，VM で見る

2026-12-26: 246 と合わせた形（73d7632b）で Swift 1,609 件が合格．preview.5 の公開の後に統合する

2026-12-27: develop に統合した（8b416eb8）．次の Preview の候補の VM で見てから Done にする

2026-12-27: VM（161ffc86，data/gate032-hand/result.md）で合格
<!-- SECTION:NOTES:END -->
