import Foundation

public struct DownloadEntry: Equatable, Identifiable {
    public let id: String
    public let profile: String
    public let name: String
    public let url: String
    public let path: String
    public let paused: Bool
    public let state: Int
    public let running: Bool
    public let restored: Bool
    public let start: Double
    public let received: Int64
    public let total: Int64
    public let secondsRemaining: Int?
    public let status: String
    public let actions: [String]
    public static let fileWarning = "Risky file type.\nKeep or Delete?"
    public var needsFileConfirmation: Bool { outcome == .fileWarning }
    fileprivate enum Outcome { case noResult, complete, failed, blocked, fileWarning }
    fileprivate let outcome: Outcome

    public init?(_ value: [String: Any]) {
        guard let id = value["id"] as? String, let profile = value["profile"] as? String,
              let url = value["url"] as? String, let path = value["path"] as? String, let paused = value["paused"] as? Bool,
              let name = value["name"] as? String, let state = value["state"] as? Int, let running = value["running"] as? Bool, let restored = value["restored"] as? Bool,
              let start = value["start"] as? Double, let received = value["received"] as? Int64,
              let total = value["total"] as? Int64, let status = value["status"] as? String,
              let actions = value["actions"] as? [String] else { return nil }
        self.id = id; self.profile = profile; self.name = name; self.state = state; self.running = running; self.restored = restored
        self.url = url
        self.path = path
        self.paused = paused
        self.start = start; self.received = received; self.total = total
        secondsRemaining = (value["secondsRemaining"] as? Int).flatMap { $0 >= 0 ? $0 : nil }
        self.actions = actions
        if state == 2 || value["scanning"] as? Bool == true { outcome = .noResult }
        else if state == 0 && value["danger"] as? Int == 1 && actions.contains("keep") && actions.contains("discard") { outcome = .fileWarning }
        else if actions.contains("discard") || actions.contains("keep") || (state == 0 && !running && !paused) { outcome = .blocked }
        else if state == 3 { outcome = .failed }
        else if state == 1 { outcome = .complete }
        else { outcome = .noResult }
        self.status = outcome == .fileWarning ? Self.fileWarning : status
    }
}

@MainActor
final class DownloadResults {
    fileprivate typealias Record = (outcome: DownloadEntry.Outcome, unseen: Bool)
    fileprivate var records: [String: [String: Record]] = [:]
    let models = NSHashTable<DownloadsModel>.weakObjects()
}

@MainActor
public final class DownloadsModel {
    public enum ResultMark { case complete, problem, fileWarning }
    private let results: DownloadResults
    public private(set) var resultMark: ResultMark?
    public enum Progress: Equatable { case none, indeterminate, fraction(Double), paused(Double) }
    public private(set) var items: [DownloadEntry] = []
    public var onChange: (() -> Void)?
    public var onAction: ((String, String) -> Bool)?
    public init(session: WorkspaceSession? = nil) {
        results = session?.downloadResults ?? DownloadResults()
        results.models.add(self)
    }
    public func update(_ values: [[String: Any]]) {
        items = values.compactMap(DownloadEntry.init).sorted {
            $0.start == $1.start ? $0.id < $1.id : $0.start > $1.start
        }
        resultMark = nil
        if let profile = items.first?.profile {
            var current: [String: DownloadResults.Record] = [:]
            for item in items {
                let previous = results.records[profile]?[item.id]
                let unseen = previous.map { $0.outcome != item.outcome || $0.unseen } ?? !item.restored
                current[item.id] = (item.outcome, unseen)
                guard unseen, item.outcome != .noResult else { continue }
                if item.needsFileConfirmation { resultMark = .fileWarning }
                else if item.outcome != .complete && resultMark != .fileWarning { resultMark = .problem }
                else if resultMark == nil { resultMark = .complete }
            }
            results.records[profile] = current
        }
        onChange?()
    }
    public func markResultsSeen() {
        guard resultMark != nil, let profile = items.first?.profile else { return }
        for item in items { results.records[profile]?[item.id]?.unseen = false }
        for model in results.models.allObjects where model.items.first?.profile == profile {
            model.resultMark = nil
            if model !== self { model.onChange?() }
        }
    }
    public var progress: Progress {
        let running = items.filter { $0.running || ($0.state == 0 && $0.paused) }
        guard !running.isEmpty else { return .none }
        // Why not calculate a percentage for zero: Chromium uses zero for an unknown total.
        let paused = running.allSatisfy(\.paused)
        guard running.allSatisfy({ $0.total > 0 }) else { return paused ? .paused(0) : .indeterminate }
        let total = running.reduce(0.0) { $0 + Double($1.total) }
        let received = running.reduce(0.0) { $0 + Double(max(0, min($1.received, $1.total))) }
        return paused ? .paused(received / total) : .fraction(received / total)
    }
    public func filteredItems(_ query: String) -> [DownloadEntry] {
        let query = query.trimmingCharacters(in: .whitespacesAndNewlines)
        return items.filter { query.isEmpty || $0.name.localizedCaseInsensitiveContains(query) || $0.url.localizedCaseInsensitiveContains(query) }
    }
    public func clearableItems(matching query: String = "") -> [DownloadEntry] {
        filteredItems(query).filter { [1, 2, 3].contains($0.state) && $0.actions.contains("remove") }
    }
    public func clearAll(matching query: String = "") {
        for item in clearableItems(matching: query) { perform("remove", id: item.id) }
    }
    public func dragFileURL(id: String) -> URL? {
        guard let item = items.first(where: { $0.id == id }), item.state == 1,
              item.actions.contains("open"), !item.path.isEmpty,
              FileManager.default.fileExists(atPath: item.path) else { return nil }
        return URL(fileURLWithPath: item.path)
    }
    public var hasSessionDownloads: Bool { resultMark != nil || items.contains { !$0.restored || ($0.state == 3 && $0.actions.contains("resume")) } }
    @discardableResult public func perform(_ action: String, id: String) -> Bool {
        guard items.contains(where: { $0.id == id && $0.actions.contains(action) }) else { return false }
        return onAction?(action, id) ?? false
    }
}
