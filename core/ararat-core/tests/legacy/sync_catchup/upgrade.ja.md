# DB版9からの更新をテストする

リポジトリのルートで次のコマンドを実行する．テスト用のデータベース3個，中継サーバーの応答，独立した検証位置を新しいディレクトリに保存する．1回目はリリース版（edbbc72f）のコードでデータベースに書き込み，2回目は現在のコードで各データベースのコピーを読み込む．2回とも Cargo の出力先は同じである．中継サーバーも Keychain も必要ない．

```sh
set -eu
mkdir -p .scratch
work=$(mktemp -d "$PWD/.scratch/upgrade.XXXXXX")
export UPGRADE_DIR="$work" CARGO_TARGET_DIR="$PWD/core/target"
git archive edbbc72f core macos/Sources/AraratHarness/Fixtures/arc-sidebar-synthetic.json | tar -xf - -C "$work"
tests=core/ararat-core/tests
cp "$tests/sync_catchup/upgrade.rs" "$work/$tests/sync_catchup/"
printf '\n#[path = "sync_catchup/upgrade.rs"]\nmod upgrade;\n' >> "$work/$tests/sync_catchup.rs"
for manifest in "$work/core/Cargo.toml" core/Cargo.toml
do
    cargo test --locked --release --manifest-path "$manifest" -p ararat-core --test sync_catchup \
        upgrade::retired_checkpoint_from_version_nine -- --ignored --exact --nocapture
done
```

最初の2例では，チェックポイントを作成した端末の交換後に，それぞれ300件と1,500件のログを保存する．3例目では，300件を保存した後，交換後の端末からさらに1件を受信する．いずれの例でもデータベースを2回開き直す．空のログでも暗号化した本文は1件あたり少なくとも1,024バイトある．このため，件数の上限である1,024件を超える例だけで，データベースと中継サーバーのオーバーヘッドを除いても1 MiBを超える．
