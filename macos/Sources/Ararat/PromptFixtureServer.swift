import Foundation
import Network

final class PromptFixtureServer {
  static let copyHighlight = "AraratHighlightSample"
  static let readmeZip = Data(base64Encoded: "UEsDBAoAAAAAAM5GjV1c4htOFgAAABYAAAAKAAAAcmVhZG1lLnR4dEFyYXJhdCBkb3dubG9hZCBjaGVjawpQSwECHgMKAAAAAADORo1dXOIbThYAAAAWAAAACgAAAAAAAAAAAAAApIEAAAAAcmVhZG1lLnR4dFBLBQYAAAAAAQABADgAAAA+AAAAAAA=")!
  private let listener: NWListener
  private let tracePasswordPrompt: Bool
  private let queue = DispatchQueue(label: "ararat.prompt-fixture")
  private var suggestions: [String] = []
  private var searches: [String] = []
  private var resumeAllowed = false
  private var pendingConnections: [NWConnection] = []
  private var pendingPeekDownload: (() -> Void)?
  private var peekRouteTraffic: [String] = []
  private var profileDeleteDownloads: [NWConnection] = []
  private var profileDeletePaths: [String] = []

  init(tracePasswordPrompt: Bool = false) throws {
    self.tracePasswordPrompt = tracePasswordPrompt
    let parameters = NWParameters.tcp
    parameters.requiredLocalEndpoint = .hostPort(host: "127.0.0.1", port: .any)
    listener = try NWListener(using: parameters)
  }

  func start(ready: @escaping (Result<UInt16, Error>) -> Void) {
    listener.stateUpdateHandler = { [weak self] state in
      switch state {
      case .ready:
        if let port = self?.listener.port { ready(.success(port.rawValue)) }
      case .failed(let error): ready(.failure(error))
      default: break
      }
    }
    listener.newConnectionHandler = { [weak self] connection in
      guard let self else { connection.cancel(); return }
      connection.start(queue: self.queue)
      self.receive(connection, data: Data())
    }
    listener.start(queue: queue)
  }

  func stop() { listener.cancel() }

  private static let peekInputProbe = """
    function afterRender(callback) { requestAnimationFrame(() => requestAnimationFrame(callback)) }
    for (const type of ['mousedown', 'click', 'contextmenu', 'keydown']) {
      document.addEventListener(type, event => {
        const anchor = event.target.closest('a')
        const fields = new URLSearchParams({
          mode: new URLSearchParams(location.search).get('case') || location.pathname,
          target: event.target.id || event.target.localName, trusted: event.isTrusted,
          href: anchor?.href || '', disposition: anchor?.target || '', shift: event.shiftKey,
          meta: event.metaKey, alt: event.altKey, ctrl: event.ctrlKey, event: type,
          key: event.key || '', source: location.href, user_activation: navigator.userActivation.isActive
        })
        navigator.sendBeacon('/peek/route-click?' + fields)
      }, true)
    }
    """

  private static let peekFocusProbe = """
    function observeFocus(label, source) {
      let rendered = false
      let mouseDownTarget = ''
      function update() {
        if (!rendered) return
        document.title = [label, Number(document.hasFocus()), Number(document.activeElement === source), mouseDownTarget].join(':')
      }
      addEventListener('focus', () => setTimeout(update), true)
      addEventListener('blur', () => setTimeout(update), true)
      document.addEventListener('visibilitychange', update)
      document.addEventListener('mousedown', event => {
        const target = event.target
        mouseDownTarget = target.localName + (target.id ? '#' + target.id : '')
        setTimeout(update)
      }, true)
      requestAnimationFrame(() => requestAnimationFrame(() => {
        rendered = true
        update()
      }))
    }
    """

  private static let peekSourcePage = """
    <!doctype html><title>peek-source</title>
    <style>input,a{position:absolute;left:12px} input{top:12px} a{padding:8px} #shift{top:52px} #auto{top:92px}</style>
    <input id="source" value="source">
    <a id="shift" href="/peek/shift">Shift link</a><a id="auto">Cross-site link</a>
    <script>
      \(peekInputProbe)
      const source = document.getElementById('source')
      const shift = document.getElementById('shift')
      const auto = document.getElementById('auto')
      auto.href = 'http://localhost:' + location.port + '/peek/automatic'
      if (location.search) shift.href = '/peek/private'
      for (const link of [shift, auto]) link.onmousedown = event => event.preventDefault()
      \(peekFocusProbe)
      observeFocus('peek-source', source)
    </script>
    """

  private static let peekPreviewPage = """
    <!doctype html><title>peek-preview</title>
    <style>body{min-height:2400px} input{position:fixed;top:16px;left:12px}</style>
    <input id="value" autofocus>
    <script>
      \(peekInputProbe)
      const input = document.getElementById('value')
      let rendered = false
      let mouseDownTarget = ''
      let mouseDownCount = 0
      function update() {
        if (!rendered) return
        document.title = ['peek-preview', input.value, Math.round(scrollY), document.visibilityState,
          mouseDownTarget, mouseDownCount].join(':')
      }
      document.addEventListener('mousedown', event => {
        const target = event.target
        mouseDownTarget = target.localName + (target.id ? '#' + target.id : '')
        ++mouseDownCount
        update()
      }, true)
      input.oninput = () => { scrollTo(0, 420); update() }
      addEventListener('scroll', update)
      document.addEventListener('visibilitychange', update)
      addEventListener('load', () => afterRender(() => { rendered = true; update() }))
    </script>
    """

