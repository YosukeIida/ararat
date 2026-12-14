import AppKit
import AraratEngineAPI
import AraratUI

extension Runtime {
    func settingsPasswordsTick(_ probe: SettingsCheckProbe, check: SettingsScreenCheck,
                               note: (String) -> Void, step: (Int) -> Void, end: (String, Bool) -> Void,
                               finish: () -> Void, capture: (String) -> Bool) {
        let fixtures = [
            (website: "https://calendar.example/", username: "calendar-user", password: "Fixture-calendar-123"),
            (website: "https://news.example/", username: "news-user", password: "Fixture-news-456"),
        ] + (1...10).map { (website: "https://sample\($0).example/", username: "sample", password: "Fixture-\($0)") }
        let target = fixtures[0]
        func hasMarker(_ id: String) -> Bool { probe.marker(id)?.isEmpty == false }

        guard probe.isVisible, probe.paneID == "passwords" else {
            note("waiting for the Passwords pane"); return
        }
        switch check.phase {
        case 2:
            guard probe.passwordsLocked, let profile = (root ?? self).settings?.passwordsProfile,
                  let handle = passwordsHandle(profile: profile) else {
                note("waiting for the locked pane and its profile"); return
            }
            step(3)
            handle.authenticate { ok in
                probe.refreshPasswordPreferences()
                check.report("fake_auth", ok && handle.showsFillAuthentication)
            }
        case 3:
            guard let authenticated = check.conditions["fake_auth"] else {
                note("waiting for mock authentication"); return
            }
            guard authenticated else { finish(); return }
            if check.conditions["fixtures"] == nil {
                guard !check.passwordSnapshotPending, let profile = (root ?? self).settings?.passwordsProfile,
                      let handle = passwordsHandle(profile: profile) else { return }
                check.passwordSnapshotPending = true
                note("waiting for the empty scratch password store")
                handle.snapshot { state, rows in
                    check.passwordSnapshotPending = false
                    guard state != .loading else { return }
                    let added = state == .ready && rows.isEmpty && fixtures.allSatisfy { fixture in
                        Array(fixture.password.utf16).withUnsafeBufferPointer {
                            guard let password = $0.baseAddress else { return false }
                            return handle.addWebsite(fixture.website, username: fixture.username,
                                                     password: password, length: UInt($0.count))
                        }
                    }
                    check.report("fixtures", added)
                }
                return
            }
            guard check.conditions["fixtures"] == true else { finish(); return }
            guard probe.passwordsLocked, hasMarker("passwords-unlock"), hasMarker("row-password-fill"),
                  !hasMarker("passwords-search"), !hasMarker("passwords-result") else {
                note("waiting for the locked list and Fill passwords row"); return
            }
            check.report("locked", true)
            guard capture("locked") else { end("capture", false); return }
            probe.unlockPasswords()
            step(4)
        case 4:
            guard probe.passwordWebsites?.sorted() == fixtures.map(\.website).sorted() else {
                note("waiting for all fixture sign-ins in the unlocked list"); return
            }
            probe.scrollDetail(to: 50)
            step(40)
        case 40:
            guard abs(probe.headerProgress - 0.5) < 0.05 else { return }
            guard capture("scrolled") else { end("capture", false); return }
            probe.scrollDetail(to: 0)
            step(41)
        case 41:
            guard probe.headerProgress < 0.05 else { return }
            check.report("header_fade", true)
            probe.searchPasswords("calendar")
            step(5)
        case 5:
            guard probe.passwordWebsites == [target.website], hasMarker("passwords-search"),
                  probe.markers(prefix: "passwords-result").filter({ !$0.frame.isEmpty }).count == 1,
                  hasMarker("row-password-fill"), !hasMarker("passwords-unlock") else {
                note("waiting for the filtered list to show just the calendar result"); return
            }
            check.report("search", true)
            guard capture("search") else { end("capture", false); return }
            probe.revealPassword(for: target.website)
            step(6)
        case 6:
            guard probe.isShowingRevealedPassword(for: target.website, matching: target.password),
                  hasMarker("passwords-revealed"), !hasMarker("passwords-search"), !hasMarker("passwords-result") else {
                note("waiting for the detail with the revealed fixture password"); return
            }
            check.report("detail", true)
            probe.editRevealedPasswordForCheck()
            probe.togglePasswordRevealForCheck()
            guard probe.passwordDiscardConfirmation, probe.passwordIsRevealed else {
                end("discard_password_edit", false); return
            }
            probe.discardPasswordEditForCheck()
            guard !probe.passwordDiscardConfirmation, !probe.passwordIsRevealed else {
                end("discard_password_edit", false); return
            }
            probe.togglePasswordRevealForCheck()
            step(7)
        case 7:
            guard probe.isShowingRevealedPassword(for: target.website, matching: target.password) else {
                note("waiting for the unchanged fixture password"); return
            }
            probe.togglePasswordRevealForCheck()
            step(8)
        case 8:
            guard !probe.passwordIsRevealed, hasMarker("passwords-hidden"),
                  !hasMarker("passwords-revealed") else { return }
            check.report("discard_password_edit", true)
            guard capture("detail") else { end("capture", false); return }
            probe.passwordDraftUsername = "fixture-draft"
            guard probe.pressSettingsBack() else { end("discard_prompt", false); return }
            step(9)
        case 9:
            guard let buttons = probe.passwordDiscardButtons() else { return }
            check.report("discard_prompt", true)
            guard capture("discard") else { end("capture", false); return }
            buttons.keep.performClick(nil)
            step(10)
        case 10:
            guard (root ?? self).settings?.window?.attachedSheet == nil else { return }
            guard hasMarker("passwords-hidden"), probe.passwordDraftUsername == "fixture-draft" else {
                end("keep_editing", false); return
            }
            check.report("keep_editing", true)
            guard probe.pressSettingsBack() else { end("filtered_back", false); return }
            step(11)
        case 11:
            guard let buttons = probe.passwordDiscardButtons() else { return }
            buttons.discard.performClick(nil)
            step(12)
        case 12:
            guard probe.passwordWebsites == [target.website], hasMarker("passwords-search"),
                  hasMarker("header-icon"), !hasMarker("passwords-hidden") else { return }
            check.report("filtered_back", probe.passwordDraftUsername.isEmpty)
            finish()
        default:
            break
        }
    }
}
