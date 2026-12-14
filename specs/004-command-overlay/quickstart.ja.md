# 重ねる画面をオフラインで確かめる

[English](quickstart.md) · [設計](plan.ja.md) · [操作の契約](contracts/command-overlay.ja.md)

uv と Python 3 がある環境でリポジトリの直下から実行し，[Flows](mock/index.html) をオフラインで開く．各例はリンクから始める．欄をクリックすると入力例が入り，キーの案内を押すとその操作が進む．時間を進めるにはページをクリックする．

```sh
uv run --offline --no-project python specs/004-command-overlay/mock/gen.py
uv run --offline --no-project python specs/check-mock-tokens.py
```

1. SC-001．[Hover](mock/index.html#Hover) で ↩ Open を押すと検索する．同じ画面で Reef survey を押すとタブが切り替わる．[Query](mock/index.html#Query) で矢印を押して1回進め，更新後も reef.test/survey が残ることを確かめる．Esc で Reading に戻る．[Hold](mock/index.html#Hold) で時間を進め，次の候補へ2回進んで Control を離すと固定タブを選ぶ．
2. SC-002．[Find](mock/index.html#Find) に入力する．2回進めて検索中の印と 1 of 3 を見る．欄を2回押して 1 of 1 と Not found を確かめる．[検索中](mock/index.html#Pending)に閉じる．[DNS](mock/index.html#DNS) で2回再試行する．[PinCrash](mock/index.html#PinCrash) で Close Tab を選び，Harbour log が残ることを確かめる．
3. SC-003．[Little](mock/index.html#Little) の下向き矢印を押し，候補を絞って Range を選ぶ．Today の行を[移動を拒む例](mock/index.html#Refusal)で ⌘O を押した後と比べる．最後の[プライベートタブ](mock/index.html#Private)を閉じる．[Clear](mock/index.html#Clear) と [BatchProposal](mock/index.html#BatchProposal) でリンクをコピーし，Edit から取り消す．同じ画面で今度は5秒進めて Undo が消えることを確かめる．

Components の Notifications で2つの Link copied を選び，Layers と Inspect の値を Tokens と比べる．音声，実際の時間，同じページが移動したか，プライベート窓の履歴やアーカイブが残っていないかはアプリで別に確かめる．
