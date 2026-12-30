import Cocoa
import ImageIO

// MARK: - Animated GIF / PNG Sprite

final class AnimatedSprite {
    let frames: [CGImage]
    let delaysSec: [Double]
    let totalSec: Double
    var isAnimated: Bool { frames.count > 1 }

    init(frames: [CGImage], delaysSec: [Double]) {
        self.frames = frames
        self.delaysSec = delaysSec
        let sum = delaysSec.reduce(0, +)
        self.totalSec = max(0.05, sum)
    }

    func frame(at timeSec: Double) -> CGImage {
        if frames.count <= 1 { return frames[0] }
        var t = timeSec.truncatingRemainder(dividingBy: totalSec)
        if t < 0 { t += totalSec }
        var acc: Double = 0
        for i in 0..<frames.count {
            acc += delaysSec[i]
            if t < acc { return frames[i] }
        }
        return frames[frames.count - 1]
    }

    static func load(url: URL, targetBox: Int = 192) -> AnimatedSprite? {
        guard let src = CGImageSourceCreateWithURL(url as CFURL, nil) else { return nil }
        let count = CGImageSourceGetCount(src)
        if count <= 0 { return nil }

        var frames: [CGImage] = []
        var delays: [Double] = []
        frames.reserveCapacity(count)
        delays.reserveCapacity(count)

        for i in 0..<count {
            guard let raw = CGImageSourceCreateImageAtIndex(src, i, nil) else { continue }
            let delay = Self.frameDelay(src: src, index: i)
            let norm = Self.normalize(cgImage: raw, box: targetBox)
            frames.append(norm)
            delays.append(delay)
        }
        guard !frames.isEmpty else { return nil }
        return AnimatedSprite(frames: frames, delaysSec: delays)
    }

    private static func frameDelay(src: CGImageSource, index: Int) -> Double {
        guard let props = CGImageSourceCopyPropertiesAtIndex(src, index, nil) as? [CFString: Any],
              let gif = props[kCGImagePropertyGIFDictionary] as? [CFString: Any] else {
            return 0.10
        }
        if let unclamped = gif[kCGImagePropertyGIFUnclampedDelayTime] as? Double, unclamped > 0.01 {
            return max(0.03, unclamped)
        }
        if let clamped = gif[kCGImagePropertyGIFDelayTime] as? Double, clamped > 0.01 {
            return max(0.03, clamped)
        }
        return 0.10
    }

    private static func normalize(cgImage: CGImage, box: Int) -> CGImage {
        let cs = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: nil,
            width: box,
            height: box,
            bitsPerComponent: 8,
            bytesPerRow: box * 4,
            space: cs,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return cgImage
        }
        ctx.interpolationQuality = .high
        let iw = CGFloat(max(1, cgImage.width))
        let ih = CGFloat(max(1, cgImage.height))
        let fit = min(CGFloat(box - 4) / iw, CGFloat(box - 4) / ih)
        let dw = iw * fit
        let dh = ih * fit
        let dx = (CGFloat(box) - dw) * 0.5
        let dy = (CGFloat(box) - dh) * 0.5
        ctx.draw(cgImage, in: CGRect(x: dx, y: dy, width: dw, height: dh))
        return ctx.makeImage() ?? cgImage
    }
}

// MARK: - Custom Skin Entry & Pack (Single GIF/PNG, Folder, or .zip)

struct CustomSkinEntry {
    let name: String
    let url: URL
    let isFolder: Bool
    let isZip: Bool
}

final class CustomSkinPack {
    let name: String
    var sprites: [String: AnimatedSprite] = [:]
    var customMeowWavURL: URL?
    var fallback: AnimatedSprite?

    private static let imageExts: Set<String> = ["gif", "png", "bmp", "jpg", "jpeg"]

    init(name: String) {
        self.name = name
    }

