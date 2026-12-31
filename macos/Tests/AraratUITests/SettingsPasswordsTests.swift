import AppKit
import AraratEngineAPI
import AraratKit
import Testing
@testable import AraratUI

private final class PasswordRow: NSObject, ARPasswordRowAPI {
    let rowID: String
    let website: String
    let username: String

    init(_ rowID: String, _ website: String, _ username: String) {
        self.rowID = rowID
        self.website = website
        self.username = username
    }
}

@MainActor
private final class PasswordsFixture: NSObject, ARPasswordsAPI {
    var enabled = true
    var offersToSave = true
    var showsFillAuthentication = true
    var authenticatesBeforeFilling = false
    let checkUsesFakeAuthentication = false
    let checkHadBiometricsAvailable = false
    var invalidated = false
    var cancellations = 0
    var auth: ((Bool) -> Void)?
    var snapshots: [(ARPasswordsState, [any ARPasswordRowAPI]) -> Void] = []
    var changed: (() -> Void)?
    var reveal: ((UnsafePointer<unichar>?, UInt) -> Void)?
    var added: (website: String, username: String, length: UInt)?
    var edited: (rowID: String, username: String, length: UInt)?
    var fillRequest: (enabled: Bool, reply: (Bool) -> Void)?

    func setManagerEnabled(_ enabled: Bool) -> Bool { self.enabled = enabled; return true }
    func setAuthenticatesBeforeFilling(_ enabled: Bool, completion: @escaping @MainActor @Sendable (Bool) -> Void) {
        fillRequest = (enabled, completion)
    }
    func finishFillAuthentication(_ success: Bool) {
        guard let request = fillRequest else { return }
        fillRequest = nil
        if success { authenticatesBeforeFilling = request.enabled }
        request.reply(success)
    }
    func authenticate(_ completion: @escaping @MainActor @Sendable (Bool) -> Void) { auth = completion }
    func cancelAuthentication() { cancellations += 1; fillRequest = nil }
    func snapshot(_ completion: @escaping @MainActor @Sendable (ARPasswordsState, [any ARPasswordRowAPI]) -> Void) {
        snapshots.append(completion)
    }
    func setChangedHandler(_ handler: (@MainActor @Sendable () -> Void)?) { changed = handler }
    func addWebsite(_ website: String, username: String, password: UnsafePointer<unichar>, length: UInt) -> Bool {
        added = (website, username, length)
        return true
    }
    func editRow(_ rowID: String, username: String, password: UnsafePointer<unichar>?, length: UInt) -> Bool {
        edited = (rowID, username, length)
        return true
    }
    func deleteRow(_ rowID: String) -> Bool { false }
    func revealRow(_ rowID: String, completion: @escaping @MainActor @Sendable (UnsafePointer<unichar>?, UInt) -> Void) { reveal = completion }
    func checkWriteArcFixture(_ path: String) -> Bool { false }
    func importArcPasswords(from path: String, completion: @escaping @MainActor @Sendable (ARArcPasswordImportStatus, ARArcPasswordImportCounts) -> Void) {
        completion(.storeUnavailable, ARArcPasswordImportCounts())
    }
    func invalidate() { invalidated = true }
}

@Suite @MainActor
struct SettingsPasswordsTests {
    @Test(arguments: ["site", "user", "password"])
    func backAndCancelProtectEachAddField(field: String) {
        let (settings, engine) = unlockedSettings()
        let passwords = settings.passwords
        passwords.add()
        if field == "site" { passwords.website = "https://sample.test" }
        if field == "user" { passwords.username = "Sam" }
        if field == "password" { passwords.input.objectValue = "fixture" as NSString }
        settings.go(-1)
        #expect(passwords.confirmDiscardChanges)
        passwords.confirmDiscardChanges = false
        #expect(passwords.page == .add)
        passwords.backToList()
        #expect(passwords.confirmDiscardChanges)
        #expect(engine.added == nil)
        passwords.configure(profile: "Other", openWebsite: { _ in }) { $0(PasswordsFixture()) }
        #expect(!passwords.confirmDiscardChanges)
        #expect(passwords.state == .locked)
        #expect(passwords.input.stringValue.isEmpty && passwords.username.isEmpty && passwords.website.isEmpty)
    }

