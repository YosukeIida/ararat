import AraratKit
import AppKit
import Testing
@testable import AraratUI

private final class WindowOwner: Sendable {
    let result: AsyncStream<Bool>.Continuation

    init(_ result: AsyncStream<Bool>.Continuation) { self.result = result }

    func save(_ session: WorkspaceSession) {
        session.queue.async {
            do { try session.store?.flush() }
            catch { DispatchQueue.main.async { [weak self] in self?.report(error) } }
        }
    }

    func report(_ error: Error) { Issue.record(error) }
    deinit { result.yield(Thread.isMainThread) }
}

@Test @MainActor
func workspaceQueueLifetime() async throws {
    for presentation in [true, false] {
        let session = WorkspaceSession()
        let released = AsyncStream.makeStream(of: Bool.self)
        var owner: WindowOwner? = WindowOwner(released.continuation)
        weak let pending = owner
        session.queue.suspend()
        if presentation {
            owner?.save(session)
        } else {
            let adapter = WorkspaceAdapter(windowID: "w", session: session)
            adapter.enqueue({ [owner] in owner != nil }) { result in
                #expect((try? result.get()) == true)
            }
        }
        owner = nil
        #expect(pending != nil)
        session.queue.resume()
        await withCheckedContinuation { done in
            session.queue.async { DispatchQueue.main.async { done.resume() } }
        }
        released.continuation.finish()
        var iterator = released.stream.makeAsyncIterator()
        let main = await iterator.next() ?? false
        print("presentation=\(presentation) main=\(main)")
        #expect(main)
        #expect(pending == nil)
    }
}

@Test @MainActor
func workspaceQueueLifetimeDuringTermination() throws {
    let dir = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
    defer { try? FileManager.default.removeItem(at: dir) }
    let path = dir.appendingPathComponent("workspace.sqlite").path
    let session = WorkspaceSession()
    session.store = try WorkspaceStore.open(path: path)
    let adapter = WorkspaceAdapter(windowID: "w", session: session)
    var owner: WindowOwner? = WindowOwner(AsyncStream.makeStream(of: Bool.self).continuation)
    weak let pending = owner
    var edited = false
    var replied = false
    adapter.enqueue({ [owner] in
        _ = try session.store?.createSpace(windowId: "w", name: "Saved", spaceId: "saved")
        return owner != nil
    }) { result in edited = (try? result.get()) == true }
    owner = nil
    adapter.shutdown { result in
        if case .failure(let error) = result { Issue.record(error) }
        #expect(edited)
        #expect(pending == nil)
        replied = true
    }
    session.queue.sync {}
    let deadline = Date().addingTimeInterval(3)
    let timer = Timer(timeInterval: 0.01, repeats: true) { _ in }
    RunLoop.main.add(timer, forMode: .modalPanel)
    defer { timer.invalidate() }
    while !replied && Date() < deadline {
        RunLoop.main.run(mode: .modalPanel, before: Date().addingTimeInterval(0.02))
    }
    #expect(replied)
    #expect(session.store == nil)
    let reopened = try WorkspaceStore.open(path: path)
    #expect(reopened.snapshot(windowId: "w").spaces.contains { $0.id == "saved" })
}
