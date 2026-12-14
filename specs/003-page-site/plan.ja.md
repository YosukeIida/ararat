# ページとサイトの操作の計画

`docs/page-site-stage2` · 2026-12-14 · [English](plan.md) · [仕様](spec.ja.md)

## 目的

URL欄から権限の選択や撮影まで，操作の対象がフォーカス中の文書に一致するかを確かめる．ダウンロードは同じプロファイルの窓をまたいで追う．[調査結果](research.ja.md)に拡張機能の一覧（`5d0e5fa8`）と固定した操作だけを表示する版（`2a3dc69b`）の違いを記した．

## 技術的な前提

macOS 15以降のアプリはSwift 6とAppKitを使う．Chromiumがページとプロファイルのサービスを管理し，RustとSQLiteが保存済みのワークスペースを提供する．Pythonとscreen-flowで[オフラインのモック](mock/index.html#Host)を生成する．配布単位と外部システムに変更がないため，構成図は省略した．

## 構成

[データモデル](data-model.ja.md)で窓の選択，文書の識別子，プロファイルの履歴を区別する．[操作の契約](contracts/page-site.ja.md)にFR-001〜FR-008をまとめた．[gen.py](mock/gen.py)はヘッダー，分割行，ドックに[共通の値](../mock_tokens.py)と[描画関数](../mock_components.py)を使う．PlayとComponentsも同じ関数を呼ぶ．[確認手順](quickstart.ja.md)でSC-001〜SC-003を検査する．

## 原則との照合

設計の前後とも憲章はひな形のままである．[AGENTS.md](../../AGENTS.md)に従い，図は独自に描いた．製品コードと保存形式は変更しない．
