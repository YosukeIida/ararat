import AppKit
import AraratEngineAPI
import ObjectiveC.runtime
import Testing
@testable import AraratKit

@MainActor private final class MediaHost: NSObject {
    var rows: [[String: Any]] = []
    var commands: [String] = []

    @objc func mediaSessions() -> [[String: Any]] { rows }

    @objc(performMediaAction:liveId:generation:)
    func perform(_ action: ARTabMediaAction, live: String, generation: UInt64) -> Bool {
        commands.append("\(live)/\(generation)/\(action.rawValue)")
        return true
    }
}

@Suite @MainActor
struct TabMediaSessionTests {
    @Test func forwardsLiveIDAndGenerationAndIgnoresDetachedHost() throws {
        let directory = try testTemporaryDirectory()
        defer { try? FileManager.default.removeItem(at: directory) }
        let adapter = try EngineAdapter(path: directory.appendingPathComponent("workspace.sqlite").path,
                                        windowID: "media", card: NSView())
        class_addProtocol(MediaHost.self, objc_getProtocol("ARWindowHostAPI")!)
        let source = MediaHost()
        let host = try #require(source as? any ARWindowHostAPI)
        adapter.host = host
        let row: [String: Any] = ["live": "a", "generation": UInt64(4), "order": UInt64(9),
                                  "audible": false, "controllable": true, "playing": false, "muted": true, "previous": false, "next": true,
                                  "title": "Shared", "artwork": ["https://a.test/art"], "visible": false,
                                  "canEnterPiP": false, "inPiP": false]
        source.rows = [row, row.merging(["live": "b", "generation": UInt64(7), "playing": true, "canEnterPiP": true]) { $1 },
                       row.filter { $0.key != "generation" }]
        var notifications = 0
        adapter.onMediaSessionsChanged = { notifications += 1 }
        adapter.mediaSessionsChanged(forWindowHost: host)
        #expect(notifications == 1)
        let sessions = adapter.mediaSessions
        try #require(sessions.count == 2)
        #expect(!sessions[0].playing && sessions[0].muted && !sessions[0].previous && sessions[0].next)
        #expect(sessions[0].artwork == ["https://a.test/art"])
        #expect(sessions[1].playing)
        #expect(adapter.performMediaAction(.play, session: sessions[0]))
        #expect(adapter.performMediaAction(.pause, session: sessions[1]))
        #expect(adapter.performMediaAction(.enterPiP, session: sessions[1]))
        #expect(source.commands == ["a/4/\(ARTabMediaAction.play.rawValue)", "b/7/\(ARTabMediaAction.pause.rawValue)",
                                    "b/7/\(ARTabMediaAction.enterPiP.rawValue)"])
        source.rows.removeAll()
        #expect(adapter.mediaSessions.isEmpty)
        adapter.host = nil
        adapter.mediaSessionsChanged(forWindowHost: host)
        #expect(notifications == 1)
        #expect(!adapter.performMediaAction(.next, session: sessions[1]))
    }
}