    static func discover(in skinsDir: URL) -> [CustomSkinEntry] {
        let fm = FileManager.default
        guard let items = try? fm.contentsOfDirectory(at: skinsDir, includingPropertiesForKeys: [.isDirectoryKey], options: [.skipsHiddenFiles]) else {
            return []
        }

        var entries: [CustomSkinEntry] = []
        var seen = Set<String>()
        let sorted = items.sorted { $0.lastPathComponent.localizedCaseInsensitiveCompare($1.lastPathComponent) == .orderedAscending }

        // Folders first
        for url in sorted {
            let isDir = (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
            guard isDir else { continue }
            if let sub = try? fm.contentsOfDirectory(at: url, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]),
               sub.contains(where: { imageExts.contains($0.pathExtension.lowercased()) }) {
                let name = url.lastPathComponent
                entries.append(CustomSkinEntry(name: name, url: url, isFolder: true, isZip: false))
                seen.insert(name.lowercased())
            }
        }

        // .zip and single images
        for url in sorted {
            let isDir = (try? url.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
            if isDir { continue }
            let ext = url.pathExtension.lowercased()
            let base = url.deletingPathExtension().lastPathComponent
            if ext == "zip" {
                if seen.contains(base.lowercased()) { continue }
                entries.append(CustomSkinEntry(name: base, url: url, isFolder: false, isZip: true))
                seen.insert(base.lowercased())
            } else if imageExts.contains(ext) {
                entries.append(CustomSkinEntry(name: base, url: url, isFolder: false, isZip: false))
            }
        }
        return entries
    }

    static func load(entry: CustomSkinEntry) -> CustomSkinPack? {
        let pack = CustomSkinPack(name: entry.name)

        if entry.isZip {
            let tempDir = FileManager.default.temporaryDirectory.appendingPathComponent("catcursor_zip_\(UUID().uuidString)")
            defer { try? FileManager.default.removeItem(at: tempDir) }
            try? FileManager.default.createDirectory(at: tempDir, withIntermediateDirectories: true)

            let proc = Process()
            proc.executableURL = URL(fileURLWithPath: "/usr/bin/unzip")
            proc.arguments = ["-qq", "-o", entry.url.path, "-d", tempDir.path]
            guard (try? proc.run()) != nil else { return nil }
            proc.waitUntilExit()
            guard proc.terminationStatus == 0 else { return nil }

            loadFromDirectoryTree(pack: pack, dir: tempDir)
            return pack.fallback != nil ? pack : nil
        }

        if !entry.isFolder {
            guard let sp = AnimatedSprite.load(url: entry.url, targetBox: 192) else { return nil }
            pack.sprites["idle"] = sp
            pack.fallback = sp
            return pack
        }

        let wav = entry.url.appendingPathComponent("meow.wav")
        if FileManager.default.fileExists(atPath: wav.path) {
            pack.customMeowWavURL = wav
        }
        loadFromDirectoryTree(pack: pack, dir: entry.url)
        return pack.fallback != nil ? pack : nil
    }

    private static func extPriority(_ ext: String) -> Int {
        if ext == "gif" { return 0 }
        if ext == "png" { return 1 }
        return 2
    }

    private static func loadFromDirectoryTree(pack: CustomSkinPack, dir: URL) {
        let fm = FileManager.default
        guard let enumerator = fm.enumerator(at: dir, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles]) else { return }
        var files: [URL] = []
        for case let fileURL as URL in enumerator {
            if fileURL.path.contains("__MACOSX") { continue }
            if imageExts.contains(fileURL.pathExtension.lowercased()) {
                files.append(fileURL)
            }
        }
        files.sort { a, b in
            let pa = extPriority(a.pathExtension.lowercased())
            let pb = extPriority(b.pathExtension.lowercased())
            if pa != pb { return pa < pb }
            return a.lastPathComponent.localizedCaseInsensitiveCompare(b.lastPathComponent) == .orderedAscending
        }

        for f in files {
            let ext = f.pathExtension.lowercased()
            let key = f.deletingPathExtension().lastPathComponent.lowercased()
            if let existing = pack.sprites[key], existing.isAnimated { continue }
            guard let sp = AnimatedSprite.load(url: f, targetBox: 192) else { continue }
            if let existing = pack.sprites[key] {
                if sp.isAnimated && !existing.isAnimated {
                    pack.sprites[key] = sp
                } else if !existing.isAnimated && !sp.isAnimated && ext == "png" {
                    pack.sprites[key] = sp
                }
            } else {
                pack.sprites[key] = sp
            }
        }
        pack.fallback = pack.sprites["idle"] ?? pack.sprites.values.first
    }

    func hasDedicated(_ key: String) -> Bool {
        sprites[key] != nil
    }

    private func pick(_ keys: String...) -> AnimatedSprite? {
        for k in keys {
            if let sp = sprites[k] { return sp }
        }
        return fallback
    }

