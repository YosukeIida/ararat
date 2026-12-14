# 外観と取り込みの処理契約

[English](flow.md) · [計画](../plan.ja.md) · [データモデル](../data-model.ja.md)

syncは同期呼び出し，asyncはコールバックで完了する非同期呼び出しを示す．以下のSwiftの呼び出し元はタイムアウトを設定しない．各図に処理を進める応答とエラーを示す．

## FR-001〜003　外観

[LookEditorModel.swift](../../../macos/Sources/AraratUI/LookEditorModel.swift)はスペース順に個別の書き込みを依頼する．SQ-5では依頼前に確認する．編集対象が切り替わった後は以前の応答を無視する．

```mermaid
sequenceDiagram
    participant E as Editor
    participant S as Settings
    participant W as Workspace
    E->>S: sync preview during drag
    alt dismissed mid-drag or overwrite cancelled
        E->>S: sync discard preview or keep saved values
    else release, reset or confirmed overwrite
        loop each target space
            E-)W: async setSpaceLook with value or nil
            alt saved
                W-->>E: updated snapshot
            else failed
                W-->>E: error for this space
                E->>S: sync restore affected space and show error
            end
        end
    end
```

## FR-004〜006　取り込み元とワークスペース

[ArcImport.swift](../../../macos/Sources/Ararat/ArcImport.swift)は通常の入口で1つの窓を共有する．[ArcImportFiles.swift](../../../macos/Sources/AraratUI/ArcImportFiles.swift)はArcを読み取り専用で開く．読み取りの再試行はファイルを読み直し，書き込みの再試行は検査済みの入力を使う．Copy Detailsは理由をクリップボードに写す．

```mermaid
sequenceDiagram
    participant A as Ararat
    participant L as LaunchServices
    participant Q as Workspace queue
    participant F as Arc files
    A->>L: sync detect Arc at discovery and selection
    alt not installed
        L-->>A: hide entries or show error after discovery
    else installed
        A-)Q: async preview then recheck on Import
        Q->>F: sync read sidebar even for history only
        alt required file missing or invalid
            Q-->>A: reason and retry, suggest opening Arc if missing
        else valid
            Q->>F: sync read optional files
            Q-->>A: prepared data and unreadable file names
            A->>A: record default choice
            opt Workspace selected
                A-)Q: async import checked contents
                alt write fails
                    Q-->>A: stop without default request
                else saved
                    Q-->>A: counts and profile destinations
                end
            end
        end
    end
```

## FR-006〜008　結果

[OnboardingModel.swift](../../../macos/Sources/AraratUI/OnboardingModel.swift)は非表示中も処理を続ける．[ArcImport.swift](../../../macos/Sources/Ararat/ArcImport.swift)とこのモデルは，対応先のないプロファイルと登録後に使えなくなったプロファイルを区別する．拒否後は今回の処理でパスワードへのアクセスを再度求めない．

```mermaid
sequenceDiagram
    participant A as Ararat
    participant C as Chromium
    participant M as macOS
    loop selected profiles with destinations
        opt history selected
            A-)C: async import history
            C-->>A: counts, unreadable or unavailable store
        end
        opt passwords selected and no earlier denial
            A-)C: async import passwords
            opt access needed
                C->>M: request Keychain access during import
                M-->>C: allow or deny
            end
            C-->>A: counts, denial, unsupported, unreadable or unavailable
        end
    end
    A->>A: assemble report with skips and partial results
    opt requested and completed
        A-)M: async request http default once
        M-->>A: refusal or error leaves default unchanged
    end
    A->>A: show or retain result without waiting for macOS
```

キーチェーンへの矢印はChromiumの非同期処理内の依存関係を表す．Araratからキーチェーンだけのタイムアウトは指定できない．書き込みの停止時に変更がなければStart Without Import，変更の可能性があればCloseを表示する．