  private static let peekPopupProbe = """
    function openPopup(event, url) {
      const target = event.currentTarget
      const click = {target: target.localName + '#' + target.id, is_trusted: event.isTrusted,
        user_activation: navigator.userActivation.isActive, open_return: 'pending'}
      const report = () => { document.title = 'peek-popup-click:' + JSON.stringify(click) }
      report()
      try {
        click.open_return = window.open(url, '_blank', 'popup,width=340,height=260') === null
          ? 'null' : 'window_proxy'
      } catch (error) {
        click.open_return = 'exception'
        throw error
      } finally {
        report()
      }
    }
    function popupReady() {
      requestAnimationFrame(() => requestAnimationFrame(() => { document.title = 'peek-popup:ready' }))
    }
    """

  private static let peekRoutePage = """
    <!doctype html><title>peek-route</title>
    <style>button, #link{position:absolute;left:12px;top:52px;padding:8px;width:140px;text-align:left}</style>
    <a id="link" href="/peek/shift">Test link</a>
    <button id="trigger" hidden>Test script</button>
    <script>
      \(peekInputProbe)
      \(peekFocusProbe)
      \(peekPopupProbe)
      const mode = new URLSearchParams(location.search).get('case')
      const otherSite = 'http://localhost:' + location.port + '/peek/'
      const link = document.getElementById('link')
      const trigger = document.getElementById('trigger')
      if (mode === 'blank' || mode === 'shift-blank' || mode === 'off-shift') {
        link.href = mode === 'shift-blank' ? '/peek/shift-blank' : otherSite + mode
        link.target = '_blank'
      } else if (mode === 'meeting') {
        link.href = 'https://meet.google.com/abc-defg-hij'
      } else if (mode === 'synthetic' || mode === 'popup') {
        link.href = otherSite + 'synthetic'
        link.hidden = true
        trigger.hidden = false
        if (mode === 'synthetic') {
          trigger.onclick = () => link.click()
        } else {
          trigger.onclick = event => openPopup(event, otherSite + 'popup')
          popupReady()
        }
      } else if (mode === 'same' || mode === 'today' || mode === 'command' || mode === 'off-auto' || mode === 'keyboard') {
        link.href = (mode === 'same' ? '/peek/' : otherSite) + mode
        if (mode === 'keyboard') {
          trigger.hidden = false
          trigger.style.top = '12px'
          trigger.textContent = 'Focus link'
          trigger.onclick = () => link.focus()
        }
      } else if (mode === 'download') {
        link.href = '/complete-download?peek=1'
      } else if (mode === 'redirect') {
        link.href = otherSite + 'redirect'
      } else if (mode === 'loading' || mode === 'stale') {
        link.href = '/switcher/slow?peek=' + mode
      } else if (mode.startsWith('request-')) {
        link.href = '/peek/request?case=' + mode.slice(8)
        if (mode === 'request-source-alert') {
          const channel = new BroadcastChannel('peek-source-alert')
          channel.onmessage = () => {
            alert('Peek source fixture')
            document.title = 'peek-source-alert:answered'
          }
        }
      } else if (mode === 'beforeunload' || mode === 'close' || mode === 'layers') {
        link.href = '/peek/' + mode
      }
      if (mode === 'request-source-alert') {
        afterRender(() => { document.title = 'peek-route:ready' })
      } else if (mode !== 'popup') {
        observeFocus(link.target === '_blank' ? 'peek-blank' : 'peek-link', link)
      }
    </script>
    """

