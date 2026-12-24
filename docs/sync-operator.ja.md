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

## 中継のエラーを調べる

Cloudflare のダッシュボードで `ararat-sync` Worker の **Observability** を開く．報告された時刻の前後で `event = "sync-relay-error"` を抽出する．ログには HTTP メソッド，経路のテンプレート，例外の型，診断情報が入る．中継は既知の SQLite エラーコードを記録し，自由形式の例外メッセージは省略する．JSON パーサー，ランタイムのバインディング，依存ライブラリの例外メッセージには入力値が入ることがある．このログに要求本文，鍵，ID，実際の URL は含まれない．

本番の設定では，障害の発生後に調査できるよう Workers Logs を有効にする．呼び出しログには要求 URL やヘッダーが入るため，無効のままにする．まれな障害も記録できるよう，サンプリング率は 100% にする．[Workers Logs の設定と呼び出しログの項目](https://developers.cloudflare.com/workers/observability/logs/workers-logs/)

`locations` がある場合は，先頭の `関数名 (ファイル名:行:列)` を使って，対応する Worker のビルドで発生箇所を確認する．

Workers Logs の保存期間は最大 7 日間である．Cloudflare はアカウント全体で取り込みと保存のデータ量を計測する．有料プランでは，それぞれの利用枠を超えた分に料金がかかる場合がある．[Workers Logs の上限](https://developers.cloudflare.com/workers/observability/logs/workers-logs/#limits)・[Cloudflare Observability の料金](https://developers.cloudflare.com/observability/pricing/)

## Macを使う方へ　同期の制限

Macを外すときや同期用の鍵を交換するときは，先に残す各Macの Settings › Sync で「Up to date」と表示されるまで待ってください．「Remove…」では鍵の交代と同時に新しいチェックポイントを作ります．「Confirm Writer Replacement」では，直近のチェックポイントに古い鍵の署名が残ることがあります．この場合，全台が「Up to date」でも，残った1台が履歴を検証して新しいチェックポイントを公開するまで，全台の送信が止まります．残すMacの少なくとも1台で，ネットワークに接続したままAraratを開いておいてください．復元したMacで「Review Workspace Merge」を終えても，送信は再開します．確認済みの最新のチェックポイントを再利用できるよう，鍵の交換が終わるまで編集を控えてください．編集は各Macに残り，その後に送信が再開します．

受信が3秒続くと，Settings › Sync に「Receiving edits…」か「Waiting to send」と送信待ちの件数が表示されます．1,028件の試験で，公開までの時間は，残ったMacが同期済みなら試験時計で3.1秒，最新のチェックポイントを受け取っていなければ，未受信が最後の4件だけでも約3分でした．同期が始まるまで，さらに数分かかることがあります．上限の10万件近くで履歴をすべて確認すると，要求の頻度制限だけで計算上約5時間半かかります．実際の時間は状況によって変わります．

4台以上で毎日長時間使うと，リリースから30日を待たずに同期容量の上限に達することがあります．4,000タブで各Macが毎時120件を8時間送る試験では，1日で2台は1,920件，5台は4,800件増えました．このペースなら10万件に達するのは計算上，4台で27日目，5台で21日目です．また，5台では1日の書き込み枠50,000行のうち49,595行を使いました．この別の枠で先に送信が止まることもあります．Settings › Sync は同期容量の75%から警告を表示します．容量が尽きても編集は各Macに残ります．今後の更新で上限を引き上げる予定です．
