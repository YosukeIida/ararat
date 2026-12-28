---
id: TASK-307
title: Ararat を開き直すたびに，期限の無い Cookie が消えて，サイトによってはログインし直しになる
status: In Progress
assignee: []
created_date: '2026-12-28T15:33:46Z'
updated_date: '2026-12-28T15:34:08Z'
labels: []
dependencies: []
priority: medium
ordinal: 313000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-168 の調査（reports/protected-media-second-final.txt と docs/protected-media.ja.md）と，0.0.14 と 0.0.15 の更新の検査（期限の無い Cookie は，正常に終了すると消える）から．Chrome は「前回開いていたページを開く」の時に，期限の無い Cookie を残す．Ararat は起動の設定を固定していて，前のタブを復元するのに Cookie は消す．本当に利用者のログインが切れるかは，code を読んだだけで未確認
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 Restore windows and tabs の時に，期限の無い Cookie が残るべきかを，Chrome と Arc の動作と比べて決めている
- [ ] #2 残すと決めたら，正常な終了の後に開き直しても，手元のサイトのログインが続く
- [ ] #3 Open a new window の時と，プライベートウィンドウの動作は変わらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: Codex（session-cookies，medium）に出した．決定: Restore windows and tabs の時は残し，Open a new window の時とプライベートは残さない（Chrome に合わせる）．消したはずの Cookie が戻る道があれば止まる
<!-- SECTION:NOTES:END -->
