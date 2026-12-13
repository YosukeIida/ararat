# コマンドバーと重ねる画面の設計

`docs/command-overlay-stage2` · 2026-12-14 · [English](plan.md) · [仕様](spec.ja.md)

## 概要

Return で開くページ，ページ内検索の結果を表示するページ，アーカイブを取り消せる窓を追う．[調査結果](research.ja.md)では11件の決定を `c3b9a7e5` のアプリと照合した．[モック](mock/index.html#Home)には比較用に，プライベートタブがクラッシュしたときの以前のボタン名と，アーカイブ時の以前の読み上げ文を残した．

## 技術構成

macOS 15以降で Swift 6 と AppKit を使って操作部を描く．Chromium が開いているページとプロファイルごとの処理を受け持つ．通常のワークスペースは Rust と SQLite で保存する．Python と screen-flow でオフライン用の HTML を1本生成する．外部サービスと配布単位に変更はないため，構成図は省いた．

## ファイルの分担

[データモデル](data-model.ja.md)では保存する選択と，入力途中の文字列や一時的な窓を区別する．[操作の契約](contracts/command-overlay.ja.md)に FR-001 から FR-008 を，[確認手順](quickstart.ja.md)に SC-001 から SC-003 をまとめた．[gen.py](mock/gen.py) は [共通の描画関数](../mock_components.py)と [Ararat のトークン](../mock_tokens.py)を使って Play と Components を描く．キー操作と時間の経過はクリックで進める．タブ切り替えを表示するまでの150 msと検索中の印を表示するまでの250 msは実機で確かめる．

## 憲章の確認

設計の前後とも憲章はひな形のままである．[AGENTS.md](../../AGENTS.md) に従い，モックの例は独自に作った．アプリとデータベースのスキーマは変更しない．
