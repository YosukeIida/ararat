---
id: TASK-308
title: 保護された音を鳴らしている WebContents を直接破棄すると，browser が異常終了する
status: Done
assignee: []
created_date: '2026-12-28T15:33:47Z'
updated_date: '2026-12-31T05:03:11Z'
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
- [x] #1 タブ，窓，Space，プロファイルを閉じる操作のどれでも，鳴っている間に異常終了しない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-29: 機能を製品に入れる事が決まったので Medium に上げ，protected-media-destroy（Codex xhigh）に出した

2026-12-29: 直しが届いた（8e1fc8267，製品 5 行）．WebContentsDestroyed で，音の監視役が生きている間に再生を終える．タブ，窓，プロファイルを閉じる普通の操作でも起こりえた（code で確認）．pstack/protected-media/work に合流．build と試験を親が流している

2026-12-29: 鳴らしたまま閉じる試験を含むエンジンの試験が合格（unit 91，browser の既存と新しい物）
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
鳴らしたままタブ，窓，プロファイルを閉じても異常終了しない．8e1fc8267 が 0.0.22 に入った．エンジンの試験と VM の全検査が合格
<!-- SECTION:FINAL_SUMMARY:END -->
