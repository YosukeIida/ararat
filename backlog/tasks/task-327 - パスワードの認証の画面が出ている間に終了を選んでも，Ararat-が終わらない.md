---
id: TASK-327
title: パスワードの認証の画面が出ている間に終了を選んでも，Ararat が終わらない
status: Done
assignee: []
created_date: '2026-12-29T16:31:41Z'
updated_date: '2026-12-31T09:18:28Z'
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
- [x] #1 認証の画面の間に終了を選ぶと，画面が閉じて Ararat が終わる．macOS が止めていて直せない時は，その根拠を記録する
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
コードでは，Touch ID の無い Mac の認証が AuthorizationCopyRights の同期の呼び出しで，UI スレッドを止めるのが有力（reports/quit-during-auth-final.txt）．VM で終了の記録と stack を取り，0.0.17 と比べて確定する

VM で確定（reports/quit-during-auth-vm-final.txt，記録 data/authquit/）: Touch ID が使えない時，Chromium の AuthorizationCopyRights の同期の呼び出しが main thread を止め，終了の要求が届かない．0.0.17 も同じで，後退ではない．認証を取り消せば操作でき，データの喪失もパスワードの露出も無い．直すなら Touch ID を使わない道を LAContext の非同期の認証に替える Chromium の patch が要る．害が小さいので今は手を付けない

2026-12-31: 再現の記録 ~/.local/share/ararat-dev/data/authquit は，この task が終わったら消す．

2026-12-31: owner の了承で着手．auth-quit-fix（Claude Opus，medium）に出した．認証を LAContext の非同期に替える Chromium の patch

2026-12-31: 直しが届いた（auth-quit-fix，1e0acdc07）．Touch ID の無い時の認証を LAContext の非同期に 1 本化（patch 1 個，製品は +2/-28 行と Swift 7 行）．エンジンの試験 70 件と，VM の 27.2.1 と 26.4 が合格．親が差分を読んだ．認証の画面に focus がある間の ⌘Q は macOS に届くので効かない（窓を一度押せば効く）．残り: ログインパスワードの無い利用者は保存したパスワードを見られなくなるので，理由と解決方法を画面に出す（auth-no-password）．その後に統合

2026-12-31: ログインパスワードの無い利用者への案内は，解除に失敗した時の文に 1 文足す形にした．空のパスワードを照合する案は，ロックまでの失敗回数に数えられる恐れがあるので採らない．Swift の全件が合格し，develop に統合した．公開の前の全 VM の検査はまだ．リリースノートに，ログインパスワードが空だと保存したパスワードを見られなくなる事を書く
<!-- SECTION:NOTES:END -->

## Final Summary

<!-- SECTION:FINAL_SUMMARY:BEGIN -->
Touch ID の無い Mac で認証の画面が出たままでも Ararat が応答し，終了を選ぶと画面が閉じて終わる．認証の画面に focus がある間の ⌘Q だけは macOS に届くので効かない
<!-- SECTION:FINAL_SUMMARY:END -->
