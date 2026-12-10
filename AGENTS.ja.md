# Ararat

Stableの修正（`docs/architecture.md`の§12を参照）を除き，作業ブランチは`develop`から作り，`develop`にマージする．

## 進め方

pstack（`~/.claude/plugins/marketplaces/cursor-plugins/pstack/`）に沿って進める．単位ごとに`skills/poteto-mode/SKILL.md`からplaybookを選び，そのplaybookのファイルと，当てはめる原則の`SKILL.md`を読む．pluginを読み込めない席は，それらのファイルをパスで読む．pull requestのためのplaybook（opening a PR，shipping，babysit）は使わない．単位はpull requestを通さずに`develop`へmergeする．

## 他のプロジェクト

- ほかのオープンソースのプロジェクトのコードは，このGPL-3.0のrepoでライセンスが許す場合にだけ流用する．流用したファイルには，そのプロジェクトの著作権表示とライセンスを残して変更点を書き，そのプロジェクトのLICENSEとNOTICEは`third_party/<project>/`に置く
- プロジェクトの名前・ロゴ・アプリアイコンと，別のライセンスの素材は写さない
- Arc・Diaは非公開である．公開されている解析結果と，規約が許す範囲の静的な解析だけを使い，コードや素材は写さない
