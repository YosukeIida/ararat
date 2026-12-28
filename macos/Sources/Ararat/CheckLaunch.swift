import Darwin
import Foundation
import os

struct CheckLaunch: Sendable {
    static let current = CheckLaunch(arguments: CommandLine.arguments)

    let argument: String
    private let output: FileHandle
    private let state: OSAllocatedUnfairLock<(stage: String, started: Double)>

    init?(arguments: [String], output: FileHandle? = nil) {
        guard let argument = arguments.first(where: { $0.hasPrefix("--ararat-check=") || $0.hasPrefix("--ararat-screen=") }),
              !arguments.contains(where: { $0.hasPrefix("--type=") }) else { return nil }
        let main = Date().timeIntervalSince1970
        self.argument = argument
        self.output = output ?? .standardError
        state = OSAllocatedUnfairLock(initialState: ("", 0))
        var info = proc_bsdinfo()
        let size = Int32(MemoryLayout.size(ofValue: info))
        if proc_pidinfo(getpid(), PROC_PIDTBSDINFO, 0, &info, size) == size {
            mark("process", at: Double(info.pbi_start_tvsec) + Double(info.pbi_start_tvusec) / 1_000_000)
        }
        mark("main", at: main)
    }

    func mark(_ stage: String, at time: Double = Date().timeIntervalSince1970) {
        state.withLock {
            $0.stage = stage
            if stage == "watchdog" { $0.started = time }
        }
        output.write(Data("ararat-trace: launch stage=\(stage) at=\(time)\n".utf8))
    }

    func watchdogFields(fired: Double = Date().timeIntervalSince1970) -> [String: Any] {
        let snapshot = state.withLock { $0 }
        return ["last_launch_stage": snapshot.stage, "watchdog_started_at": snapshot.started,
                "watchdog_fired_at": fired]
    }
}
