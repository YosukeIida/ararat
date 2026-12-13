# Look and import contracts

[日本語](flow.ja.md) · [Plan](../plan.md) · [Model](../data-model.md)

Calls marked sync return inline. Async calls complete by callback. The Swift callers below set no deadline. Each diagram shows the response or error that advances the flow.

## FR-001–003 · Look

[LookEditorModel.swift](../../../macos/Sources/AraratUI/LookEditorModel.swift) submits separate writes in space order. SQ-5 adds confirmation before submission. A context change invalidates old replies.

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

## FR-004–006 · Discovery and workspace

[ArcImport.swift](../../../macos/Sources/Ararat/ArcImport.swift) shares a window across regular entries. [ArcImportFiles.swift](../../../macos/Sources/AraratUI/ArcImportFiles.swift) reads Arc without changing it. A source retry reads again. A write retry uses the checked input. Copy Details copies the reason to the pasteboard.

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

## FR-006–008 · Results

[OnboardingModel.swift](../../../macos/Sources/AraratUI/OnboardingModel.swift) finishes even when hidden. [ArcImport.swift](../../../macos/Sources/Ararat/ArcImport.swift) distinguishes a source with no matching profile from a registered destination that has become unavailable. A denial suppresses later password requests for this run.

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

The arrows for Keychain show the logical dependency within Chromium’s asynchronous operation. The interface exposes no separate Keychain timeout to Ararat. A stopped write offers Start Without Import when nothing arrived and Close when changes are possible.
