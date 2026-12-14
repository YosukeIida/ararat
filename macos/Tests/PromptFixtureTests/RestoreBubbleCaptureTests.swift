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
            }, capture: { window in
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
