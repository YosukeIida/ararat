import AppKit
import Foundation
import Testing
@testable import Ararat

@MainActor
@Test func peekFixtureTitleReportsDocumentAndElementFocusIndependently() {
    let inactiveDocument = PeekCheck.fixtureFocus("peek-source:0:1:input#source")
    #expect(inactiveDocument.documentHasFocus == false)
    #expect(inactiveDocument.activeElementIsSource == true)
    #expect(inactiveDocument.mouseDownTarget == "input#source")

    let unfocusedLink = PeekCheck.fixtureFocus("peek-link:1:0:")
    #expect(unfocusedLink.documentHasFocus == true)
    #expect(unfocusedLink.activeElementIsSource == false)
    #expect(unfocusedLink.mouseDownTarget == nil)

    let blankLink = PeekCheck.fixtureFocus("peek-blank:1:1:a#link")
    #expect(blankLink.documentHasFocus == true)
    #expect(blankLink.activeElementIsSource == true)
    #expect(blankLink.mouseDownTarget == "a#link")

    let unknown = PeekCheck.fixtureFocus("peek-source")
    #expect(unknown.documentHasFocus == nil)
    #expect(unknown.activeElementIsSource == nil)
    #expect(unknown.mouseDownTarget == nil)
}

@MainActor
@Test func peekLinkMenuConfirmsOnlyTheHighlightedItem() {
    #expect(Runtime.linkMenuKey(highlighted: nil, target: 3).code == 125)
    #expect(Runtime.linkMenuKey(highlighted: 1, target: 3).code == 125)
    #expect(Runtime.linkMenuKey(highlighted: 4, target: 3).code == 126)
    #expect(Runtime.linkMenuKey(highlighted: 3, target: 3).code == 36)
}

@MainActor
@Test func peekInputIdentifiesSourceTargetEventModifiersAndHref() {
    let source = "http://127.0.0.1:9000/peek/route?case=off-shift"
    let href = "http://localhost:9000/peek/off-shift"
    let path = "/peek/route-click?source=http%3A%2F%2F127.0.0.1%3A9000%2Fpeek%2Froute%3Fcase%3Doff-shift" +
        "&event=click&target=link&trusted=true&shift=true&meta=false&alt=false&ctrl=false&href=http%3A%2F%2Flocalhost%3A9000%2Fpeek%2Foff-shift"
    let request = "POST \(path) HTTP/1.1 Host: 127.0.0.1:9000"
    func matches(_ line: String) -> Bool {
        PeekCheck.matchesInput(line, source: source, target: "link", event: "click", flags: .shift, href: href)
    }
    #expect(matches(request))
    for (old, new) in [("POST", "GET"), ("target=link", "target=trigger"), ("event=click", "event=mousedown"),
                       ("trusted=true", "trusted=false"), ("shift=true", "shift=false"), ("meta=false", "meta=true"),
                       ("source=http", "source=https"), ("href=http", "href=https")] {
        #expect(!matches(request.replacingOccurrences(of: old, with: new)))
    }
}

