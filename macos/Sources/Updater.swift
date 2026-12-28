import Foundation
import CryptoKit

struct ReleaseInfo {
    let tagName: String
    let notes: String
    let htmlURL: String
    let dmgDownloadURL: String?
    let zipDownloadURL: String?
    let zipSha256URL: String?
    let zipSha256Digest: String?
}

struct UpdateCheckResult {
    let success: Bool
    let hasUpdate: Bool
    let isNotFound: Bool
    let errorMessage: String?
    let latest: ReleaseInfo?
}

enum UpdaterError: LocalizedError {
    case missingZipURL
    case invalidURL(String)
    case httpError(Int)
    case missingDownloadFile
    case missingChecksum
    case checksumMismatch(expected: String, actual: String)
    case extractFailed(String)
    case missingAppBundle
    case unsafeBundlePath
    case invalidBundleID(String)
    case invalidSignature(String)
    case fileOperationFailed(String)

    var errorDescription: String? {
        switch self {
        case .missingZipURL:
            return "该版本未提供 macOS 自动更新压缩包（.zip）。"
        case .invalidURL(let url):
            return "无效的下载地址：\(url)"
        case .httpError(let code):
            return "下载失败（HTTP \(code)）。"
        case .missingDownloadFile:
            return "下载完成后未找到临时安装包文件。"
        case .missingChecksum:
            return "未获取到官方 SHA-256 校验摘要，为确保安全已取消自动更新，请改用浏览器手动下载。"
        case .checksumMismatch(let expected, let actual):
            return "安装包 SHA-256 校验失败（期望 \(expected.prefix(12))…，实际 \(actual.prefix(12))…）。"
        case .extractFailed(let detail):
            return detail.isEmpty ? "解压更新包失败。" : "解压更新包失败：\(detail)"
        case .missingAppBundle:
            return "更新包中未找到可执行的 CatCursor.app。"
        case .unsafeBundlePath:
            return "更新包目录结构或符号链接校验未通过，已取消自动更新。"
        case .invalidBundleID(let actual):
            return "更新包 Bundle ID 不匹配（实际：\(actual.isEmpty ? "缺失" : actual)）。"
        case .invalidSignature(let detail):
            return detail.isEmpty ? "更新包签名校验未通过（非官方固定发布证书）。" : "更新包签名校验未通过：\(detail)"
        case .fileOperationFailed(let detail):
            return "准备更新文件失败：\(detail)"
        }
    }
}

enum Updater {
    private static let expectedBundleID = "com.duye0120.catcursor"
    private static let expectedCertSHA1 = "ccf28236cbb0f18b7226d7587c9f185d6e1c2db0"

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

    static func currentAppBundleURL() -> URL? {
        let url = Bundle.main.bundleURL
        guard url.pathExtension.lowercased() == "app" else { return nil }
        return url.standardizedFileURL
    }

