import Foundation
import AraratKit

struct ArcImportFiles: Sendable {
    let sidebar: String
    let windows: String?
    let keyBindings: String?
    let routing: String?
    let localState: String?
    let warnings: [String]

    init(data: OnboardingData) {
        sidebar = data.sidebar
        windows = data.windows
        keyBindings = data.keyBindings
        routing = data.routing
        localState = data.localState
        warnings = []
    }

    init(directory: URL) throws {
        var warnings: [String] = []
        func read(_ name: String) throws -> String {
            let bytes = try Data(contentsOf: directory.appendingPathComponent(name))
            guard let json = String(data: bytes, encoding: .utf8) else {
                throw ReadError(message: "The file is not UTF-8.")
            }
            return json
        }
        func optional(_ name: String) -> String? {
            do {
                return try read(name)
            } catch {
                if !Self.isMissing(error) {
                    warnings.append("\(name): \(error.localizedDescription)")
                }
                return nil
            }
        }
        let name = "StorableSidebar.json"
        do {
            sidebar = try read(name)
        } catch {
            let message = Self.isMissing(error) ? "\(name) was not found. Open Arc once, then try importing again." : "\(name): \(error.localizedDescription)"
            throw ReadError(message: message)
        }
        windows = optional("StorableWindows.json")
        keyBindings = optional("StorableKeyBindings.json")
        routing = optional("StorableLinkRouting.json")
        localState = optional("User Data/Local State")
        self.warnings = warnings
    }

    private static func isMissing(_ error: Error) -> Bool {
        let error = error as NSError
        return error.domain == NSCocoaErrorDomain && error.code == NSFileReadNoSuchFileError
    }

    struct ReadError: LocalizedError {
        let message: String
        var errorDescription: String? { message }
    }

    func preview() throws -> ImportResult {
        do {
            return try importArcSidebar(json: sidebar, windowsJson: windows, keyBindingsJson: keyBindings,
                                        linkRoutingJson: routing, ownerProfile: nil, localStateJson: localState)
        } catch CoreError.Import(let message) {
            throw ReadError(message: "StorableSidebar.json: \(message)")
        }
    }

    func apply(to store: WorkspaceStore, windowID: String, mode: ArcImportMode) throws -> ImportResult? {
        try store.importArcWorkspace(windowId: windowID, json: sidebar, windowsJson: windows,
                                     keyBindingsJson: keyBindings, linkRoutingJson: routing,
                                     ownerProfile: nil, localStateJson: localState, mode: mode)
    }
}


struct PreparedArcImport: Sendable {
    let syncActive: Bool
    let files: ArcImportFiles
    let preview: ImportResult
    let existingProfiles: [ArcFaviconProfile]
    let snapshot: WorkspaceSnapshot
}
