# Ararat

この文書は`AGENTS.md`の日本語訳である．agentが読むのは英語版で，内容が食い違うときは英語版に従う．

Arcの操作感をChromiumの上に作るmacOSブラウザ．Windows・Linux・iPhoneは後で対応するが，構成は最初からそれを前提にする．設計は`docs/architecture.md`．

## 言語

repoのファイルとcommit messageは，ファイルに別の指定がない限り英語で書く．正本は英語のファイルで，`<名前>.ja.md`の訳は同じ変更で更新する．

## 作業の進め方（サンドイッチ）

Stableの修正（`docs/architecture.md`の§12を参照）を除き，作業ブランチは`develop`から作り，`develop`にマージする．

作業の1単位ごとに，design，orchestrator，implementation，reviewの席で分担する．

1. 範囲と設計: Claudeを使う．作るもの，触るファイル，不変条件，境界の場合を書く．orchestratorもClaudeの席である．
2. 実装: 2つの席を別々のworktreeで並べて動かす．難しい作業（engineの変更，入力とイベントの処理，境界の不具合，reviewで2回差し戻されたもの）はeffortの高い席に，仕様が決まった機械的な作業（文書，checkの一覧，小さなUIの修正）はもう1つの席に回す．個人のCodexの週枠を使い切ったら，OpenCode Goの席で扱える作業だけを続け，週枠のリセットを待つ．Araratではlabteamを使わない．
3. レビュー: Claudeを使う．指摘ごとに，直すか直さないかとその理由を決め，直すものを2に戻す．

各席のモデルとeffortは，ここではなくチームの設定`~/.config/herdr-agent-team/ararat.json`で決める．

際どい境界の不具合では順序を逆にする．implementationが調べ，designがセカンドオピニオンを出し，implementationが修正し，reviewが確認する．

計測と設計の段階の作業（研究ノート，`docs/architecture.md`）は，オーナーが頼まない限りレビューを要しない．

席は，Orcaの中のCodexのセッションからはorca-agent-team（役割ごとにOrcaのタブ1つ）で，herdrの中のセッションからはherdr-agent-teamで動かす．`command -v cargo`が`/nix/store`を指さないときは，別のツールチェーンでビルドせず，repoからagentを起動し直す．2つ目のツールチェーンは同じ`target/`に書き込むためである．

## 他のプロジェクト

- ほかのオープンソースのプロジェクトのコードは，このGPL-3.0のrepoでライセンスが許す場合にだけ流用する．流用したファイルには，そのプロジェクトの著作権表示とライセンスを残して変更点を書き，そのプロジェクトのLICENSEとNOTICEは`third_party/<project>/`に置く
- プロジェクトの名前・ロゴ・アプリアイコンと，別のライセンスの素材は写さない
- Arc・Diaは非公開である．公開されている解析結果と，規約が許す範囲の静的な解析だけを使い，コードや素材は写さない
- 動きの値はArcの計測に従う．Arcで計測していない値は，Araratが使う値とその理由を設計資料に記録する
- 調査の記録は，比較したプロジェクトとそのライセンスも含めて`docs/research/`に置く
- REA（`morluto/rea`）で解析するときは，npmの配布物（`npx rea-agents`）ではなく，repoをcloneして使う
