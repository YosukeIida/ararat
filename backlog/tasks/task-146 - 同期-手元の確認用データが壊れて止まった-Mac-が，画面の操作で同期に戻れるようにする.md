---
id: TASK-146
title: '同期: 手元の確認用データが壊れて止まった Mac が，画面の操作で同期に戻れるようにする'
status: Done
assignee: []
created_date: '2026-12-23T07:39:40Z'
updated_date: '2026-12-26T00:18:47Z'
labels:
  - unit:local-damage-exits
dependencies: []
ordinal: 152000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
pin か同期の DB が 1 か所壊れると，その Mac は止まる．ほかの Mac で外してからボタンを押しても除名に気付かず，抜ける操作が無い（17r の仕上げで確認．reports/syncbusy-17r.md の 3）．止まる判断とデータの保持は正しい．Stable の条件（決定 297）．検証は弱めない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 「Invalid sync signature」が，手元の破損と中継の応答で別の種類になり，画面の文も分かれる
- [x] #2 手元の破損（pin，DB）で止まった Mac が，未送信の編集を失わずに，画面の操作だけで参加し直せる
- [x] #3 「Roster does not extend pinned authority」で止まった Mac が抜けられるかを確認し，抜けられなければ同じ直しに含める
- [x] #4 破損を装った中継の応答では，除名や破棄を保存せず，検証も弱まらない
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-23 作成（決定 297）．Preview では，外しても抜けられない種類の文に，外す案内を付けない．着手の前に design の方式の確認が要る．

2026-12-26: 今のコードでの壊れ方ごとの再現と，直し方の案を子（DeepSeek，local-damage-exits）に渡した

2026-12-26: 壊れ方ごとの再現が終わった（reports/local-damage-exits.txt，再現は data/deadends.patch）．戻れるのは，pin が無い，鍵と pin の両方が無い，DB が少し古い，復旧の記録が無いか古い場合．行き止まりは，pin の破損，鍵だけが無い，同期の DB の破損と欠落，復旧と交代の記録の破損．床より古い DB は戻れるが未送信の編集を失う．「Roster does not extend pinned authority」（#3）は，pin の公開鍵の破損の後に外されると起き，抜けられない．親の案は，手元の破損の時だけ「同期の設定をやり直す」操作を出し，今ある「鍵が無い」時の戻り道に合流させること．Claude に反証と計画を頼んだ（local-damage-design）

2026-12-26: 設計が決まった（reports/local-damage-design-final.txt，試作は data/task146/proto.patch）．手元の物だけを読む検査で破損の種類を 3 つに分け，壊れた物だけを消して，今ある戻り道に渡す．中継の応答からは出せない．pin だけの破損は，ほかの Mac もフレーズも要らずに戻れ，未送信の削除も残る．鍵か DB の破損では，未送信の削除と Clear Archive は失う（確認の文に書く）．owner の判断は不要．単位 A（読めない記録）と B（検査と消去）を子（DeepSeek）に渡した．C（画面と仕様書）は B の後

2026-12-26: 単位 A が届いた（unreadable-sync-record，e5137399，製品 90 行）．中継の試験 178 件が合格．承認を省く条件が 1 つ増えているので，子（Claude）が重点的にレビュー中．親が Swift の試験を流している

2026-12-26: 単位 A のレビュー（reports/unreadable-sync-record-review.txt）で，統合を止める指摘が 3 件（参加の後にほかの Mac が編集を送ると終えられない，計画も失うと余分な端末が残る，端末を外す復旧が参加だけで成立しても確認なしに進む）．直しの試作と再現がある．直しを子（DeepSeek，unreadable-record-fix）に渡した．Swift の全試験は合格．小さい 2 点は TASK-226 に分けた

2026-12-26: 単位 B が届いた（local-damage-repair，b38f8672，製品 145 行．DeepSeek が 1 回で完了）．中継の試験 185 件（新規 25）が合格．親が全文を読んだ．参加や復旧の途中の状態を破損と誤らないかを中心に，子（Claude）がレビュー中

2026-12-26: 単位 B のレビューは合格（reports/local-damage-repair-review-final.txt）．正常な途中の状態の誤判定は 360 件の試験で 0．フレーズでの復旧の途中だけは Membership と判定されるので，画面の側で出さない（必須）．単位 C（画面，仕上げ，仕様書）を子（Claude，local-damage-screen）に渡した．DeepSeek の環境では Swift を build できないため．残るまれな壊れ方は TASK-229 に分けた

2026-12-26: 単位 A を develop に統合した．再確認は合格（reports/unreadable-record-recheck-final.txt）．残る点: 端末を外す復旧の記録を書き直した後，導入の前に preview.3 へ戻すと，復旧が進まない（新しい版に戻せば進む）．リリースノートに書く

2026-12-26: 単位 C（画面，仕上げ，仕様書）が届いた（local-damage-screen，6347af47）．Swift の全試験（436 と 1117），中継 167 件が合格．検査は 5 万件で 2 回目から 1.6 秒．親が差分を読んだ．別の子（Claude）がレビュー中．VM で見る画面の一覧は reports/local-damage-screen-final.txt

2026-12-26: 単位 C を develop に統合した．レビューは合格（reports/local-damage-screen-review-final.txt）．正常な Mac に操作が出る道は見つからない．公開の前の仕上げとして，鍵を消す前に復旧フレーズを控えられるようにすることと，確認の文の追加を子（Claude，repair-phrase-first）に渡した

2026-12-26: 仕上げ（鍵を消す前に復旧フレーズを控える，確認の文，検査の繰り返しの抑制）を develop に統合した（17740227）．Swift の全試験と中継 145 件が合格．親が差分を読み，24 語が状態やログに残らないことを確かめた．残りは VM での画面の確認

2026-12-26: VM（macOS 27）で確認した（reports/verify-vm-gate029-final.txt）．正常な Mac に修復は出ない．image の破損，行の欠落，anchor の破損，端末の鍵の欠落から，画面の操作だけで Up to date に戻り，未送信のタブも残った．修復の途中の強制終了からも戻れた．pin の破損は macOS が項目ごと捨てるので「pin が無い」道になり，戻れた

2026-12-26: 0.0.11-preview.4 で公開した．公開した実物での preview.3 からの更新（鍵の引き継ぎ）を VM で確認中

2026-12-26: 条件を照合して完了．1: 中継の応答だけの文（WorkspaceSync.swift:368）と修復の文に分かれた．2: VM で，画面の操作だけで戻り未送信も残った．3: 試験 damage_position_members_after_removal_uses_phrase．4: 判定は手元だけを読み，中継の応答では出ない（レビューで確認）．残る点: フレーズの部分だけが壊れた資格情報は，誤った 24 語を出す
<!-- SECTION:NOTES:END -->
