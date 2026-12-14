import AppKit
import Testing
@testable import Ararat

@Test @MainActor func syntheticStatusOnlyCapturesOverflowAndRestoresTheField() throws {
    let check = DownloadsCheck()
    let field = NSTextField(labelWithString: "Complete")
    field.font = .systemFont(ofSize: 11)
    field.frame.size.width = 100
    check.captureSyntheticStatus(field) {
        #expect(field.stringValue == "1,023.9/1,024 MB, 23 hours left")
        #expect(field.bounds.width == 100)
        return true
    }
    #expect(field.stringValue == "Complete")
    #expect(check.diagnostics(screen: false)["synthetic_status"] == nil)
    let data = try JSONSerialization.data(withJSONObject: check.diagnostics(screen: true))
    let result = try #require(JSONSerialization.jsonObject(with: data) as? [String: Any])
    let sample = try #require(result["synthetic_status"] as? [String: Any])
    #expect(sample["phase"] as? String == "awaiting_visual_check")
    #expect(sample["field_width_pt"] as? Double == 100)
    let natural = try #require(sample["text_width_pt"] as? Double)
    #expect(natural > 100)
    #expect(sample["overflows"] as? Bool == true)
    field.frame.size.width = natural
    check.captureSyntheticStatus(field) { Issue.record("Captured at equal width"); return true }
}

@Test @MainActor func syntheticStatusReportsUnverifiedSamplesWithoutLosingUpdates() {
    let check = DownloadsCheck()
    let field = NSTextField(labelWithString: "Complete")
    func phase() -> String? {
        (check.diagnostics(screen: true)["synthetic_status"] as? [String: Any])?["phase"] as? String
    }
    field.frame.size.width = 1000
    check.captureSyntheticStatus(field) { Issue.record("Captured a fitting status"); return true }
    #expect(phase() == "unverified_fits")
    field.frame.size.width = 100
    check.captureSyntheticStatus(field) { false }
    #expect(phase() == "unverified_capture")
    #expect(field.stringValue == "Complete")
    check.captureSyntheticStatus(field) {
        field.stringValue = "Updated"
        return true
    }
    #expect(phase() == "unverified_changed")
    #expect(field.stringValue == "Updated")
}

@Test @MainActor func downloadsCheckWaitsOnlyForUnavailablePrivateSettings() {
    let check = DownloadsCheck()
    check.directory = "/downloads/custom"
    #expect(check.privateSettingsMatch([:]) == nil)
    #expect(check.privateSettingsMatch(["directory": check.directory, "prompt": false]) == true)
    #expect(check.privateSettingsMatch(["directory": "/downloads/standard", "prompt": false]) == false)
    #expect(check.privateSettingsMatch(["directory": check.directory, "prompt": true]) == false)
    #expect(check.privateSettingsMatch(["directory": check.directory]) == false)
    #expect(check.privateSettingsMatch(["prompt": false]) == false)
}

@Test @MainActor func downloadsCheckReportsEveryMissingConditionAndUnverifiedPath() {
    let check = DownloadsCheck()
    check.mark("seed")
    let ordinary = check.diagnostics(screen: false)
    let conditions = ordinary["conditions"] as? [String: Bool] ?? [:]
    let failed = ordinary["failed_conditions"] as? [String] ?? []
    #expect(conditions["seed"] == true)
    #expect(!failed.contains("seed"))
    #expect(failed.contains("resume"))
    for name in ["pause", "paused_bytes_stopped", "paused_completion", "search_name", "search_url", "search_empty", "clear_shown_scope", "clear_shown_keeps_hidden", "clear_keeps_running", "private_clear_isolated", "drag_popover", "drag_page"] {
        #expect(failed.contains(name))
    }
    #expect(!failed.contains("capture_ring"))
    let screen = check.diagnostics(screen: true)
    #expect((screen["failed_conditions"] as? [String] ?? []).contains("capture_ring"))
    #expect(!(screen["unverified"] as? [String] ?? []).isEmpty)
}

