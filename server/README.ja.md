# 同期リレー

リポジトリのNode 22 devshellで `server/` に入り，次を実行する．

```sh
npm ci
npm test
npm exec -- cf dev
```

開発サーバーは `http://127.0.0.1:8787` で待ち受け，起動ごとに空のSQLite Durable Objectを使う．テストの前に開発サーバーを止める．Vitestはworkerd内で動く．HTTPテストは同じWorkerをローカルで起動し，Rust Coreのテストをビルドして，ループバック上で `curl` を使う．2つのSQLiteストアには合成データを使う．

## 配備前の環境確認

dry-run と配備の直前に，次の変数がシェルに残っていないことを確認する．構成の読み込み時に `Unset NAME` と出たら，表示された変数名で `unset NAME` を実行し，dry-run からやり直す．空の値でも停止する．
`--prebuilt` は付けない．構成の検査を通らずに配備される．

```sh
unset CLOUDFLARE_CI_OVERRIDE_WORKER_NAME WRANGLER_CI_OVERRIDE_NAME CLOUDFLARE_ENV
unset WRANGLER_API_ENVIRONMENT CLOUDFLARE_COMPLIANCE_REGION CLOUDFLARE_API_BASE_URL CF_API_BASE_URL
```

リポジトリのルートで `find server -maxdepth 1 -name '.env*' -print` を実行する．何か表示されたら中止し，該当するファイルのない作業ツリーを使う．CLI は構成を評価した後にもこれらのファイルを読み込むことがある．

dry-run と配備の出力を保存する．どちらかに `Overriding` と出たら中止し，アカウントと Worker 名を確認する．本番の手順 2 で照合する `worker.config.json` には変更前の名前が残る．

## v2の書き込みを計測する

