---
id: TASK-256
title: ほかの Mac で消されたプロファイルのデータ（Cookie，履歴，パスワード）を，この Mac で消す画面が無い
status: Done
assignee: []
created_date: '2026-12-26T08:42:50Z'
updated_date: '2026-12-26T21:07:34Z'
labels: []
dependencies: []
priority: high
ordinal: 262000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
preview.5 の候補の VM（data/gate030-hand/result.md の最後，画像 1-07）で見つかった．Mac A がプロファイルを消すと，Mac B の Settings > Profiles からも消えるが，B のディスクには Chromium のディレクトリと登録が残る．仕様（docs/sync-protocol.md:213）は「実際の削除には，その Mac での確認が要る」と定めるので，残ること自体は設計どおり．ただし，確認して消す画面が無く，利用者はデータが残っていることも分からない．前からある（preview.1 以降の動作とみられる．未確認）．owner の判断が要る: 案 A: Settings > Profiles に「Deleted on another Mac」として出し，Delete Data… と Keep（新しいプロファイルとして共有）を選べるようにする．案 B: 受信の時に，自動で消す
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 利用者が，この Mac に残っているデータに気付き，消せる
- [x] #2 確認なしにサインインやパスワードを消さない（案 A の時）
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-26: preview.5 のノートの Known issues に書く．owner の返事待ち（案 A を勧めた）

2026-12-27: owner が案 A に決めた．Codex（deleted-elsewhere）が始めた．データの削除なので，統合の前に別の子のレビューを通す

2026-12-27: Codex の実装を Claude がレビューした．止める 1 件（Keep の後に Archive のタブを消すと，履歴ファイルが残る）と，隠れた規則の復活，画面の文を親が直した．develop と合わせた形で全試験を流している

2026-12-27: develop に統合した（52d91e74）．コア 1,278，中継 1,097，Swift 1,609 件が合格．次の候補の VM で，消す，残す，取り消しを見てから Done にする

2026-12-27: VM（161ffc86，data/gate032-hand/result.md）で合格
<!-- SECTION:NOTES:END -->
