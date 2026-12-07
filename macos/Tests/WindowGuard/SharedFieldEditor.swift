@MainActor
public final class SharedFieldEditor {
    public static let settings = SharedFieldEditor()

    private var claimed = false
    private var waiters: [CheckedContinuation<Void, Never>] = []

    private init() {}

    public func withLock(_ edit: @MainActor () async throws -> Void) async rethrows {
        // Offscreen SwiftUI text fields share an editor even across Settings windows.
        if claimed {
            await withCheckedContinuation { waiters.append($0) }
        } else {
            claimed = true
        }
        defer {
            if waiters.isEmpty {
                claimed = false
            } else {
                waiters.removeFirst().resume()
            }
        }
        try await edit()
    }
}
