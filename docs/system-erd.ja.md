# Ararat のシステム全体の ERD

内容が食い違うときは[英語版](system-erd.md)に従う．対象は `ararat-core` がワークスペースの SQLite データベースに作る永続テーブル19表51列である．最初の3表は[ワークスペースの保存処理](../core/ararat-core/src/storage.rs)が，残りの16表は[同期の保存処理](../core/ararat-core/src/sync/store.rs)が定義する．同期時に必要に応じて `sync_journal_cursor` を作成する．Chromium のプロファイルと同期の中継サーバーのデータベースは対象外である．

SQLite は `AUTOINCREMENT` の採番に使う内部テーブル `sqlite_sequence` も作成する．この表は19表に含めない．

## 図の読み方

機能ごとの計画には，その機能が読み書きする表を，属性行，引用符内の制約，該当する `classDef` 行と `class` 行を含めて写す．関連の両端の表を載せるときは線も写す．インデックスと表のオプションを併記する．`records.body` 内の値を参照するときは，[Record](../core/ararat-core/src/model.rs) でレコード種別と JSON のフィールドを確認する．

`sync_outbox` を写すときは，`blob` の注記にある表全体の `CHECK` 制約も写す．`name` と `blob` は両方を NULL にするか，両方に値を入れる．

`sync_clear.item` と `sync_selected.former` は，いずれも `kind = 'item'` の行の `records.id` に対応する．項目がすでに消えている場合もある．これらの対応は図をまたぐため，線を省略した．

| 記号 | 意味 |
| --- | --- |
| 青枠，`ararat` | Ararat の表．SQLite の物理名で示す． |
| 破線（`..`） | Ararat 内の論理的な対応．現在のレコードに対応する履歴は0件以上ある．削除すると現在の行が消えるため，履歴の `(kind, id)` に対応する現在の行は0件か1件である．SQLite の外部キー宣言はない． |
| 黄褐色の枠，`chromium`，接頭辞 `chromium_` | 今後 Chromium の表を追加するときに使う．図の ID を `chromium_<database>_<table>` とし，ラベルに物理名を表示する． |
| `profile_ref` と記した実線（`--`） | 今後，Ararat が Chromium のプロファイルを参照する処理を確認できたときに使う．このラベルに限り，Mermaid の通常の識別関係よりも，アプリによる参照という凡例の意味を優先する． |

今後 Chromium の表を追加するときは，次のクラスを使う．

```text
classDef chromium fill:#fef3c7,stroke:#b45309,color:#78350f
```

`PK` は主キーを構成する列を宣言順に，`UK` は単独で一意な列を示す．引用符内には保存する値の制約を記した．`INTEGER PRIMARY KEY` は rowid の別名で，必ず整数が入る．挿入時に NULL を渡すと SQLite が採番する．キーを1に制限する表には最大1行を保存できる．

`records`，`sync_log`，`sync_selected`，`sync_previous_local`，`sync_pair_anchor`，`sync_local_key` の6表に `WITHOUT ROWID` を指定する．ほかの表は rowid を使う．

## ワークスペースと変更履歴

```mermaid
erDiagram
    records {
        TEXT kind PK "NOT NULL"
        TEXT id PK "NOT NULL"
        TEXT body "NOT NULL"
    }
    journal {
        INTEGER seq PK "NOT NULL AUTOINCREMENT"
        TEXT kind "NOT NULL"
        TEXT id "NOT NULL"
        TEXT body "NULL"
    }
    profile_deletion_revision {
        INTEGER id PK "NOT NULL CHECK (id = 1)"
        INTEGER revision "NOT NULL"
    }
    records |o..o{ journal : "kind, id"
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class records ararat
    class journal ararat
    class profile_deletion_revision ararat
```

部分一意インデックス `profile_binding_id` の対象は `records(body) WHERE kind = 'profile_binding'` である．

