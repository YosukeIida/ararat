# サイドバーの操作と表示の計画

`docs/sidebar-stage2` · 2026-12-14 · [仕様](spec.ja.md) · [English](plan.md)

## 対象

通常の窓で，幅を変えても操作対象のペインが変わらず，ピンを閉じても保存先が残り，フォルダを畳んでも選択行が見えることを確認する．Playと部品一覧で同じ描画処理を使う．

## 技術構成

macOS 15以降のデスクトップアプリはSwift 6のツールとAppKitを使い，RustでワークスペースをSQLiteに保存する．Pythonのscreen-flowで単体のHTMLを生成する．幅164〜500ptでは2クリック以内で再読み込みできることを確認する（SC-001）．外部システムと配布単位に変更がないため，コンテキスト図は省く．

## ファイル構成

[調査結果](research.ja.md)に寸法の差をまとめた．[データモデル](data-model.ja.md)と[操作仕様](contracts/sidebar.ja.md)はワークスペースの編集と表示の対応を示す．[検査手順](quickstart.ja.md)に従い[モック](mock/index.html#Home)を確認する．

[mock_tokens.py](../mock_tokens.py)はSwiftと`mock-values.json`を読み，共通のトークンを定義する．[mock_components.py](../mock_components.py)は行，タイル，ヘッダーのボタンを描画する．[gen.py](mock/gen.py)はサイドバーの状態，遷移，部品シートを定義する．

製品に反映する際は，`macos/Sources/AraratUI/SidebarDrag.swift`の挿入先判定と`SidebarView.swift`の全配置処理で同じ幅の規則を使う．端数の行と228ptの境界を一緒に検査する．

## 制約の確認

設計前後ともconstitutionはひな形のままである．[AGENTS.ja.md](../../AGENTS.ja.md)に従いdevelopから分岐した．変更は文書とモック用ツールに限り，独自の記号を使う．スキーマと製品の変更は伴わない．
