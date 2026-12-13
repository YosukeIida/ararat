# 外観と取り込みのデータモデル

[English](data-model.md) · [計画](plan.ja.md) · [システム全体のERD](../../docs/system-erd.ja.md)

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
    records |o..o{ journal : "kind, id"
    classDef ararat fill:#e0f2fe,stroke:#0369a1,color:#0c4a6e
    class records ararat
    class journal ararat
```

表と列の追加や変更はない．[storage.rs](../../core/ararat-core/src/storage.rs)は`records`をWITHOUT ROWIDで定義し，`records(body) WHERE kind = 'profile_binding'`に部分一意インデックス`profile_binding_id`を設ける．点線は変更履歴と削除済みかもしれないレコードの対応を示す．

## 項目と出典

[Record](../../core/ararat-core/src/model.rs)が保存形式を定める．[OnboardingModel.swift](../../macos/Sources/AraratUI/OnboardingModel.swift)は1回の取り込みの状態をメモリに保持する．

| 項目 | 出典 |
|---|---|
| スペース | `space`の`records.id`と`records.body`からID，`title`，`profile`，任意の`look`を得る．再取り込みの判定ではArcのスペースIDとプロファイルのディレクトリの両方を照合する． |
| 外観 | `look.colors`にはRGBと座標x，yを持つ点を1〜3個保存する．`opacity`，`grain`，`glass`，`appearance`でサイドバーを描く．リセットで`look`を消し，透明度55%，粒状感5%から編集を始める． |
| ワークスペース | `records.body`にタブ，フォルダー，プロファイル名と対応，ショートカット，経路規則を保存する．`journal.seq`が変更順を示す．履歴とパスワードは図の対象外のChromiumプロファイルに属する． |
| プレビューと選択 | Arcのファイルから名前とピン数を得る．一致するスペースがあれば初期選択からWorkspaceを外す．利用者が項目と既定ブラウザー変更の希望を選ぶ．古い検査結果は無視する． |
| 報告 | 今回の取り込みと`imported_rules`から6項目の件数を求める．Workspaceを選ばなければ集計を省く．0件を除く例外と各プロファイルの結果を加える．アプリ終了後に報告は残らない． |

## 外観の編集

[LookEditorModel.swift](../../macos/Sources/AraratUI/LookEditorModel.swift)はプレビューと保存済みの値を分けて扱う．ConfirmingはSQ-5で承認された手順である．

```mermaid
stateDiagram-v2
    [*] --> Editing : open space
    Editing --> Preview : begin gesture
    Preview --> Editing : dismiss and discard
    Preview --> Saving : release
    Editing --> Saving : preset or reset
    Editing --> Confirming : SQ-5 apply to all
    Confirming --> Editing : cancel
    Confirming --> Saving : confirm
    Saving --> Editing : save or restore failed space
    Editing --> [*] : close
```

## 取り込みと窓の表示

[OnboardingWindow.swift](../../macos/Sources/AraratUI/OnboardingWindow.swift)は処理中の窓を隠す．[ArcImport.swift](../../macos/Sources/Ararat/ArcImport.swift)は窓を閉じるまで同じコントローラーを使う．

```mermaid
stateDiagram-v2
    [*] --> Choices : either entry
    Choices --> Checking : import selected categories
    Checking --> Unavailable : missing app or invalid sidebar
    Unavailable --> Choices : retry discovery
    Unavailable --> Checking : retry files
    Unavailable --> [*] : start without import
    Choices --> [*] : close
    Checking --> DefaultChoice : validated
    DefaultChoice --> [*] : close
    DefaultChoice --> Running : set as default or not now
    Running --> Stopped : write failure
    Stopped --> Running : retry captured input
    Stopped --> [*] : close or start without import
    Running --> Report : complete or partial
    Report --> [*] : continue or close
```

```mermaid
stateDiagram-v2
    [*] --> Visible : start work
    Visible --> Hidden : close progress
    Hidden --> Visible : reopen during work
    Hidden --> Retained : finish or stop while hidden
    Retained --> Result : reopen from either entry
    Visible --> Result : finish or stop
    Result --> Visible : retry stopped write
    Result --> [*] : dismiss result
```
