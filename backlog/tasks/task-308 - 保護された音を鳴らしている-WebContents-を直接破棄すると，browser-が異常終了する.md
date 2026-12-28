---
id: TASK-308
title: 保護された音を鳴らしている WebContents を直接破棄すると，browser が異常終了する
status: In Progress
assignee: []
created_date: '2026-12-28T15:33:47Z'
updated_date: '2026-12-28T19:47:04Z'
labels: []
dependencies: []
priority: medium
ordinal: 314000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
TASK-168 の unit test で見つかった．製品のタブを閉じる操作で起きるかは未確認．直し方の案は docs/protected-media.ja.md（branch pstack/protected-media-second/work）．機能は既定で無効なので，今の利用者には影響しない
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 タブ，窓，Space，プロファイルを閉じる操作のどれでも，鳴っている間に異常終了しない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 機能を製品に入れる事が決まったので Medium に上げ，protected-media-destroy（Codex xhigh）に出した
<!-- SECTION:NOTES:END -->
