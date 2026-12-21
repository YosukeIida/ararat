# サイドバーをオフラインで検査する

uvとローカルのPython 3，デスクトップブラウザを使う．リポジトリのルートで次を実行する．

```sh
uv run --offline --no-project python specs/001-sidebar/mock/gen.py
uv run --offline --no-project python specs/check-mock-tokens.py
```

127画面と150遷移が生成される．オフラインで[Flows](mock/index.html)を開き，フロー名を選んで各開始画面のPlayを押す．例ごとにデータは独立している．

1. HomeからMoreを開いてReloadを選び，W200とW232の操作と比べる．SplitでReefを選んで再読み込みするとReefだけに読み込み中の印が出る．Minは2列，W178は3列，Wideは4列になる．
2. TodayでClearのホバーと押下を順にたどり，Undoを押すと2行が元の順で薄く表示される．PinHoverからUnloadedに進むと行が残り，OffHoverからRemovedに進むと消える．
3. DenseとDockを比べる．Denseでは現在の記号と11個の点が並ぶ．ChildでSurveysを畳んでもDune mapは深さ3のまま残る．
4. Componentsで分割行のペインを選び，レイヤーを調べる．間隔と角半径をTokensと[操作仕様](contracts/sidebar.ja.md)に照らす．時間と実ページへの作用はアプリで検査する．

[共通のトークン](../mock_tokens.py)や[部品](../mock_components.py)を変更したら，影響を受けるモックをすべて再生成してから検査する．CIは`check-conventions.py`の直後にコミット済みのHTMLを検査する．

検査スクリプトは`specs/*/mock/`の生成済みのTokensを読み，Stage 1を除外する．複数のモックで共有する色と書体は名前を，間隔と角半径は用途の表記をそろえる．値は文字列で完全一致を検査するため，`#FFF`と`#ffffff`は異なる値として扱う．2ファイルだけを比較するには両方のHTMLのパスを渡す．値が異なると両方のファイル名を表示し，終了コード1を返す．
