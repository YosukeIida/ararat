# スペースの外観とArcからの取り込みの計画

`docs/look-import-onboarding-stage2` · 2026-12-14 · [English](plan.md) · [仕様](spec.ja.md)

## 概要

[外観の編集画面](mock/index.html#RowLook)でプレビューと保存後の状態を比較する（FR-001〜003）．[一般設定](mock/index.html#General)と[コマンドバー](mock/index.html#Command)のどちらからも同じ取り込みを再開できる．窓を閉じたまま完了した場合も確認する（FR-004〜008）．[調査結果](research.ja.md)に検証済みの4件と承認済みの確認画面を分けて記した．

## 技術的な前提

macOS 15以降でSwift 6を使う．AppKitのポップオーバーにはSwiftUIで外観の編集画面を描く．取り込み画面はAppKitである．RustがSQLiteにワークスペースを書き込み，Chromiumがブラウザーデータを管理する．OSサービスと配布単位に変更がないため，コンテキスト図は省略した．

## 構成

[データモデル](data-model.ja.md)では保存する外観と一時的な選択を区別した．[処理の契約](contracts/flow.ja.md)に書き込み，再試行，OSへの依頼を示す．[確認手順](quickstart.ja.md)はSC-001〜003に対応する．

[gen.py](mock/gen.py)は画面と部品一覧に同じ描画結果を使う．ヘッダー，ウィンドウボタン，タイル，行，分割行，ドック，設定画面は[共通の描画関数](../mock_components.py)を呼ぶ．サイドバーと設定の値は[共通トークン](../mock_tokens.py)から，外観と取り込みの値はSwiftから取得する．

## 憲章の確認

設計の前後とも憲章はひな形のままである．[AGENTS.md](../../AGENTS.md)に従い，架空のデータを使った．製品コードとスキーマに変更はない．
