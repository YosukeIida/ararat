import Foundation

enum PeekMeeting {
    private static let routes: [(hosts: [String], pathPrefixes: [String])] = [
        (["meet.google.com"], []),
        (["zoom.us", "*.zoom.us"], ["/j/", "/my/", "/wc/"]),
        (["teams.microsoft.com", "teams.live.com"], ["/l/meetup-join", "/meetup-join", "/meet"]),
        (["*.webex.com"], []),
    ]

    static func matches(_ address: String) -> Bool {
        guard let url = URL(string: address), let scheme = url.scheme?.lowercased(),
              scheme == "http" || scheme == "https", let urlHost = url.host?.lowercased() else { return false }
        let host = urlHost.hasSuffix(".") ? String(urlHost.dropLast()) : urlHost
        let path = url.path(percentEncoded: true)
        return routes.contains { route in
            let matchingHost = route.hosts.contains { domain in
                domain.hasPrefix("*.") ? host.hasSuffix(domain.dropFirst()) && host.count >= domain.count : host == domain
            }
            return matchingHost && (route.pathPrefixes.isEmpty || route.pathPrefixes.contains { prefix in
                path == prefix || path.hasPrefix(prefix.hasSuffix("/") ? prefix : prefix + "/")
            })
        }
    }
}
