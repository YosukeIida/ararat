# Ararat Sync の作成依頼と廃止通知にオフラインで署名する

[English](sync-operator.md)

リポジトリのルートで運用者用の実行ファイルをビルドし，運用者の Mac で実行する．このツールは Keychain を使わず，中継サーバーにも接続しない．

```sh
cargo build --locked --manifest-path core/Cargo.toml --bin sync-operator --target-dir .scratch/target
operator="$PWD/.scratch/target/debug/sync-operator"
```

## 運用者の鍵を生成する

ホームディレクトリが Git の作業ツリーの外にある信頼できるアカウントで，一度だけ実行する．

```sh
"$operator" keygen
```

ツールは Ed25519 の秘密鍵の種となる32バイトを，暗号化せずに `~/.config/ararat/operator/ed25519.seed` にモード `0600` で保存する．作成と廃止の両方に使うため，オフラインで保管し，安全な場所にバックアップを残す．既存の鍵は上書きできない．ホームディレクトリ以下の鍵のパスにシンボリックリンクがある場合も処理を中止する．標準出力には公開鍵だけが出る．この1行をデプロイの記録に残す．

公開鍵，世代，グループ ID，ハッシュの表記には，すべてパディングなしの base64url を使う．Ararat と[本番の中継サーバー](../server/README.ja.md)の `ARARAT_OPERATOR_PUBLIC_KEY` に，同じ32バイトの公開鍵を指定する．本番のモードは `--mode ararat-production` を使う．Ararat に入力する16バイトの世代は，Worker の `DEPLOYMENT_GENERATION` と揃える．以下は本番の初回の値である．署名の前に，対象の origin と世代をデプロイの記録と照合する．

```sh
origin=https://ararat-sync.iodine2.net
generation=RnDk0yCloqEok7QnDsFYqg
```

## 作成を承認する

Ararat で **Export public provisioning request…** を選び，書き出したファイルをそのまま運用者のホームディレクトリに移す．作成画面は開いたままにする．

```sh
"$operator" sign-provision "$origin" "$generation" \
  "$HOME/Ararat Sync Provisioning.cbor" "$HOME/provision.cbor"
```

運用者は操作名，origin，世代，グループ ID，genesis エントリの SHA-256 ダイジェストを信頼できる依頼元の記録と照合する．ツールは origin と世代を引数と照合する．依頼に含まれるのは genesis のダイジェストだけなので，genesis の照合には別途記録が要る．すべて一致した場合だけ，標準エラー出力に表示された確認行を全文入力する．空行のまま Return キーを押すと中止できる．

同じ作成画面で **Import signed operator proof…** を選び，運用者から受け取った `provision.cbor` を読み込む．作成と廃止のどちらでも，ツールは `[statement, signature]` を CBOR のバイナリファイルに書き出す．毎回，未使用の出力先を指定する．

## 廃止通知に署名する

最後に使える共有ワークスペースを検証して書き出し，各 Mac にもローカルのコピーを残す．廃止する世代の鍵，origin，世代を使う．`group` には16バイトのグループ ID，`last` には最後に検証した32バイトのroster ハッシュを，パディングなしの base64url で指定する．ハッシュが得られない場合は `null` と入力する．

```sh
"$operator" sign-retire "$origin" "$generation" "$group" "$last" "$HOME/retire.cbor"
```

