import AraratKit
import Testing
@testable import Ararat

@Test @MainActor
func toastRetryRequiresBothPendingPurgesAndTheirRequests() {
    let check = ToastsCheck()
    check.firstID = "first"
    check.secondID = "second"
    let first = HistoryPurge(id: "first", profile: .default, item: "a", changedAt: 1)
    let second = HistoryPurge(id: "second", profile: .default, item: "b", changedAt: 2)
    check.held = [("b", { _ in })]
    #expect(!check.retryingBoth([first, second]))
    check.held.append(("a", { _ in }))
    #expect(check.retryingBoth([first, second]))
    #expect(!check.retryingBoth(nil))
    #expect(!check.retryingBoth([first]))
    #expect(!check.retryingBoth([first, HistoryPurge(id: "other", profile: .default, item: "b", changedAt: 2)]))
    check.held[0].item = "a"
    #expect(!check.retryingBoth([first, second]))
}

@Test @MainActor
func toastRetryCapturesAreRequiredOnlyForScreens() {
    let check = ToastsCheck()
    for name in ToastsCheck.common + ["capture_toast", "capture_banner", "capture_playback"] { check.mark(name) }
    #expect(check.diagnostics(screen: false)["failed_conditions"] as? [String] == [])
    #expect(check.diagnostics(screen: true)["failed_conditions"] as? [String] == ["capture_banner_retrying", "capture_retry_success"])
    check.mark("capture_banner_retrying")
    check.mark("capture_retry_success", false)
    #expect(check.diagnostics(screen: true)["failed_conditions"] as? [String] == ["capture_retry_success"])
    check.mark("capture_retry_success")
    #expect(check.diagnostics(screen: true)["failed_conditions"] as? [String] == [])
}