    @Test(arguments: [true, false])
    func saveConsumesEditorAndCutsOffPreviousForwardPage(add: Bool) {
        let (settings, engine) = unlockedSettings()
        let passwords = settings.passwords
        settings.navigate(.general)
        settings.go(-1)
        passwords.unlock()
        engine.auth?(true)
        engine.snapshots.last?(.ready, [PasswordRow("1", "https://calendar.test", "Sam")])
        if add {
            passwords.add()
            passwords.website = "https://sample.test"
            passwords.input.objectValue = "fixture" as NSString
            passwords.write()
            #expect(engine.added != nil)
        } else {
            passwords.detail(passwords.rows[0])
            passwords.username = "Alex"
            settings.go(-1)
            #expect(passwords.confirmDiscardChanges)
            passwords.confirmDiscardChanges = false
            #expect(passwords.username == "Alex")
            passwords.saveDetail()
            #expect(engine.edited?.username == "Alex")
        }
        #expect(passwords.page == .list)
        settings.go(1)
        #expect(settings.page == .passwords)
        settings.go(-1)
        #expect(settings.page == .spaces)
        #expect(passwords.state == .locked)
    }

    @Test func backProtectsRevealedEditSeparatelyFromHide() {
        let (settings, engine) = unlockedSettings()
        let passwords = settings.passwords
        passwords.detail(passwords.rows[0])
        passwords.toggleReveal()
        Array("fixture".utf16).withUnsafeBufferPointer { engine.reveal?($0.baseAddress, UInt($0.count)) }
        passwords.revealed.objectValue = "edited" as NSString
        passwords.passwordDidChange()
        settings.go(-1)
        #expect(passwords.confirmDiscardChanges)
        #expect(!passwords.confirmDiscardPassword)
        passwords.confirmDiscardChanges = false
        #expect(passwords.revealed.stringValue == "edited")
        passwords.backToList()
        #expect(passwords.confirmDiscardChanges)
        passwords.list()
        #expect(passwords.revealed.stringValue.isEmpty)
        #expect(passwords.state == .ready)
    }

    private func unlockedSettings() -> (SettingsModel, PasswordsFixture) {
        let adapter = WorkspaceAdapter(windowID: "password-navigation")
        let settings = SettingsModel(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []),
            adapter: adapter, publish: { _ in }, resetWidth: {},
            keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
        let engine = PasswordsFixture()
        settings.navigate(.passwords)
        settings.passwords.configure(profile: "Default", openWebsite: { _ in }) { $0(engine) }
        settings.passwords.unlock()
        engine.auth?(true)
        engine.snapshots.last?(.ready, [PasswordRow("1", "https://calendar.test", "Sam")])
        return (settings, engine)
    }

    @Test func backRestoresFilteredListThenLocksWhenLeaving() {
        let (settings, engine) = unlockedSettings()
        let passwords = settings.passwords
        passwords.query = "cal"
        passwords.detail(passwords.rows[0])
        passwords.toggleReveal()
        settings.go(-1)
        #expect(settings.page == .passwords)
        #expect(passwords.page == .list)
        #expect(passwords.filtered.count == 1)
        #expect(passwords.query == "cal")
        engine.reveal?(nil, 0)
        #expect(passwords.error == nil)
        #expect(!passwords.busy)
        settings.go(-1)
        #expect(settings.page == .spaces)
        #expect(passwords.state == .locked)
        settings.go(1)
        #expect(passwords.page == .list)
        #expect(passwords.state == .locked)
    }

    @Test func backFromBlankAddRestoresEmptyList() {
        let (settings, engine) = unlockedSettings()
        engine.changed?()
        engine.snapshots.last?(.ready, [])
        settings.passwords.add()
        settings.go(-1)
        #expect(settings.page == .passwords)
        #expect(settings.passwords.page == .list)
        #expect(settings.passwords.state == .empty)
    }

