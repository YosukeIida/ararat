# ページ操作をオフラインで確認する

[English](quickstart.md) · [計画](plan.ja.md) · [操作の契約](contracts/page-site.ja.md)

uvとローカルのPython 3を使い，リポジトリのルートで実行する．[Flows](mock/index.html)をオフラインで開く．Playではクリックでジェスチャーや時間を進める．各リンクは独立した例を開く．

```sh
uv run --offline --no-project python specs/003-page-site/mock/gen.py
uv run --offline --no-project python specs/check-mock-tokens.py
```

1. SC-001 · [Three](mock/index.html#Three)で境界をドラッグし，最初のタイルを右クリックする．Unpinを選び，再び境界をドラッグすると2個が欄に戻る．[Secure](mock/index.html#Secure)でFernを実行する．[Host](mock/index.html#Host)でコピーしてチェック印を確認する．
2. SC-002 · [Waiting](mock/index.html#Waiting)で右ペインを選び，Escを押す．閉じる前に右だけが暗くなる．[AnotherRequest](mock/index.html#AnotherRequest)で2回拒否する．[Tools](mock/index.html#Tools)で範囲を選んで放す．[FailureTools](mock/index.html#FailureTools)での全体撮影と比べる．
3. SC-003 · [Finished](mock/index.html#Finished)と[InterruptedDock](mock/index.html#InterruptedDock)でLibraryを開く．どちらも印が消える．[Library](mock/index.html#Library)で検索し，Clear Shownを押す．検索を解除すると転送中の行が残る．窓幅が667ptを下回ると一覧が狭くなる．幅600ptの[Compact](mock/index.html#Compact)で配置の違いを確認する．

Componentsで権限のボタンを選び，LayersとInspectをTokensと照合する．Playはクリップボード，ファイル，エンジンを模擬する．文書の識別，プロファイル間の分離，保存したファイル，撮影の可否は製品のテストで確認する．
