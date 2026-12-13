# 設定をオフラインで検証する

[English](quickstart.md) · [設計](plan.ja.md) · [画面の契約](contracts/settings.ja.md)

uvで管理するローカルのPythonを使い，リポジトリのルートで実行する．2回の出力を比較し，全ページのトークンを検査する．

```sh
export SPECIFY_FEATURE_DIRECTORY=specs/005-settings
mkdir -p .scratch
uv run --offline --no-project python "$SPECIFY_FEATURE_DIRECTORY/mock/gen.py"
cp "$SPECIFY_FEATURE_DIRECTORY/mock/index.html" .scratch/settings-first.html
uv run --offline --no-project python "$SPECIFY_FEATURE_DIRECTORY/mock/gen.py"
cmp .scratch/settings-first.html "$SPECIFY_FEATURE_DIRECTORY/mock/index.html"
uv run --offline --no-project python specs/check-mock-tokens.py specs/*/mock/index.html
```

## Play

[General](mock/index.html#General)をオフラインで開く．入力欄を押すと例文が入り，右端を押すとスクロールする．待機画面を押すと次に進む．左列のリンクは個別の例を開く．

1. SC-001．幅を検索し，Sidebar widthを選んで検索を解除する．173ptの説明を確認する．[最初に一致するルール](mock/index.html#Tested)と[既定の送り先](mock/index.html#Fallback)を比較し，[Profiles](mock/index.html#Profiles)で対象名を確認する．
2. SC-002．[サイト](mock/index.html#Site)のClear…を一度取り消し，再度開いて確定する．[拡張機能](mock/index.html#EmptyExtensions)でInstallを押すと無効になることを確認する．[認証拒否](mock/index.html#Denied)と[絞り込み後の詳細](mock/index.html#FilteredDetail)を比べ，詳細から2回戻る．[編集後](mock/index.html#Edited)にBack，Keep Editingを選び，Hideでパスワードの変更だけを破棄する．変更した名前が残ることを確認する．
3. SC-003．[初回の統合](mock/index.html#Merge)を延期し，再確認して承認する．[停止中](mock/index.html#Paused)と[復元後](mock/index.html#Restored)を比較する．[更新の確認失敗](mock/index.html#Failed)から再試行し，更新の表題と進捗を押して[再起動できる状態](mock/index.html#Ready)まで進む．

Playを閉じる．ComponentsのLayersでカードと行を選び，Inspectで角半径12ptと強調行の内側の余白3ptを確認する．Tokensで色，書体，間隔，角半径を確認する．

## 製品での確認

製品の検査には検証専用のプロファイルと架空のデータを使う．キー操作，見出しの動き，プロファイル間の独立性，実際の削除範囲，認証を確認する．ペアリング，復旧，停止中の編集の保持は複数のMacで試す．更新の10状態すべてで再起動の可否を確認する．Playは結果を例示し，外部サービスを呼び出さない．
