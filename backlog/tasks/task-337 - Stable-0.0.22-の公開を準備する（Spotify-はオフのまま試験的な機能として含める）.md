---
id: TASK-337
title: Stable 0.0.22 の公開を準備する（Spotify はオフのまま試験的な機能として含める）
status: Done
assignee: []
created_date: '2026-12-30T23:08:24Z'
updated_date: '2026-12-31T03:29:18Z'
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
- [x] #1 「Play Spotify with the macOS player」が，新しく入れた時も 0.0.17 から更新した時もオフである
- [x] #2 オフの時の再生と消去が 0.0.17 と変わらない事を，実際のアプリで比べて示した
- [x] #3 0.0.17 からの更新で保存データが失われない
- [x] #4 Rust，Swift，中継の全件と，VM の全検査が合格
- [x] #5 リリースノートに experimental と，長時間の再生は未確認である事を書いた．README の Spotify の文は変えない
- [x] #6 DRM の映像の試作（TASK-318）を含まない
- [x] #7 版，主な変更，検査の結果を owner に見せ，公開の了承を得た
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-31: 0.0.17 からの更新，Spotify の既定，オフの時の再生と消去の比較を worker の stable-0022（Claude，指示書 envelopes/pstack/stable-0022.md）に出した．候補は fa4338926，エンジンは公開済みの 0.0.22-preview.1 と同じ 4C4C449E…CA10A．製品の code も v0.0.22-preview.1 と同じ．Rust，Swift の全件を実行中．次は中継の全件，VM の全検査（gate075）．リリースノートの下書き: design/next-notes/release-0.0.22.md．

2026-12-31: 試験は全部合格: Rust 1,666，Swift 1,696，中継 1,196，中継の server 158（vitest 146，node 12），tsc．

2026-12-31: 0.0.17 からの更新と比較（reports/stable-0022-final.txt，data/stable-0022/README.md）: 公開を止める物なし．保存データは正常終了（43 件）も強制終了（45 件）も残り，Spotify の設定は新規も更新もオフ．オフの時の User-Agent，保護された再生の応答，再生は 1 ページ 1,688 個の値で 0.0.17 と同じ，WebKit の process は 0．消去は消える物と残る物が同じで，消せないファイルがある時の失敗の表示だけが増えた（意図した改善）．落ちた回数 0．確認していない事: 本物の Spotify，同期を設定した状態での更新，Sparkle による更新，公証した配布物，プライベートウィンドウでの再生の比較，Downloads の引き継ぎ．VM の全検査（gate075）を実行中．

gate075（2026-12-31 09:20〜10:28）: VM の全検査が合格．macOS 27 は all 194・extra 31・sync 1・inv 1，26.4 は inv 1・all 194．不合格と流し直しは0．公開の了承待ち（#7）．

2026-12-31 owner がこの端末で「全検査に合格したらそのままStableまで公開して」と了承．v0.0.22（55ffa561c，build 202612310317）を公開し，main を同じ commit へ fast-forward した（326 commit，squash なし）．ダウンロードして checksum，署名，公証，エンジンの UUID，stable.xml，ノートを確認した．
<!-- SECTION:NOTES:END -->
