import AppKit
import AraratKit
import Testing
@testable import AraratUI

@Test @MainActor
func archiveExpiry() {
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 600, height: 420))
    let label = library.expiryLabel
    var status = WorkspaceSyncStatus()
    #expect(!status.showsArchiveExpiry)
    library.setOpen(true, sync: nil, windowID: "w")
    #expect(label.isHidden)
    status.active = true
    #expect(status.showsArchiveExpiry)
    status.restoredWriter = SyncRestoredWriter(device: Data(), pinsSurvived: false, removed: false)
    #expect(!status.showsArchiveExpiry)
    status.restoredWriter = nil
    status.setupAvailable = true
    #expect(!status.showsArchiveExpiry)
    for count: UInt64 in [0, 1, 2] {
        let value = SyncArchiveExpiry(withinWeek: count, otherProfiles: 0, nextWarningMs: nil, removed: 0)
        #expect(!library.displayExpiry(value, opening: true))
        library.layoutSubtreeIfNeeded()
        #expect(label.isHidden == (count == 0))
        if count > 0 {
            let noun = count == 1 ? "tab" : "tabs"
            #expect(label.stringValue == "\(count) \(noun) will be removed from Archive within 7 days. Restore a tab to keep it.")
            #expect(label.accessibilityLabel() == label.stringValue)
            #expect(label.frame.height > 0)
        }
    }
}

@Test @MainActor
func archiveRemoval() {
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 360, height: 420))
    let first = SyncArchiveExpiry(withinWeek: 0, otherProfiles: 0, nextWarningMs: nil, removed: 1)
    let more = SyncArchiveExpiry(withinWeek: 2, otherProfiles: 0, nextWarningMs: nil, removed: 2)
    let label = library.expiryLabel
    #expect(library.displayExpiry(first, opening: true))
    #expect(label.stringValue == "1 tab archived more than a year ago was removed.")
    #expect(!library.displayExpiry(more, opening: false))
    #expect(label.stringValue == "2 tabs will be removed from Archive within 7 days. Restore a tab to keep it.\n1 tab archived more than a year ago was removed.")
    library.layoutSubtreeIfNeeded()
    let needed = label.cell!.cellSize(forBounds: NSRect(x: 0, y: 0, width: label.frame.width, height: 1000))
    #expect(label.frame.height >= needed.height - 1)
    library.showDownloads()
    #expect(label.isHidden)
    library.showArchive()
    #expect(library.displayExpiry(more, opening: true))
    #expect(label.stringValue.hasSuffix("2 tabs archived more than a year ago were removed."))
    library.setOpen(false, sync: nil, windowID: "w")
    #expect(label.isHidden)
}

@Test @MainActor
func archiveExpiryInOtherProfiles() {
    let library = LibraryView(frame: NSRect(x: 0, y: 0, width: 360, height: 420))
    let label = library.expiryLabel
    let one = SyncArchiveExpiry(withinWeek: 0, otherProfiles: 1, nextWarningMs: nil, removed: 0)
    #expect(!library.displayExpiry(one, opening: true))
    #expect(label.stringValue == "1 tab in another profile will be removed from Archive within 7 days. Open or create a space in that profile to restore it.")
    let both = SyncArchiveExpiry(withinWeek: 1, otherProfiles: 2, nextWarningMs: nil, removed: 0)
    #expect(!library.displayExpiry(both, opening: false))
    #expect(label.stringValue == "1 tab will be removed from Archive within 7 days. Restore a tab to keep it.\n2 tabs in other profiles will be removed from Archive within 7 days. Open or create a space in those profiles to restore them.")
    library.layoutSubtreeIfNeeded()
    let needed = label.cell!.cellSize(forBounds: NSRect(x: 0, y: 0, width: label.frame.width, height: 1000))
    #expect(label.frame.height >= needed.height - 1)
}
