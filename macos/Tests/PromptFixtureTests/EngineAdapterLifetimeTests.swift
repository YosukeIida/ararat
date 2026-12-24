import AppKit
import AraratEngineAPI
@testable import AraratKit
import SQLite3
import Testing

private final class ClosingHost: NSObject {
    let released: (Bool) -> Void
    init(_ released: @escaping (Bool) -> Void) { self.released = released }
    @objc func isClosing() -> Bool { false }
    @objc func isClosingAll() -> Bool { false }
    deinit { released(Thread.isMainThread) }
}

private func savedSelection(_ path: String) -> String? {
    var db: OpaquePointer?
    defer { sqlite3_close(db) }
    guard sqlite3_open_v2(path, &db, SQLITE_OPEN_READONLY, nil) == SQLITE_OK else { return nil }
    var statement: OpaquePointer?
    defer { sqlite3_finalize(statement) }
    let sql = "SELECT json_extract(body, '$.selected') FROM records WHERE kind='window' AND id='peer'"
    guard sqlite3_prepare_v2(db, sql, -1, &statement, nil) == SQLITE_OK,
          sqlite3_step(statement) == SQLITE_ROW, let text = sqlite3_column_text(statement, 0) else { return nil }
    return String(cString: text)
}

@Test @MainActor
func engineAdapterLifetime() async throws {
    class_addProtocol(ClosingHost.self, objc_getProtocol("ARWindowHostAPI")!)
    for mode in ["close", "shutdown", "selections", "private"] {
        let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
        try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        defer { try? FileManager.default.removeItem(at: dir) }
        let path = dir.appendingPathComponent("workspace.sqlite").path
        let session = WorkspaceSession()
        let isPrivate = mode == "private"
        if isPrivate { session.store = WorkspaceStore.openPrivate(profile: .default) }
        var adapter: EngineAdapter? = try EngineAdapter(path: path, windowID: "w", card: NSView(), private: isPrivate, session: session)
        let sibling = mode == "selections" ? try EngineAdapter(path: path, windowID: "peer", card: NSView(), session: session) : nil
        let store = try #require(session.store)
        let target: String
        if isPrivate {
            target = ""
        } else {
            _ = try store.createSpace(windowId: "peer", name: "Home", spaceId: "home")
            let first = try store.createTab(windowId: "peer", url: "https://first.test")
            target = try #require(first.selectedId)
            let second = try store.createTab(windowId: "peer", url: "https://second.test")
            #expect(savedSelection(path) == second.selectedId)
            #expect(second.selectedId != target)
        }
        weak let closed = adapter
        let result = AsyncStream.makeStream(of: (Bool, Bool).self)
        var host: ClosingHost? = ClosingHost { main in
            result.continuation.yield((main, savedSelection(path) == target))
            result.continuation.finish()
        }
        weak let closedHost = host
        adapter?.onTransaction = { [host] _, _ in _ = host?.isClosing() }
        session.register(adapter!, window: "w")
        session.queue.suspend()
        func enqueueSelection() {
            session.queue.async {
                do { _ = try store.selectItem(windowId: "peer", id: target) }
                catch { Issue.record(error) }
            }
        }
        if sibling == nil && !isPrivate { enqueueSelection() }
        if mode == "shutdown" {
            var next: ClosingHost? = ClosingHost { main in #expect(main) }
            weak let nested = next
            var extra: ClosingHost? = ClosingHost { [next] main in
                #expect(main)
                session.queue.async { _ = next?.isClosing() }
            }
            session.queue.async { [extra] in _ = extra?.isClosing() }
            next = nil
            extra = nil
            session.queue.resume()
            adapter?.shutdown()
            #expect(savedSelection(path) == target)
            adapter = nil
            host = nil
            #expect(closed == nil)
            #expect(closedHost == nil)
            #expect(nested == nil)
        } else {
            adapter?.closeWindow(host! as! any ARWindowHostAPI)
            if let sibling {
                let sender = ClosingHost { _ in } as! any ARWindowHostAPI
                let tab: [String: Any] = ["off_the_record": false, "profile": "Default", "live_id": "live",
                    "item": NSNull(), "opener": NSNull(), "url": NSNull(), "title": NSNull(),
                    "navigated": false, "crashed": false]
                let strip: [String: Any] = ["window": "peer", "tabs": [tab], "active": "live"]
                sibling.windowHost(sender, didReceiveTransaction: ["off_the_record": false, "epoch": 1,
                    "rev": 1, "cause": "Engine", "strips": [strip]])
                sibling.windowHostWillBeginClosing(sender)
                enqueueSelection()
            }
            host = nil
            adapter = nil
            #expect(closed != nil)
            session.queue.resume()
            if isPrivate {
                let root = try EngineAdapter(path: path, windowID: "root", card: NSView(), session: WorkspaceSession())
                root.shutdown()
                #expect(closed == nil)
                #expect(closedHost == nil)
            }
            if let sibling {
                sibling.shutdown()
                #expect(savedSelection(path) == target)
            }
        }
        await withCheckedContinuation { done in
            session.queue.async { DispatchQueue.main.async { done.resume() } }
        }
        result.continuation.finish()
        var iterator = result.stream.makeAsyncIterator()
        let (main, saved) = try #require(await iterator.next())
        print("mode=\(mode) main=\(main) savedAtRelease=\(saved)")
        #expect(main)
        #expect(saved == !isPrivate)
        #expect(closed == nil)
    }
}