  private static let peekRequestPage = """
    <!doctype html><title>peek-request</title>
    <style>#trigger,#file,#link{position:absolute;top:52px;left:12px;width:145px;padding:8px}</style>
    <button id="trigger">Request</button>
    <input id="file" type="file" hidden>
    <a id="link" href="/peek/popup" target="_blank" hidden>Open target blank</a>
    <script>
      \(peekInputProbe)
      \(peekPopupProbe)
      const mode = new URLSearchParams(location.search).get('case')
      const button = document.querySelector('#trigger')
      const input = document.querySelector('#file')
      const link = document.querySelector('#link')
      const report = value => { document.title = 'peek-request:' + mode + ':' + value }
      if (mode === 'file') {
        button.hidden = true
        input.hidden = false
        input.addEventListener('cancel', () => report('cancelled'))
        input.addEventListener('change', () => report('selected'))
      }
      if (mode === 'blank' || mode === 'download') {
        button.hidden = true
        link.hidden = false
        link.addEventListener('click', () => report('clicked'))
        if (mode === 'download') {
          link.removeAttribute('target')
          link.href = '/complete-download?peek=committed'
          link.textContent = 'Download fixture'
          link.download = 'peek-fixture.bin'
        }
      }
      addEventListener('beforeprint', () => report('printing'))
      addEventListener('afterprint', () => report('finished'))
      button.onclick = async event => {
        switch (mode) {
          case 'alert': alert('Peek fixture'); report('dismissed'); break
          case 'source-alert': {
            const channel = new BroadcastChannel('peek-source-alert')
            channel.postMessage('alert')
            channel.close()
            break
          }
          case 'confirm': report(confirm('Peek fixture')); break
          case 'prompt': report(prompt('Peek fixture') === null ? 'null' : 'accepted'); break
          case 'picker':
            try { await window.showOpenFilePicker(); report('selected') }
            catch (error) { report(error.name) }
            break
          case 'media':
            try {
              const stream = await navigator.mediaDevices.getUserMedia({video: true, audio: true})
              stream.getTracks().forEach(track => track.stop())
              report('granted')
            } catch (error) { report(error.name) }
            break
          case 'location': {
            const status = await navigator.permissions.query({name: 'geolocation'})
            const before = status.state
            navigator.geolocation.getCurrentPosition(
              () => report('granted'),
              async error => {
                const after = await navigator.permissions.query({name: 'geolocation'})
                report(error.code === error.PERMISSION_DENIED && before === after.state ? 'denied' : 'unexpected')
              })
            break
          }
          case 'notification': {
            const before = Notification.permission
            const result = await Notification.requestPermission()
            report(result === 'denied' && before === Notification.permission ? 'denied' : 'unexpected')
            break
          }
          case 'auth': location.href = '/peek/auth'; break
          case 'fullscreen':
            try { await button.requestFullscreen(); report('entered') }
            catch { report(document.fullscreenElement ? 'entered' : 'refused') }
            break
          case 'print': window.print(); break
          case 'popup':
            openPopup(event, '/peek/popup')
            break
          case 'back':
            history.back()
            afterRender(() => report(navigation.canGoBack ? 'has-history' : 'stayed'))
            break
        }
      }
      if (mode === 'popup') popupReady()
      else afterRender(() => { document.title = 'peek-request:ready' })
    </script>
    """

  func suggestRequests() -> (suggestions: [String], searches: [String]) {
    queue.sync { (suggestions, searches) }
  }

  func peekRouteRequests() -> [String] { queue.sync { peekRouteTraffic } }
  func receivedPeekGET(_ url: String, since offset: Int) -> Bool {
    guard let parts = URLComponents(string: url), let host = parts.host, let port = parts.port else { return false }
    let target = parts.percentEncodedPath + (parts.percentEncodedQuery.map { "?" + $0 } ?? "")
    let prefix = "GET \(target) HTTP/1.1 "
    return peekRouteRequests().dropFirst(offset).contains {
      $0.hasPrefix(prefix) && $0.dropFirst(prefix.count).lowercased() == "host: \(host.lowercased()):\(port)"
    }
  }
  var hasPendingPeekDownload: Bool { queue.sync { pendingPeekDownload != nil } }

  func allowDownloadResume(_ completion: @escaping () -> Void) {
    queue.async { self.resumeAllowed = true; completion() }
  }

  func releasePeekDownload() -> Bool {
    queue.sync {
      guard let send = pendingPeekDownload else { return false }
      pendingPeekDownload = nil
      send()
      return true
    }
  }

  func finishProfileDeleteDownload() {
    queue.async {
      for connection in self.profileDeleteDownloads {
        connection.send(content: Data(repeating: 65, count: 4096),
                        completion: .contentProcessed { _ in connection.cancel() })
      }
      self.profileDeleteDownloads.removeAll()
    }
  }

  func profileDeleteRequests() -> [String] { queue.sync { profileDeletePaths } }