@Test(.timeLimit(.minutes(1)))
func promptFixtureServesOnlyLoopbackPages() async throws {
    let server = try PromptFixtureServer()
    defer { server.stop() }
    let port: UInt16 = try await withCheckedThrowingContinuation { continuation in
        server.start { result in continuation.resume(with: result) }
    }
    #expect(port > 0)

    let configuration = URLSessionConfiguration.ephemeral
    configuration.connectionProxyDictionary = [:]
    configuration.timeoutIntervalForRequest = 2
    let session = URLSession(configuration: configuration)
    defer { session.invalidateAndCancel() }

    func response(_ path: String, host: String = "127.0.0.1") async throws -> (HTTPURLResponse, String) {
        let url = try #require(URL(string: "http://\(host):\(port)\(path)"))
        let (data, response) = try await session.data(from: url)
        return (try #require(response as? HTTPURLResponse), String(decoding: data, as: UTF8.self))
    }

    for (path, name) in [("/zip-download", "regular-check.zip"), ("/private-zip-download", "private-check.zip")] {
        let url = try #require(URL(string: "http://127.0.0.1:\(port)\(path)"))
        let (data, reply) = try await session.data(from: url)
        #expect(reply.suggestedFilename == name)
        #expect(reply.mimeType == "application/zip")
        #expect(data == PromptFixtureServer.readmeZip)
    }

    let (_, copyPage) = try await response("/copy-menu")
    let highlight = PromptFixtureServer.copyHighlight
    #expect((20...300).contains(highlight.utf16.count))
    #expect(copyPage.contains("<div>\(highlight)</div>"))
    #expect(copyPage.components(separatedBy: highlight).count == 2)

    for (path, marker) in [
        ("/permissions", "requestNotifications"),
        ("/dialogs", "runAlert"),
        ("/protocol", "Protocol fixture"),
        ("/profiledelete-target", "<title>Target ready</title>"),
        ("/profiledelete-little", "href=\"/profiledelete-download\" download"),
        ("/profiledelete-cookie-read?external", "Profile deletion cookie missing"),
        ("/keyboard", "registerFixtureProtocol"),
        ("/slides", "window.open('/presenter', '_blank', 'popup,width=640,height=360"),
        ("/slides", "window.open('/presenter', 'deck-presenter', 'width=1400,height=820')"),
        ("/slides", "['popup=1', 'toolbar=no', 'plain']"),
        ("/slides", "window.open('/popup-probe?plain', '_blank')"),
        ("/popup-probe?toolbar=no", "document.title = location.search.slice(1)"),
        ("/presenter", "window.opener.postMessage"),
        ("/search?q=example.com", "Search fixture"),
        ("/autofill", "address-submit"),
        ("/webauthn", "runCreate"),
        ("/peek/source", "observeFocus('peek-source', source)"),
        ("/peek/route?case=keyboard", "trigger.onclick = () => link.focus()"),
        ("/peek/route?case=blank", "'peek-blank' : 'peek-link'"),
        ("/peek/route?case=same", "navigator.sendBeacon('/peek/route-click?'"),
        ("/peek/route?case=meeting", "shift: event.shiftKey"),
        ("/peek/route?case=redirect", "source: location.href, user_activation: navigator.userActivation.isActive"),
        ("/peek/route?case=download", "link.href = '/complete-download?peek=1'"),
        ("/peek/route?case=off-shift", "link.target = '_blank'"),
        ("/peek/route?case=off-auto", "anchor?.href"),
        ("/peek/route?case=menu", "'contextmenu', 'keydown'"),
        ("/peek/close", "document.title = 'peek-close:ready'"),
        ("/peek/request?case=back", "navigation.canGoBack"),
        ("/peek/layers", "document.title = 'peek-layers:ready'"),
        ("/peek/shift", "mouseDownTarget, mouseDownCount"),
        ("/peek/beforeunload", "'peek-beforeunload:armed:' + mouseDownTarget"),
        ("/peek/layers", "id=\"resize\""),
        ("/peek/layers", "++mouseDownCount"),
        ("/peek/route?case=request-prompt", "'/peek/request?case=' + mode.slice(8)"),
        ("/peek/route?case=request-source-alert", "mode === 'request-source-alert'"),
        ("/peek/route?case=request-source-alert", "new BroadcastChannel('peek-source-alert')"),
        ("/peek/route?case=request-source-alert", "alert('Peek source fixture')"),
        ("/peek/route?case=request-source-alert", "document.title = 'peek-source-alert:answered'"),
        ("/peek/request?case=source-alert", "case 'source-alert':"),
        ("/peek/request?case=source-alert", "new BroadcastChannel('peek-source-alert')"),
        ("/peek/request?case=source-alert", "channel.postMessage('alert')"),
        ("/peek/request?case=prompt", "prompt('Peek fixture') === null"),
        ("/peek/request?case=file", "addEventListener('cancel'"),
        ("/peek/request?case=picker", "window.showOpenFilePicker()"),
        ("/peek/request?case=notification", "Notification.requestPermission()"),
        ("/peek/request?case=print", "addEventListener('afterprint', () => report('finished'))"),
    ] {
        let (http, body) = try await response(path)
        #expect(http.statusCode == 200)
        #expect(body.contains(marker))
    }
    #expect(server.profileDeleteRequests() == ["/profiledelete-target", "/profiledelete-little", "/profiledelete-cookie-read?external"])

    for (path, handler) in [
        ("/peek/route?case=popup", "trigger.onclick = event => openPopup(event, otherSite + 'popup')"),
        ("/peek/request?case=popup", "openPopup(event, '/peek/popup')"),
    ] {
        let (http, body) = try await response(path)
        #expect(http.statusCode == 200)
        #expect(body.contains("<button id=\"trigger\""))
        #expect(body.contains("is_trusted: event.isTrusted"))
        #expect(body.contains("user_activation: navigator.userActivation.isActive"))
        #expect(body.contains("window.open(url, '_blank', 'popup,width=340,height=260') === null"))
        #expect(body.contains("? 'null' : 'window_proxy'"))
        #expect(body.contains("document.title = 'peek-popup-click:' + JSON.stringify(click)"))
        #expect(body.contains("document.title = 'peek-popup:ready'"))
        let handlerRange = try #require(body.range(of: handler))
        let readyCall = try #require(body.range(of: "popupReady()", options: .backwards))
        #expect(handlerRange.upperBound <= readyCall.lowerBound)
    }

    let trafficBeforeClick = server.peekRouteRequests().count
    let clickPath = "/peek/route-click?mode=meeting&target=link&trusted=true&shift=true"
    var click = URLRequest(url: try #require(URL(string: "http://127.0.0.1:\(port)\(clickPath)")))
    click.httpMethod = "POST"
    let (_, receipt) = try await session.data(for: click)
    #expect((receipt as? HTTPURLResponse)?.statusCode == 204)
    let (destination, _) = try await response("/peek/blank", host: "localhost")
    #expect(destination.statusCode == 200)
    let (sameSite, _) = try await response("/peek/same")
    #expect(sameSite.statusCode == 200)
    let (popup, popupBody) = try await response("/peek/popup", host: "localhost")
    #expect(popup.statusCode == 200)
    #expect(popupBody.contains("if (window.opener) document.title += ':opener'"))
    let (redirected, redirectedBody) = try await response("/peek/redirect", host: "localhost")
    #expect(redirected.statusCode == 200)
    #expect(redirected.url?.absoluteString == "http://127.0.0.1:\(port)/peek/redirected")
    #expect(redirectedBody.contains("peek-preview"))
    _ = try await response("/peek/off-shift", host: "localhost")
    _ = try await response("/peek/shift")
    _ = try await response("/complete-download?peek=committed")
    #expect(server.peekRouteRequests().dropFirst(trafficBeforeClick).map { $0.lowercased() } == [
        "post \(clickPath) http/1.1 host: 127.0.0.1:\(port)",
        "get /peek/blank http/1.1 host: localhost:\(port)",
        "get /peek/same http/1.1 host: 127.0.0.1:\(port)",
        "get /peek/popup http/1.1 host: localhost:\(port)",
        "get /peek/redirect http/1.1 host: localhost:\(port)",
        "get /peek/redirected http/1.1 host: 127.0.0.1:\(port)",
        "get /peek/off-shift http/1.1 host: localhost:\(port)",
        "get /peek/shift http/1.1 host: 127.0.0.1:\(port)",
        "get /complete-download?peek=committed http/1.1 host: 127.0.0.1:\(port)",
    ])

    #expect(server.receivedPeekGET("http://localhost:\(port)/peek/off-shift", since: trafficBeforeClick))
    #expect(!server.receivedPeekGET("http://127.0.0.1:\(port)/peek/off-shift", since: trafficBeforeClick))
    #expect(!server.receivedPeekGET("http://localhost:\(port)/peek/off-shift", since: server.peekRouteRequests().count))
    #expect(server.receivedPeekGET("http://127.0.0.1:\(port)/complete-download?peek=committed", since: trafficBeforeClick))
    #expect(!server.receivedPeekGET("http://127.0.0.1:\(port)/complete-download?peek=1", since: trafficBeforeClick))

    let (query, queryBody) = try await response("/autofill?submitted=address")
    #expect(query.statusCode == 200)
    #expect(queryBody.contains("address-submit"))

    let (login, form) = try await response("/password-login?case=save")
    #expect(login.statusCode == 200)
    #expect(form.contains("action=\"/password-success\" method=\"post\""))
    #expect(form.contains("autocomplete=\"username\""))
    #expect(form.contains("autocomplete=\"current-password\""))
    let (successGET, _) = try await response("/password-success")
    #expect(successGET.statusCode == 404)
    var submission = URLRequest(url: try #require(URL(string: "http://127.0.0.1:\(port)/password-success")))
    submission.httpMethod = "POST"
    submission.httpBody = Data("username=fixture&password=fixture".utf8)
    let (successPage, successPOST) = try await session.data(for: submission)
    #expect((successPOST as? HTTPURLResponse)?.statusCode == 200)
    #expect(!String(decoding: successPage, as: UTF8.self).contains("<form"))

    let (auth, authBody) = try await response("/auth")
    #expect(auth.statusCode == 401)
    #expect(auth.value(forHTTPHeaderField: "WWW-Authenticate") == "Basic realm=\"Ararat fixture\"")
    #expect(authBody.contains("401 body"))
    #expect(authBody.contains("dataset.auth = 'body'"))

    let (peekAuth, peekAuthBody) = try await response("/peek/auth")
    #expect(peekAuth.statusCode == 401)
    #expect(peekAuth.value(forHTTPHeaderField: "WWW-Authenticate") == "Basic realm=\"Ararat Peek fixture\"")
    #expect(peekAuthBody.contains("peek-auth-cancelled"))

    let (missing, _) = try await response("/missing")
    #expect(missing.statusCode == 404)
    await #expect(throws: (any Error).self) { try await response("/permissions", host: "127.0.0.2") }
}

@MainActor
@Test(arguments: [
    ("button#trigger", true, true, false, true),
    ("button#trigger", true, true, true, false),
    ("button#trigger", true, false, false, false),
    ("button#trigger", false, true, false, false),
    ("a#link", true, true, false, false),
])
func peekPopupTimeoutDistinguishesMissingPopup(
    target: String, trusted: Bool, activated: Bool, hasNewPopup: Bool, blocked: Bool
) {
    let title = #"peek-popup-click:{"target":"\#(target)","is_trusted":\#(trusted),"user_activation":\#(activated),"open_return":"null"}"#
    #expect(PeekCheck.popupTimeoutIsBlocked(title, hasNewPopup: hasNewPopup) == blocked)
}

@MainActor
@Test func peekPopupTitleReportsClickAndActivation() throws {
    #expect(PeekCheck.popupClick("peek-popup:ready") == nil)
    #expect(!PeekCheck.popupTimeoutIsBlocked("peek-popup:ready", hasNewPopup: false))
    let click = try #require(PeekCheck.popupClick(
        #"peek-popup-click:{"target":"button#trigger","is_trusted":true,"user_activation":false,"open_return":"null"}"#
    ))
    #expect(click["target"] as? String == "button#trigger")
    #expect(click["is_trusted"] as? Bool == true)
    #expect(click["user_activation"] as? Bool == false)
    #expect(click["open_return"] as? String == "null")
}

