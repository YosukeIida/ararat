---
id: TASK-337
title: Stable 0.0.22 の公開を準備する（Spotify はオフのまま試験的な機能として含める）
status: In Progress
assignee: []
created_date: '2026-12-30T23:08:24Z'
updated_date: '2026-12-30T23:09:32Z'
labels:
  - unit:stable-0022
dependencies: []
priority: high
ordinal: 343000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.18〜0.0.22 の Preview で入った修正をまとめて Stable にする．owner の了承は準備まで．公開（tag，release，main への push，feed）は，版，主な変更，検査の結果を見せて聞いた後に行う．Spotify の長時間の再生（TASK-168 の段階 6）は未確認のままで，リリースノートに書く．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [ ] #1 「Play Spotify with the macOS player」が，新しく入れた時も 0.0.17 から更新した時もオフである
- [ ] #2 オフの時の再生と消去が 0.0.17 と変わらない事を，実際のアプリで比べて示した
- [ ] #3 0.0.17 からの更新で保存データが失われない
- [ ] #4 Rust，Swift，中継の全件と，VM の全検査が合格
- [ ] #5 リリースノートに experimental と，長時間の再生は未確認である事を書いた．README の Spotify の文は変えない
- [ ] #6 DRM の映像の試作（TASK-318）を含まない
- [ ] #7 版，主な変更，検査の結果を owner に見せ，公開の了承を得た
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: 0.0.17 からの更新，Spotify の既定，オフの時の再生と消去の比較を worker の stable-0022（Claude，指示書 envelopes/pstack/stable-0022.md）に出した．候補は fa4338926，エンジンは公開済みの 0.0.22-preview.1 と同じ 4C4C449E…CA10A．製品の code も v0.0.22-preview.1 と同じ．Rust，Swift の全件を実行中．次は中継の全件，VM の全検査（gate075）．リリースノートの下書き: design/next-notes/release-0.0.22.md．
<!-- SECTION:NOTES:END -->