  private func receive(_ connection: NWConnection, data: Data) {
    connection.receive(minimumIncompleteLength: 1, maximumLength: 8192) { chunk, _, complete, error in
      var request = data
      if let chunk { request.append(chunk) }
      if request.first == 0x16 {
        connection.send(content: Data("HTTP/1.1 400 Bad Request\r\nConnection: close\r\n\r\n".utf8),
                        completion: .contentProcessed { _ in connection.cancel() })
        return
      }
      if let headerEnd = request.range(of: Data("\r\n\r\n".utf8)) {
        let headerLines = String(decoding: request[..<headerEnd.lowerBound], as: UTF8.self)
          .components(separatedBy: "\r\n")
        let line = headerLines.first ?? ""
        let target = line.split(separator: " ").dropFirst().first.map(String.init) ?? ""
        let path = String(target.split(separator: "?", maxSplits: 1).first ?? "")
        if line.hasPrefix("GET "), path.hasPrefix("/profiledelete-") { self.profileDeletePaths.append(target) }
        let peekAttachment = line.hasPrefix("GET ") && target == "/complete-download?peek=1"
        if path.hasPrefix("/peek/") || target.hasPrefix("/complete-download?peek=") || target.hasPrefix("/switcher/slow?peek=") {
          let host = headerLines.first { $0.lowercased().hasPrefix("host:") } ?? ""
          self.peekRouteTraffic.append("\(line) \(host)")
        }
        if path == "/password-success", line.hasPrefix("POST ") {
          let length = headerLines.dropFirst().first {
            $0.lowercased().hasPrefix("content-length:")
          }.flatMap { Int($0.dropFirst("content-length:".count).trimmingCharacters(in: .whitespaces)) }
          guard let length, (1...4096).contains(length) else { connection.cancel(); return }
          if request.count - headerEnd.upperBound < length {
            if complete || error != nil { connection.cancel() }
            else { self.receive(connection, data: request) }
            return
          }
          if self.tracePasswordPrompt {
            FileHandle.standardError.write(Data("ararat-trace: password-fixture post_received success_page=form_gone\n".utf8))
          }
        }
        if path == "/switcher/slow" {
          self.pendingConnections.append(connection)
          return
        }
        if path == "/switcher/icon.png" {
          let icon = Data(base64Encoded: "iVBORw0KGgoAAAANSUhEUgAAABAAAAAQCAIAAACQkWg2AAAAFklEQVR4nGP4f06OJMQwqmFUw/DVAADoIOsQc8wSkwAAAABJRU5ErkJggg==")!
          let header = "HTTP/1.1 200 OK\r\nContent-Type: image/png\r\nContent-Length: \(icon.count)\r\nConnection: close\r\n\r\n"
          connection.send(content: Data(header.utf8) + icon, completion: .contentProcessed { _ in connection.cancel() })
          return
        }
        if path == "/pending" {
          self.pendingConnections.append(connection)
          let response = "HTTP/1.1 200 OK\r\nContent-Type: text/html\r\nContent-Length: 100000\r\n\r\n<title>Pending</title>"
          connection.send(content: Data(response.utf8), completion: .contentProcessed { _ in })
          return
        }
        if path == "/profiledelete-download" {
          self.profileDeleteDownloads.append(connection)
          let response = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=profiledelete.bin\r\nContent-Length: 8192\r\nCache-Control: no-store\r\n\r\n"
          connection.send(content: Data(response.utf8) + Data(repeating: 65, count: 4096), completion: .contentProcessed { _ in })
          return
        }
        if path == "/slow-download" || path == "/pausable-download" {
          let total = path == "/pausable-download" ? 32768 : 1048576
          let name = path == "/pausable-download" ? "pausable-check.bin" : "fixture.bin"
          let header = "HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\(name)\r\nContent-Length: \(total)\r\nCache-Control: no-store\r\n\r\n"
          connection.send(content: Data(header.utf8), completion: .contentProcessed { error in
            if error == nil { Self.sendDownloadChunk(connection, remaining: total) } else { connection.cancel() }
          })
          return
        }
        if path == "/zip-download" || path == "/private-zip-download" {
          let name = path == "/zip-download" ? "regular-check.zip" : "private-check.zip"
          let header = "HTTP/1.1 200 OK\r\nContent-Type: application/zip\r\nContent-Disposition: attachment; filename=\(name)\r\nContent-Length: \(Self.readmeZip.count)\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
          connection.send(content: Data(header.utf8) + Self.readmeZip, completion: .contentProcessed { _ in connection.cancel() })
          return
        }
        if path == "/complete-download" || path == "/private-download" || path == "/resume-download" {
          let name = path == "/private-download" ? "private-check.txt" : path == "/resume-download" ? "resume-check.bin" : "complete-check.txt"
          let total = path == "/resume-download" ? 262144 : 8192
          let rangeLine = request.split(separator: 10).map { String(decoding: $0, as: UTF8.self).trimmingCharacters(in: .whitespacesAndNewlines) }
            .first { $0.lowercased().hasPrefix("range: bytes=") }
          let start = rangeLine.flatMap { Int($0.dropFirst("range: bytes=".count).split(separator: "-").first ?? "") }
          let offset = start.flatMap { $0 >= 0 && $0 < total ? $0 : nil } ?? 0
          let partial = path == "/resume-download" && !self.resumeAllowed
          let count = partial ? min(32768, max(0, total - offset - 1)) : total - offset
          let rangeHeader = start == nil ? "" : "Content-Range: bytes \(offset)-\(total - 1)/\(total)\r\n"
          let header = "HTTP/1.1 \(start == nil ? "200 OK" : "206 Partial Content")\r\nContent-Type: application/octet-stream\r\nContent-Disposition: attachment; filename=\(name)\r\nContent-Length: \(start == nil ? total : total - offset)\r\nAccept-Ranges: bytes\r\nETag: \"ararat-download-fixture\"\r\nCache-Control: no-store\r\nConnection: close\r\n\(rangeHeader)\r\n"
          let send = {
            connection.send(content: Data(header.utf8) + Data(repeating: 65, count: count),
                            completion: .contentProcessed { _ in connection.cancel() })
          }
          if peekAttachment { self.pendingPeekDownload = send } else { send() }
          return
        }
        if path == "/suggest" || path == "/search" {
          let encodedQuery = URLComponents(string: target)?.percentEncodedQueryItems?.first { $0.name == "q" }?.value ?? ""
          let query = encodedQuery.replacingOccurrences(of: "+", with: " ").removingPercentEncoding ?? ""
          if path == "/search" {
            self.searches.append(query)
          } else {
            self.suggestions.append(query)
            let candidates = query == "どらえもん" ? ["ドラえもん", "ドラえもん映画"] : [query + " fixture"]
            let body = (try? JSONSerialization.data(withJSONObject: [query, candidates])) ?? Data()
            let headers = "HTTP/1.1 200 OK\r\nContent-Type: application/json; charset=utf-8\r\nContent-Length: \(body.count)\r\nCache-Control: no-store\r\nConnection: close\r\n\r\n"
            let delay: DispatchTimeInterval = query == "slow query" ? .seconds(1) : .milliseconds(0)
            self.queue.asyncAfter(deadline: .now() + delay) {
              connection.send(content: Data(headers.utf8) + body, completion: .contentProcessed { _ in connection.cancel() })
            }
            return
          }
        }
        let (status, headers, body): (String, String, String)
        switch path {
        case "/copy-menu":
          status = "200 OK"; headers = ""; body = """
          <!doctype html><style>
          body{margin:0;font:20px/48px sans-serif}img,a,video,div{display:block;width:200px;height:48px}
          video{object-fit:fill}
          </style><img id="picture"><a href="/copy-menu?target">Copy this link</a>
          <video muted autoplay playsinline></video><div>\(Self.copyHighlight)</div>
          <script>
          const canvas = document.createElement('canvas'), ctx = canvas.getContext('2d')
          canvas.width = 64; canvas.height = 32
          ctx.fillStyle = 'red'; ctx.fillRect(0,0,64,32)
          picture.src = canvas.toDataURL()
          const video = document.querySelector('video')
          canvas.width = 200; canvas.height = 48
          video.srcObject = canvas.captureStream(10)
          ctx.fillStyle = 'blue'
          setInterval(() => ctx.fillRect(0,0,200,48), 100)
          video.requestVideoFrameCallback(async () => {
            await picture.decode()
            document.title = 'Copy ready'
          })
          document.querySelector('div').onclick = e => getSelection().selectAllChildren(e.target)
          </script>
          """
        case "/peek/source":
          status = "200 OK"; headers = ""; body = Self.peekSourcePage
        case "/peek/route":
          status = "200 OK"; headers = ""; body = Self.peekRoutePage
        case "/peek/route-click":
          status = "204 No Content"; headers = ""; body = ""
        case "/peek/layers":
          status = "200 OK"; headers = ""; body = """
            <!doctype html><title>peek-layers</title>
            <style>button{position:absolute;left:12px;width:140px} #resize{top:12px}</style>
            <button id="resize">Resize probe</button>
            <script>
              \(Self.peekInputProbe)
              let mouseDownCount = 0
              afterRender(() => { document.title = 'peek-layers:ready' })
              document.addEventListener('mousedown', event => {
                const target = event.target
                document.title = 'peek-layers:' + target.localName + (target.id ? '#' + target.id : '') + ':' + ++mouseDownCount
              }, true)
            </script>
            """
        case "/peek/request":
          status = "200 OK"; headers = ""; body = Self.peekRequestPage
        case "/peek/auth":
          status = "401 Unauthorized"; headers = "WWW-Authenticate: Basic realm=\"Ararat Peek fixture\"\r\n"
          body = "<!doctype html><title>peek-auth-cancelled</title><p>Authentication required</p>"
        case "/peek/shift", "/peek/automatic", "/peek/private", "/peek/blank", "/peek/shift-blank",
             "/peek/off-shift", "/peek/same", "/peek/today", "/peek/command", "/peek/off-auto",
             "/peek/keyboard", "/peek/synthetic", "/peek/redirected":
          status = "200 OK"; headers = ""; body = Self.peekPreviewPage
        case "/peek/redirect":
          status = "302 Found"; headers = "Location: http://127.0.0.1:\(self.listener.port?.rawValue ?? 0)/peek/redirected\r\n"; body = ""
        case "/peek/popup":
          status = "200 OK"; headers = ""
          body = "<!doctype html><title>peek-popup</title><script>if (window.opener) document.title += ':opener'</script>"
        case "/peek/beforeunload":
          status = "200 OK"; headers = ""
          body = """
            <!doctype html><title>peek-beforeunload</title>
            <style>button{position:absolute;top:52px;left:12px;width:140px;padding:8px}</style>
            <button id="edit">Edit page</button>
            <script>
              \(Self.peekInputProbe)
              const edit = document.querySelector('#edit')
              let mouseDownTarget = ''
              document.addEventListener('mousedown', event => {
                const target = event.target
                mouseDownTarget = target.localName + (target.id ? '#' + target.id : '')
                document.title = 'peek-beforeunload:mouse-down:' + mouseDownTarget
              }, true)
              edit.onclick = () => {
                window.onbeforeunload = event => event.preventDefault()
                document.title = 'peek-beforeunload:armed:' + mouseDownTarget
              }
              requestAnimationFrame(() => requestAnimationFrame(() => { document.title = 'peek-beforeunload:ready' }))
            </script>
            """
        case "/peek/close":
          status = "200 OK"; headers = ""
          body = """
            <!doctype html><title>peek-close</title>
            <style>button{position:absolute;top:52px;left:12px;width:140px;padding:8px}</style>
            <button id="close" onclick="window.close()">Close page</button>
            <script>
              \(Self.peekInputProbe)
              afterRender(() => { document.title = 'peek-close:ready' })
            </script>
            """
        case "/profiledelete-target":
          status = "200 OK"; headers = "Cache-Control: no-store\r\n"
          body = "<title>Target ready</title>"
        case "/profiledelete-little":
          status = "200 OK"; headers = "Cache-Control: no-store\r\n"
          body = """
            <!doctype html><a id="download" href="/profiledelete-download" download style="position:fixed;inset:0">Download fixture</a>
            <script>
              \(Self.peekInputProbe)
              afterRender(() => { document.title = 'Target Little ready' })
            </script>
            """
        case "/profiledelete-cookie-set":
          status = "200 OK"; headers = "Set-Cookie: profiledelete=survivor; Max-Age=86400; Path=/\r\n"
          body = "<title>Profile deletion cookie set</title>"
        case "/profiledelete-cookie-read":
          status = "200 OK"; headers = "Cache-Control: no-store\r\n"
          let found = headerLines.contains { $0.lowercased().hasPrefix("cookie:") && $0.contains("profiledelete=survivor") }
          body = found ? "<title>Profile deletion cookie present</title>" : "<title>Profile deletion cookie missing</title>"
        case "/password-login":
          status = "200 OK"; headers = ""; body = Self.passwordLoginPage
        case "/password-complete",
             "/password-success" where line.hasPrefix("POST "):
          status = "200 OK"; headers = ""; body = "<!doctype html><title>Signed in</title><p>Fixture sign-in succeeded.</p>"
        case "/permissions":
          status = "200 OK"; headers = ""; body = Self.permissionsPage
        case "/dialogs":
          status = "200 OK"; headers = ""; body = Self.dialogsPage
        case "/protocol":
          status = "200 OK"; headers = ""; body = "<!doctype html><title>Protocol fixture</title>"
        case "/translation":
          status = "200 OK"; headers = "Cache-Control: no-store\r\n"
          let lang = URLComponents(string: target)?.queryItems?.first(where: { $0.name == "lang" })?.value ?? "fr"
          body = Self.translationFixture(language: lang)
        case "/find-large":
          status = "200 OK"; headers = ""
          let row = String(repeating: FindPendingCheck.query + " ", count: 50)
          body = "<!doctype html><title>Find</title>" + String(repeating: "<p>\(row)</p>", count: 4000)
        case "/popup-probe":
          status = "200 OK"; headers = ""
          body = "<!doctype html><script>document.title = location.search.slice(1)</script>"
        case "/slides", "/private-slides", "/presenter":
          status = "200 OK"; headers = ""
          body = """
            <!doctype html><meta charset="utf-8">
            <style>button {position:fixed; inset:0; background:#193649; color:white;
              border:6px solid #70ccc0; font:24px system-ui}</style>
            <button>Open presenter view</button>
            <script>
            const button = document.querySelector('button')
            const probes = location.pathname === '/slides' ? ['popup=1', 'toolbar=no', 'plain'] : []
            let presenter
            button.onclick = event => {
              if (location.pathname === '/presenter' && event.clientX < 80) {
                if (document.title.startsWith('Slide 7')) {
                  document.title = 'Title only'
                  onpopstate = () => document.title = location.hash ? 'Forward' : 'Back'
                } else if (document.title === 'Title only') {
                  history.pushState(null, '', '#second')
                  document.title = 'Second'
                } else if (location.hash) history.back()
                else history.forward()
                return
              }
              const feature = probes.shift()
              if (feature === 'plain') return window.open('/popup-probe?plain', '_blank')
              if (feature) return window.open('/popup-probe?' + feature, '_blank', feature)
              document.title = 'Opening presenter'
              presenter = document.fullscreenElement
                ? window.open('/presenter', 'deck-presenter', 'width=1400,height=820')
                : window.open('/presenter', '_blank', 'popup,width=640,height=360,left=180,top=120')
            }
            onmessage = event => {
              if (event.origin !== location.origin) return
              if (event.source === presenter && event.data === 'ready') {
                presenter.postMessage('slide 7', location.origin)
              } else if (event.source === window.opener && event.data === 'slide 7') {
                button.textContent = 'Presenter view · Slide 7'
                onresize = () => document.title = 'Slide 7 ' + innerWidth + 'x' + innerHeight
                onresize()
                window.opener.postMessage('shown', location.origin)
              } else if (event.source === presenter && event.data === 'shown') {
                document.title = 'Presenter acknowledged'
              }
            }
            if (location.pathname === '/presenter') window.opener.postMessage('ready', location.origin)
            else document.title = 'Slides ready'
            </script>
            """
        case "/keyboard":
          status = "200 OK"; headers = ""; body = Self.keyboardPage
        case "/Home1", "/Home2", "/Left", "/Right":
          let name = path.dropFirst()
          status = "200 OK"; headers = ""; body = "<!doctype html><title>\(name)</title><h1>\(name)</h1>"
        case "/split-keyboard":
          status = "200 OK"; headers = ""; body = """
            <!doctype html><title>Split keyboard fixture</title>
            <input autofocus>
            <script>
            document.querySelector('input').addEventListener('input', event => {
              document.title = 'Split input: ' + event.target.value;
            });
            </script>
            """
        case "/search":
          status = "200 OK"; headers = ""; body = "<!doctype html><title>Search fixture</title>"
        case "/autofill":
          status = "200 OK"; headers = ""; body = Self.autofillPage
        case "/webauthn":
          status = "200 OK"; headers = ""; body = Self.webauthnPage
        case "/folder-upload":
          status = "200 OK"; headers = ""; body = Self.folderUploadPage
        case "/switcher/red", "/switcher/blue", "/switcher/green":
          let name = String(path.split(separator: "/").last ?? "")
          let colors = ["red": "#e12427", "blue": "#194bec", "green": "#13a238"]
          status = "200 OK"; headers = ""
          body = """
            <!doctype html><title>Switcher \(name)</title><link rel="icon" href="/switcher/icon.png">
            <style>body{margin:0;background:#111} header{background:\(colors[name] ?? "#111");height:44vh;color:#fff}</style>
            <header>Switcher \(name)</header>
            """
        case "/auth":
          status = "401 Unauthorized"; headers = "WWW-Authenticate: Basic realm=\"Ararat fixture\"\r\n"; body = "<!doctype html><title>Unauthorized</title><p>401 body</p><script>document.documentElement.dataset.auth = 'body';</script>"
        default:
          status = "404 Not Found"; headers = ""; body = "Not found"
        }
        let bodyData = Data(body.utf8)
        let response = "HTTP/1.1 \(status)\r\nContent-Type: text/html; charset=utf-8\r\nCache-Control: no-store\r\nConnection: close\r\n\(headers)Content-Length: \(bodyData.count)\r\n\r\n"
        connection.send(content: Data(response.utf8) + bodyData, completion: .contentProcessed { _ in connection.cancel() })
      } else if complete || error != nil || request.count >= 32768 {
        connection.cancel()
      } else {
        self.receive(connection, data: request)
      }
    }
  }

