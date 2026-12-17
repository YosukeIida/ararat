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

1. `cloudflare.config.ts` で，`name: stagingName` と同じブロックの `generation`を出力の先頭の値に置き換える．ローカルの値は変更しない．
2. `../core/ararat-core/tests/sync_http.rs` の `Ok("staging")` で，`STAGING_ORIGIN` の直後の配列を出力の配列に置き換える．運用者の鍵は変えない．
3. 上の手順をdry-runからやり直す．新しい世代名で空のDurable Objectを使うため，旧世代のデータは残る．計測クエリだけを再実行するときは世代を変えない．

WorkerとDurable ObjectのfetchごとのCPU時間，操作ごとのSQLカーソルの読み書き行数，SQLiteの割当バイト数を出力する．対象は3aの合成データによる操作である．Workers LogsのCPU時間はミリ秒の整数で記録される．WorkerのCPU時間をWorkers Freeの10msの上限と照合する．スクリプトはサンプルが欠けた場合や取得上限で切れた場合に失敗し，Workerの異常終了や上限到達も検出する．[Workers Logsのフィールド](https://developers.cloudflare.com/workers/observability/logs/workers-logs/)

## 本番

本番のWorkerを選ぶには `--mode ararat-production` を指定する．Viteのビルド時の既定値 `production` ではローカルのWorkerを使う．運用者は秘密鍵をオフラインで保管し，運用者用ツールの `keygen` が出力した公開鍵1行をデプロイ用シェルの `ARARAT_OPERATOR_PUBLIC_KEY` に設定する．公開鍵が未設定の場合と，ローカル用またはステージング用のテスト鍵を指定した場合は，設定の読み込み時に失敗する．

1. Cloudflareの認証情報を使わずにdry-runを実行する．

   ```sh
   export ARARAT_OPERATOR_PUBLIC_KEY='<keygenが出力した公開鍵>'
   npm exec -- cf deploy --dry-run --mode ararat-production
   ```

2. `.cloudflare/output/v1/workers/default/worker.config.json` をデプロイの記録と照合する．Worker名は `ararat-sync`，Custom Domainは `ararat-sync.iodine2.net` のみで，`workersDev` と `previewUrls` は両方ともfalseである．`SOURCE_LIMIT` と `GROUP_LIMIT` のnamespaceは本番では順に3と4，ステージングでは1と2である．CLIは公開鍵を省略して表示するため，ファイルで全文を確認する．両方のMacの「Settings → Sync」と作成依頼の署名には同じ値を使う．

   | 設定項目 | Workerの変数 | 値 |
   |---|---|---|
   | Relay origin | `ORIGIN` | `https://ararat-sync.iodine2.net` |
   | Deployment generation | `DEPLOYMENT_GENERATION` | `RnDk0yCloqEok7QnDsFYqg`（16バイト，22文字） |
   | Operator public key | `OPERATOR_PUBLIC_KEY` | `keygen` が出力したEd25519公開鍵（32バイト，43文字） |

   世代と公開鍵はパディングなしのbase64urlで表す．世代を変更すると空のDurable Objectに切り替わるため，再デプロイ時も世代を維持する．

3. デプロイ前に，このホスト名に対して下記の正規化前のパスの検査を設定する．オーナーの承認後，`iodine2.net` を管理するCloudflareアカウントの権限を限定した認証情報を用意し，同じシェルで公開鍵を変えずに実行する．

   初めて新しい表の形式を反映するときは，反映の直前，直後，10分後に，本番のDurable Objectを数える．新版が行き渡るまでは旧版も要求を受け，グループがなくても旧形式の表を作ることがある．

   読み取り専用で `GET /accounts/{account_id}/workers/durable_objects/namespaces` を呼び，本番Workerの `Relay` の名前空間を選ぶ．[オブジェクト一覧](https://developers.cloudflare.com/api/durable-objects/namespaces/objects/methods/list/)の `GET /accounts/{account_id}/workers/durable_objects/namespaces/{namespace_id}/objects` を呼ぶ．次のページがあればカーソルをたどり，全ページの `result` の件数を合計する．3回とも0件なら確認を終える．1件でもあれば作業を止め，グループがないことを確かめる．確認に失敗した場合も含め，解決するまでグループを作らない．

   ```sh
   npm exec -- cf deploy --mode ararat-production
   ```

4. WorkerのCustom Domainが有効でTLSが使え，workers.devとプレビューURLが無効であることを確認する．`GET https://ararat-sync.iodine2.net/v1/time` がHTTP 200を返し，CBOR配列の第2要素が記録した世代と一致することを確認する．グループ作成前に `curl --path-as-is` で `/v1/extra/../time` を送り，入口で拒否されることも確認する．

### 正規化前のパスの検査

Cloudflareは，公開リクエストがWorkerに届く前にパスのドットセグメントを取り除くことがある．同期用の公開ホスト名を追加する際は，正規化前のパスを入口で検査する．ローカルサーバーはMiniflareに渡す前のリクエスト対象を検査する．[URLの正規化設定](https://developers.cloudflare.com/rules/normalization/settings/)・[正規化前のパス](https://developers.cloudflare.com/ruleset-engine/rules-language/fields/reference/raw.http.request.uri.path/)
