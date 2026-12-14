# サイドバーの状態と窓の設計計画

`docs/sidebar-state-stage2` · 2026-12-14 · [English](plan.md) · [仕様](spec.ja.md)

## 目的

左端でサイドバーを開いてもページが動かず，ドロップを拒否しても順序が変わらないことを確認する．履歴の削除に失敗したときは，該当プロファイルの窓だけに警告が出ることを確認する．[調査結果](research.ja.md)に3件の判断を記した．

## 技術構成

macOS 15以降の通常の窓はSwift 6，AppKit，ChromiumとRustのワークスペースを使う．保存先はSQLiteである．Pythonのscreen-flowで[オフライン用のHTML](mock/index.html#Default)を生成する．ジェスチャーと時間経過はクリックで進める．配布単位と外部システムに変更がないので構成図は省く．

## ファイル構成

[データモデル](data-model.ja.md)で保存する選択と一時的な表示を区別し，[画面の契約](contracts/sidebar-state.ja.md)でFR-001〜008の操作と失敗時の動作を定める．[gen.py](mock/gen.py)はPlayとComponentsで[共通の値](../mock_tokens.py)と[描画関数](../mock_components.py)を使う．窓のボタン，URL欄，ドック，分割行はAとBで同じ関数で描き，操作の遷移先は各フローで決める．[確認手順](quickstart.ja.md)でSC-001〜003を検査する．

## 規約の確認

設計の前後とも憲章はひな型である．[AGENTS.md](../../AGENTS.ja.md)に従い，図は独自に描いた．製品コードとスキーマに変更はない．
