import AppKit
import os

final class WheelSchedulerProbe {
    private struct Sample: Sendable {
        let time: Double
        let end: Double
        let state: Int32?
        let cpu: Double?
        let result: kern_return_t

        init(thread: thread_t) {
            var info = thread_basic_info_data_t()
            let words = MemoryLayout.size(ofValue: info) / MemoryLayout<integer_t>.stride
            var count = mach_msg_type_number_t(words)
            time = CACurrentMediaTime()
            result = withUnsafeMutablePointer(to: &info) {
                $0.withMemoryRebound(to: integer_t.self, capacity: words) {
                    thread_info(thread, thread_flavor_t(THREAD_BASIC_INFO), $0, &count)
                }
            }
            end = CACurrentMediaTime()
            if result == KERN_SUCCESS, count == words {
                state = info.run_state
                cpu = Double(info.user_time.seconds) + Double(info.system_time.seconds)
                    + Double(info.user_time.microseconds + info.system_time.microseconds) / 1e6
            } else {
                state = nil
                cpu = nil
            }
        }
    }

    private let samples: OSAllocatedUnfairLock<[Sample]>
    private let task: Task<Void, Never>
    private let start: Double
    private let deadline: Double

    @MainActor
    init(start: Double) {
        self.start = start
        deadline = start + 0.070
        let thread = mach_thread_self()
        samples = OSAllocatedUnfairLock(initialState: [Sample(thread: thread)])
        task = Task.detached(priority: .high) { [samples, deadline] in
            defer { mach_port_deallocate(mach_task_self_, thread) }
            for tick in 1..<70 {
                let delay = start + Double(tick) / 1000 - CACurrentMediaTime()
                guard delay > 0 else { continue }
                do { try await Task.sleep(for: .seconds(delay), tolerance: .zero) } catch { return }
                guard !Task.isCancelled, CACurrentMediaTime() < deadline else { return }
                let sample = Sample(thread: thread)
                samples.withLock { $0.append(sample) }
            }
        }
    }

    func finish(origin: Double) -> [String: Any] {
        task.cancel()
        let readings = samples.withLock { $0 }
        let end = min(deadline, CACurrentMediaTime())
        var previous = start
        var maxGap = 0.0
        let rows: [[String: Any]] = readings.filter { $0.time < end }.map { sample in
            let gap = sample.time - previous
            maxGap = max(maxGap, gap)
            previous = sample.time
            return ["wall_s": sample.time - origin, "read_s": sample.end - sample.time,
                    "gap_s": gap, "run_state": sample.state as Any? ?? NSNull(),
                    "cpu_s": sample.cpu as Any? ?? NSNull(), "kern_return": sample.result]
        }
        return ["start_s": start - origin, "end_s": end - origin,
                "max_gap_s": max(maxGap, end - previous), "samples": rows]
    }
}
