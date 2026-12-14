import Foundation
import Testing
@testable import Ararat

@Test func relaunchExecutableAcceptsOriginalAndRejectsHardLinkedClone() throws {
    let files = FileManager.default
    let root = files.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    defer { try? files.removeItem(at: root) }
    let original = root.appendingPathComponent("Ararat.app/Contents/MacOS/Ararat")
    let clone = root.appendingPathComponent(
        "net.iodine2.ararat.code_sign_clone/code_sign_clone.fixture/Ararat.app.bundle/Contents/MacOS/Ararat")
    for executable in [original, clone] {
        try files.createDirectory(at: executable.deletingLastPathComponent(), withIntermediateDirectories: true)
    }
    try Data().write(to: original)
    try files.setAttributes([.posixPermissions: 0o755], ofItemAtPath: original.path)
    try files.linkItem(at: original, to: clone)

    #expect(try relaunchExecutable(invokedAs: original.path) == original.resolvingSymlinksInPath().path)
    #expect(throws: NSError.self) { try relaunchExecutable(invokedAs: clone.path) }
}

@Test func relaunchTraceKeepsLastTraceAndBoundedTail() {
    let trace = RelaunchTrace()
    trace.append(Data("ararat-trace: phase=1\n".utf8))
    trace.append(Data(repeating: 65, count: 5000))
    let (tail, line) = trace.snapshot()
    #expect(tail.utf8.count == 4096)
    #expect(line == "ararat-trace: phase=1")
    trace.append(Data("\nararat-trace: phase=".utf8))
    trace.append(Data("2\n".utf8))
    #expect(trace.snapshot().1 == "ararat-trace: phase=2")
}