[配備前の環境確認](#配備前の環境確認)を済ませてから配備する．

`server/` で `node scripts/sync-load.mjs --devices 2 --count 120 --stagger --speed 1` を実行すると，手元のworkerd（ポート18760）で§6の送信1時間分を再現する．各端末（1〜8台）は30秒ごとに確定し，そのたびに他の全端末が前回の位置から差分を取得する．各端末は10回ごとと終了時にページを確認し，署名付きACKを送る．2台で各960回なら送信8時間分（確定1,920回，挿入200件，更新3,448件）になる．

- `--stagger` は送信時刻を等間隔にずらす．省略すると全端末が毎回同時にslotを要求する．この競合試験の先着数は要求の到着順に依存する．2台では敗者の再試行に競合相手がいないため，待ち順の偏りは3台以上でも調べる．端末別に1回の取得に要した再試行回数の最大と，最初の要求から取得までの最大時間を示す．再取得のp50とp95は最初のslotの409応答から測る．slotの409応答数と，再試行を要したslotの数を別々に示す．予約後に回収位置が進んでcommitが `[409, null]` を返すと，ドライバーは予約と回収位置を再取得して再署名する．この回数をcommitの再試行として数える．
- `--speed`（既定6）は送信と定期確認の間隔だけを短縮する．slotの期限，409の指定時間と揺らぎ，setAlarm，アラームの起床と回収は実時間で動く．§6と比較するときは `--speed 1` を使う．
- 実行ごとに別のDurable Objectを使う．初期化後のrowsWrittenにはpage_budgetの更新と証明の削除を含む．合計はこれに通常のsetAlarmの成功回数を加える．終了時に強制した回収（forced drains）はSQL行だけを加算し，起床とsetAlarmには数えない．計測専用Workerは退避後もsync_groupの行で初期化済みかを判定し，Durable Objectのfetchとアラームの呼び出しごとに内訳をログに出す．ドライバーは手元ではworkerdのログを，ステージングではCPU時間と同じクエリで取得したWorkers Logsを集計する．要求数，証明の削除数，ページの書き込み行数を照合してから表を出力する．slotとcommitの間に退避すると，予約が失われて試験が停止する場合がある．手元のCPU時間は初期化を含むworkerdプロセスのCPU時間の差をpsで測る．

既定の6倍速で事前検査を通るのは3台までである．等速なら8台まで通る．台数を d とすると，各端末は毎ラウンドにslot取得と確定を各1回，他端末の確定後の取得を d − 1 回行う．10ラウンドごとにページ確認とACKの2要求が加わるため，その分を毎分 `c = 2 × ⌈speed / 5⌉` 回と見積もる．中継は暦の分ごとに要求を数える．1分に入るラウンド数を切り上げ，端末別の毎分要求数を `r = (d + 1) × ⌈2 × speed⌉ + c` とし，端末別の上限（`r ≤ 60`）かグループ全体の上限（`d × r ≤ 240`）のどちらかを超えた場合は通信前に拒否する．

| 台数 | 倍率の例 | 端末別／分 | グループ全体／分 | 事前検査 |
|---|---:|---:|---:|---|
| 3 | 6 | 52 | 156 | 通過 |
| 4 | 5.5 | 59 | 236 | 通過 |
| 4 | 5.6 | 64 | 256 | 拒否 |
| 8 | 1.5 | 29 | 232 | 通過 |
| 8 | 2 | 38 | 304 | 拒否 |

全端末が送信元を共有するため，計測専用Workerの送信元上限は毎分480回とする．再試行や定期確認と重ならない終了時の確認は式に含まない．実行中にHTTP 429が返ったら倍率を下げる．

通信前に1回の実行がUTCの1日分の上限に収まるかも検査する．各端末のラウンド数をcountとすると，ページ取得は `d(d − 1) × count + d × ⌈count / 10⌉ ≤ 8,000`，証明の削除は `d × count ≤ 6,400` を満たす必要がある．超える場合は `--count` を減らす．2台で8時間分の確認は192回で，§6の1日576回には休止中の384回も含む．日次と比較するときは休止中の各確認にページ1行とACK更新2行を加える．

Freeの日次枠はアカウントで共有する．本番と同じアカウントでは，8時間分の試験で本番にも使える書き込み枠を約2万行消費する．

非公開のステージングではdesignだけが次を実行する．MEASURE_ORIGINに末尾のスラッシュを除いた内部HTTPSオリジンを設定し，次節の権限でCLOUDFLARE_ACCOUNT_IDとCLOUDFLARE_API_TOKENを設定する．計測専用WorkerにはリモートのService Bindingで接続する．複数の計測を同時に実行しない．ログが不足した場合は，反映後に最後のコマンドだけを再実行する．

```sh
npm exec -- cf deploy --dry-run --mode measure
npm exec -- cf deploy --mode measure
mkdir -p ../.scratch
node scripts/sync-load.mjs --staging --stagger --speed 1 > ../.scratch/load.json
node scripts/sync-load.mjs --report ../.scratch/load.json
```

結果を保存したら，designは対象アカウントと計測専用Worker名を確認し，`npm exec -- cf workers delete ararat-sync-measure` で削除する．試験を中止した場合も削除する．

ステージングではアラームを含むWorkerとDurable ObjectのCPU時間をミリ秒で合計する．この負荷試験では合成データとメモリ上の共通の参照状態を使う．Mac実機2台とローカルストアの計測は別途行う．

## 非公開の専用 Worker でリリース前に同期を確認する

[配備前の環境確認](#配備前の環境確認)を済ませてから配備する．

design が対象の commit を固定し，repo の Node 22 環境で `server/` から実行する．`cf-ray` の取得には curl 7.84 以降を使う．試験には合成データを使う．対象は `ararat-sync-rehearsal` に限る．入口は `src/worker.ts`，レート制限の名前空間は専用の 7 と 8 である．固定の内部 URL にリモートの Service Binding で接続する．公開 URL は設けない．

1. 手元でビルドと試験を行う．コンパイル後，短縮試験には約 140 秒，通常の試験にはさらに 30 分かかる．いずれも最初の slot で HTTP 500 を 1 回返す．`synthetic-ray` に続いて `outcome=recovered` が出ることを確認する．

   配備する commit で次の手順を実行する．審査時に出力した server/src の tree ID を配備の承認記録に残す．配備前に，承認記録の値を REVIEWED_TREE に設定して照合する．不一致や未審査の変更があれば，審査が済むまで配備を止める．

```sh
commit=$(git rev-parse --verify HEAD) || exit 1
tree=$(git rev-parse "$commit:server/src") || exit 1
printf '%s %s\n' "$commit" "$tree"
test "$tree" = "${REVIEWED_TREE:?}" || exit 1
test -z "$(git status --porcelain -- src)" || exit 1
npm ci
npm test
worker=ararat-sync-rehearsal
gen=$(node -p 'crypto.randomBytes(16).toString("hex")')
node scripts/rehearsal.mjs smoke "$worker" "$gen"
node scripts/rehearsal.mjs local "$worker" "$gen"
```

2. 承認後，配備先のアカウントを確認する．「非公開のステージング」に従い，アカウント ID と権限を絞った API トークンを設定する．試験は一度に 1 件だけ実行する．配備ごとに新しい世代を生成し，事前確認から削除まで同じ値を使う．[配備モード](https://developers.cloudflare.com/cf/projects/)の事前確認で，名前が `ararat-sync-rehearsal` であり，独自ドメイン，workers.dev，プレビュー URL が無効なことを確認してから配備する．

   Cloudflare の対象アカウントで Workers & Pages → Overview を開き，`ararat-sync-rehearsal` が一覧に無いことを確認する．当日 00:00 UTC 以降の要求数を Workers & Pages で，要求数と SQL の書き込み行数を Durable Objects → 各名前空間 → Metrics で確認する．ほかの用途も含めて合算し，[Workers](https://developers.cloudflare.com/workers/platform/pricing/) と [Durable Objects](https://developers.cloudflare.com/durable-objects/platform/pricing/) の残枠に余裕が無ければ延期する．1 回に約 1,400 要求を見込む．書き込み行数は要求数から算出できない．

```sh
gen=$(node -p 'crypto.randomBytes(16).toString("hex")')
mkdir -p ../.scratch
log="../.scratch/rehearsal-$gen.log"
node scripts/rehearsal.mjs dry-run "$worker" "$gen"
node scripts/rehearsal.mjs deploy "$worker" "$gen"
```

3. 空の世代で 1 回実行し，配備した Worker のバージョン ID と終了コードを記録する．どちらかの作成要求が届いた可能性があれば，次回は新しい世代で配備し直す．

   別の端末で同じアカウントの `server/` から次を起動し，接続を確認してから元の端末で試験を始める．終了後に Ctrl+C で記録を止める．

```sh
./node_modules/.bin/cf observability tail --worker ararat-sync-rehearsal >"../.scratch/relay-$(date -u +%Y%m%dT%H%M%SZ).jsonl"
```

```sh
node scripts/rehearsal.mjs run "$worker" "$gen" >"$log" 2>&1
result=$?
printf 'exit=%s log=%s\n' "$result" "$log"
grep -E 'HTTP (408|5[0-9]{2})|connection=|outcome=(un)?recovered|converged|phrase recovery|collection|recovery=|test result' "$log"
```

4. 終了コード 0，Rust 試験 2 件の成功と，次の 5 行を確認する．
   - `converged commits=240` は，v1 の再生と同じ Worker で v2 の 2 台が 15 秒ごとに 30 分間編集し，240 件の状態が一致し，版も 240 だけ進んだことを示す．
   - `rotation, removal and phrase recovery verified` は，除名後に旧フレーズを拒否し，新フレーズで内容鍵を復元して署名済み名簿を確認したことを示す．
   - `new Mac joined after collection` は，交代後に 1 件を削除し，ACK の回収位置が最新の変更に達してから新しい Mac が招待で参加し，残りの行が一致したことを示す．通常の試験では `collection floor=244` を確認する．回収は 5 秒間隔で最大 120 秒待つ．送信元ごとの 1 分間 120 件の上限に収めるため，61 秒待ってから，ほかの Mac から要求を送らずにフレーズで 2 回復旧する．
   - `recovery=add epoch=2 members=3 first_sync=ok` は，別の Mac がグループを読み取り，参加を確定し，状態を導入して初回同期を完了したことを示す．
   - `recovery=recover-rotate epoch=3 members=3 first_sync=ok` は，直前の Mac を除名して鍵を交代し，新しい Mac が参加したことを示す．どちらも初回同期後の全行を招待で参加した Mac と照合する．この試験の成功だけでは本番に配備できない．

   削除前にクライアントと中継のログを保存する．Workers & Pages → Overview → ararat-sync-rehearsal → [Observability](https://developers.cloudflare.com/workers/observability/logs/workers-logs/) で試験時間帯の Worker と Relay Durable Object の記録を照合し，欠けたイベントの詳細も保存する．HTTP 408 と 5xx は UNIX 時刻（ミリ秒），要求の種類，取得できた `cf-ray`，16 進数の本文で照合する．切断と 10 秒のタイムアウトは時刻，種類，理由で照合する．30 分の同期中は切断，タイムアウト，HTTP 408，500，502，503，504 に対して 2 秒間隔で最大 3 回再試行し，回復しなければ失敗する．回復時も原因を確認する．リモートで収束し `request_errors=0` なら「30 分で再現せず」と記録する．

5. 失敗した場合も証拠を保存し，アカウントと名前を再確認して専用 Worker と試験データの[削除](https://developers.cloudflare.com/api/tooling/workers/delete/)を承認する．

```sh
node scripts/rehearsal.mjs delete "$worker" "$gen"
```

### v1 の除名の途中で Worker を置き換える

手順 1 の後，`9505107e` と `v0.0.9` がある完全な checkout の `server/` で，合成データだけを使う．1 行ずつ実行し，失敗したら止める．前半は手元で Durable Object の DB を残し，同じポートの中継を置き換える．空行から後は手順 2 のアカウント，残枠，許可を確認してから実行する．配備の前に両方の dry run で専用の Worker 名と世代が一致し，domain が空であることを確認する．最後まで同じ checkout とディレクトリを使う．

```sh
worker=ararat-sync-rehearsal
gen=$(node -p 'crypto.randomBytes(16).toString("hex")')
mkdir -p ../.scratch
tmp=$(mktemp -d ../.scratch/replace.XXXXXXXX)
node scripts/rehearsal.mjs replace-local "$worker" "$gen" "$tmp" >"$tmp/local.log" 2>&1

gen=$(node -p 'crypto.randomBytes(16).toString("hex")')
node scripts/rehearsal.mjs dry-run-old "$worker" "$gen"
node scripts/rehearsal.mjs dry-run "$worker" "$gen"
node scripts/rehearsal.mjs deploy-old "$worker" "$gen"
node scripts/rehearsal.mjs before "$worker" "$gen" "$tmp" >"$tmp/before.log" 2>&1
node scripts/rehearsal.mjs deploy "$worker" "$gen"
node scripts/rehearsal.mjs after "$worker" "$gen" "$tmp" >"$tmp/after.log" 2>&1
```

旧版は `9505107e` の `server/src` だけを計測用の構成で配備する．`v1 before exchanged` と `v1 removal pending` を確認したら，同じ Worker を置き換え，30 分のリースが切れる前に速やかに `after` を開始する．最初に新しい v2 グループで `converged commits=4` を確認する．旧版は v2 に応答できない．送信元ごとの 1 分間 120 件の上限に収めるため，試験は 61 秒待つ．その後，v1 の除名を再開してから書き込み，元の 2 台の同期と 3 台目の追加を確認する．`v1 after exchanged`，`v1 resumed epoch=2 members=3`，終了コード 0 を確認する．配備後は失敗時もログを保存し，手順 5 で専用 Worker を削除する．

手元の試験と `after` は成功時に `$tmp/rehearsal-$gen` を削除する．中断時は合成鍵，pin，DB，バックアップ，除名の記録，手元の中継の状態が残り得る．共有せず，調査後に該当する回のサブディレクトリだけを削除し，次は新しい世代を使う．`../.scratch/rehearsal-9505107e` と `../.scratch/rehearsal-v009` はコードの写しで，Mac の状態を含まない．

## 非公開のステージング

[配備前の環境確認](#配備前の環境確認)を済ませてから配備する．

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

[配備前の環境確認](#配備前の環境確認)を済ませてから配備する．

Durable Object の時点を指定した復元を含め，中継の DB を過去の状態に戻さない．事故で過去の状態に戻すしかない場合は，元の世代を廃止し，新しい世代でグループを作り直してから同期を再開する．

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