    static func canSelfUpdateInPlace(targetApp: URL) -> (ok: Bool, reasonCN: String, reasonEN: String) {
        let standardized = targetApp.standardizedFileURL
        if let values = try? standardized.resourceValues(forKeys: [.volumeIsReadOnlyKey]),
           values.volumeIsReadOnly == true {
            return (
                false,
                "当前正从只读卷或安装包镜像运行，请先将 CatCursor.app 拖入「应用程序」文件夹后再使用自动更新。",
                "CatCursor is currently running from a read-only volume or disk image. Please drag CatCursor.app into the Applications folder before using automatic updates."
            )
        }
        let parentDir = standardized.deletingLastPathComponent().path
        if !FileManager.default.isWritableFile(atPath: parentDir) {
            return (
                false,
                "当前应用所在目录（\(parentDir)）没有写入权限，建议前往 Release 页面手动下载或使用一行终端命令更新。",
                "No write permission for \(parentDir). Please download from the Release page or update via the terminal one-liner."
            )
        }
        return (true, "", "")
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
            var primaryZipName: String? = nil
            var primaryZipURL: String? = nil
            var primaryZipDigest: String? = nil
            var fallbackZipName: String? = nil
            var fallbackZipURL: String? = nil
            var fallbackZipDigest: String? = nil
            var zipSha256URL: String? = nil

            if let assets = json["assets"] as? [[String: Any]] {
                for asset in assets {
                    let rawName = (asset["name"] as? String) ?? ""
                    let name = rawName.lowercased()
                    let downloadURL = asset["browser_download_url"] as? String
                    if dmgURL == nil && name.hasSuffix(".dmg") {
                        dmgURL = downloadURL
                    }
                    if primaryZipURL == nil && name.hasSuffix(".zip") && name.contains("macos") {
                        primaryZipName = rawName
                        primaryZipURL = downloadURL
                        primaryZipDigest = extractSha256Hex(from: asset["digest"] as? String)
                    } else if fallbackZipURL == nil && name.hasSuffix(".zip") && !name.contains("win") {
                        fallbackZipName = rawName
                        fallbackZipURL = downloadURL
                        fallbackZipDigest = extractSha256Hex(from: asset["digest"] as? String)
                    }
                }

                // Pair .zip.sha256 strictly with the selected .zip asset filename
                if let selectedZipName = primaryZipName ?? fallbackZipName {
                    let expectedShaAssetName = "\(selectedZipName.lowercased()).sha256"
                    for asset in assets {
                        let assetName = ((asset["name"] as? String) ?? "").lowercased()
                        if assetName == expectedShaAssetName {
                            zipSha256URL = asset["browser_download_url"] as? String
                            break
                        }
                    }
                }
            }

            let chosenZipURL = primaryZipURL ?? fallbackZipURL
            let chosenZipDigest = (primaryZipURL != nil) ? primaryZipDigest : fallbackZipDigest

            let info = ReleaseInfo(
                tagName: tag,
                notes: notes,
                htmlURL: html,
                dmgDownloadURL: dmgURL,
                zipDownloadURL: chosenZipURL,
                zipSha256URL: zipSha256URL,
                zipSha256Digest: chosenZipDigest
            )
            let newer = !tag.isEmpty && isNewer(latestTag: tag, current: AppVersion.current)
            completion(UpdateCheckResult(success: true, hasUpdate: newer, isNotFound: false, errorMessage: nil, latest: info))
        }.resume()
    }

    static func downloadAndStageApp(
        release: ReleaseInfo,
        statusUpdate: @escaping (String) -> Void,
        completion: @escaping (Result<(stagedApp: URL, tempRoot: URL), Error>) -> Void
    ) {
        guard let zipURLStr = release.zipDownloadURL, !zipURLStr.isEmpty else {
            completion(.failure(UpdaterError.missingZipURL))
            return
        }
        guard let zipURL = URL(string: zipURLStr), zipURL.scheme?.lowercased() == "https" else {
            completion(.failure(UpdaterError.invalidURL(zipURLStr)))
            return
        }

        // Fail fast if no official SHA-256 digest or HTTPS .sha256 asset URL is available
        let presetDigest = extractSha256Hex(from: release.zipSha256Digest)
        let shaURL: URL? = {
            guard let raw = release.zipSha256URL,
                  let parsed = URL(string: raw),
                  parsed.scheme?.lowercased() == "https" else {
                return nil
            }
            return parsed
        }()
        if presetDigest == nil && shaURL == nil {
            completion(.failure(UpdaterError.missingChecksum))
            return
        }

        let fm = FileManager.default
        let tempRoot = fm.temporaryDirectory
            .appendingPathComponent("CatCursorUpdate-\(UUID().uuidString)", isDirectory: true)
            .standardizedFileURL
        let zipDest = tempRoot.appendingPathComponent("update.zip")

        func fail(_ error: Error) {
            try? fm.removeItem(at: tempRoot)
            completion(.failure(error))
        }

        do {
            try fm.createDirectory(at: tempRoot, withIntermediateDirectories: true)
        } catch {
            fail(UpdaterError.fileOperationFailed(error.localizedDescription))
            return
        }

        statusUpdate("正在下载更新...")
        var req = URLRequest(url: zipURL, timeoutInterval: 120)
        req.setValue("CatCursor-macOS/\(AppVersion.current)", forHTTPHeaderField: "User-Agent")

        URLSession.shared.downloadTask(with: req) { localTempURL, response, error in
            if let error = error {
                fail(error)
                return
            }
            if let http = response as? HTTPURLResponse, !(200...299).contains(http.statusCode) {
                fail(UpdaterError.httpError(http.statusCode))
                return
            }
            guard let localTempURL = localTempURL else {
                fail(UpdaterError.missingDownloadFile)
                return
            }

            do {
                if fm.fileExists(atPath: zipDest.path) {
                    try fm.removeItem(at: zipDest)
                }
                try fm.moveItem(at: localTempURL, to: zipDest)
            } catch {
                fail(UpdaterError.fileOperationFailed(error.localizedDescription))
                return
            }

            statusUpdate("正在校验与解压中...")

            let proceedWithDigest: (String) -> Void = { expectedDigest in
                DispatchQueue.global(qos: .userInitiated).async {
                    verifyExtractAndStage(
                        zipPath: zipDest,
                        tempRoot: tempRoot,
                        expectedSha256: expectedDigest,
                        completion: completion
                    )
                }
            }

            if let presetDigest = presetDigest {
                proceedWithDigest(presetDigest)
            } else if let shaURL = shaURL {
                var shaReq = URLRequest(url: shaURL, timeoutInterval: 15)
                shaReq.setValue("CatCursor-macOS/\(AppVersion.current)", forHTTPHeaderField: "User-Agent")
                URLSession.shared.dataTask(with: shaReq) { shaData, shaResp, shaErr in
                    guard shaErr == nil,
                          let shaHttp = shaResp as? HTTPURLResponse,
                          (200...299).contains(shaHttp.statusCode),
                          let shaData = shaData,
                          let shaText = String(data: shaData, encoding: .utf8),
                          let fetchedDigest = extractSha256Hex(from: shaText) else {
                        fail(UpdaterError.missingChecksum)
                        return
                    }
                    proceedWithDigest(fetchedDigest)
                }.resume()
            } else {
                fail(UpdaterError.missingChecksum)
            }
        }.resume()
    }

    static func launchSwapAndRestart(stagedAppURL: URL, targetAppURL: URL, tempRootURL: URL) throws {
        let runID = String(UUID().uuidString.replacingOccurrences(of: "-", with: "").prefix(12)).lowercased()
        let script = """
        PID="$1"
        STAGED_APP="$2"
        TARGET_APP="$3"
        TEMP_ROOT="$4"
        RUN_ID="$5"
        NEW_APP="${TARGET_APP}.new.${RUN_ID}"
        BAK_APP="${TARGET_APP}.bak.${RUN_ID}"

        i=0
        while [ "$i" -lt 50 ]; do
          if ! kill -0 "$PID" 2>/dev/null; then
            break
          fi
          sleep 0.2
          i=$((i + 1))
        done

        # Abort safely if old process is still alive after timeout
        if kill -0 "$PID" 2>/dev/null; then
          rm -rf "$TEMP_ROOT"
          exit 1
        fi

        if ! /usr/bin/ditto "$STAGED_APP" "$NEW_APP"; then
          rm -rf "$NEW_APP" "$TEMP_ROOT"
          /usr/bin/open "$TARGET_APP" >/dev/null 2>&1 || true
          exit 1
        fi
        /usr/bin/xattr -cr "$NEW_APP" 2>/dev/null || true

        HAD_TARGET=0
        if [ -e "$TARGET_APP" ]; then
          HAD_TARGET=1
          if ! mv "$TARGET_APP" "$BAK_APP"; then
            rm -rf "$NEW_APP" "$TEMP_ROOT"
            /usr/bin/open "$TARGET_APP" >/dev/null 2>&1 || true
            exit 1
          fi
        fi

        if ! mv "$NEW_APP" "$TARGET_APP"; then
          if [ "$HAD_TARGET" -eq 1 ] && [ -e "$BAK_APP" ]; then
            mv "$BAK_APP" "$TARGET_APP" 2>/dev/null || true
            /usr/bin/open "$TARGET_APP" >/dev/null 2>&1 || true
          fi
          rm -rf "$NEW_APP" "$TEMP_ROOT"
          exit 1
        fi

        LAUNCH_OK=0
        if /usr/bin/open "$TARGET_APP"; then
          sleep 1.5
          if /usr/bin/pgrep -x CatCursor >/dev/null 2>&1; then
            LAUNCH_OK=1
          fi
        fi

        if [ "$LAUNCH_OK" -ne 1 ]; then
          if [ "$HAD_TARGET" -eq 1 ] && [ -e "$BAK_APP" ]; then
            rm -rf "$TARGET_APP" "$NEW_APP"
            mv "$BAK_APP" "$TARGET_APP" 2>/dev/null || true
            /usr/bin/open "$TARGET_APP" >/dev/null 2>&1 || true
          else
            rm -rf "$NEW_APP"
          fi
          rm -rf "$TEMP_ROOT"
          exit 1
        fi

        rm -rf "$BAK_APP" "$TEMP_ROOT"
        """

        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: "/bin/bash")
        proc.arguments = [
            "-c",
            script,
            "catcursor-updater",
            "\(ProcessInfo.processInfo.processIdentifier)",
            stagedAppURL.standardizedFileURL.path,
            targetAppURL.standardizedFileURL.path,
            tempRootURL.standardizedFileURL.path,
            runID
        ]
        proc.standardInput = FileHandle.nullDevice
        proc.standardOutput = FileHandle.nullDevice
        proc.standardError = FileHandle.nullDevice
        try proc.run()
    }

    // MARK: - Helpers

    private static func extractSha256Hex(from raw: String?) -> String? {
        guard var text = raw?.trimmingCharacters(in: .whitespacesAndNewlines), !text.isEmpty else {
            return nil
        }
        if text.lowercased().hasPrefix("sha256:") {
            text = String(text.dropFirst(7)).trimmingCharacters(in: .whitespacesAndNewlines)
        }
        for token in text.split(whereSeparator: { $0.isWhitespace || $0.isNewline }) {
            if token.count == 64 && token.allSatisfy({ $0.isASCII && $0.isHexDigit }) {
                return token.lowercased()
            }
        }
        return nil
    }

    private static func isSymbolicLink(at url: URL) -> Bool {
        guard let attrs = try? FileManager.default.attributesOfItem(atPath: url.path),
              let fileType = attrs[.type] as? FileAttributeType else {
            return false
        }
        return fileType == .typeSymbolicLink
    }

    private static func isStrictlyInside(_ candidate: URL, root: URL) -> Bool {
        let rootPath = root.resolvingSymlinksInPath().standardizedFileURL.path
        let prefix = rootPath.hasSuffix("/") ? rootPath : (rootPath + "/")
        let resolvedPath = candidate.resolvingSymlinksInPath().standardizedFileURL.path
        return resolvedPath.hasPrefix(prefix)
    }

    private static func verifyExtractAndStage(
        zipPath: URL,
        tempRoot: URL,
        expectedSha256: String,
        completion: @escaping (Result<(stagedApp: URL, tempRoot: URL), Error>) -> Void
    ) {
        let fm = FileManager.default
        func fail(_ error: Error) {
            try? fm.removeItem(at: tempRoot)
            completion(.failure(error))
        }

        // 1. Strict mandatory SHA-256 verification (never skipped)
        guard expectedSha256.count == 64 && expectedSha256.allSatisfy({ $0.isASCII && $0.isHexDigit }) else {
            fail(UpdaterError.missingChecksum)
            return
        }
        do {
            let data = try Data(contentsOf: zipPath, options: .mappedIfSafe)
            let actual = SHA256.hash(data: data).map { String(format: "%02x", $0) }.joined()
            if actual != expectedSha256.lowercased() {
                fail(UpdaterError.checksumMismatch(expected: expectedSha256, actual: actual))
                return
            }
        } catch {
            fail(UpdaterError.fileOperationFailed(error.localizedDescription))
            return
        }

        // 2. Extract archive via ditto (preserves bundle metadata & code signatures)
        let extractedDir = tempRoot.appendingPathComponent("extracted", isDirectory: true)
        do {
            try fm.createDirectory(at: extractedDir, withIntermediateDirectories: true)
        } catch {
            fail(UpdaterError.fileOperationFailed(error.localizedDescription))
            return
        }

        let unzipRes = runTool("/usr/bin/ditto", arguments: ["-xk", zipPath.path, extractedDir.path])
        guard unzipRes.exitCode == 0 else {
            fail(UpdaterError.extractFailed(unzipRes.stderr))
            return
        }

        // 3. Reject symlinks & path traversal, and locate executable CatCursor.app
        let stagedApp = extractedDir.appendingPathComponent("CatCursor.app", isDirectory: true)
        let contentsDir = stagedApp.appendingPathComponent("Contents", isDirectory: true)
        let macOSDir = contentsDir.appendingPathComponent("MacOS", isDirectory: true)
        let executable = macOSDir.appendingPathComponent("CatCursor")
        let infoPlist = contentsDir.appendingPathComponent("Info.plist")

        guard fm.fileExists(atPath: stagedApp.path),
              fm.fileExists(atPath: executable.path),
              fm.fileExists(atPath: infoPlist.path) else {
            fail(UpdaterError.missingAppBundle)
            return
        }
        guard !isSymbolicLink(at: stagedApp),
              !isSymbolicLink(at: contentsDir),
              !isSymbolicLink(at: macOSDir),
              !isSymbolicLink(at: executable),
              !isSymbolicLink(at: infoPlist),
              isStrictlyInside(stagedApp, root: extractedDir),
              isStrictlyInside(executable, root: extractedDir),
              isStrictlyInside(infoPlist, root: extractedDir) else {
            fail(UpdaterError.unsafeBundlePath)
            return
        }
        guard fm.isExecutableFile(atPath: executable.path) else {
            fail(UpdaterError.missingAppBundle)
            return
        }

        // 4. Verify Info.plist CFBundleIdentifier matches official Bundle ID
        guard let plistData = try? Data(contentsOf: infoPlist),
              let plist = try? PropertyListSerialization.propertyList(from: plistData, options: [], format: nil) as? [String: Any],
              let bundleID = plist["CFBundleIdentifier"] as? String else {
            fail(UpdaterError.invalidBundleID(""))
            return
        }
        guard bundleID == expectedBundleID else {
            fail(UpdaterError.invalidBundleID(bundleID))
            return
        }

        // 5. Verify code signature pinned to official Bundle ID + fixed release certificate SHA-1
        let req = "identifier \"\(expectedBundleID)\" and certificate leaf = H\"\(expectedCertSHA1)\""
        let signRes = runTool("/usr/bin/codesign", arguments: ["--verify", "--deep", "--strict", "-R", "=" + req, stagedApp.path])
        guard signRes.exitCode == 0 else {
            fail(UpdaterError.invalidSignature(signRes.stderr))
            return
        }

        // 6. Strip quarantine attributes only AFTER checksum, path, Bundle ID & signature checks pass
        _ = runTool("/usr/bin/xattr", arguments: ["-cr", stagedApp.path])

        completion(.success((stagedApp: stagedApp.standardizedFileURL, tempRoot: tempRoot)))
    }

    private static func runTool(_ executablePath: String, arguments: [String]) -> (exitCode: Int32, stderr: String) {
        let proc = Process()
        proc.executableURL = URL(fileURLWithPath: executablePath)
        proc.arguments = arguments
        proc.standardInput = FileHandle.nullDevice
        proc.standardOutput = FileHandle.nullDevice
        let errPipe = Pipe()
        proc.standardError = errPipe

        do {
            try proc.run()
        } catch {
            return (-1, error.localizedDescription)
        }
        let errData = errPipe.fileHandleForReading.readDataToEndOfFile()
        proc.waitUntilExit()
        let errText = String(data: errData, encoding: .utf8)?.trimmingCharacters(in: .whitespacesAndNewlines) ?? ""
        return (proc.terminationStatus, errText)
    }
}