    private static func yawToCompass(_ yawDeg: CGFloat) -> String {
        let a = (yawDeg.truncatingRemainder(dividingBy: 360) + 360).truncatingRemainder(dividingBy: 360)
        if a >= 337.5 || a < 22.5 { return "s" }
        if a < 67.5 { return "se" }
        if a < 112.5 { return "e" }
        if a < 157.5 { return "ne" }
        if a < 202.5 { return "n" }
        if a < 247.5 { return "nw" }
        if a < 292.5 { return "w" }
        return "sw"
    }

    private func pickDirectional(_ dir: String, _ bases: String...) -> (AnimatedSprite?, Bool) {
        for b in bases {
            if let sp = sprites["\(b)_\(dir)"] {
                return (sp, true)
            }
        }
        for b in bases {
            if let sp = sprites[b] { return (sp, false) }
        }
        return (fallback, false)
    }

    func resolve(state: CatState, yawDeg: CGFloat = 0) -> (AnimatedSprite?, Bool) {
        let dir = Self.yawToCompass(yawDeg)
        switch state {
        case .run: return pickDirectional(dir, "run", "walk", "move", "idle")
        case .walk: return pickDirectional(dir, "walk", "move", "idle")
        case .leftPaw: return (pick("left", "left_click", "click", "idle"), false)
        case .rightPaw: return (pick("right", "right_click", "click", "idle"), false)
        case .bothPaws: return (pick("middle", "middle_click", "click", "idle"), false)
        case .drag: return (pick("drag", "stretch", "walk", "idle"), false)
        case .stretch: return (pick("stretch", "drag", "idle"), false)
        case .loading: return (pick("load", "loading", "idle"), false)
        case .roll: return (pick("scroll", "roll", "idle"), false)
        case .meow: return (pick("meow", "volume", "idle"), false)
        case .purr: return pickDirectional(dir, "purr", "shake_gently", "idle")
        case .spinAndFall: return (pick("dizzy", "shake_hard", "fall", "idle"), false)
        case .lieDown: return (pick("lie_down", "liedown", "sleep", "rest", "idle"), false)
        case .sleep: return (pick("sleep", "rest", "idle"), false)
        case .tired: return (pick("tired", "pant", "rest", "sleep", "sit", "idle"), false)
        case .pounceCrouch: return (pick("pounce_crouch", "crouch", "drag", "stretch", "idle"), false)
        case .pounceLeap: return (pick("pounce_leap", "pounce", "jump", "click", "run", "idle"), false)
        case .carried: return (pick("carried", "carry", "dangle", "middle", "idle"), false)
        case .falling: return (pick("falling", "fall", "pounce_leap", "dizzy", "idle"), false)
        case .windowPeek: return pickDirectional(dir, "peek", "sit", "idle")
        case .butterfly: return (pick("butterfly", "play", "left", "click", "idle"), false)
        case .lickTreat: return pickDirectional(dir, "lick", "purr", "meow", "sit", "idle")
        case .wakeUp: return (pick("wake_up", "wakeup", "stretch", "idle"), false)
        case .sit: return pickDirectional(dir, "sit", "idle")
        case .typing: return (pick("typing", "type", "bongo", "idle"), false)
        default: return pickDirectional(dir, "idle")
        }
    }

