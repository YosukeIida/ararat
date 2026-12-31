---
id: TASK-327
title: パスワードの認証の画面が出ている間に終了を選んでも，Ararat が終わらない
status: In Progress
assignee: []
created_date: '2026-12-29T16:31:41Z'
updated_date: '2026-12-31T05:03:10Z'
labels: []
dependencies: []
priority: low
ordinal: 333000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
実際のアプリの確認（reports/upgrade-0020-final.txt の 5）で見つかった．設定の Passwords で macOS の認証の画面が出ている時に終了を選ぶと，20 秒待っても終わらなかった．前の版との比較はしていない．認証を取り消せば終わるかも未確認
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 認証の画面の間に終了を選ぶと，画面が閉じて Ararat が終わる．macOS が止めていて直せない時は，その根拠を記録する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
コードでは，Touch ID の無い Mac の認証が AuthorizationCopyRights の同期の呼び出しで，UI スレッドを止めるのが有力（reports/quit-during-auth-final.txt）．VM で終了の記録と stack を取り，0.0.17 と比べて確定する

VM で確定（reports/quit-during-auth-vm-final.txt，記録 data/authquit/）: Touch ID が使えない時，Chromium の AuthorizationCopyRights の同期の呼び出しが main thread を止め，終了の要求が届かない．0.0.17 も同じで，後退ではない．認証を取り消せば操作でき，データの喪失もパスワードの露出も無い．直すなら Touch ID を使わない道を LAContext の非同期の認証に替える Chromium の patch が要る．害が小さいので今は手を付けない

2026-12-31: 再現の記録 ~/.local/share/ararat-dev/data/authquit は，この task が終わったら消す．

2026-12-31: owner の了承で着手．auth-quit-fix（Claude Opus，medium）に出した．認証を LAContext の非同期に替える Chromium の patch
<!-- SECTION:NOTES:END -->
