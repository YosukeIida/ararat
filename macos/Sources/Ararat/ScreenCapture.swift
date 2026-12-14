import ImageIO
import UniformTypeIdentifiers
import os

func readCapture(at url: URL) throws(ScreenCaptureFailure) -> Data {
    do { return try Data(contentsOf: url) }
    catch CocoaError.fileReadNoSuchFile { throw .missingFile }
    catch { throw .invalidPNG }
}

func pngCaptureFailure(at url: URL) -> ScreenCaptureFailure? {
    let png: Data
    do { png = try readCapture(at: url) } catch { return error }
    let iend: [UInt8] = [0, 0, 0, 0, 0x49, 0x45, 0x4e, 0x44, 0xae, 0x42, 0x60, 0x82]
    guard png.suffix(iend.count).elementsEqual(iend),
          let source = CGImageSourceCreateWithData(png as CFData, nil),
          CGImageSourceGetType(source) == UTType.png.identifier as CFString,
          let image = CGImageSourceCreateImageAtIndex(source, 0, [kCGImageSourceShouldCacheImmediately: true] as CFDictionary),
          CGImageSourceGetStatusAtIndex(source, 0) == .statusComplete,
          let context = CGContext(data: nil, width: image.width, height: image.height, bitsPerComponent: 8,
                                  bytesPerRow: image.width, space: CGColorSpaceCreateDeviceGray(),
                                  bitmapInfo: CGImageAlphaInfo.alphaOnly.rawValue),
          let data = context.data else { return .invalidPNG }
    context.setBlendMode(.copy)
    context.draw(image, in: CGRect(x: 0, y: 0, width: image.width, height: image.height))
    return withExtendedLifetime(context) {
        UnsafeRawBufferPointer(start: data, count: image.width * image.height).contains(255) ? nil : .noOpaquePixel
    }
}

enum ScreenCaptureFailure: Error {
    case permissionDenied
    case timeout
    case setup
    case launch
    case exit(Int32)
    case missingFile
    case invalidPNG
    case noOpaquePixel
    case jsonWrite

    func traceLine(name: String, details: String = "") -> String {
        let line = "ararat-trace: capture name=\(name) failure=\(self)\(details)"
        return line.split(whereSeparator: \.isNewline).joined(separator: " ") + "\n"
    }

    func trace(name: String, details: String = "") {
        FileHandle.standardError.write(Data(traceLine(name: name, details: details).utf8))
    }

    var stage: String {
        switch self {
        case .permissionDenied: return "permission_denied"
        case .timeout: return "timeout"
        case .setup: return "setup"
        case .launch: return "launch"
        case .exit: return "exit"
        case .missingFile: return "missing_file"
        case .invalidPNG: return "invalid_png"
        case .noOpaquePixel: return "no_opaque_pixel"
        case .jsonWrite: return "json_write"
        }
    }
}

final class TimeoutScreen: Sendable {
    private let completed = DispatchGroup()
    private let state = OSAllocatedUnfairLock(initialState: (
        deadline: nil as DispatchTime?, result: nil as Result<String, ScreenCaptureFailure>?
    ))

    var fields: [String: Any] {
        fields(traceFailure: false)
    }

    private func fields(traceFailure: Bool) -> [String: Any] {
        let snapshot = state.withLock { $0 }
        guard snapshot.deadline != nil else { return [:] }
        switch snapshot.result ?? .failure(.timeout) {
        case .success(let path): return ["timeout_screen": path]
        case .failure(let error):
            if traceFailure { error.trace(name: "timeout_screen") }
            return ["timeout_screen": NSNull(), "timeout_screen_failure": error.stage]
        }
    }

    func capture(allowed: @escaping @Sendable () -> Bool = { CGPreflightScreenCaptureAccess() },
                 run: @escaping @Sendable (Process, String) -> Result<String, ScreenCaptureFailure> = {
                     runScreenCapture($0, path: $1) { true }
                 }) -> [String: Any] {
        let (deadline, start) = state.withLock { value in
            if let deadline = value.deadline { return (deadline, false) }
            let deadline = DispatchTime.now() + 2
            value.deadline = deadline
            completed.enter()
            return (deadline, true)
        }
        if start {
            DispatchQueue.global().async { [self] in
                defer { completed.leave() }
                let permitted = allowed()
                guard DispatchTime.now() < deadline else { return }
                guard permitted else {
                    state.withLock { $0.result = .failure(.permissionDenied) }
                    return
                }
                let path = FileManager.default.temporaryDirectory.appendingPathComponent("ararat-timeout-\(UUID()).png").path
                let task = Process()
                task.executableURL = URL(fileURLWithPath: "/usr/sbin/screencapture")
                task.arguments = ["-x", "-m", path]
                DispatchQueue.global().asyncAfter(deadline: deadline) {
                    if task.isRunning { task.terminate() }
                }
                let captured = run(task, path)
                if DispatchTime.now() < deadline { state.withLock { $0.result = captured } }
            }
        }
        _ = completed.wait(timeout: deadline)
        return fields(traceFailure: start)
    }
}

func runScreenCapture(_ task: Process, path: String, writeTree: () -> Bool) -> Result<String, ScreenCaptureFailure> {
    do { try task.run() } catch { return .failure(.launch) }
    task.waitUntilExit()
    guard task.terminationStatus == 0 else { return .failure(.exit(task.terminationStatus)) }
    if let failure = pngCaptureFailure(at: URL(fileURLWithPath: path)) { return .failure(failure) }
    guard writeTree() else { return .failure(.jsonWrite) }
    return .success(path)
}
