---
id: TASK-160
title: 'Little Window: 新しいタブで開くリンクを同じ Little Window で開き，戻れるようにする'
status: Done
assignee: []
created_date: '2026-12-23T18:33:05Z'
updated_date: '2026-12-25T10:20:25Z'
labels:
  - unit:little-window-links
dependencies: []
references:
  - >-
    /Users/yosuke/.config/herdr-agent-team/ararat/envelopes/pstack/little-window-links.md
priority: high
ordinal: 166000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
owner の決定（2026-12-24）．target=_blank のリンクは本体のタブに開く設計だった．Little Window と本体が表示中の Space のプロファイルが違うと，タブは隠れた Space に開き，本体が手前に出るだけになる（962e732c の VM で再現）．直す所: core/ararat-core/src/live.rs の adopt()，engine/ararat/ararat_window_host.mm，Little Window のバー，docs/architecture.md:217-220，docs/research/peek.md:54．次の Preview には入れない．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 Little Window で，元のページと連携しない target=_blank のリンクを押すと，同じ Little Window で開き，Back で元のページに戻れる
- [x] #2 バーに Back と Forward があり，履歴が無い時は無効になる．キーボードと VoiceOver で使える
- [x] #3 window.open，rel=opener，フォームの送信（target=_blank），iframe の中の _blank のリンクは別の Little Window で開き，opener と送信内容が失われない
- [x] #4 ⌘クリックは，バーの Open in が示す既定の行き先の Space にタブを開き，本体がその Space に切り替わる．プロファイルが違っても同じ．そのプロファイルの Space が無い時は，そのプロファイルの新しい Little Window で開く
- [x] #5 設計書と調査の文が，新しい動作に変わっている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-24（決定 374）: 計画は reports/littlelinks-plan.md．engine の作り直しが要る（engine 125〜235 行，Swift 110〜185 行の見積もり）．実装は Preview の公開の後．

実装の子（Codex）に渡した．基点は 179 の branch．親が engine を build して VM で確かめる．統合は次の Preview の後

2026-12-25: 実装の子が完了（8be12e13）．親が差分を読み，問題なし．残りは engine の build と，VM での手の確認（手順は reports/little-window-links.txt）

2026-12-25: 親の確認に加えて，Claude Opus の子がレビュー中

2026-12-25: Claude Opus のレビューで，統合を止める指摘が 2 件（reports/review-160.txt）．どちらも直した．
- ポップアップとして開いた窓でリンクを押すと，リンク先が opener のページを操作できた → 別の Little Window で開く．
- 本体に Browser が無いと⌘クリックのリンクが開かなかった → 作成を要求してから待つ．
- 残す: 1 つ目のタブができる前に次のリンクを⌘クリックすると，先のリンクが知らせなしで消える．
VM で見る: リンク先の window.opener が無いこと，本体のタブを全部閉じた後の⌘クリック

2026-12-25: 親の直しを Codex が確認し，統合を止める指摘は無し（reports/review-160-fix.txt）．Swift 34 件が合格．残りは engine の build と VM．積んだ事: 試験用の偽の host は，Browser を作る待ちの間に窓を閉じた時を試せない

2026-12-25: macOS 27 の VM で，手順の表の全部と，opener が渡らないこと，本体にタブが無い時の⌘クリックが合格．残りは次の Preview の後の統合

2026-12-25: 条件を 1 つずつ develop（7d8dd944）の試験と記録に照合した（reports/match-criteria-1225.txt）．VoiceOver はラベルをコードで確かめた．操作した記録は無い．
<!-- SECTION:NOTES:END -->
