# 外観と取り込みの確認手順

[English](quickstart.md) · [計画](plan.ja.md) · [確認記録](research.ja.md)

リポジトリのルートで2回生成し，HTMLを比較する．

```sh
export SPECIFY_FEATURE_DIRECTORY=specs/006-look-import-onboarding
mkdir -p .scratch
uv run --offline --no-project python "$SPECIFY_FEATURE_DIRECTORY/mock/gen.py"
cp "$SPECIFY_FEATURE_DIRECTORY/mock/index.html" .scratch/first-f.html
uv run --offline --no-project python "$SPECIFY_FEATURE_DIRECTORY/mock/gen.py"
cmp .scratch/first-f.html "$SPECIFY_FEATURE_DIRECTORY/mock/index.html"
uv run --offline --no-project python specs/check-mock-tokens.py specs/*/mock/index.html
```

[Flows](mock/index.html)をオフラインで開く．Playで例をたどる．点を押して操作を確定し，進捗画面を押して先へ進む．Componentsでレイヤーを選び，InspectとTokensで選択領域340×300 ptとボタン左右の余白16 ptを照合する．

1. SC-001　[Harbor](mock/index.html#Sidebar)の名前とドックからメニューを開く．[Appearance](mock/index.html#Appearance)ではLookを選び，強調された色見本を押す．ドラッグ中に閉じた場合と確定後を比べる．[Options](mock/index.html#Options)で取消後に再度開いて確定し，[一部失敗](mock/index.html#Mixed)と比べる．
2. SC-002　[General](mock/index.html#General)と[コマンドバー](mock/index.html#Command)から8通りを試す．選択が0件のときだけImportが無効になる．[再取り込み](mock/index.html#GRepeat3)，[サイドバーの欠落](mock/index.html#GUnreadable)，[任意ファイルの警告](mock/index.html#GSibling)を比べる．
3. SC-003　[進捗画面](mock/index.html#GSetWork7)を閉じる．処理中に再度開くか，非表示のまま進める．模擬した確認を拒否し，既定の設定を維持して開き直す．6項目の件数と省略した処理を[コマンドからの報告](mock/index.html#CDenied7)と比べる．Continueで結果が消える．Not Nowでは既定ブラウザー変更の依頼は出ない．

モックの枠は初期フォーカスを示す．製品ではキーボードとアクセシビリティのフォーカスがCancelにあること，CancelとEscapeで保存しないこと，取消と承認の後に編集項目がアクセシビリティツリーに戻ることを確認する．モックは架空のプロファイルを使う．製品では`OnboardingTests`，`ArcImportTests`，`ArcImportFilesTests`のテストデータで確認する．オフラインの操作では実際の描画，永続化，OSの許可，VMでの動作は検証できない．
