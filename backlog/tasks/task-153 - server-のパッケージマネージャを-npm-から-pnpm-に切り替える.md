---
id: TASK-153
title: server/ のパッケージマネージャを npm から pnpm に切り替える
status: Done
assignee: []
created_date: '2026-12-23T14:11:12Z'
updated_date: '2026-12-25T11:18:44Z'
labels:
  - unit:server-pnpm
dependencies:
  - TASK-186
  - TASK-194
priority: low
ordinal: 159000
---

## Description

<!-- SECTION:DESCRIPTION:BEGIN -->
2026-12-23，オーナーの指示．中継サーバーの開発で npm コマンドを使わず，pnpm を使う．

Node は残す（cf は Bun のランタイムに対応していない）．パッケージの取得元は npm registry のまま変わらない．中継サーバーのコードと本番の動作は変えない．

時期: 本番デプロイと Preview の公開の後．それより前に入れると，デプロイの手順の確認をやり直すことになるため．Preview の条件にはしない．

採らなかった方法: Bun（Node が残り，ランタイムが 2 つになる），Vite+（内部で pnpm 等を呼び，Node の管理が Nix の devshell と重なる），Void（Node 24.22 以上と設定の移行が要り，この Worker には利点が少ない）．
<!-- SECTION:DESCRIPTION:END -->

## Acceptance Criteria
<!-- AC:BEGIN -->
- [x] #1 nix/flake.nix の devshell に pnpm があり，package.json の packageManager で版を固定する
- [x] #2 pnpm-lock.yaml は pnpm import で package-lock.json から作り，直接の依存と workerd，miniflare の版が変わっていない．package-lock.json は削除する
- [x] #3 インストール時スクリプトは，必要なパッケージ（workerd，esbuild など）だけを許可する
- [x] #4 server/README.md，README.ja.md，docs，scripts に npm と npx のコマンドが残っていない．node_modules を直接参照する rehearsal.mjs と fixture の手順も動く
- [x] #5 pnpm install --frozen-lockfile の後，中継サーバーの試験が失敗 0 件．各 mode の cf deploy --dry-run の Worker の設定が切り替え前と同じで，デプロイ前の環境変数の検査も効く
- [x] #6 server/.gitignore の /.wrangler/ を削除する．cf が読む WRANGLER_ で始まる環境変数の検査は残す
<!-- AC:END -->

## Implementation Notes

<!-- SECTION:NOTES:BEGIN -->
2026-12-25: 待っていた公開が済んだので，子（DeepSeek）に渡した

2026-12-25: 実装が完了し，develop に統合した（ef3f009f）．親が差分を読み，lock の 161 件の版が全部同じことを確かめた．別の repo（REA）の手順まで pnpm に変えていたので戻した（指示書の対象の書き方が広すぎた）．残りは #5 の，Rust から中継を使う試験（次の全試験で流す）
- DeepSeek の実績（9 件目，実装）: 1 回で完了．親の直しは README の 1 か所

2026-12-25: pnpm で入れた依存で，Rust から中継を使う試験を含む全試験を流した．不合格は，切り替えと関係の無い 151 の試験の条件 1 件だけで，直して合格した
<!-- SECTION:NOTES:END -->