  private static func sendDownloadChunk(_ connection: NWConnection, remaining: Int) {
    guard remaining > 0 else { connection.cancel(); return }
    connection.send(content: Data(repeating: 0, count: 1024), completion: .contentProcessed { error in
      guard error == nil else { connection.cancel(); return }
      DispatchQueue.global().asyncAfter(deadline: .now() + 0.25) { sendDownloadChunk(connection, remaining: remaining - 1024) }
    })
  }

  private static let passwordLoginPage = """
    <!doctype html><meta charset="utf-8"><title>Password fixture</title>
    <form action="/password-success" method="post">
      <label>User name <input id="username" name="username" autocomplete="username" required></label>
      <label>Password <input id="password" name="password" type="password" autocomplete="current-password" required></label>
      <button type="submit">Sign in</button>
    </form>
    <script>
      function fillAraratPasswordFixture() {
        const form = document.querySelector('form');
        if (!form) return 'missing_form';
        const scenario = new URL(location.href).searchParams.get('case');
        const updated = scenario === 'update' || scenario === 'samePassword';
        const known = scenario === 'save' || updated;
        for (const [id, value] of [
          ['username', known ? 'fixture' : 'fixture-' + scenario + (location.search.includes('variant=2') ? '-2' : '')],
          ['password', updated ? 'fixture-updated-72' : 'fixture-initial-43'],
        ]) {
          const input = document.getElementById(id);
          if (!input || input.form !== form) return 'missing_field';
          if (input.dataset.typed) {
            if (input.value !== value) return 'typing';
            continue;
          }
          input.dataset.typed = 'true';
          input.focus();
          input.select();
          return {type: value};
        }
        return 'filled';
      }
      function startAraratPasswordConfirmation() {
        if (!window.PasswordCredential || !navigator.credentials) return 'unsupported';
        const credential = new PasswordCredential({id: 'fixture', password: 'fixture-confirmed-39'});
        navigator.credentials.store(credential).catch(() => {});
        return 'started';
      }
    </script>
    """