| 表 | 列 | 意味 |
| --- | --- | --- |
| `records` | `kind` | 本体の読み取り方を決めるレコード種別 |
| `records` | `id` | 種別内のキー．`profile_binding` ではディレクトリ名 |
| `records` | `body` | 現在の値を表す JSON．`profile_binding` では論理プロファイル ID |
| `journal` | `seq` | 変更を記録した順序 |
| `journal` | `kind` | 変更したレコードの種別．同期対象の種別の一部を記録する． |
| `journal` | `id` | 変更したレコードの種別内のキー |
| `journal` | `body` | 書き込み時の値を表す JSON．削除時は SQL の NULL |
| `profile_deletion_revision` | `id` | 唯一の行を識別する値（1） |
| `profile_deletion_revision` | `revision` | プロファイル削除の開始（`Begin`），取り消し（`Cancel`），完了（`Finish`）の各段階で，変更を確定するたびに増える番号．古い番号に基づく書き込みを拒む． |

## 同期の設定と時刻

```mermaid
erDiagram
    direction LR
    sync_configuration {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        TEXT scope "NOT NULL"
        TEXT clock "NOT NULL"
        TEXT paused "NULL"
    }
    sync_time {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        BLOB sample "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_configuration ararat
    class sync_time ararat
```

| 表 | 列 | 意味 |
| --- | --- | --- |
| `sync_configuration` | `only_row` | 唯一の行を識別する値（1） |
| `sync_configuration` | `scope` | 同期グループ，世代，基点のダイジェスト，エポック，起点のハッシュ，端末を表す JSON |
| `sync_configuration` | `clock` | 最後に保存した同期時計の JSON（ミリ秒，カウンタ，端末） |
| `sync_configuration` | `paused` | 同期の一時停止理由．一時停止の記録がなければ NULL |
| `sync_time` | `only_row` | 唯一の行を識別する値（1） |
| `sync_time` | `sample` | 中継サーバーの時刻（ミリ秒）と，その時点の端末の起動 ID と単調時計の値を表す JSON |

## 送信待ちの編集

```mermaid
erDiagram
    sync_outbox {
        INTEGER ordinal PK "NOT NULL AUTOINCREMENT"
        BLOB intent "NOT NULL"
        TEXT status "NOT NULL DEFAULT 'queued'"
        BLOB name "NULL"
        BLOB blob "NULL CHECK ((name IS NULL) = (blob IS NULL))"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_outbox ararat
```

| 表 | 列 | 意味 |
| --- | --- | --- |
| `sync_outbox` | `ordinal` | 送信順．番号の小さいものから送る |
| `sync_outbox` | `intent` | 送信待ちの編集を一括して格納した JSON 配列 |
| `sync_outbox` | `status` | 送信状態（`queued`，`sealed`，`uncertain`，`accepted`，`oversized`，`blocked`） |
| `sync_outbox` | `name` | 暗号化したオブジェクトのヘッダーにある名前．暗号化前は NULL |
| `sync_outbox` | `blob` | 送信と再送に使う暗号化済みのバイト列．暗号化前は NULL |

## ログとチェックポイント

```mermaid
erDiagram
    direction LR
    sync_log {
        BLOB coordinate PK "NOT NULL"
        BLOB digest "NOT NULL"
        BLOB payload "NOT NULL"
        BLOB raw "NOT NULL"
    }
    sync_journal_cursor {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        INTEGER seq "NOT NULL"
    }
    sync_checkpoint {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        BLOB checkpoint "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_log ararat
    class sync_journal_cursor ararat
    class sync_checkpoint ararat
```

| 表 | 列 | 意味 |
| --- | --- | --- |
| `sync_log` | `coordinate` | エポック，端末，連番を順に並べた48バイトのキー |
| `sync_log` | `digest` | この位置にあるバッチのダイジェスト |
| `sync_log` | `payload` | 同期状態の再構築に使う符号化済みのログ |
| `sync_log` | `raw` | 元のバッチのバイト列．同期状態の適用時に取得できなければ空 |
| `sync_journal_cursor` | `only_row` | 唯一の行を識別する値（1） |
| `sync_journal_cursor` | `seq` | 検証済みのレコードを反映した時点でjournalに割り当てた最後の番号．未採番なら0 |
| `sync_checkpoint` | `only_row` | 唯一の行を識別する値（1） |
| `sync_checkpoint` | `checkpoint` | ログ再生の起点を表す JSON．エポック，チェックポイントのハッシュ，時計，各ストリームの末尾を順に格納する |

## 書き込み端末とペアリング

```mermaid
erDiagram
    direction LR
    sync_anchor {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        BLOB pins "NOT NULL"
    }
    sync_fence {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        TEXT reason "NOT NULL"
    }
    sync_pair_anchor {
        BLOB rendezvous PK "NOT NULL"
        BLOB device "NOT NULL"
        BLOB target "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_anchor ararat
    class sync_fence ararat
    class sync_pair_anchor ararat
```