@Test(.timeLimit(.minutes(1)))
func downloadsFixtureCompletesAndSupportsRangeResume() async throws {
    let server = try PromptFixtureServer()
    defer { server.stop() }
    let port: UInt16 = try await withCheckedThrowingContinuation { continuation in server.start { continuation.resume(with: $0) } }
    let session = URLSession(configuration: .ephemeral)
    defer { session.invalidateAndCancel() }
    let complete = try #require(URL(string: "http://127.0.0.1:\(port)/complete-download"))
    let (data, response) = try await session.data(from: complete)
    #expect((response as? HTTPURLResponse)?.statusCode == 200)
    #expect(data.count == 8192)
    let resume = try #require(URL(string: "http://127.0.0.1:\(port)/resume-download"))
    await #expect(throws: (any Error).self) { try await session.data(from: resume) }
    var request = URLRequest(url: resume)
    request.setValue("bytes=32768-", forHTTPHeaderField: "Range")
    await #expect(throws: (any Error).self) { try await session.data(for: request) }
    await withCheckedContinuation { continuation in server.allowDownloadResume { continuation.resume() } }
    let (tail, rangeResponse) = try await session.data(for: request)
    let http = try #require(rangeResponse as? HTTPURLResponse)
    #expect(http.statusCode == 206)
    #expect(http.value(forHTTPHeaderField: "Content-Range") == "bytes 32768-262143/262144")
    #expect(tail.count == 262144 - 32768)
}