  private static let permissionsPage = """
    <!doctype html><title>Permissions fixture</title>
    <script>
    const result = document.documentElement.dataset;
    window.requestNotifications = async () => { result.notifications = await Notification.requestPermission(); };
    window.requestLocation = () => navigator.geolocation.getCurrentPosition(
      () => { result.location = 'granted'; }, error => { result.location = String(error.code); });
    window.requestMidi = async () => {
      try { await navigator.requestMIDIAccess({sysex: true}); result.midiResult = 'granted'; }
      catch (error) { result.midiResult = error.name; }
      result.midiState = (await navigator.permissions.query({name: 'midi', sysex: true})).state;
    };
    </script>
    """

  private static let dialogsPage = """
    <!doctype html><title>Dialogs fixture</title>
    <script>
    const result = document.documentElement.dataset;
    window.runAlert = () => { alert('Alert'); result.alert = 'done'; };
    window.runConfirm = key => { result[key] = String(confirm('Confirm')); };
    window.runPrompt = key => { const value = prompt('Prompt'); result[key] = value === null ? 'null' : value; };
    </script>
    """

  static func translationFixture(language: String) -> String {
    let lang = language.utf8.count <= 64 && language.allSatisfy { $0.isASCII && ($0.isLetter || $0.isNumber || $0 == "-") } ? language : "fr"
    let formatter = DateFormatter()
    formatter.locale = Locale(identifier: lang)
    let months = formatter.monthSymbols.joined(separator: ", ")
    return """
    <!doctype html><html lang="\(lang)"><meta charset="utf-8"><title>translation-ready</title>
    <style>
    body{font:24px system-ui;margin-left:48px}
    input{position:fixed;right:8px;top:8px}
    #page-menu-target{position:fixed;top:0;left:0;width:48px;height:48px;-webkit-user-select:none}
    </style>
    <div id="page-menu-target"></div>
    <article><p id="topText">\(months)</p><a href="#below">\(months)</a>
    <iframe srcdoc="<p lang='\(lang)'>\(months)</p>"></iframe>
    <input value="fixture input" autofocus><div style="height:200vh"></div><p id="below">\(months)</p></article>
    <script>
    const article = document.querySelector('article'), input = document.querySelector('input');
    const topText = document.querySelector('#topText'), below = document.querySelector('#below');
    const marker = new URL(location.href).searchParams.get('private'), framedText = below.textContent;
    if (marker) { topText.append(' ' + marker); below.append(' ' + marker); }
    const link = document.querySelector('a'), framed = document.querySelector('iframe'), original = article.innerHTML, text = below.textContent;
    let y, clicked = false, wordSelected = false;
    document.querySelector('#page-menu-target').addEventListener('mousedown', event => { if (event.button === 2) event.preventDefault(); });
    addEventListener('contextmenu', event => {
      if (marker || document.title !== 'translation-ready') return;
      setTimeout(() => {
        const selection = getSelection();
        wordSelected = event.target === topText && topText.contains(selection.anchorNode) && selection.toString().trim() !== '';
        if (!wordSelected) document.title = 'translation-missed-word';
      }, 0);
    });
    link.addEventListener('click', () => { clicked = true; });
    addEventListener('hashchange', () => { if (location.hash === '#follow') link.click(); });
    function frame() {
      if ((marker || wordSelected) && document.title === 'translation-ready' && topText.textContent !== text && below.textContent === text &&
          topText.getBoundingClientRect().bottom > 0) document.title = 'translation-drawn';
      if (document.title === 'translation-drawn' && clicked && location.hash === '#below' &&
          below.textContent !== text && below.getBoundingClientRect().top < innerHeight &&
          framed.contentDocument.body.textContent === framedText) {
        input.focus({preventScroll:true}); y = scrollY; document.title = 'translation-below';
      }
      if (document.title === 'translation-below' && article.innerHTML === original && document.activeElement === input &&
          scrollY === y && y > 0 && input.value === 'fixture input' && link === document.querySelector('a'))
        document.title = 'translation-restored';
      requestAnimationFrame(frame);
    }
    requestAnimationFrame(frame);
    </script>
    """
  }

