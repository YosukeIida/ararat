---
id: TASK-341
title: 検査用の port（--remote-debugging-port）を付けて起動すると，終了した後も process が残る
status: Done
assignee: []
created_date: '2026-12-31T09:19:11Z'
updated_date: '2026-12-31T15:42:25Z'
labels:
  - unit:debug-port-quit
dependencies: []
priority: low
ordinal: 347000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
問題: --remote-debugging-port を付けて起動した Ararat は，Quit の後に窓が消えても process が残る事がある
なぜ: 普段の起動では起きていないが，port を使う利用者は，次の起動が妨げられるかもしれない
終わり: 原因が分かり，直すか，直さない理由を記録している
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 0.0.22 と比べ，前からあるかを示した
- [x] #2 原因を直したか，直さない理由を記録した
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: voiceover-vm（2 回）と auth-no-password の worker が別々に気付いた．port 無しでは毎回終了した

2026-12-31: voiceover-vm-3 が macOS 27.2.1 で，0.0.22 と今の版を各 5 回比べ，どちらも 5 回とも残った（data/voiceover-vm/round3-README.md）．前からある．固まってはおらず，event を待っている．原因の見込み（source を読んだだけ）: Ararat が常に付ける --no-startup-window と port が揃うと，Chromium は DevTools の Browser.close が来るまで process を残す．port 無しでは 1.6 秒で終わる．残り: 残った process がある時に普通に起動し直せるかを見てから，直すかを決める

保留: VM の全検査（gate076）の間は host で重い build と試験を流せないので，その後に出す

gate076 が終わったので再開．担当 debug-port-quit．VM で開き直せるかを見て，直すかを決める

12-31 VM で確認: port 付きで Quit すると，開き直しても窓が出ず（各 3/3），macOS の Restart も止まる（3/3）．Browser.close なら終わる．原因: Chromium が DevTools の Browser.close まで keep-alive を持つ．直す: 終了の通知で AllowBrowserToClose() を呼ぶ（約 5 行，patch なし，エンジンの build が要る）．同じ worker が続ける．記録 data/debug-port-quit/README.md

1-1 直した（13d11fd17）．終了が確定した時に AllowBrowserToClose() を呼ぶ．VM 27.2.1 で開き直し 3/3，Restart 6/6，26.4 で各 1/1．終了を取り消した後も port は使える．見ていない: ログアウト，Sparkle の再起動，--remote-debugging-pipe
<!-- SECTION:NOTES:END -->
