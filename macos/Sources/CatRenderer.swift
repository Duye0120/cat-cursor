import Cocoa

// MARK: - Menu Bar Icon & CustomSkin Overlays (Built-in cats now rendered via CatSdfRenderer)

enum CatRenderer {
    static func drawOverlays(
        in ctx: CGContext,
        cx: CGFloat, cy: CGFloat,
        scale: CGFloat,
        state: CatState,
        st: CGFloat, gt: CGFloat,
        showSpeechMeow: Bool,
        volumeScalar: Float,
        typingHand: Int,
        typingCombo: Int
    ) {
        let s = scale * 0.90

        if showSpeechMeow {
            let pop = 0.90 + 0.12 * sin(min(1, st * 4) * .pi)
            let bw = 78 * s * pop
            let bh = 25 * s * pop
            let bx = cx - bw * 0.5
            let by = cy + 48 * s
            let rect = CGRect(x: bx, y: by, width: bw, height: bh)
            let path = CGPath(roundedRect: rect, cornerWidth: bh * 0.48, cornerHeight: bh * 0.48, transform: nil)
            ctx.setFillColor(NSColor.white.cgColor)
            ctx.setStrokeColor(NSColor(calibratedWhite: 0.08, alpha: 1).cgColor)
            ctx.setLineWidth(max(1.5, 2.0 * s))
            ctx.addPath(path)
            ctx.drawPath(using: .fillStroke)

            let attrs: [NSAttributedString.Key: Any] = [
                .font: NSFont.boldSystemFont(ofSize: max(7.5, 9.4 * s * pop)),
                .foregroundColor: NSColor(calibratedWhite: 0.08, alpha: 1)
            ]
            let nsStr = "MEOW!" as NSString
            let sz = nsStr.size(withAttributes: attrs)
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
            nsStr.draw(at: CGPoint(x: cx - sz.width * 0.5, y: by + (bh - sz.height) * 0.5), withAttributes: attrs)
            NSGraphicsContext.restoreGraphicsState()
        }

        if state == .sleep {
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
            for i in 0..<2 {
                let phase = (gt * 0.75 + CGFloat(i) * 0.5).truncatingRemainder(dividingBy: 1.0)
                let alpha = sin(phase * .pi)
                let attrs: [NSAttributedString.Key: Any] = [
                    .font: NSFont.boldSystemFont(ofSize: max(8, (10 + CGFloat(i) * 3) * s)),
                    .foregroundColor: NSColor(calibratedWhite: 0.45, alpha: alpha)
                ]
                ("Z" as NSString).draw(at: CGPoint(x: cx + (18 + phase * 12) * s, y: cy + (12 + phase * 24) * s), withAttributes: attrs)
            }
            NSGraphicsContext.restoreGraphicsState()
        }

        if state == .purr || (state == .typing && typingCombo >= 8) {
            ctx.setFillColor(NSColor(calibratedRed: 0.98, green: 0.76, blue: 0.25, alpha: 0.92).cgColor)
            for side: CGFloat in [-1, 1] {
                let floatY = sin(gt * 5 + side) * 5 * s
                ctx.fillEllipse(in: CGRect(x: cx + side * 28 * s - 4 * s, y: cy + 26 * s + floatY - 4 * s, width: 8 * s, height: 8 * s))
            }
        }

        if state == .spinAndFall || (state == .typing && typingHand == 2) {
            ctx.setFillColor(NSColor(calibratedRed: 0.98, green: 0.80, blue: 0.22, alpha: 1).cgColor)
            for i in 0..<3 {
                let ang = gt * 4.5 + CGFloat(i) * (.pi * 2 / 3)
                ctx.fillEllipse(in: CGRect(x: cx + cos(ang) * 24 * s - 3.5 * s, y: cy + 28 * s + sin(ang) * 7 * s - 3.5 * s, width: 7 * s, height: 7 * s))
            }
        }
    }