  private static let keyboardPage = """
    <!doctype html><title>Keyboard fixture</title>
    <input id="edit" value="selection survives" autofocus>
    <p>ararat-find ararat-find ararat-find</p>
    <a id="next" href="/keyboard?second">Next</a>
    <script>
    window.registerFixtureProtocol = () => navigator.registerProtocolHandler('web+ararat', '/protocol?url=%s');
    </script>
    """

  private static let autofillPage = """
    <!doctype html><title>Autofill fixture</title>
    <form id="address" action="/autofill" method="get">
      <input name="name" autocomplete="name">
      <input name="street" autocomplete="address-line1">
      <input name="city" autocomplete="address-level2">
      <input name="state" autocomplete="address-level1">
      <input name="zip" autocomplete="postal-code">
      <input name="country" autocomplete="country-name">
      <button id="address-submit" type="submit">Submit address</button>
    </form>
    <form id="card" action="/autofill" method="get">
      <input name="name" autocomplete="cc-name">
      <input name="number" autocomplete="cc-number">
      <input name="month" autocomplete="cc-exp-month">
      <input name="year" autocomplete="cc-exp-year">
      <button id="card-submit" type="submit">Submit card</button>
    </form>
    <script>
    window.fillAddress = () => {
      const form = document.getElementById('address');
      for (const [key, value] of Object.entries({name:'John Smith', street:'123 Testing St', city:'Mountain View', state:'CA', zip:'94043', country:'US'})) form.elements[key].value = value;
    };
    window.fillCard = () => {
      const form = document.getElementById('card');
      for (const [key, value] of Object.entries({name:'John Smith', number:'5454545454545454', month:'12', year:String(new Date().getFullYear()+2)})) form.elements[key].value = value;
    };
    </script>
    """

