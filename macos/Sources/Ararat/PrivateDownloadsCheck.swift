import AppKit
import AraratEngineAPI
import AraratKit
import AraratUI

@MainActor
final class PrivateDownloadsCheckState {
    static let names = ["private_window", "private_download_saved", "private_no_prompt",
                        "private_list_has_download", "private_regular_list_clean",
                        "private_list_released", "private_file_kept",
                        "regular_txt_quarantine", "regular_zip_quarantine",
                        "private_txt_quarantine", "private_zip_quarantine",
                        "regular_txt_where_froms", "regular_zip_where_froms",
                        "private_txt_where_froms", "private_zip_where_froms"]
    var sources: [String: [String: Any]] = [:]
    var quarantineErrors: [String: Int32] = [:]
    var conditions: [String: Bool] = [:]
    var waitName = ""
    var waitCount = 0
    var directory = ""
    var guid = ""

    func inspect(_ path: String, sample: String, expectedURL: String) {
        let count = getxattr(path, "com.apple.quarantine", nil, 0, 0, XATTR_NOFOLLOW)
        if count < 0 { quarantineErrors[sample] = errno }
        mark(sample + "_quarantine", count > 0)
        let key = "com.apple.metadata:kMDItemWhereFroms"
        var passed = false
        defer { mark(sample + "_where_froms", passed) }
        let size = getxattr(path, key, nil, 0, 0, XATTR_NOFOLLOW)
        guard size >= 0 else {
            let error = errno
            passed = sample.hasPrefix("private_") && error == ENOATTR
            sources[sample] = error == ENOATTR ? ["status": "absent"] : ["status": "read_error", "errno": error]
            return
        }
        var data = Data(count: size)
        guard data.withUnsafeMutableBytes({ getxattr(path, key, $0.baseAddress, size, 0, XATTR_NOFOLLOW) }) == size else {
            sources[sample] = ["status": "read_error"]
            return
        }
        guard let urls = try? PropertyListDecoder().decode([String].self, from: data) else {
            sources[sample] = ["status": "invalid_plist"]
            return
        }
        let matches = urls.first == expectedURL
        sources[sample] = ["status": "present", "urls": urls, "source_matches": matches]
        passed = sample.hasPrefix("regular_") && matches
    }

    func mark(_ name: String, _ value: Bool = true) {
        conditions[name] = value
        FileHandle.standardError.write(Data("ararat-trace: private-downloads \(name)=\(value)\n".utf8))
    }

    func wait(_ name: String, _ value: @autoclosure () -> String) {
        if waitName != name || waitCount % 20 == 0 {
            FileHandle.standardError.write(Data("ararat-trace: private-downloads wait=\(name) \(value())\n".utf8))
        }
        if waitName != name { waitName = name; waitCount = 0 }
        waitCount += 1
    }

    func diagnostics() -> [String: Any] {
        ["check": "private-downloads",
         "conditions": Dictionary(uniqueKeysWithValues: Self.names.map { ($0, conditions[$0] == true) }),
         "failed_conditions": Self.names.filter { conditions[$0] != true },
         "where_froms": sources, "quarantine_errno": quarantineErrors,
         "wait": waitName, "directory": directory, "guid": guid]
    }
}