@MainActor
@Test(.timeLimit(.minutes(1)))
func profileDeleteDownloadStreamsBeforeRelease() async throws {
    let server = try PromptFixtureServer()
    defer { server.stop() }
    let port: UInt16 = try await withCheckedThrowingContinuation { continuation in server.start { continuation.resume(with: $0) } }
    let configuration = URLSessionConfiguration.ephemeral
    configuration.timeoutIntervalForRequest = 5
    let session = URLSession(configuration: configuration)
    defer { session.invalidateAndCancel() }
    let url = try #require(URL(string: "http://127.0.0.1:\(port)/profiledelete-download"))
    let (bytes, response) = try await session.bytes(from: url)
    #expect(response.expectedContentLength == 8192)
    var body = Data()
    var release: Task<Void, Error>?
    defer { release?.cancel() }
    for try await byte in bytes {
        body.append(byte)
        if body.count == 4096 {
            release = Task {
                try await Task.sleep(for: .milliseconds(200))
                #expect(body.count == 4096)
                server.finishProfileDeleteDownload()
            }
        }
    }
    try await release?.value
    #expect(body == Data(repeating: 65, count: 8192))
}

@Test(.timeLimit(.minutes(1)))
func peekDownloadFixtureHoldsAttachmentUntilReleased() async throws {
    let server = try PromptFixtureServer()
    defer { server.stop() }
    let port: UInt16 = try await withCheckedThrowingContinuation { continuation in server.start { continuation.resume(with: $0) } }
    let configuration = URLSessionConfiguration.ephemeral
    configuration.timeoutIntervalForRequest = 5
    let session = URLSession(configuration: configuration)
    defer { session.invalidateAndCancel() }
    let url = try #require(URL(string: "http://127.0.0.1:\(port)/complete-download?peek=1"))

    #expect(!server.hasPendingPeekDownload)
    #expect(!server.releasePeekDownload())
    async let attachment = session.data(from: url)
    let deadline = ContinuousClock.now + .seconds(3)
    while !server.hasPendingPeekDownload && ContinuousClock.now < deadline {
        try await Task.sleep(for: .milliseconds(10))
    }
    try #require(server.hasPendingPeekDownload)
    #expect(server.peekRouteRequests().map { $0.lowercased() } == ["get /complete-download?peek=1 http/1.1 host: 127.0.0.1:\(port)"])
    #expect(server.releasePeekDownload())
    #expect(!server.hasPendingPeekDownload)
    #expect(!server.releasePeekDownload())
    let (data, response) = try await attachment
    let http = try #require(response as? HTTPURLResponse)
    #expect(http.statusCode == 200)
    #expect(http.value(forHTTPHeaderField: "Content-Disposition") == "attachment; filename=complete-check.txt")
    #expect(data == Data(repeating: 65, count: 8192))
}

