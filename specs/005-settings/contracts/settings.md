# Settings interactions

[日本語](settings.ja.md) · [Plan](../plan.md) · [Model](../data-model.md)

Solid requests wait for a result. Open arrows start asynchronous work. Dashed arrows give results. Unless specified, the Settings UI imposes no timeout. The Swift files below live in `macos/Sources/AraratUI`.

## FR-001 to FR-003

SettingsWindow.swift and SettingsModel.swift keep one history. Search replaces the rail. Arrows stop at the ends. Return reveals the row and also starts import for an available import result. Opening a missing space resolves to Spaces. Manage Spaces returns to Profiles. Theme applies across regular windows. Look applies to the sidebar. Tabs resets width to 173 pt.

SettingsGeneral.swift delegates default browser and folder choices to macOS. SettingsWindow.swift dispatches shortcut changes and tests routes in order. Little Window uses its own destination and global shortcut. Import continues in [onboarding](../../006-look-import-onboarding/spec.md).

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

SettingsProfiles.swift distinguishes renaming from deleting. Deletion needs a remaining regular profile with a space. Block deletion of the last space and any space still needed for a pending profile deletion.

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

## FR-004 and FR-005

SettingsPrivacy.swift limits clearing to the selected profile, interval and categories. An empty selection disables Clear. SettingsWebsites.swift separates translation, exception reset and deletion. Cancel is the default. Site data removal covers the registrable domain. SettingsModel.swift refreshes exceptions on completion without inspecting the result flag. [SiteCleared](../mock/index.html#SiteCleared) illustrates a successful example only.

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

SettingsExtensions.swift offers Review for increased permissions. Declining leaves it pending. Manage Extension requires a space in that profile. Remove needs confirmation.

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

SettingsPasswords.swift masks saved entries. Toolbar Back, Saved passwords and Add’s Cancel ask about unsaved input. Keep Editing preserves it. Hide only concerns the changed password. Leaving the pane or closing locks and drops drafts. Page prompts permit Not Now without editing the list.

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

## FR-006 to FR-008

SyncSettingsPane.swift shows deployment details and requires first merge review. Check device identity before pairing or removal. Cancelling clears the joining code. A restored copy requires review. The request and wait limits come from `macos/Sources/AraratKit/SyncPlatformAdapter.swift`.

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

SettingsAbout.swift shows the version and credits even when updates are unavailable. Sparkle controls progress. Only Ready offers restart.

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
