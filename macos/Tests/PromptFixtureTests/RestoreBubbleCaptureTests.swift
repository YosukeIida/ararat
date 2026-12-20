import Foundation
import XCTest
@testable import Ararat

final class RestoreBubbleCaptureTests: XCTestCase {
    func testPhase232ReportsFailedAndUnattemptedChecksInJSON() throws {
        let cases: [(name: String, results: [Bool?], operations: [String])] = [
            ("invisible", [nil, nil, nil, nil, nil], []),
            ("width", [false, nil, nil, nil, nil], []),
            ("height", [true, false, nil, nil, nil], []),
            ("anchor", [true, true, false, nil, nil], ["anchor"]),
            ("window", [true, true, true, false, nil], ["anchor", "window"]),
            ("screenshot", [true, true, true, true, false], ["anchor", "window", "screenshot"]),
            ("success", [true, true, true, true, true], ["anchor", "window", "screenshot"])
        ]
        let keys = ["width_ok", "height_ok", "anchor_ok", "window_matched", "screenshot_ok"]
        for test in cases {
            let visible = test.name != "invisible"
            let frame = NSRect(x: 40, y: 606, width: test.name == "width" ? 0 : 448,
                               height: test.name == "height" ? 0 : 444)
            let state: [String: Any] = ["visible": visible, "frame": NSStringFromRect(frame),
                "host_frame": "{{0, 450}, {800, 600}}", "anchor_x": 40, "anchor_y": 30, "rtl": false]
            let path = test.name == "success" ? "/fixture/keyboard-restore.png" : nil
            var operations: [String] = []
            let capture = RestoreBubbleCapture(state: state, nearAnchor: { observed in
                operations.append("anchor")
                XCTAssertEqual(observed, frame, test.name)
                return test.name != "anchor"
            }, findWindow: { observed in
                operations.append("window")
                XCTAssertEqual(observed, frame, test.name)
                return test.name == "window" ? nil : 42
            }, capture: { window, _ in
                operations.append("screenshot")
                XCTAssertEqual(window, 42, test.name)
                return path.map { .success($0) } ?? .failure(.exit(17))
            })
            let encoded = try JSONSerialization.data(withJSONObject: capture.diagnostics)
            let json = try XCTUnwrap(JSONSerialization.jsonObject(with: encoded) as? [String: Any])
            XCTAssertEqual(capture.visible, visible, test.name)
            XCTAssertEqual(json["visible"] as? Bool, visible, test.name)
            XCTAssertEqual(json["state"] as? NSDictionary, state as NSDictionary, test.name)
            XCTAssertEqual(operations, test.operations, test.name)
            XCTAssertEqual(capture.screenshot, path, test.name)
            XCTAssertEqual(json["screenshot"] as? String, path, test.name)
            XCTAssertEqual(json["screenshot_failure"] as? String, test.name == "screenshot" ? "exit" : nil)
            XCTAssertEqual(json["screenshot_exit_status"] as? Int, test.name == "screenshot" ? 17 : nil)
            if path == nil {
                XCTAssertTrue(json["screenshot"] is NSNull, test.name)
            }
            if visible {
                XCTAssertEqual(json["width"] as? Double, Double(frame.width), test.name)
                XCTAssertEqual(json["height"] as? Double, Double(frame.height), test.name)
            } else {
                XCTAssertTrue(json["width"] is NSNull, test.name)
                XCTAssertTrue(json["height"] is NSNull, test.name)
            }
            for (key, expected) in zip(keys, test.results) {
                if let expected {
                    XCTAssertEqual(json[key] as? Bool, expected, "\(test.name) \(key)")
                } else {
                    XCTAssertTrue(json[key] is NSNull, "\(test.name) \(key)")
                }
            }
        }
    }
}

extension RestoreBubbleCaptureTests {
    private func tick(_ wait: inout RestoreBubbleWait, at time: TimeInterval, alpha: CGFloat = 1,
                      number: Int = 42, x: Int = 40, failure: ScreenCaptureFailure? = nil,
                      file: StaticString = #filePath, line: UInt = #line) -> Bool {
        let state: [String: Any] = ["visible": true, "frame": "{{\(x), 742}, {320, 308}}"]
        let result = wait.tick(state: state, nearAnchor: { _ in true }, findWindow: { _ in (number, number, alpha) },
                               now: { time }) { window in
            XCTAssertEqual(window, 42, file: file, line: line)
            return failure.map { .failure($0) } ?? .success("restore.png")
        }
        XCTAssertTrue(JSONSerialization.isValidJSONObject(wait.diagnostics), file: file, line: line)
        return result.waiting
    }

    func testCaptureWaitsForConsecutiveOpaqueStableFramesAndKeepsFirstFailure() {
        var wait = RestoreBubbleWait(start: 0)
        XCTAssertTrue(tick(&wait, at: 0))
        XCTAssertTrue(tick(&wait, at: 0.1, alpha: 0.99))
        XCTAssertTrue(tick(&wait, at: 0.2))
        XCTAssertTrue(tick(&wait, at: 0.3, x: 41))
        XCTAssertTrue(wait.diagnostics["screenshot_ok"] is NSNull)
        XCTAssertTrue(tick(&wait, at: 0.5, x: 41, failure: .noOpaquePixel))
        XCTAssertFalse(tick(&wait, at: 0.75, x: 41))
        let attempts = wait.diagnostics["attempts"] as? [[String: Any]]
        XCTAssertEqual(attempts?.compactMap { $0["stage"] as? String }, ["no_opaque_pixel", "success"])
        XCTAssertEqual(attempts?.compactMap { $0["elapsed_ms"] as? Int }, [500, 750])
        XCTAssertEqual(wait.diagnostics["screenshot"] as? String, "restore.png")
    }

    func testTimeoutAndWindowReplacementPreventCapture() {
        for (time, number, stage) in [(2.0, 42, "timeout"), (0.1, 43, "window_changed")] {
            var wait = RestoreBubbleWait(start: 0)
            XCTAssertTrue(tick(&wait, at: 0))
            XCTAssertFalse(tick(&wait, at: time, number: number))
            XCTAssertEqual(wait.diagnostics["stage"] as? String, stage)
            XCTAssertTrue(wait.diagnostics["screenshot_ok"] is NSNull)
        }
        var wait = RestoreBubbleWait(start: 0)
        XCTAssertTrue(tick(&wait, at: 1.8))
        XCTAssertTrue(tick(&wait, at: 1.9, failure: .noOpaquePixel))
        XCTAssertFalse(tick(&wait, at: 2))
        XCTAssertEqual(wait.diagnostics["stage"] as? String, "timeout")
        XCTAssertEqual((wait.diagnostics["attempts"] as? [[String: Any]])?.count, 1)
    }

    func testOnlyTheFirstDecodedTransparentCaptureCanRetry() {
        for failure in [ScreenCaptureFailure.setup, .launch, .exit(17), .missingFile, .invalidPNG, .jsonWrite, .noOpaquePixel] {
            var wait = RestoreBubbleWait(start: 0)
            XCTAssertTrue(tick(&wait, at: 0))
            if case .noOpaquePixel = failure {
                XCTAssertTrue(tick(&wait, at: 0.1, failure: failure))
            }
            XCTAssertFalse(tick(&wait, at: 0.2, failure: failure))
            XCTAssertEqual(wait.diagnostics["screenshot_failure"] as? String, failure.stage)
            XCTAssertEqual(wait.diagnostics["screenshot_ok"] as? Bool, false)
        }
    }
}