    static func createMenuBarIcon(skin: CatSkin, customFrame: CGImage? = nil) -> NSImage {
        let ptSize: CGFloat = 18
        let pxSize = 72 // 4x Retina supersampled backing for razor-sharp edges on 1x/2x/3x displays
        let cs = CGColorSpaceCreateDeviceRGB()

        if let cg = customFrame {
            if let ctx = CGContext(data: nil, width: pxSize, height: pxSize, bitsPerComponent: 8, bytesPerRow: pxSize * 4, space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) {
                ctx.setShouldAntialias(true)
                ctx.setAllowsAntialiasing(true)
                ctx.interpolationQuality = .high
                let pad: CGFloat = 2
                let rect = CGRect(x: pad, y: pad, width: CGFloat(pxSize) - pad * 2, height: CGFloat(pxSize) - pad * 2)
                ctx.draw(cg, in: rect)
                if let out = ctx.makeImage() {
                    let img = NSImage(cgImage: out, size: NSSize(width: ptSize, height: ptSize))
                    img.isTemplate = false
                    return img
                }
            }
        }

        // Render the actual selected 3D cat live for the menu bar icon (switches automatically between Siamese & Dark Tabby!)
        let sdfSize = 220
        if let sdfCtx = CGContext(data: nil, width: sdfSize, height: sdfSize, bitsPerComponent: 8, bytesPerRow: sdfSize * 4, space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) {
            let sdf = CatSdfRenderer()
            let pose = CatRig3D.evaluateClip(state: .sit, stateTime: 0.25, globalTime: 0.25, walkPhase: 0, rollAngleDeg: 0, lookX: 0.10, lookY: 0.04, showMeowBubble: false, volumeScalar: 0.5, typingHand: 0, typingCombo: 0)
            sdf.render(in: sdfCtx, bounds: CGRect(x: 0, y: 0, width: sdfSize, height: sdfSize), scale: 1.55, skin: skin, pose: pose, baseYawDeg: -16, showBones: false, accessory: .none)
            if let fullCg = sdfCtx.makeImage() {
                // Tight opaque crop so the 3D cat fills the menu bar icon crisply
                var croppedCg = fullCg
                if let data = fullCg.dataProvider?.data, let ptr = CFDataGetBytePtr(data) {
                    let bpr = fullCg.bytesPerRow
                    var minX = sdfSize, minY = sdfSize, maxX = 0, maxY = 0
                    for y in 0..<sdfSize {
                        let row = ptr + y * bpr
                        for x in 0..<sdfSize where row[x * 4 + 3] > 24 {
                            if x < minX { minX = x }
                            if x > maxX { maxX = x }
                            if y < minY { minY = y }
                            if y > maxY { maxY = y }
                        }
                    }
                    if maxX > minX && maxY > minY,
                       let sub = fullCg.cropping(to: CGRect(x: minX, y: minY, width: maxX - minX + 1, height: maxY - minY + 1)) {
                        croppedCg = sub
                    }
                }
                if let ctx = CGContext(data: nil, width: pxSize, height: pxSize, bitsPerComponent: 8, bytesPerRow: pxSize * 4, space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) {
                    ctx.setShouldAntialias(true)
                    ctx.setAllowsAntialiasing(true)
                    ctx.interpolationQuality = .high
                    let pad: CGFloat = 2
                    let avail = CGFloat(pxSize) - pad * 2
                    let cw = CGFloat(croppedCg.width)
                    let ch = CGFloat(croppedCg.height)
                    let ratio = min(avail / max(1, cw), avail / max(1, ch))
                    let dw = cw * ratio, dh = ch * ratio
                    ctx.draw(croppedCg, in: CGRect(x: (CGFloat(pxSize) - dw) * 0.5, y: (CGFloat(pxSize) - dh) * 0.5, width: dw, height: dh))
                    if let out = ctx.makeImage() {
                        let img = NSImage(cgImage: out, size: NSSize(width: ptSize, height: ptSize))
                        img.isTemplate = false
                        return img
                    }
                }
            }
        }

        guard let ctx = CGContext(data: nil, width: pxSize, height: pxSize, bitsPerComponent: 8, bytesPerRow: pxSize * 4, space: cs, bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue) else {
            return NSImage(size: NSSize(width: ptSize, height: ptSize))
        }
        ctx.setShouldAntialias(true)
        ctx.setAllowsAntialiasing(true)
        ctx.interpolationQuality = .high

        let ox = CGFloat(pxSize) * 0.02
        let oy = CGFloat(pxSize) * 0.02
        let s = (CGFloat(pxSize) * 0.96) / 100.0
        func pt(_ x: CGFloat, _ y: CGFloat) -> CGPoint {
            CGPoint(x: ox + x * s, y: CGFloat(pxSize) - (oy + y * s))
        }

        ctx.setFillColor(CGColor(gray: 0.0, alpha: 1.0))

        // Minimalist bounding running cat silhouette (auto-adapts to macOS Light/Dark menu bar via isTemplate = true)
        let cat = CGMutablePath()
        cat.move(to: pt(9.5, 42.5))
        cat.addCurve(to: pt(15.5, 31.5), control1: pt(10.5, 36.5), control2: pt(13.5, 34.0))
        cat.addCurve(to: pt(20.5, 22.8), control1: pt(16.0, 24.5), control2: pt(18.0, 21.5))
        cat.addCurve(to: pt(26.2, 29.5), control1: pt(22.5, 24.0), control2: pt(24.5, 28.0))
        cat.addCurve(to: pt(33.8, 24.5), control1: pt(28.8, 24.2), control2: pt(31.5, 22.5))
        cat.addCurve(to: pt(35.5, 37.5), control1: pt(35.8, 26.5), control2: pt(35.8, 33.0))
        cat.addCurve(to: pt(64.5, 41.5), control1: pt(45.0, 37.0), control2: pt(56.0, 38.5))
        cat.addCurve(to: pt(94.5, 45.8), control1: pt(75.5, 39.2), control2: pt(87.5, 40.5))
        cat.addCurve(to: pt(91.5, 49.5), control1: pt(96.2, 47.2), control2: pt(94.8, 50.2))
        cat.addCurve(to: pt(67.5, 48.2), control1: pt(84.0, 46.2), control2: pt(74.5, 45.8))
        cat.addCurve(to: pt(82.8, 61.8), control1: pt(73.5, 52.5), control2: pt(80.0, 58.2))
        cat.addCurve(to: pt(78.2, 65.5), control1: pt(84.2, 63.8), control2: pt(81.8, 66.8))
        cat.addCurve(to: pt(67.5, 60.5), control1: pt(74.0, 63.8), control2: pt(69.5, 61.2))
        cat.addCurve(to: pt(72.5, 74.8), control1: pt(70.8, 66.0), control2: pt(73.2, 71.5))
        cat.addCurve(to: pt(65.5, 74.2), control1: pt(71.8, 77.2), control2: pt(68.0, 77.2))
        cat.addCurve(to: pt(51.5, 59.5), control1: pt(60.8, 68.5), control2: pt(56.5, 63.0))
        cat.addCurve(to: pt(29.0, 57.5), control1: pt(43.0, 57.5), control2: pt(35.0, 57.0))
        cat.addCurve(to: pt(14.0, 64.2), control1: pt(23.5, 61.0), control2: pt(18.0, 64.5))
        cat.addCurve(to: pt(13.5, 58.2), control1: pt(10.5, 63.8), control2: pt(10.5, 60.0))
        cat.addCurve(to: pt(11.2, 52.8), control1: pt(10.2, 58.0), control2: pt(8.5, 55.2))
        cat.addCurve(to: pt(18.8, 48.5), control1: pt(14.2, 50.2), control2: pt(17.5, 49.5))
        cat.addCurve(to: pt(9.5, 42.5), control1: pt(13.5, 48.2), control2: pt(8.8, 46.2))
        cat.closeSubpath()
        ctx.addPath(cat)
        ctx.fillPath()

        // Crisp transparent eye cutouts looking forward
        ctx.setBlendMode(.clear)
        let e1 = pt(14.8, 41.2)
        let e2 = pt(22.8, 41.6)
        ctx.fillEllipse(in: CGRect(x: e1.x, y: e1.y, width: 3.8 * s, height: 4.4 * s))
        ctx.fillEllipse(in: CGRect(x: e2.x, y: e2.y, width: 3.8 * s, height: 4.4 * s))
        ctx.setBlendMode(.normal)

        if let out = ctx.makeImage() {
            let img = NSImage(cgImage: out, size: NSSize(width: ptSize, height: ptSize))
            img.isTemplate = true
            return img
        }
        return NSImage(size: NSSize(width: ptSize, height: ptSize))
    }
}
