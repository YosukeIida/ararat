# オフラインで窓の状態を確認する

[English](quickstart.md) · [画面の契約](contracts/sidebar-state.ja.md)

uvとローカルのPython 3を使い，リポジトリのルートで実行する．

```sh
uv run --offline --no-project python specs/002-sidebar-state/mock/gen.py
uv run --offline --no-project python specs/check-mock-tokens.py
```

デスクトップのブラウザで[Flows](mock/index.html)をオフラインで開く．フロー名を選び，Playを押す．時間経過はクリックで進める．開始画面ごとにデータが初期化される．

1. [Hidden](mock/index.html#Hidden)の左端を押して2回進める．Coastを開き，外側を押して閉じる．ページの位置を比較する．[Full](mock/index.html#Full)の左端でサイドバーを開くと案内が消える．終了するとBrowserに戻る．VideoからPageに入り，Videoに戻る場合と比べる．
2. [Press](mock/index.html#Press)でHarbourをドックのFにドラッグする．放して進めると元の順に戻る．PairでReefを選び，仕切りを動かしてホスト名と枠を確認する．Startの＋からNew Spaceを選び，Ridgeを入力して送信する．失敗後に再試行するとRidgeが1件だけ増える．
3. [Browse](mock/index.html#Browse)でLibraryを開く．検索欄を3回押すと2件，該当なし，全件の順に変わる．Wind mapをクリックしてホバー状態にし，復元する．ProfileWindowsで再試行するとCoastの2窓だけで警告が消える．
4. ComponentsでArchiveのフッターと作成フォームを選ぶ．各層の寸法をTokensと比較する．フッターの下端はドックの12pt上にある．

保存内容は[データモデル](data-model.ja.md)に示す．永続化，読み上げ，実際の経過時間はPlayでは検証できない．
