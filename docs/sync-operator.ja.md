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