操作名が廃止を示す `retire` であることと4項目の値を確認してから，確認行を全文入力する．標準出力にはグループ ID をキー，CBOR ファイル全体を値とする JSON オブジェクトが出る．キーと値はどちらもパディングなしの base64url である．Worker の `RETIREMENT_NOTICES` には過去の通知を残し，今回の項目を追加する．署名の時点では中継サーバーの設定は変わらない．通知を公開すると該当する世代の同期が停止する．以降は[同期プロトコルの廃止手順](sync-protocol.ja.md#デプロイ廃止置き換え)に従う．

## 残った1台のMacで新しいグループを始める

旧グループの Mac とペアリングできず，現在の復旧フレーズも使えない場合の手順である．世代を廃止すると，旧グループのすべての Mac で同期が停止する．新グループの初期データは選んだ Mac のワークスペースに限る．ほかのMacの未送信の編集は各Macの参加時に確認する．旧中継サーバーにしかない編集は引き継げない．

1. **ワークスペースを確認し，バックアップを取る．** スペース，フォルダ，タブ，Archive，プロファイル，リンクの規則，ショートカット，設定を確認する．特にバックアップから復元した場合，旧グループの履歴を検証できなくても，復元したタイトルや URL は新グループに公開される．Ararat を終了し，WAL があればそれも含めて整合性の取れたデータベースのコピーを残す．デプロイの記録と署名済みの作成証明は別に保管する．Ararat を再度開き，ローカルデータが使えることを確認する．復元した Mac では旧世代の稼働中に **Review Replacement…** または **Resume Replacement** を試す．置き換えや **Match Sync Group…** で復帰できる場合は未送信の編集の扱いを確認し，廃止の手順を中止する．通信エラーだけでは復帰できないと判断できない．
2. **旧グループを特定する．** Settings → Sync → Deployment details の **Group ID** を確認する．鍵を失った場合はこの項目だけが表示されることがある．origin，運用者の公開鍵，世代と併せてデプロイの記録と照合する．当初の作成依頼と署名済みの証明があれば，genesis のダイジェストも含めて照合する．グループを特定できない場合や記録に不一致がある場合は中止する．`null` を指定できるのは最後に検証した roster ハッシュだけである．オーナーに廃止の意思を確認し，旧世代の値を使って[廃止通知に署名する](#廃止通知に署名する)．
3. **旧世代への通信を遮断する．** 過去の通知をすべて残し，署名ツールの JSON 出力を追加する．世代は変更せず，`SERVING=0` でデプロイする．[中継サーバーのデプロイ手順](../server/README.ja.md)に従い，この origin の全経路で `GET /v1/retired/{G}` の応答と署名済み CBOR ファイルが一致することを確認する．世代を変更する前に，旧グループへの有効な要求，ペアリング，`POST /v2/groups` に対して 403，旧復旧ロケータに対して 401 が返ることを確認する．旧ロケータが不明な場合は隔離した中継サーバーと既知の試験データで確認する．ロケータはログに残さない．時刻の取得は引き続き利用できる．
4. **新しい世代を記録し，デプロイする．** 手元で `openssl rand -base64 16 | tr '+/' '-_' | tr -d '='` などを使って16バイトの乱数を生成し，過去のどの世代とも異なることを確認する．origin，運用者の公開鍵，廃止通知は維持し，`DEPLOYMENT_GENERATION` に新しい値を指定する．`SERVING=1` に変更し，生成した設定を確認してデプロイする．`GET /v1/time` の CBOR 応答の第2要素が新しい世代と一致することを確認し，旧世代の廃止通知も再度確認する．
5. **選んだ Mac でグループを作成する．** Settings → Syncを開く．旧グループの鍵がある場合は，画面に応じて **Retry**，**Review Replacement…** または **Resume Replacement** を実行する．復旧フレーズの変更をまたがない写しを復元した場合も，Araratは署名済みの廃止通知を検証する．**Start a New Sync Group…** を選び，内容を確認して続行する．大きすぎる項目があれば，項目名の横に示す手順で修正し，**Check Again** を押す．同じ origin，新しい世代，運用者の公開鍵を入力し，新しい世代で[作成を承認する](#作成を承認する)．新しいグループ ID と genesis のダイジェストを記録する．この Mac で署名済みの証明を読み込み，新しい復旧フレーズをオフラインで保管して初回のアップロードが完了するまで待つ．
6. **ほかのMacを1台ずつペアリングする．** 旧グループの鍵があるMacでは，同期を待つか **Retry** を押す．復元したMacでは置き換えの確認を再度実行する．運用者が旧グループを廃止したと表示されない場合は，鍵を残したまま通信と手順3の通知を確認する．1台目で **Pair a Mac**，参加するMacで **Pair with another Mac** を選び，新しいデプロイ情報と招待を入力する．Araratは参加するMacのバックアップを取る．未送信の編集を含むマージ内容を確認してから承認する．
7. **中断した場合**はAraratを再度開く．Keychainがロックされていれば解除し，鍵の保存が完了するまで待つ．ペアリングが中断した場合は旧グループの廃止通知を引き続き公開し，参加するMacで招待または **Review Workspace Merge** を再開する．復元した Mac では **Review Replacement…** または **Resume Replacement** を再度実行し，Ararat に署名済みの廃止通知を検証させる．手順5で選んだMacが旧ワークスペースのままなら，そのMacに限り同じデプロイで手順5を繰り返す．中断後の編集を含めるため，作成依頼を再度書き出す．署名済みの依頼と一致すれば証明を再利用できる．誤った origin で承認した場合は訂正して再度書き出し，世代，グループ ID，genesis のダイジェストが同じことを確認してから再署名する．使用中の世代に別のグループを承認してはならない．先に既存のグループを特定して廃止する．

**再デプロイと切り戻し．** `server/cloudflare.config.ts` の本番用の既定値では世代が固定され，廃止通知は空で，通信を受け付ける．通常のデプロイを再開する前に，変更後の値をデプロイ設定に保存する．コードを切り戻す場合も，毎回，生成した `worker.config.json` 全体を運用記録と照合する．通知が欠けている場合や世代，通信の遮断設定が異なる場合は中止する．旧 Worker の設定を復元したり，旧 Durable Object への通信を再開したりしてはならない．データベースのバックアップで復元できるのはローカルの内容だけで，グループへの所属は復元できず，廃止も取り消せない．

## 中継のエラーを調べる

Cloudflareがコンソールの記録にグループIDを含む要求URLを付加する場合があるため，本番ではWorkers Logsを無効にする．中継は想定外の例外と明示的な`HttpError(500)`を，要求ごとに1件，Workers Analytics Engineの`ararat_sync_errors`に記録する．[保存期間は3か月](https://developers.cloudflare.com/analytics/analytics-engine/limits/)である．書き込みに失敗しても応答は変わらない．例外処理の前に強制終了すると記録は残らない．サンプリングで個別の障害を確認できない場合もある．

対象のアカウントIDを`CLOUDFLARE_ACCOUNT_ID`に，そのアカウントの**Account Analytics Read**権限を持つトークンを`ANALYTICS_READ_TOKEN`に設定する．[SQL API](https://developers.cloudflare.com/analytics/analytics-engine/sql-api/)で取得した`timestamp`を障害の発生時刻と照合する．過去の障害を調べる場合は検索期間を指定する．

```sh
curl -fsS "https://api.cloudflare.com/client/v4/accounts/$CLOUDFLARE_ACCOUNT_ID/analytics_engine/sql" \
  -H "Authorization: Bearer $ANALYTICS_READ_TOKEN" \
  --data "SELECT * FROM ararat_sync_errors ORDER BY timestamp DESC LIMIT 50"
```

`index1`は固定値`sync-relay-error`である．`blob1`から`blob4`には順にメソッド，経路のテンプレート，例外の型，診断情報が入る．既知のSQLiteコードと`Invalid URL`以外の文は`Exception message omitted`に置換する．`blob5`のJSONには再試行の可否（`retryable`），過負荷（`overloaded`），Durable Objectのリセット（`durableObjectReset`）が真偽値で入る．各属性が明示的に`true`の場合だけ真になる．`blob6`から`blob8`に発生位置がある場合は，`requireThat`や`id`などの共通関数を飛ばし，最初の呼び出し元の`関数名 (ファイル名:行:列)`を配備したビルドと照合する．

### 本番配備前に保存行を確認する

1. 計測用Workerの配備についてownerの承認を得る．`server/`で[配備前の環境確認](../server/README.ja.md#配備前の環境確認)を済ませ，`ararat-sync-measure`が未使用であることを確認する．計測用アカウントと，配備とリモートバインディングの権限を持つトークンを使う．workers.dev，プレビューURL，独自ドメインは無効のままにする．

   Cloudflareのダッシュボードで，配備先のアカウントごとにWorkers Analytics Engineが有効か確認する．無効の場合，Cloudflareは`ERRORS`バインディングを含む配備をコード`10089`で拒否する．この場合はアカウント管理者に有効化を依頼し，利用できることを確認してから配備を再試行する．

2. 今回の確認に限り，`cloudflare.config.ts`の`observability.enabled`を`false`に，`RETIREMENT_NOTICES`を`bindings.text(measure ? '{"invalid":"A"}' : "{}")`に変更する．不正な証明により認証前に明示的な500が発生する．配備前にdry runでWorker名が`ararat-sync-measure`，`ERRORS`の接続先が`ararat_sync_errors_measure`であることを確認する．

```sh
export MEASURE_ORIGIN=https://ararat-sync-measure.invalid
pnpm exec cf deploy --dry-run --mode measure
pnpm exec cf deploy --mode measure
pnpm exec vite --mode measure-probe --port 18760
```

3. 別の端末でUTC時刻を記録し，試験用の要求を1回送信する．HTTP 500が返り，`Retry-After`がないことを確認する．

```sh
curl -sS -D - -o /dev/null -H 'X-Measure-Run: 0123456789abcdef0123456789abcdef' \
  -H 'Ararat-Auth-Device: probe-device' --data 'probe-body' \
  http://127.0.0.1:18760/v2/groups/AAAAAAAAAAAAAAAAAAAAAA/epochs/123/commit
```

4. 上記のSQLを`SELECT * FROM ararat_sync_errors_measure ORDER BY timestamp DESC LIMIT 50`に変更し，取り込み後に実行する．新しい行は1件で，`POST`，`/v2/groups/:group/epochs/:epoch/commit`，`HttpError`，`Exception message omitted`が入り，真偽値はすべて偽になる．`dataset`，`timestamp`，`_sample_interval`，インデックス，未使用の列，追加のメタデータを含む全列を確認する．行の欠落や重複がある場合，または実際のURL，グループID，エポック番号，IP，ヘッダー，本文，鍵など利用者の特定につながる値がある場合は本番配備を中止する．
5. 成否にかかわらずローカルのプローブを停止し，アカウントを確認して`pnpm exec cf workers delete ararat-sync-measure`で計測用Workerを削除する．一時的な設定変更だけを元に戻す．試験の行は3か月間残るものとして扱う．本番配備には別途ownerの承認を得る．

## Macを使う方へ　同期の制限

Macを外すときは，残す各MacのSettings › Syncで「Last checked」の時刻が更新されるまで待ってください．更新後は，Connectionが「Waiting to send」でも「Remove…」をクリックできます．残すMacの少なくとも1台で，ネットワークに接続したままAraratを開いておいてください．

バックアップから復元したMacでは，Settings › Syncで「Review Replacement…」をクリックします．「Replace」が表示されたら，「Previous device ID」と「New device ID」を確認して「Replace」をクリックします．未送信の編集はこのMacに残ります．

「Match Sync Group…」が表示された場合は，バックアップが古いため，置き換えの際に未送信の編集を残せません．「Match Sync Group…」をクリックして，両方の端末IDを確認し，未送信の編集が何件あるかを確認します．0件なら「Match」が表示されます．「Discard and Match」で破棄した編集は復元できません．

AraratがこのMacで確認済みの変更をすべて検証できなかった場合は，バックアップを保管し，別のMacで最新の編集を確認してから続行してください．「Resume Replacement」が表示されていれば，このボタンで置き換えを再開できます．

受信が3秒続くと，Settings › Sync に「Receiving edits…」か「Waiting to send」と送信待ちの件数が表示されます．1,028件の試験で，公開までの時間は，残ったMacが同期済みなら試験時計で3.1秒，最新のチェックポイントを受け取っていなければ，未受信が最後の4件だけでも約3分でした．同期が始まるまで，さらに数分かかることがあります．上限の10万件近くで履歴をすべて確認すると，要求の頻度制限だけで計算上約5時間半かかります．実際の時間は状況によって変わります．

4台以上で毎日長時間使うと，リリースから30日を待たずに同期容量の上限に達することがあります．4,000タブで各Macが毎時120件を8時間送る試験では，1日で2台は1,920件，5台は4,800件増えました．このペースなら10万件に達するのは計算上，4台で27日目，5台で21日目です．また，5台では1日の書き込み枠50,000行のうち49,595行を使いました．この別の枠で先に送信が止まることもあります．Settings › Sync は同期容量の75%から警告を表示します．容量が尽きても編集は各Macに残ります．今後の更新で上限を引き上げる予定です．