  // p4checks (design): the folder-upload row. The label fills the page view's top-left
  // so a real click at (70, 70) lands on it and gives the picker its user activation.
  private static let folderUploadPage = """
    <!doctype html><title>Folder upload fixture</title>
    <style>html,body{margin:0;height:100%}label{position:absolute;left:0;top:0;width:220px;height:160px;display:block}</style>
    <label id="pick">Upload a folder
      <input id="folder" type="file" webkitdirectory multiple style="display:none">
    </label>
    <script>
    const result = document.documentElement.dataset;
    document.getElementById('folder').addEventListener('change', e => { result.files = String(e.target.files.length); });
    document.getElementById('folder').addEventListener('cancel', () => { result.cancelled = 'yes'; });
    </script>
    """

  private static let webauthnPage = """
    <!doctype html><title>WebAuthn fixture</title><script>
    const result = document.documentElement.dataset;
    window.runGet = async () => {
      try { await navigator.credentials.get({publicKey:{challenge:new Uint8Array(32), timeout:120000}}); result.get = 'success'; }
      catch (error) { result.get = error.name; }
    };
    window.runCreate = async () => {
      try { await navigator.credentials.create({publicKey:{challenge:new Uint8Array(32), rp:{name:'Ararat fixture'}, user:{id:new Uint8Array([1]), name:'test', displayName:'Test'}, pubKeyCredParams:[{type:'public-key',alg:-7}], timeout:120000}}); result.create = 'success'; }
      catch (error) { result.create = error.name; }
    };
    </script>
    """
}