| 表 | 列 | 意味 |
| --- | --- | --- |
| `sync_anchor` | `only_row` | 唯一の行を識別する値（1） |
| `sync_anchor` | `pins` | 別の保存先と照合する JSON．グループ，エポック，メンバー一覧の版番号とハッシュ，基点，各ストリームの末尾，書き込み端末の ID と世代を保持する |
| `sync_fence` | `only_row` | 唯一の行を識別する値（1） |
| `sync_fence` | `reason` | 現在の書き込み端末の同期を禁止した理由 |
| `sync_pair_anchor` | `rendezvous` | ペアリングの招待 ID |
| `sync_pair_anchor` | `device` | 参加候補端末の署名公開鍵のダイジェスト |
| `sync_pair_anchor` | `target` | 招待と端末に対応付けて固定した参加先の情報を符号化したもの |

## アーカイブの一括削除

```mermaid
erDiagram
    direction LR
    sync_clear {
        INTEGER ordinal PK "NOT NULL"
        TEXT item UK "NOT NULL"
    }
    sync_clear_cursor {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        INTEGER verified "NOT NULL"
        INTEGER staged "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_clear ararat
    class sync_clear_cursor ararat
```

| 表 | 列 | 意味 |
| --- | --- | --- |
| `sync_clear` | `ordinal` | 一括削除の開始時に確定した一覧での順番 |
| `sync_clear` | `item` | 削除対象のアーカイブ項目の ID |
| `sync_clear_cursor` | `only_row` | 唯一の行を識別する値（1） |
| `sync_clear_cursor` | `verified` | 同期で削除を確認した範囲の末尾の番号．初期値は0 |
| `sync_clear_cursor` | `staged` | 削除処理を準備した範囲の末尾の番号．初期値は0 |

## ページの復元と端末内の退避データ

```mermaid
erDiagram
    sync_selected {
        TEXT former PK "NOT NULL"
        BLOB page "NOT NULL"
    }
    sync_previous_local {
        BLOB revision PK "NOT NULL"
        BLOB records "NOT NULL"
        BLOB intents "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_selected ararat
    class sync_previous_local ararat
```

| 表 | 列 | 意味 |
| --- | --- | --- |
| `sync_selected` | `former` | 選択中だったページの元の項目 ID |
| `sync_selected` | `page` | ページが消えたときに復元するため，項目本体（`Item`）とウィンドウ ID の一覧を保存した JSON |
| `sync_previous_local` | `revision` | 置き換えを識別する承認またはメンバー一覧のダイジェスト |
| `sync_previous_local` | `records` | 置き換え前の端末の `records` 全行を保存した JSON |
| `sync_previous_local` | `intents` | 置き換え前の送信待ちの編集をバイト列のまま送信順に並べた JSON 配列 |

## 初回の送信

```mermaid
erDiagram
    direction LR
    sync_initial_publish {
        INTEGER only_row PK "NOT NULL CHECK (only_row = 1)"
        BLOB body "NOT NULL"
    }
    sync_initial_edit {
        INTEGER ordinal PK "NOT NULL"
        BLOB body "NOT NULL"
    }
    sync_local_key {
        TEXT kind PK "NOT NULL"
        TEXT id PK "NOT NULL"
    }
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class sync_initial_publish ararat
    class sync_initial_edit ararat
    class sync_local_key ararat
```

| 表 | 列 | 意味 |
| --- | --- | --- |
| `sync_initial_publish` | `only_row` | 唯一の行を識別する値（1） |
| `sync_initial_publish` | `body` | 初回送信の再開に使う JSON．プレビュー，選択内容，リース，進捗，バックアップ先などを保持する |
| `sync_initial_edit` | `ordinal` | 初回送信中に加えた編集の再生順 |
| `sync_initial_edit` | `body` | 統合したワークスペースを適用するときにキーを割り当て直す編集の JSON 配列 |
| `sync_local_key` | `kind` | この ID を送信対象から外すために記録した同期キーの種別 |
| `sync_local_key` | `id` | 初回の統合時か，未対応のリンク先の編集時期を判定できない場合に端末内に残すID |
