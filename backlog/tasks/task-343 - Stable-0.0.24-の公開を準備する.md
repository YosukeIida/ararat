---
id: TASK-343
title: Stable 0.0.24 の公開を準備する
status: Done
assignee: []
created_date: '2027-01-01T00:40:09Z'
updated_date: '2027-01-02T03:10:35Z'
labels:
  - unit:stable-0024
dependencies: []
priority: high
ordinal: 349000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
0.0.23-preview.1 と 0.0.24-preview.1 の修正（TASK-342 のデータ損失を含む）をまとめて Stable にする．準備と検査は owner の了承済み（t27t の画面で確認）．公開（tag，release，main への push，feed，Homebrew の ZIP）は，owner がこの端末に直接了承を書いた後に行う．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 0.0.22 からの更新で保存データが失われない
- [x] #2 Rust，Swift，サーバーの全件と，VM の全検査が Stable 用の build で合格
- [x] #3 リリースノートに，TASK-342 の残る穴と，ログインパスワードが空の Mac で保存したパスワードを見られない事を書いた
- [x] #4 owner が公開と main への push をこの端末で了承した
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2027-01-01: Rust 1,670，server 146＋12，Swift 468＋1,234 が合格．0.0.22 からの更新（正常終了，強制終了）で，Space，タブ，フォルダ，分割，Archive，履歴，設定，パスワード，拡張機能，Cookie，sessionStorage が残った．異常終了 0．記録: data/stable-0024/README.md．確認していない事: アプリ内更新，ログインパスワードの無い利用者，Touch ID のある Mac，26.4 での更新．

owner がこの端末で「全検査に合格したらそのままStableまで公開して」と了承．VM の全検査（gate078）を実行中．

gate078（2027-01-01 10:26〜11:36）: VM の全検査が合格．macOS 27 は all 194・extra 31・sync 1・inv 1，26.4 は inv 1・all 194．不合格と流し直しは0．

v0.0.24（4ed7ce3ef，build 202701010237）を公開し，main を同じ commit へ fast-forward した（48 commit）．ダウンロードして checksum，署名，公証，エンジンの UUID，stable.xml，ノート，Homebrew の ZIP を確認した．

2027-01-01 15:49: owner の Mac Studio で，アプリ内更新により 0.0.17 から 0.0.24 に上がった（design が確認）．署名と公証は合格，quarantine なし，workspace.sqlite の整合性 ok，schema 12，records 1122→1130，journal 2884→2896，7 プロファイルの Cookie の件数は減っていない，クラッシュの記録なし．未確認: ログインの画面上の状態．
<!-- SECTION:NOTES:END -->
