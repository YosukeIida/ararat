# 同期リレー

リポジトリのNode 22 devshellで `server/` に入り，次を実行する．

```sh
npm ci
npm test
npm exec -- cf dev
```

開発サーバーは `http://127.0.0.1:8787` で待ち受け，起動ごとに空のSQLite Durable Objectを使う．テストの前に開発サーバーを止める．Vitestはworkerd内で動く．HTTPテストは同じWorkerをローカルで起動し，Rust Coreのテストをビルドして，ループバック上で `curl` を使う．2つのSQLiteストアには合成データを使う．

## 非公開のステージング

`staging` モードでは専用の世代・Worker名・合成データ用の運用者公開鍵を使う．署名に含める `https://ararat-sync-staging.invalid` はService Binding内のURLとする．workers.devとプレビューURLを無効にし，ルートとカスタムドメインを設定しない．`staging-probe` モードは，ローカルのループバックサーバーからリモートのService Bindingを通じてステージングWorkerを呼ぶ．probeはローカル開発用であり，fixtureの署名シードは公開のテスト値である．

オーナーがステージングを承認し，権限を絞ったCloudflareトークンとアカウントIDをシェル環境に設定した後，designは次を実行する．

```sh
npm exec -- cf deploy --dry-run --mode staging
npm exec -- cf deploy --mode staging
sync_start_ms=$(node -p 'Date.now()')
node scripts/rust-http.mjs --staging
sync_end_ms=$(node -p 'Date.now()')
node scripts/measure.mjs "$sync_start_ms" "$sync_end_ms"
```

トークンには対象アカウントのWorkerデプロイとリモートバインディングの権限，計測クエリのためのWorkers Observability Readが要る．fixtureは世代につき1回の作成認可を消費するため，空のステージング世代で1回実行する．Rustテストはリレーが返す世代を確認してから作成リクエストを送る．ログが取り込まれた後で，同じ時刻範囲を指定して計測クエリを再実行できる．[リモートのService Binding](https://developers.cloudflare.com/workers/local-development/bindings-per-env/)・[ObservabilityのクエリAPI](https://developers.cloudflare.com/api/observability/telemetry/methods/query/)

作成要求を送った可能性がある場合は，失敗後も次の実行前に新しい世代を用意する．次のコマンドで同じ16バイトを2通りの形式で出力する．

```sh
node -e 'const g = require("node:crypto").randomBytes(16); console.log(g.toString("base64url"), JSON.stringify([...g]))'
```

1. `cloudflare.config.ts` の `DEPLOYMENT_GENERATION` で，`staging` が真のときの文字列を出力の先頭の値に置き換える．ローカルの値は変更しない．
2. `../core/ararat-core/tests/sync_http.rs` の `Ok("staging")` で，`STAGING_ORIGIN` の直後の配列を出力の配列に置き換える．運用者の鍵は変えない．
3. 上の手順をdry-runからやり直す．新しい世代名で空のDurable Objectを使うため，旧世代のデータは残る．計測クエリだけを再実行するときは世代を変えない．

WorkerとDurable ObjectのfetchごとのCPU時間，操作ごとのSQLカーソルの読み書き行数，SQLiteの割当バイト数を出力する．対象は3aの合成データによる操作である．Workers LogsのCPU時間はミリ秒の整数で記録される．WorkerのCPU時間をWorkers Freeの10msの上限と照合する．スクリプトはサンプルが欠けた場合や取得上限で切れた場合に失敗し，Workerの異常終了や上限到達も検出する．[Workers Logsのフィールド](https://developers.cloudflare.com/workers/observability/logs/workers-logs/)

Cloudflareは，公開リクエストがWorkerに届く前にパスのドットセグメントを取り除くことがある．同期用の公開ホスト名を追加する際は，正規化前のパスを入口で検査する．ローカルサーバーはMiniflareに渡す前のリクエスト対象を検査する．[URLの正規化設定](https://developers.cloudflare.com/rules/normalization/settings/)・[正規化前のパス](https://developers.cloudflare.com/ruleset-engine/rules-language/fields/reference/raw.http.request.uri.path/)
