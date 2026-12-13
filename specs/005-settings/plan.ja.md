# 設定の設計

`docs/settings-stage2` · 2026-12-14 · [English](plan.md) · [仕様](spec.ja.md)

## 概要

[モック](mock/index.html#FirstSpaces)で，変更がどのスペース，プロファイル，Macに及ぶかを追う．戻る操作や取消の後に残る内容も確認する．[調査結果](research.ja.md)に8件の決定と`68143692`の実装を照合した結果を記す．

## 技術構成

macOS 15以降でSwift 6を使う．AppKitで窓を作り，SwiftUIで各設定画面を描く．Rustで通常のワークスペースをSQLiteに保存し，Chromiumでプロファイルのデータを管理する．同期には既存の中継サーバー，更新にはSparkleを使う．配備構成と外部サービスに変更がないため，構成図は省略する．

## ファイル構成

[データモデル](data-model.ja.md)で保存する記録と窓の状態を分ける．[画面の契約](contracts/settings.ja.md)はFR-001〜FR-008の処理がプロセスをまたぐ箇所を示す．[検証手順](quickstart.ja.md)ではSC-001〜SC-003をモックで確認する部分と製品で試す部分に分けた．

[gen.py](mock/gen.py)でPlayとComponentsの確認画面を組み立てる．左列，見出し，カード，窓のボタンは[共通の描画関数](../mock_components.py)と[トークン](../mock_tokens.py)を使って描く．設定のツールバーには専用の履歴ボタンを置く．ブラウザのナビゲーション，分割，ドック，通知は他の領域で扱う．

## 原則の確認

設計の前後ともconstitutionはひな形のままである．[AGENTS.md](../../AGENTS.ja.md)に従い，モックに架空のデータを使う．製品コードとスキーマは変更しない．
