import Foundation
import Testing
@testable import Ararat

@Test(arguments: ["--ararat-screen=settings-about", "--ararat-check=header"])
func checkLaunchWritesStagesInOrder(argument: String) throws {
    let pipe = Pipe()
    let launch = try #require(CheckLaunch(arguments: ["Ararat", argument], output: pipe.fileHandleForWriting))
    launch.mark("framework-start")
    launch.mark("framework-loaded")
    try pipe.fileHandleForWriting.close()
    let lines = String(decoding: pipe.fileHandleForReading.readDataToEndOfFile(), as: UTF8.self)
        .split(separator: "\n")
    #expect(lines.count == 4)
    for (line, stage) in zip(lines, ["process", "main", "framework-start", "framework-loaded"]) {
        #expect(line.hasPrefix("ararat-trace: launch stage=\(stage) at="))
        #expect(Double(line.split(separator: "=").last ?? "") != nil)
    }
}

@Test func checkLaunchIsSilentForRegularLaunches() throws {
    let pipe = Pipe()
    for arguments in [["Ararat"], ["Ararat", "--ararat-measure=startup"], ["Ararat", "--type=renderer", "--ararat-check=header"]] {
        CheckLaunch(arguments: arguments, output: pipe.fileHandleForWriting)?.mark("framework-start")
    }
    try pipe.fileHandleForWriting.close()
    #expect(pipe.fileHandleForReading.readDataToEndOfFile().isEmpty)
}

@Test func checkLaunchWatchdogFreezesStageBeforeDiagnostics() throws {
    let launch = try #require(CheckLaunch(arguments: ["Ararat", "--ararat-screen=settings-about"], output: .nullDevice))
    launch.mark("watchdog", at: 10)
    launch.mark("ararat-main", at: 11)
    let fields = launch.watchdogFields(fired: 70)
    launch.mark("prepare-profiles", at: 71)
    let data = try JSONSerialization.data(withJSONObject: fields)
    let json = try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
    #expect(json["last_launch_stage"] as? String == "ararat-main")
    #expect(json["watchdog_started_at"] as? Double == 10)
    #expect(json["watchdog_fired_at"] as? Double == 70)
}