@MainActor
extension Runtime {
    func privateDownloadsCheckTick(_ host: any ARWindowHostAPI) {
        if privateDownloadsCheck == nil { privateDownloadsCheck = PrivateDownloadsCheckState() }
        guard let check = privateDownloadsCheck else { return }
        func wait(_ name: String) {
            check.wait(name, "phase=\(browserCheckPhase) children=\(children.count) private=\(children.filter(\.isPrivateWindow).count) live=\(PrivateWorkspaces.liveCount)")
        }
        func privateChildren() -> [Runtime] { children.filter { $0.isPrivateWindow && $0.host != nil } }
        guard let port = promptFixturePort else { wait("fixture port"); return }
        let base = "http://127.0.0.1:\(port)"
        let regularText = base + "/complete-download"
        let privateText = base + "/private-download?pass=0"

        switch browserCheckPhase {
        case 0:
            guard let row = sliceRows.first, row.url != nil else { wait("seed row"); return }
            browserCheckSeedID = row.id
            selectCheckSeed(row)
            browserCheckPhase = 1
        case 1:
            guard let seed = browserCheckSeedID, snapshot.selectedId == seed, sliceActive == seed else {
                wait("seed selected"); return
            }
            quitBefore = captureCheckRows()
            browserCheckBefore = snapshot
            check.directory = host.prepareDownloadsCheckDirectory("standard")
            guard !check.directory.isEmpty else { wait("regular download directory"); return }
            host.checkNavigate(regularText, disposition: "current")
            browserCheckPhase = 2
        case 4:
            guard let child = privateChildren().first, let privateHost = child.host,
                  privateHost.isPrivateWindow(), privateHost.hasBrowser() else { wait("private window"); return }
            check.mark("private_window")
            guard privateHost.prepareCheckDownload() else { wait("private download directory"); return }
            let settings = privateHost.downloadsCheckSettings()
            check.directory = settings["directory"] as? String ?? ""
            check.mark("private_no_prompt", (settings["prompt"] as? Bool) == false)
            guard !check.directory.isEmpty else { wait("private directory setting"); return }
            privateHost.window().makeKeyAndOrderFront(nil)
            privateHost.checkNavigate(privateText, disposition: "current")
            browserCheckPhase = 5
        case 2, 3, 5, 6:
            let isPrivate = browserCheckPhase >= 5
            let zip = browserCheckPhase == 3 || browserCheckPhase == 6
            guard let window = isPrivate ? privateChildren().first?.host : host else { wait("private download window"); return }
            let mode = isPrivate ? "private" : "regular"
            let zipURL = base + (isPrivate ? "/private-zip-download" : "/zip-download")
            let name = zip ? "\(mode)-check.zip" : (isPrivate ? "private-check.txt" : "complete-check.txt")
            let path = (check.directory as NSString).appendingPathComponent(name)
            let items = window.downloads()
            guard items.contains(where: { $0["path"] as? String == path && $0["state"] as? Int == 1 }),
                  FileManager.default.fileExists(atPath: path), window.checkInProgressDownloadCount() == 0,
                  window.window().attachedSheet == nil else { wait("completed \(name) without a prompt"); return }
            check.inspect(path, sample: mode + (zip ? "_zip" : "_txt"),
                          expectedURL: zip ? zipURL : (isPrivate ? privateText : regularText))
            if !zip {
                window.checkNavigate(zipURL, disposition: "current")
                browserCheckPhase += 1
                return
            }
            if !isPrivate {
                host.checkCreateIncognito()
                browserCheckPhase = 4
                return
            }
            check.mark("private_download_saved", true)
            check.mark("private_list_has_download", items.count == 2)
            guard let guid = items.first(where: { $0["url"] as? String == privateText })?["id"] as? String else { wait("private list item"); return }
            check.guid = guid
            // The regular window's own model never receives the private manager's items.
            let regularIDs = Set(sidebar?.checkDownloadIDs ?? [])
            check.mark("private_regular_list_clean", regularIDs.isDisjoint(with: items.compactMap { $0["id"] as? String }))
            window.close()
            browserCheckPhase = 7
        case 7:
            guard privateChildren().isEmpty, PrivateWorkspaces.liveCount == 0 else { wait("last private window closed"); return }
            guard FileManager.default.fileExists(atPath: (check.directory as NSString).appendingPathComponent("private-check.txt")) else {
                wait("downloaded file kept"); return
            }
            check.mark("private_file_kept")
            host.checkCreateIncognito()
            browserCheckPhase = 8
        case 8:
            guard let child = privateChildren().first, let privateHost = child.host else { wait("new private window"); return }
            check.mark("private_list_released", privateHost.downloads().isEmpty)
            let result = check.diagnostics()
            finishBrowserCheck(ok: (result["failed_conditions"] as? [String] ?? ["invalid"]).isEmpty &&
                               host.checkStockBrowsers() == 0, values: result)
        default:
            break
        }
    }
}
