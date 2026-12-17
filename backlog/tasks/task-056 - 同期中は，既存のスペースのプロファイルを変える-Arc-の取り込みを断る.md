---
id: TASK-056
title: 同期中は，既存のスペースのプロファイルを変える Arc の取り込みを断る
status: Done
assignee: []
created_date: '2026-12-16T21:33:17Z'
updated_date: '2026-12-17T07:56:51Z'
labels: []
dependencies:
  - TASK-042
ordinal: 62000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
同期中に Arc をもう一度取り込み，多くのタブがあるスペースのプロファイルが変わると，その変更は 1 行に収まらず，送れないまま残る．そのスペースの新しいタブも送られず，アプリからは直せない（TASK-042，syncheld-3.md）．大きさを見ずに，同期中はプロファイルの変更を伴う取り込みを，書き込みの前に断る．
判断は syncheld-design-4.md．同期を案内する Stable の条件とする．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 この Mac がグループに入っている間（オフラインや送信の停止中も含む）は，既存のスペースのプロファイルが変わる取り込みが断られ，何も書き込まれない
- [x] #2 論理的なプロファイルで比べ，ディレクトリの名前だけが違うときは断らない
- [x] #3 断られるのは Workspace だけで，選んだパスワードなどは取り込まれ，取り込まれなかったものが結果に表示される
- [x] #4 決まった文で，最初のスペースの名前とほかの数，直し方が表示される
- [x] #5 同期していないときの取り込みと，プロファイルが変わらない同期中の取り込みは，今までどおり動く
- [x] #6 sync-protocol.md（日英）に規則が書かれ，約 2,400 タブの制限の記述が置き換わっている
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
t1t4 が実装を始めた（importrule-implementation-2-1.md，branch は fix/sync-import-profile，TASK-042 の snapshot 64179126 の上）．

所属の判定と保存を同じトランザクションで行うため，storage.rs の変更を認めた（importrule-implementation-2-2.md）．初回の公開中も同期中として扱う．

実装が届いた（importrule-2.md，snapshot a606bb74）．TASK-042 と一緒に審査する（syncheld-review-1.md）．結果の画面の言葉 2 か所を design に確認している（orch-to-design-importrule-1.md）．

design が結果の画面の言葉を決めた（importrule-design-1.md）．指示は importrule-implementation-2-3.md で，TASK-051 と TASK-046 の直しの後に渡す．

結果の画面の言葉を直した（importrule-3.md，snapshot 4afe19f1）．TASK-042 と一緒に審査する．

t1t3 が TASK-042 と一緒に審査を始めた．

審査で承認（syncheld-review-1.md，snapshot 4afe19f1）．ただし，大きなフォルダを別のプロファイルに移した取り込みが断られない点と，グループから外された Mac でも断る点は design の判断待ち（orch-to-design-syncheld-6.md）．

design の判断（syncheld-design-5.md）: プロファイルの変わる単位が 1 回で送れない大きさのときだけ断る．分割と同じ計算を，取り込みの保存と同じトランザクションで使う．グループから外された Mac は取り込める．復元したコピーなど，ほかの理由で止まっている Mac は，これまでどおり断る．指示は importrule-implementation-2-4.md で，TASK-042 の直しの後に渡す．審査は TASK-042 と一緒に行う．

TASK-042 の新しい snapshot の上に載せ替えた．t1t4 が 2 つの規則の実装を始めた．

2 つの規則の実装が届いた（importrule-4.md，snapshot 730c6d9c）．TASK-042 と一緒に 2 回目の審査を待つ（syncheld-review-2.md）．

t1t4 が TASK-049 と 061（36b894c5）の上への載せ替えを始めた（worktree syncheldmerge，syncheldmerge-implementation-2-1.md）．2 回目の審査は載せ替えた後のコードで行う．

042，056，046 を develop と TASK-049・061 の上（36b894c5）に載せ替えた（syncheldmerge-1.md）．全テストを確認中で，2 回目の審査を待っている．

2 回目の審査で承認された．復元した複製が外された場合の扱い（B-N1）を design に確認中．

design の決定: 復元した複製が外されたことに，再登録の画面を開くまで気づけないのは受け入れる（案 A）．再登録の画面で外されたと分かった後は，取り込みが通ること．その試験を t1t4 が足す．

審査と design の指摘を t1t4 が直した（syncheldmerge-1.md の Round 2，042・056・046 の snapshot は 7f19ad9a・34dd8ab2・a8b4dbe9）．t1t3 が差分を確認中で，全試験も走らせている．

審査で承認され，全試験が通った．b638e350（origin/fix/sync-held）を design に渡した．取り込みと VM の確認を待っている．

develop に取り込まれた（merge d448e442）．VM（macOS 27.2.1，2 つのアプリ，手元の中継）の確認に通った（held-design-1.md）．未確認: VoiceOver，macOS 26，実機 2 台，本番の中継．
<!-- SECTION:NOTES:END -->