@MainActor
@Test func peekPrintEscapeDistinguishesRendererFocusFromAnotherViewOfTheSameClass() {
    let renderer = NSView()
    let child = NSView()
    renderer.addSubview(child)
    #expect(PeekCheck.printResponder(renderer, renderer: renderer, prefix: "target") ==
            "target_first_responder=NSView target_in_print_renderer=true")
    #expect(PeekCheck.printResponder(child, renderer: renderer, prefix: "key") ==
            "key_first_responder=NSView key_in_print_renderer=true")
    #expect(PeekCheck.printResponder(NSView(), renderer: renderer, prefix: "key") ==
            "key_first_responder=NSView key_in_print_renderer=false")
    #expect(PeekCheck.printResponder(nil, renderer: nil, prefix: "key") ==
            "key_first_responder=none key_in_print_renderer=false")
}

@MainActor
@Test func peekPrintActivationWaitsForPreviewControlsAndInput() {
    let area = NSAccessibilityElement()
    let heading = NSAccessibilityElement()
    heading.setAccessibilityRole(NSAccessibility.Role(rawValue: "AXHeading"))
    let button = NSAccessibilityElement()
    button.setAccessibilityRole(.button)
    button.setAccessibilityEnabled(false)
    let pdfArea = NSAccessibilityElement()
    pdfArea.setAccessibilityRole(NSAccessibility.Role(rawValue: "AXWebArea"))
    let pdfButton = NSAccessibilityElement()
    pdfButton.setAccessibilityRole(.button)
    pdfButton.setAccessibilityEnabled(true)
    pdfArea.setAccessibilityChildren([pdfButton])
    area.setAccessibilityChildren([heading, button, pdfArea])

    var router = ["widget_present": true, "active": true, "blocked": false, "ignoring": false, "context_menu_open": false]
    #expect(PeekCheck.printPreviewHeading(in: area, router: router) == nil)
    button.setAccessibilityEnabled(true)
    for flag in ["active", "blocked", "ignoring"] {
        router[flag]?.toggle()
        #expect(PeekCheck.printPreviewHeading(in: area, router: router) == nil)
        router[flag]?.toggle()
    }
    #expect(PeekCheck.printPreviewHeading(in: area, router: router) === heading)
}