    @Test func authenticationGatesSnapshotsAndSearchMatchesWebsiteAndUserName() {
        let model = SettingsPasswordsModel()
        let engine = PasswordsFixture()
        model.configure(profile: "Default", openWebsite: { _ in }) { $0(engine) }

        #expect(model.state == .locked)
        #expect(engine.snapshots.isEmpty)
        model.unlock()
        engine.auth?(false)
        #expect(model.error?.contains("set one in System Settings") == true)
        #expect(model.state == .locked)
        #expect(engine.snapshots.isEmpty)
        model.unlock()
        engine.auth?(true)
        #expect(model.state == .loading)

        engine.snapshots.last?(.loading, [])
        #expect(model.state == .loading)
        engine.changed?()
        engine.snapshots.last?(.failed, [])
        #expect(model.state == .failed)
        engine.changed?()
        engine.snapshots.last?(.ready, [])
        #expect(model.state == .empty)

        engine.changed?()
        engine.snapshots.last?(.ready, [
            PasswordRow("1", "https://calendar.test", "Sam"),
            PasswordRow("2", "https://news.test", "Alex"),
        ])
        #expect(model.state == .ready)
        model.query = " CALENDAR "
        #expect(model.filtered.map(\.rowID) == ["1"])
        model.query = "alex"
        #expect(model.filtered.map(\.rowID) == ["2"])
        model.query = "unmatched"
        #expect(model.filtered.isEmpty)
    }

    @Test func retargetAndCloseDiscardLoadsAuthenticationAndSnapshots() throws {
        _ = NSApplication.shared
        let adapter = WorkspaceAdapter(windowID: "settings-password-tests")
        let model = SettingsModel(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []),
            adapter: adapter, publish: { _ in }, resetWidth: {},
            keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
        let controller = SettingsWindowController(model: model, orderWindowFront: { _ in Issue.record("Unexpected window ordering") })
        let window = try #require(controller.window)
        var firstLoad: (((any ARPasswordsAPI)?) -> Void)?
        controller.configurePasswords(profile: "First") { firstLoad = $0 }
        let current = PasswordsFixture()
        controller.configurePasswords(profile: "Second") { $0(current) }
        firstLoad?(PasswordsFixture())
        controller.prepare(shownSpaceID: nil, page: .passwords)
        #expect(controller.isShowingPasswords())
        #expect(model.passwords.handle === current)
        model.passwords.setManagerEnabled(false)
        #expect(!current.enabled)

        model.passwords.unlock()
        let third = PasswordsFixture()
        controller.configurePasswords(profile: "Third") { $0(third) }
        current.auth?(true)
        #expect(current.invalidated)
        #expect(current.snapshots.isEmpty)
        #expect(model.passwords.state == .locked)

        model.passwords.unlock()
        third.auth?(true)
        #expect(third.snapshots.count == 1)
        NotificationCenter.default.post(name: NSWindow.willCloseNotification, object: window)
        third.snapshots.last?(.ready, [PasswordRow("3", "https://late.test", "Pat")])
        #expect(third.invalidated)
        #expect(model.passwords.state == .locked)
        #expect(model.passwords.rows.isEmpty)
        #expect(controller.passwordsProfile == nil)
        controller.configurePasswords(profile: nil) { _ in Issue.record("Unexpected profile load") }
        #expect(model.passwords.state == .failed)
    }

    @Test func ignoresOutOfOrderSnapshotsAndClearsTheAppKitReveal() throws {
        _ = NSApplication.shared
        let model = SettingsPasswordsModel()
        let engine = PasswordsFixture()
        let row = PasswordRow("1", "https://calendar.test", "Sam")
        model.configure(profile: "Default", openWebsite: { _ in }) { $0(engine) }
        model.unlock()
        engine.auth?(true)
        engine.changed?()
        engine.snapshots.last?(.ready, [row])
        engine.snapshots.first?(.failed, [])
        #expect(model.state == .ready)

        model.detail(row)
        model.toggleReveal()
        let text = Array("fixture".utf16)
        let reply = try #require(engine.reveal)
        text.withUnsafeBufferPointer { reply($0.baseAddress, UInt($0.count)) }
        #expect(model.showingPassword)
        #expect(model.revealed.stringValue == "fixture")
        let editor = try #require(model.revealed.cell?.fieldEditor(for: model.revealed))
        #expect(editor.writingToolsBehavior == .none)
        model.lock()
        #expect(!model.showingPassword)
        #expect(model.revealed.stringValue.isEmpty)

        text.withUnsafeBufferPointer { reply($0.baseAddress, UInt($0.count)) }
        #expect(!model.showingPassword)
        #expect(model.revealed.stringValue.isEmpty)
    }

