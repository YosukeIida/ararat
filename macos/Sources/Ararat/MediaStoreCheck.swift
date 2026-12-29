import AraratEngineAPI
import AraratKit
import AraratUI
import Darwin
import Foundation

@MainActor
enum MediaStoreCheck {
    static func run() async {
        guard let deletion = Launcher.profileDeletion,
              let engine = deletion.engine as? any ARMediaStoreCheckAPI,
              let argument = CommandLine.arguments.first(where: { $0.hasPrefix("--ararat-media-case=") }),
              let finish = dlsym(Launcher.handle, "AraratFinishSliceCheck") else { fail("media-store unavailable") }
        let scenario = String(argument.dropFirst("--ararat-media-case=".count))
        let passed = (try? await exercise(scenario, deletion, engine)) == true
        print("{\"check\":\"media-store\",\"case\":\"\(scenario)\",\"ok\":\(passed)}")
        fflush(stdout)
        unsafeBitCast(finish, to: (@convention(c) (Bool) -> Void).self)(passed)
    }

    private static func exercise(_ scenario: String, _ deletion: ProfileDeletion,
                                 _ engine: any ARMediaStoreCheckAPI) async throws -> Bool {
        let target = "Profile 1"
        func stage(_ name: String) {
            FileHandle.standardError.write(Data("ararat-trace: media-store stage=\(name)\n".utf8))
        }
        func check(_ step: String) async -> Bool {
            stage(step)
            return await withCheckedContinuation { done in
                engine.checkMediaStore(step) { done.resume(returning: $0) }
            }
        }
        func clearPlayback() async -> Bool {
            stage("clearall")
            return await withCheckedContinuation { done in
                EngineSiteSettingsHost.shared.clearPlaybackData { done.resume(returning: $0) }
            }
        }
        func clear(_ name: String, _ range: ClearBrowsingRange = .allTime,
                   _ types: ClearBrowsingTypes = .cookies) async -> UInt64 {
            await withCheckedContinuation { done in
                EnginePrivacySettingsHost.shared.clearBrowsingData(profile: name, range: range, types: types) {
                    done.resume(returning: $0)
                }
            }
        }
        guard await check("open"), let store = deletion.session.store else { return false }
        if scenario == "legacy" || scenario == "cache" { return true }
        if scenario == "clearall" {
            guard await check("playing"), await clearPlayback() else { return false }
            return await check("reset")
        }
        if scenario == "queued" {
            let privacy = EnginePrivacySettingsHost.shared
            var first: UInt64?
            var refused = false
            privacy.clearBrowsingData(profile: "Default", range: .allTime, types: .cookies) { first = $0 }
            let failed: UInt64 = await withCheckedContinuation { done in
                privacy.clearBrowsingData(profile: target, range: .allTime, types: .cookies) {
                    done.resume(returning: $0)
                }
                EngineSiteSettingsHost.shared.clearPlaybackData { refused = !$0 && first == nil }
            }
            guard let first, first & (1 << 10) != 0, failed == 0, refused else { return false }
            return await check("removed")
        }
        if scenario == "immediate" || scenario == "busy" {
            guard await clear(target) == 0 else { return false }
            return await check("removed")
        }
        let snapshot = try deletion.session.queue.sync {
            if store.snapshot(windowId: "w").spaces.isEmpty {
                _ = try store.createSpace(windowId: "w", name: "Work", spaceId: "work")
            }
            if scenario != "verify" { try store.registerRegularProfiles(directories: [target]) }
            return store.snapshot(windowId: "w")
        }
        if scenario == "seed" { return true }
        if scenario == "stalled" {
            guard await check("timedout"), await clear(target) & (1 << 10) != 0,
                  await check("lost") else { return false }
            return await check("unchanged")
        }
        if scenario == "timeout" {
            guard await clear(target) & (1 << 10) != 0, await check("timedout"),
                  await check("retained"), await clear(target) == 0 else { return false }
            return await check("removed")
        }
        if scenario == "unused", await clear(target) != 0 { return false }
        if scenario == "copy" || scenario == "reuse" {
            guard await clear(target) == 0 else { return false }
            return await check("isolated")
        }
        if ["clear", "lost", "disabled", "failure"].contains(scenario) {
            let adapter = WorkspaceAdapter(windowID: "w", session: deletion.session)
            let model = SettingsModel(snapshot: snapshot, adapter: adapter, publish: { _ in }, resetWidth: {},
                                      keyBindings: KeyBindingsModel(adapter: adapter), airTraffic: AirTrafficModel(adapter: adapter))
            let window = SettingsWindowController(model: model)
            window.setSiteSettings(host: EngineSiteSettingsHost.shared, defaultsApplied: { _ in })
            window.setPrivacySettings(host: EnginePrivacySettingsHost.shared)
            guard let probe = window.checkProbe() else { return false }
            let site = "https://open.spotify.com"
            if scenario == "clear" {
                guard await clear("Default", .lastHour) == 0,
                      await clear(target, .allTime, .cache) == 0,
                      await probe.clearConfirmedSiteData(origin: "https://unrelated.invalid", profile: target) == nil,
                      await check("unchanged"), await clear(target, .lastHour) == 0,
                      await check("removed"), await clear("Default") == 0 else { return false }
                return await check("empty")
            }
            guard await probe.clearConfirmedSiteData(origin: site, profile: target) == "Some data could not be cleared." else { return false }
            if scenario == "failure" {
                guard await check("retained"),
                      await probe.clearConfirmedSiteData(origin: site, profile: target) == nil,
                      await check("removed"), await check("playing"),
                      await clearPlayback() == false, await check("retry"),
                      await clearPlayback() else { return false }
                return await check("reset")
            }
            probe.openPrivacyPane()
            probe.openClearSheet()
            probe.setClearTypes(.cookies)
            probe.confirmClearSheet()
            while probe.clearing { try await Task.sleep(for: .milliseconds(50)) }
            guard probe.clearError == "Some data could not be cleared.",
                  await clear(target) & (1 << 10) != 0, await check("unchanged") else { return false }
            if scenario == "disabled" { return true }
        }
        if scenario == "verify" {
            guard deletion.pending?.directory == target else { return false }
            var error: Error?
            deletion.reconcileAtStartup { error = $0 }
            if error != nil { return false }
        } else {
            try deletion.confirm(deletion.preview(directory: target))
        }
        while case .running = deletion.state { try await Task.sleep(for: .milliseconds(50)) }
        if scenario == "lost" {
            guard case .failed(target, let message) = deletion.state,
                  message.contains("Spotify playback data"), message.contains("Settings › Websites"),
                  deletion.pending?.directory == target, await check("unchanged") else { return false }
            guard await clearPlayback(), await check("reset") else { return false }
            try deletion.retry()
            while case .running = deletion.state { try await Task.sleep(for: .milliseconds(50)) }
            guard case .deleted(target, _) = deletion.state else { return false }
            return deletion.pending == nil
        }
        guard case .deleted(target, _) = deletion.state, deletion.pending == nil else { return false }
        if scenario == "unused" { return await check("empty") }
        return await check("removed")
    }
}
