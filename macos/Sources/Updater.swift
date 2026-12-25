import Foundation

struct ReleaseInfo {
    let tagName: String
    let notes: String
    let htmlURL: String
    let dmgDownloadURL: String?
}

struct UpdateCheckResult {
    let success: Bool
    let hasUpdate: Bool
    let isNotFound: Bool
    let errorMessage: String?
    let latest: ReleaseInfo?
}

enum Updater {
    static func parseVersion(_ raw: String) -> (Int, Int, Int) {
        var s = raw.trimmingCharacters(in: .whitespacesAndNewlines)
        if s.lowercased().hasPrefix("v") { s.removeFirst() }
        if let dash = s.firstIndex(of: "-") { s = String(s[..<dash]) }
        let parts = s.split(separator: ".").map { Int($0) ?? 0 }
        let a = parts.count > 0 ? parts[0] : 0
        let b = parts.count > 1 ? parts[1] : 0
        let c = parts.count > 2 ? parts[2] : 0
        return (a, b, c)
    }

    static func isNewer(latestTag: String, current: String) -> Bool {
        let l = parseVersion(latestTag)
        let c = parseVersion(current)
        if l.0 != c.0 { return l.0 > c.0 }
        if l.1 != c.1 { return l.1 > c.1 }
        return l.2 > c.2
    }

    static func checkLatest(completion: @escaping (UpdateCheckResult) -> Void) {
        guard let url = URL(string: "https://api.github.com/repos/\(AppVersion.repoOwner)/\(AppVersion.repoName)/releases/latest") else {
            completion(UpdateCheckResult(success: false, hasUpdate: false, isNotFound: false, errorMessage: "Invalid URL", latest: nil))
            return
        }
        var req = URLRequest(url: url, timeoutInterval: 10)
        req.setValue("CatCursor-macOS/\(AppVersion.current)", forHTTPHeaderField: "User-Agent")
        req.setValue("application/vnd.github+json", forHTTPHeaderField: "Accept")

        URLSession.shared.dataTask(with: req) { data, response, error in
            if let error = error {
                completion(UpdateCheckResult(success: false, hasUpdate: false, isNotFound: false, errorMessage: error.localizedDescription, latest: nil))
                return
            }
            if let http = response as? HTTPURLResponse, http.statusCode == 404 {
                completion(UpdateCheckResult(success: false, hasUpdate: false, isNotFound: true, errorMessage: "404 Not Found", latest: nil))
                return
            }
            guard let data = data,
                  let json = try? JSONSerialization.jsonObject(with: data) as? [String: Any] else {
                completion(UpdateCheckResult(success: false, hasUpdate: false, isNotFound: false, errorMessage: "Invalid JSON", latest: nil))
                return
            }
            let tag = (json["tag_name"] as? String) ?? ""
            let notes = (json["body"] as? String) ?? ""
            let html = (json["html_url"] as? String) ?? "https://github.com/\(AppVersion.repoOwner)/\(AppVersion.repoName)/releases"
            var dmgURL: String? = nil
            if let assets = json["assets"] as? [[String: Any]] {
                for asset in assets {
                    let name = ((asset["name"] as? String) ?? "").lowercased()
                    if name.hasSuffix(".dmg") {
                        dmgURL = asset["browser_download_url"] as? String
                        break
                    }
                }
            }
            let info = ReleaseInfo(tagName: tag, notes: notes, htmlURL: html, dmgDownloadURL: dmgURL)
            let newer = !tag.isEmpty && isNewer(latestTag: tag, current: AppVersion.current)
            completion(UpdateCheckResult(success: true, hasUpdate: newer, isNotFound: false, errorMessage: nil, latest: info))
        }.resume()
    }
}