    @Test func addClearsTheSecureFieldAfterWriting() {
        _ = NSApplication.shared
        let model = SettingsPasswordsModel()
        let engine = PasswordsFixture()
        model.configure(profile: "Default", openWebsite: { _ in }) { $0(engine) }
        model.unlock()
        engine.auth?(true)
        engine.snapshots.last?(.ready, [])
        model.add()
        model.website = "https://example.test"
        model.username = "Sam"
        model.input.stringValue = "fixture"
        model.write()
        #expect(engine.added?.website == "https://example.test")
        #expect(engine.added?.username == "Sam")
        #expect(engine.added?.length == 7)
        #expect(model.input.stringValue.isEmpty)
        #expect(model.page == .list)
    }

    @Test func changingFillAuthenticationWaitsForSuccessAndDropsCancelledReplies() throws {
        let model = SettingsPasswordsModel()
        let engine = PasswordsFixture()
        model.configure(profile: "Default", openWebsite: { _ in }) { $0(engine) }

        model.setAuthenticatesBeforeFilling(true)
        #expect(engine.fillRequest?.enabled == true)
        #expect(!model.authenticatesBeforeFilling)
        engine.finishFillAuthentication(false)
        #expect(!model.authenticatesBeforeFilling)

        model.setAuthenticatesBeforeFilling(true)
        engine.finishFillAuthentication(true)
        #expect(model.authenticatesBeforeFilling)

        model.setAuthenticatesBeforeFilling(false)
        let staleReply = try #require(engine.fillRequest?.reply)
        model.lock()
        #expect(engine.fillRequest == nil)
        #expect(model.authenticatesBeforeFilling)

        model.setAuthenticatesBeforeFilling(false)
        staleReply(false)
        #expect(model.busy)
        #expect(model.error == nil)
        #expect(model.authenticatesBeforeFilling)
        engine.finishFillAuthentication(true)
        #expect(!model.authenticatesBeforeFilling)
    }

    @Test func quittingCancelsAPendingUnlockAndKeepsPasswordsLocked() {
        let model = SettingsPasswordsModel()
        let engine = PasswordsFixture()
        model.configure(profile: "Default", openWebsite: { _ in }) { $0(engine) }
        model.unlock()
        let late = engine.auth
        let before = engine.cancellations
        model.cancelAuthentication()
        #expect(engine.cancellations == before + 1)
        #expect(!model.busy)
        late?(true)
        #expect(model.state == .locked)
        #expect(engine.snapshots.isEmpty)

        model.unlock()
        engine.auth?(true)
        #expect(engine.snapshots.count == 1)
    }

    @Test func quittingCancelsAPendingRevealAndKeepsTheEdit() throws {
        _ = NSApplication.shared
        let model = SettingsPasswordsModel()
        let engine = PasswordsFixture()
        let row = PasswordRow("1", "https://calendar.test", "Sam")
        model.configure(profile: "Default", openWebsite: { _ in }) { $0(engine) }
        model.unlock()
        engine.auth?(true)
        engine.snapshots.last?(.ready, [row])
        model.detail(row)
        model.username = "Pat"
        let before = engine.cancellations
        model.cancelAuthentication()
        #expect(engine.cancellations == before)

        model.toggleReveal()
        let late = try #require(engine.reveal)
        model.cancelAuthentication()
        #expect(engine.cancellations == before + 1)
        #expect(!model.busy)
        Array("fixture".utf16).withUnsafeBufferPointer { late($0.baseAddress, UInt($0.count)) }
        #expect(!model.showingPassword)
        #expect(model.revealed.stringValue.isEmpty)
        #expect(model.page == .detail)
        #expect(model.username == "Pat")
    }

