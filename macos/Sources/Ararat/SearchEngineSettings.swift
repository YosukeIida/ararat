import Foundation
import AraratUI

@MainActor
final class EngineSearchEngineSettingsHost: SearchEngineSettingsHost {
    static let shared = EngineSearchEngineSettingsHost()

    private typealias List = @convention(c) (NSString, @escaping @convention(block) (NSArray) -> Void) -> Void
    private typealias Select = @convention(c) (NSString, NSString, @escaping @convention(block) (ObjCBool) -> Void) -> Void

    private lazy var list = dlsym(Launcher.handle, "AraratSearchEngines")
        .map { unsafeBitCast($0, to: List.self) }
    private lazy var select = dlsym(Launcher.handle, "AraratSetDefaultSearchEngine")
        .map { unsafeBitCast($0, to: Select.self) }

    func searchEngines(profile: String, completion: @escaping ([SettingsSearchEngine]) -> Void) {
        guard let list else { completion([]); return }
        list(profile as NSString) { result in
            MainActor.assumeIsolated {
                let rows = (result as? [[String: Any]] ?? []).compactMap { entry -> SettingsSearchEngine? in
                    guard let id = entry["id"] as? String, !id.isEmpty,
                          let name = entry["name"] as? String,
                          let selected = entry["selected"] as? Bool else { return nil }
                    return SettingsSearchEngine(id: id, name: name, selected: selected)
                }
                completion(rows)
            }
        }
    }

    func setDefaultSearchEngine(profile: String, id: String, completion: @escaping (Bool) -> Void) {
        guard let select else { completion(false); return }
        select(profile as NSString, id as NSString) { result in
            MainActor.assumeIsolated { completion(result.boolValue) }
        }
    }
}