    func render(
        in ctx: CGContext,
        cx: CGFloat, cy: CGFloat,
        scale: CGFloat,
        state: CatState,
        st: CGFloat, gt: CGFloat,
        facingX: CGFloat, rollAngle: CGFloat,
        showSpeechMeow: Bool, volumeScalar: Float,
        typingHand: Int, typingCombo: Int, typingStrokeCount: Int,
        yawDeg: CGFloat = 0
    ) {
        var effectiveYaw = yawDeg
        if state == .purr {
            let p = min(1, st / 1.12)
            let ease = p * p * (3 - 2 * p)
            effectiveYaw = yawDeg + ease * 360
        }
        let (maybeSp, matchedDir) = resolve(state: state, yawDeg: effectiveYaw)
        guard let sp = maybeSp else { return }

        // Soft ground shadow
        let sw = 58 * scale
        let sh = 13 * scale
        let sy = cy - 31 * scale
        ctx.saveGState()
        ctx.setFillColor(NSColor(calibratedWhite: 0, alpha: 0.14).cgColor)
        ctx.fillEllipse(in: CGRect(x: cx - sw * 0.5, y: sy - sh * 0.5, width: sw, height: sh))
        ctx.restoreGState()

        let frame: CGImage
        if state == .typing && sp.isAnimated && (hasDedicated("typing") || hasDedicated("type") || hasDedicated("bongo")) {
            frame = sp.frames[abs(typingStrokeCount) % sp.frames.count]
        } else if sp.isAnimated && (state == .leftPaw || state == .rightPaw || state == .bothPaws || state == .meow || state == .spinAndFall) {
            frame = sp.frame(at: Double(st))
        } else {
            frame = sp.frame(at: sp.isAnimated ? Double(gt) : 0)
        }

        let drawSize = 94 * scale
        let animAmt: CGFloat = sp.isAnimated ? 0.35 : 1.0
        var offsetX: CGFloat = 0
        var offsetY: CGFloat = 0
        var rotDeg: CGFloat = 0
        var squashX: CGFloat = 1
        var squashY: CGFloat = 1

        switch state {
        case .walk, .run:
            if !sp.isAnimated {
                let freq: CGFloat = (state == .run) ? 15 : 10
                offsetY = abs(sin(gt * freq)) * (state == .run ? 7 : 4) * scale
                rotDeg = sin(gt * freq) * 6
            }
        case .leftPaw, .rightPaw, .bothPaws:
            let p = sin(min(1, st / 0.34) * .pi)
            offsetY = p * 6.5 * scale * animAmt
            squashX = 1 + p * 0.07 * animAmt
            squashY = 1 - p * 0.05 * animAmt
            if state == .leftPaw { rotDeg = 5 * p }
            else if state == .rightPaw { rotDeg = -5 * p }
        case .typing:
            let imp = exp(-st * 16)
            if typingHand == 2 {
                offsetY = imp * 7 * scale
            } else {
                offsetY = -imp * 3 * scale * animAmt
                rotDeg = (typingHand == 0 ? 4.5 : -4.5) * imp * animAmt
                squashX = 1 + imp * 0.05 * animAmt
                squashY = 1 - imp * 0.05 * animAmt
            }
        case .roll:
            if !sp.isAnimated { rotDeg = -rollAngle }
        case .spinAndFall:
            if !hasDedicated("dizzy") && !hasDedicated("shake_hard") {
                rotDeg = (st < 0.25) ? (st / 0.25) * 180 : 180 + sin(st * 16) * 6
            }
        case .purr:
            if !matchedDir {
                let p = min(1, st / 1.12)
                let ease = p * p * (3 - 2 * p)
                let spinCos = cos(ease * .pi * 2)
                let sign: CGFloat = spinCos >= 0 ? 1 : -1
                squashX = sign * max(0.18, abs(spinCos))
                offsetY = abs(sin(ease * .pi * 2)) * 5.5 * scale
            } else {
                rotDeg = sin(gt * 14) * 4 * animAmt
            }
        case .wakeUp:
            let p = sin(min(1, st / 0.35) * .pi)
            offsetY = p * 8 * scale
        case .meow:
            let p = sin(min(1, st / 0.25) * .pi)
            offsetY = p * 4.5 * scale * animAmt
        case .pounceCrouch:
            let wig = sin(st * 26 + st * st * 10)
            offsetX = wig * 3.8 * scale
            offsetY = -5.5 * scale
            squashX = 1.12
            squashY = 0.84
            rotDeg = -wig * 5.5
        case .pounceLeap:
            let arc = sin(min(1, st / 0.42) * .pi)
            offsetY = arc * 22 * scale
            squashX = 1.10
            squashY = 0.92 + arc * 0.14
            rotDeg = (facingX >= 0 ? -1 : 1) * (10 * arc - 6)
        default:
            break
        }

        let flipH = !matchedDir
            && (facingX < -0.15)
            && state != .roll
            && state != .bothPaws
            && state != .typing
            && state != .loading

        ctx.saveGState()
        ctx.interpolationQuality = .high
        ctx.translateBy(x: cx + offsetX, y: cy + 2 * scale + offsetY)
        if rotDeg != 0 { ctx.rotate(by: rotDeg * .pi / 180) }
        ctx.scaleBy(x: (flipH ? -1 : 1) * squashX, y: squashY)
        ctx.draw(frame, in: CGRect(x: -drawSize * 0.5, y: -drawSize * 0.5, width: drawSize, height: drawSize))
        ctx.restoreGState()

        CatRenderer.drawOverlays(
            in: ctx, cx: cx, cy: cy, scale: scale,
            state: state, st: st, gt: gt,
            showSpeechMeow: showSpeechMeow, volumeScalar: volumeScalar,
            typingHand: typingHand, typingCombo: typingCombo
        )
    }
}
