# 設定画面の契約

[English](settings.md) · [設計](../plan.ja.md) · [データモデル](../data-model.ja.md)

実線の閉じた矢印は同期呼び出し，開いた矢印は非同期の開始，破線は結果を表す．明記した場合を除き設定画面ではタイムアウトを設けない．以下のSwiftファイルは`macos/Sources/AraratUI`にある．

## FR-001〜FR-003

SettingsWindow.swiftとSettingsModel.swiftが1つの履歴を管理する．検索結果は左列に表示し，矢印による選択は両端で止まる．Returnで行を表示し，取り込み可能な項目なら取り込みも始める．消えたスペースは一覧に戻す．Manage SpacesからはProfilesに戻る．テーマは通常の窓全体，Lookはサイドバーに適用する．Tabsで幅を173ptに戻せる．

SettingsGeneral.swiftは既定ブラウザとフォルダの選択をmacOSに委ねる．SettingsWindow.swiftからショートカットを変更し，ルールを順番に照合する．Little Windowには独自の送り先とグローバルショートカットがある．取り込みは[初回案内](../../006-look-import-onboarding/spec.ja.md)に続く．

```mermaid
sequenceDiagram
    participant UI as Settings
    participant OS as macOS
    participant Core as Workspace
    UI-)OS: Request default or choose folder
    OS-->>UI: Accepted value or cancellation
    UI->>OS: Register global shortcut
    OS-->>UI: Registered or refused
    UI->>Core: Apply setting or test URL
    Core-->>UI: Snapshot, first match, fallback or validation error
```

SettingsProfiles.swiftでは改名と削除を分ける．削除後もスペースを持つ通常のプロファイルが必要である．最後のスペースとプロファイル削除の完了に必要なスペースは削除できない．

```mermaid
sequenceDiagram
    participant UI as Profiles
    participant Host as Browser
    participant Core as Workspace
    UI-)Host: Load or choose engine for directory
    Host-->>UI: Choices, empty or error
    UI-)Host: Confirm deletion of unused profile
    Host->>Core: Check eligibility and record intent
    Core-->>Host: Revision or refusal
    alt Cannot proceed
        Host-->>UI: Explain restriction or wait for downloads
    else Ready
        Host-)Host: Close pages
        Host-->>UI: Refused close or deletion result
    end
```

## FR-004とFR-005

SettingsPrivacy.swiftではプロファイル，期間，種類を指定して消去する．種類が空ならClearを無効にする．SettingsWebsites.swiftでは翻訳，例外のリセット，データ削除を分ける．確認の既定は取消である．サイトデータの削除は登録可能ドメインに及ぶ．SettingsModel.swiftは完了時に結果の値を判定せず例外を再取得する．[SiteCleared](../mock/index.html#SiteCleared)は成功例を示す．

```mermaid
sequenceDiagram
    participant UI as Settings
    participant Host as Chromium profile
    UI-)Host: Apply defaults or edit origin override
    Host-->>UI: Refresh exceptions
    alt Cancel confirmation
        UI->>UI: Keep data
    else Confirm Clear
        UI-)Host: Remove domain data or selected browsing data
        Host-->>UI: Completion
        UI->>UI: Refresh site list or show browsing data error
    end
```

SettingsExtensions.swiftでは権限追加時にReviewを表示する．拒否すれば保留が続く．Manage Extensionには同じプロファイルのスペースが必要である．Removeは確認を求める．

```mermaid
sequenceDiagram
    participant UI as Extensions
    participant Host as Chromium profile
    UI-)Host: List by directory
    Host-->>UI: Installed, available or load error
    UI-)Host: Install once, approve permissions or remove
    alt Success
        Host-->>UI: Refresh list
    else Install failed
        Host-->>UI: Show error and enable retry
    end
```

SettingsPasswords.swiftでは保存済みの値を伏せる．ツールバーの戻る，Saved passwords，追加時のCancelは未保存の入力があれば確認を求める．Keep Editingで入力を保つ．Hideの確認は変更したパスワードだけが対象である．画面を離れるか窓を閉じると再施錠し，下書きを破棄する．ページの確認ではNot Nowで一覧を変えずに閉じられる．

```mermaid
sequenceDiagram
    participant UI as Passwords
    participant OS as macOS
    participant Host as Profile service
    UI-)OS: Unlock or request fresh Fill verification
    alt Refused
        OS-->>UI: Keep locked or retain previous switch value
    else Accepted
        OS-->>UI: Authorize request
        UI-)Host: Load list or change Fill
        Host-->>UI: Result or failure
    end
    Host-)UI: Offer page save or update
    UI-)Host: Approved save, edit or confirmed delete
    Host-->>UI: Refresh on success or show error
```

## FR-006〜FR-008

SyncSettingsPane.swiftで接続先を表示し，初回の統合前に確認を求める．ペアリングと削除の前に端末を識別する．取消時には参加側のコードを消す．復元したコピーは再確認を求める．通信と待機の上限は`macos/Sources/AraratKit/SyncPlatformAdapter.swift`による．

```mermaid
sequenceDiagram
    participant UI as Sync
    participant Adapter as Platform adapter
    participant Relay
    UI-)Adapter: Create, pair, recover or change devices
    Adapter-)Relay: URLSession request, 15 s timeout
    Note over Adapter: Wait at most 20 s for completion
    alt Refusal or timeout
        Adapter-->>UI: Report failure and retain local edits
    else Accepted
        Relay-->>Adapter: Group and device information
        Adapter-->>UI: Review first merge or refresh devices
    end
```

SettingsAbout.swiftでは更新できない場合もバージョンと謝辞を表示する．進捗はSparkleが管理し，Readyでのみ再起動を提示する．

```mermaid
sequenceDiagram
    participant UI as About
    participant Sparkle
    UI-)Sparkle: Check for updates
    alt Failure
        Sparkle-->>UI: Offer retry
    else No applicable release
        Sparkle-->>UI: Current or incompatible
    else Applicable release
        Sparkle-->>UI: Available, progress and ready
        UI-)Sparkle: Restart on request
    end
```
