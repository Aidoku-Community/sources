import Foundation
import WebKit
import ImageIO

// Test the exact expression in Apple's WebKit, as used by Aidoku.
// Run from the source directory; add --live for a fresh website session.
@MainActor
final class Smoke {
    let view = WKWebView(frame: .zero, configuration: {
        let config = WKWebViewConfiguration()
        config.websiteDataStore = .nonPersistent()
        return config
    }())
    let script: String

    init() throws {
        script = try String(contentsOfFile: "src/snapshot.js", encoding: .utf8)
    }


    func poll() async throws -> [String: Any] {
        for _ in 0..<25 {
            if let result = try? await view.evaluateJavaScript(script) as? String,
               let data = result.data(using: .utf8),
               let object = try JSONSerialization.jsonObject(with: data) as? [String: Any],
               let state = object["state"] as? String, state == "ready" || state == "missing" {
                return object
            }
            try await Task.sleep(for: .seconds(1))
        }
        let result = try? await view.evaluateJavaScript(script)
        throw NSError(domain: "ZipComicSmoke", code: 1,
                      userInfo: [NSLocalizedDescriptionKey: "Timed out: \(result ?? "no snapshot")"])
    }

    func run(live: Bool) async throws {
        view.loadHTMLString("""
        <title>Fixture</title><main id="main-container">
        <h1>Example</h1><div><strong class="text-success">Status:</strong> OnGoing</div>
        <a href="/example"><img class="img-responsive" src="/img/cover.jpg" alt="Example"></a>
        <table><tr><td>1</td><td><a href="/example-issue-1">Issue #1</a></td></tr></table>
        <div id="images"><img src="https://example.invalid/1.jpg?s=a&amp;b=2"></div>
        </main>
        """, baseURL: URL(string: "https://www.zipcomic.com/"))
        let fixture = try await poll()
        guard (fixture["cards"] as? [Any])?.count == 1,
              (fixture["chapters"] as? [Any])?.count == 1,
              fixture["images"] as? [String] == ["https://example.invalid/1.jpg?s=a&b=2"],
              fixture["hasDetails"] as? Bool == true else {
            throw NSError(domain: "ZipComicSmoke", code: 2)
        }
        print("PASS WebKit exact snapshot expression, cards, metadata, issues, signed image URL")
        guard live else { return }
        let settingsData = try Data(contentsOf: URL(fileURLWithPath: "res/settings.json"))
        let settings = try JSONSerialization.jsonObject(with: settingsData) as! [[String: Any]]
        let login = settings.flatMap { $0["items"] as? [[String: Any]] ?? [] }
            .first { $0["key"] as? String == "verify" }!
        let loginURL = URL(string: login["url"] as! String)!
        let routes = [loginURL.absoluteString, "https://www.zipcomic.com/search?kwd=batman&p=1", "https://www.zipcomic.com/guardians-of-the-galaxy-2023", "https://www.zipcomic.com/guardians-of-the-galaxy-2023-issue-10"]
        for route in routes {
            // Clear the previous DOM before polling a new navigation.
            view.loadHTMLString("<title>Loading</title>", baseURL: nil)
            try await Task.sleep(for: .seconds(1))
            var request = URLRequest(url: URL(string: route)!)
            request.setValue("https://www.zipcomic.com/", forHTTPHeaderField: "Referer")
            request.timeoutInterval = 20
            view.load(request)
            let object = try await poll()
            let cookies = await view.configuration.websiteDataStore.httpCookieStore.allCookies()
            let clearanceVisible = cookies.contains { $0.name == "cf_clearance" && $0.domain.contains(loginURL.host!) }
            print("LIVE \(route): cards=\((object["cards"] as? [Any])?.count ?? 0), chapters=\((object["chapters"] as? [Any])?.count ?? 0), images=\((object["images"] as? [Any])?.count ?? 0)")
            print("CLEARANCE visible to Aidoku login filter: \(clearanceVisible)")
            if CommandLine.arguments.contains("--images") {
                let cardCover = (object["cards"] as? [[String: Any]])?.first?["cover"] as? String
                let pages = object["images"] as? [String] ?? []
                let samples = cardCover.map { [$0] } ?? Array(pages.prefix(2))
                for sample in samples {
                    try await probeImage(sample, cookies: cookies)
                }
            }
        }
    }

    func probeImage(_ value: String, cookies: [HTTPCookie]) async throws {
        let url = URL(string: value)!
        let userAgent = try await view.evaluateJavaScript("navigator.userAgent") as! String
        let config = URLSessionConfiguration.ephemeral
        config.httpCookieStorage = nil
        let session = URLSession(configuration: config)
        defer { session.invalidateAndCancel() }
        for useSession in [false, true] {
            var request = URLRequest(url: url)
            request.timeoutInterval = 15
            request.setValue("https://www.zipcomic.com/", forHTTPHeaderField: "Referer")
            request.setValue(userAgent, forHTTPHeaderField: "User-Agent")
            if useSession && ["zipcomic.com", "www.zipcomic.com"].contains(url.host ?? "") {
                let fields = HTTPCookie.requestHeaderFields(with: cookies.filter { $0.domain.hasSuffix("zipcomic.com") })
                for (name, value) in fields { request.setValue(value, forHTTPHeaderField: name) }
            }
            let start = Date()
            do {
                let (data, response) = try await session.data(for: request)
                let http = response as! HTTPURLResponse
                let source = CGImageSourceCreateWithData(data as CFData, nil)
                let image = source.flatMap { CGImageSourceCreateImageAtIndex($0, 0, nil) }
                print("IMAGE \(url.host ?? ""): session=\(useSession), status=\(http.statusCode), type=\(response.mimeType ?? ""), bytes=\(data.count), decodable=\(image != nil), seconds=\(Date().timeIntervalSince(start))")
                if useSession {
                    guard http.statusCode == 200, response.mimeType?.hasPrefix("image/") == true, image != nil else {
                        throw NSError(domain: "ZipComicImageSmoke", code: http.statusCode)
                    }
                }
            } catch {
                print("IMAGE \(url.host ?? ""): session=\(useSession), error=\(error.localizedDescription)")
                if useSession { throw error }
            }
        }
    }
}

Task { @MainActor in
    do {
        let smoke = try Smoke()
        try await smoke.run(live: CommandLine.arguments.contains("--live"))
        exit(0)
    } catch {
        print("FAIL \(error.localizedDescription)")
        exit(1)
    }
}
RunLoop.main.run()