@Test @MainActor func downloadQuarantineAndSourceAreIndependent() throws {
    let check = PrivateDownloadsCheckState()
    let file = FileManager.default.temporaryDirectory.appendingPathComponent(UUID().uuidString)
    try Data().write(to: file)
    defer { try? FileManager.default.removeItem(at: file) }
    func set(_ name: String, _ data: Data) throws {
        let result = data.withUnsafeBytes { setxattr(file.path, name, $0.baseAddress, data.count, 0, 0) }
        try #require(result == 0)
    }
    let source = "http://127.0.0.1:8000/complete-download"
    check.inspect(file.path, sample: "regular_txt", expectedURL: source)
    #expect(check.conditions["regular_txt_where_froms"] == false)
    check.inspect(file.path, sample: "private_txt", expectedURL: source)
    #expect(check.sources["private_txt"]?["status"] as? String == "absent")
    #expect(check.quarantineErrors["private_txt"] == ENOATTR)
    #expect(check.conditions["private_txt_quarantine"] == false)
    try set("com.apple.quarantine", Data("0081;00000000;Ararat;".utf8))
    check.inspect(file.path, sample: "private_zip", expectedURL: source)
    #expect(check.conditions["private_zip_quarantine"] == true)
    #expect(check.sources["private_zip"]?["status"] as? String == "absent")
    let urls = [source, "http://127.0.0.1:8000/"]
    try set("com.apple.metadata:kMDItemWhereFroms", PropertyListEncoder().encode(urls))
    check.inspect(file.path, sample: "regular_txt", expectedURL: source)
    let result = check.diagnostics()
    let sources = try #require(result["where_froms"] as? [String: [String: Any]])
    #expect(sources["regular_txt"]?["urls"] as? [String] == urls)
    #expect(sources["regular_txt"]?["source_matches"] as? Bool == true)
    #expect(JSONSerialization.isValidJSONObject(result))
    let failed = try #require(result["failed_conditions"] as? [String])
    #expect(failed.contains("private_txt_quarantine"))
    #expect(failed.contains("regular_zip_quarantine"))
    #expect(!failed.contains("private_zip_quarantine"))
    #expect(failed.filter { $0.hasSuffix("_where_froms") } == ["regular_zip_where_froms"])
    let conditions = try #require(result["conditions"] as? [String: Bool])
    #expect(conditions["private_txt_where_froms"] == true)
    #expect(conditions["private_zip_where_froms"] == true)
    #expect(conditions["regular_txt_where_froms"] == true)
    check.inspect(file.path, sample: "private_zip", expectedURL: source)
    #expect(check.conditions["private_zip_where_froms"] == false)
    check.inspect(file.path, sample: "regular_zip", expectedURL: source)
    #expect(check.conditions["regular_zip_where_froms"] == true)
    check.inspect(file.path, sample: "regular_zip", expectedURL: urls[1])
    #expect(check.conditions["regular_zip_where_froms"] == false)
    #expect(check.sources["regular_zip"]?["source_matches"] as? Bool == false)
    #expect(check.conditions["regular_zip_quarantine"] == true)
    try set("com.apple.metadata:kMDItemWhereFroms", Data("invalid".utf8))
    check.inspect(file.path, sample: "regular_zip", expectedURL: source)
    #expect(check.sources["regular_zip"]?["status"] as? String == "invalid_plist")
    #expect(check.conditions["regular_zip_where_froms"] == false)
    check.inspect(file.path, sample: "private_txt", expectedURL: source)
    #expect(check.conditions["private_txt_where_froms"] == false)
    check.inspect(file.path + "/missing", sample: "regular_zip", expectedURL: source)
    #expect(check.sources["regular_zip"]?["status"] as? String == "read_error")
    #expect(check.conditions["regular_zip_where_froms"] == false)
    check.inspect(file.path + "/missing", sample: "private_zip", expectedURL: source)
    #expect(check.conditions["private_zip_where_froms"] == false)
}

@Test @MainActor func downloadsCheckReportsConsecutiveSettledRowDeltasOnlyOnScreen() throws {
    let check = DownloadsCheck()
    #expect(!check.pageRowsSettled([]))
    #expect(!check.pageRowsSettled([8]))
    #expect(!check.pageRowsSettled([8]))
    #expect(!check.pageRowsSettled([8, 55, 103]))
    #expect(!check.pageRowsSettled([8, 55.5, 107]))
    #expect((check.diagnostics(screen: true)["page_row_deltas_pt"] as? [CGFloat])?.isEmpty == true)
    #expect(check.pageRowsSettled([8, 55.5, 107]))
    let ordinary = check.diagnostics(screen: false)
    #expect(ordinary["page_row_deltas_pt"] == nil)
    #expect((ordinary["conditions"] as? [String: Bool])?["capture_library_multirow"] == nil)
    let screen = check.diagnostics(screen: true)
    #expect((screen["failed_conditions"] as? [String])?.contains("capture_library_multirow") == true)
    let json = try JSONSerialization.data(withJSONObject: screen)
    let result = try #require(JSONSerialization.jsonObject(with: json) as? [String: Any])
    #expect(result["page_row_deltas_pt"] as? [Double] == [47.5, 51.5])
}

@Test @MainActor func downloadsCheckRequiresTwoSuccessiveSamplesOfTheCompletedRows() {
    let check = DownloadsCheck()
    #expect(!check.pageRowsSettled([4, 49]))
    #expect(!check.pageRowsSettled([]))
    #expect(!check.pageRowsSettled([4, 49]))
    #expect(check.pageRowsSettled([4, 49]))
    #expect(check.diagnostics(screen: true)["page_row_deltas_pt"] as? [CGFloat] == [45])
}