    @Test func fillAuthenticationRowFollowsBiometricAvailability() throws {
        _ = NSApplication.shared
        let adapter = WorkspaceAdapter(windowID: "settings-password-visibility")
        let model = SettingsModel(snapshot: WorkspaceSnapshot(archive: [], shownSpaceId: nil, selectedId: nil, spaces: []),
            adapter: adapter, publish: { _ in }, resetWidth: {},
            keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
        let controller = SettingsWindowController(model: model, orderWindowFront: { _ in Issue.record("Unexpected window ordering") })
        let probe = try #require(controller.checkProbe())
        let marker = SettingsModel.rowMarker("password-fill")
        controller.prepare(shownSpaceID: nil, page: .passwords)

        let unavailable = PasswordsFixture()
        unavailable.showsFillAuthentication = false
        controller.configurePasswords(profile: "Hidden") { $0(unavailable) }
        probe.layout()
        #expect(probe.marker(marker) == nil)
        #expect(!SettingsRegistry.rows(model).contains { $0.id == "password-fill" })
        model.passwords.setAuthenticatesBeforeFilling(true)
        #expect(unavailable.fillRequest == nil)

        controller.configurePasswords(profile: "Shown") { $0(PasswordsFixture()) }
        probe.layout()
        #expect(probe.marker(marker) != nil)
        #expect(SettingsRegistry.rows(model).contains { $0.id == "password-fill" })
    }

    @Test func inlineEditsUseTheRevealedFieldAndClearItAfterSaving() throws {
        _ = NSApplication.shared
        let model = SettingsPasswordsModel()
        let engine = PasswordsFixture()
        let row = PasswordRow("1", "https://calendar.test", "Sam")
        model.configure(profile: "Default", openWebsite: { _ in }) { $0(engine) }
        model.unlock()
        engine.auth?(true)
        engine.snapshots.last?(.ready, [row])
        model.detail(row)
        #expect(model.username == "Sam")
        #expect(!model.canSaveDetail)

        model.toggleReveal()
        let text = Array("fixture".utf16)
        let reveal = try #require(engine.reveal)
        text.withUnsafeBufferPointer { reveal($0.baseAddress, UInt($0.count)) }
        #expect(model.revealed.isEditable)
        #expect(model.revealed.isSelectable)
        model.toggleReveal()
        #expect(model.revealed.stringValue.isEmpty)

        model.toggleReveal()
        let secondReveal = try #require(engine.reveal)
        text.withUnsafeBufferPointer { secondReveal($0.baseAddress, UInt($0.count)) }
        model.revealed.objectValue = "changed-password" as NSString
        model.passwordDidChange()
        model.username = "Pat"
        model.saveDetail()
        #expect(engine.edited?.rowID == row.rowID)
        #expect(engine.edited?.username == "Pat")
        #expect(engine.edited?.length == 16)
        #expect(!model.showingPassword)
        #expect(model.revealed.stringValue.isEmpty)
    }

    @Test func hidingADirtyPasswordRequiresAnExplicitDiscard() throws {
        _ = NSApplication.shared
        let model = SettingsPasswordsModel()
        let engine = PasswordsFixture()
        let row = PasswordRow("1", "https://calendar.test", "Sam")
        model.configure(profile: "Default", openWebsite: { _ in }) { $0(engine) }
        model.unlock()
        engine.auth?(true)
        engine.snapshots.last?(.ready, [row])
        model.detail(row)
        func editAndHide() throws {
            model.toggleReveal()
            let reveal = try #require(engine.reveal)
            Array("fixture".utf16).withUnsafeBufferPointer {
                reveal($0.baseAddress, UInt($0.count))
            }
            model.passwordDidChange()
            model.toggleReveal()
        }
        try editAndHide()
        #expect(model.confirmDiscardPassword)
        model.confirmDiscardPassword = false
        #expect(model.showingPassword && model.passwordChanged)
        model.username = "Pat"
        model.toggleReveal()
        model.discardPasswordEdit()
        #expect(!model.confirmDiscardPassword && !model.showingPassword && !model.passwordChanged)
        let clearedAfterDiscard = model.revealed.stringValue.isEmpty
        #expect(clearedAfterDiscard)
        #expect(model.username == "Pat" && model.canSaveDetail)
        #expect(engine.edited == nil)
        try editAndHide()
        model.lock()
        #expect(!model.confirmDiscardPassword && !model.showingPassword)
        let clearedAfterLock = model.revealed.stringValue.isEmpty
        #expect(clearedAfterLock)
    }
}
