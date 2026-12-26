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
        let size = NSSize(width: 18, height: 18)
        if let cg = customFrame {
            let img = NSImage(size: size, flipped: false) { rect in
                guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
                ctx.interpolationQuality = .high
                ctx.draw(cg, in: rect.insetBy(dx: 0.5, dy: 0.5))
                return true
            }
            img.isTemplate = false
            return img
        }
        let img = NSImage(size: size, flipped: false) { _ in
            guard let ctx = NSGraphicsContext.current?.cgContext else { return false }
            ctx.setFillColor(NSColor.black.cgColor)
            ctx.fillEllipse(in: CGRect(x: 2.2, y: 1.8, width: 13.6, height: 11.4))
            ctx.beginPath()
            ctx.move(to: CGPoint(x: 2.6, y: 9.0))
            ctx.addLine(to: CGPoint(x: 3.4, y: 16.8))
            ctx.addLine(to: CGPoint(x: 8.0, y: 11.8))
            ctx.closePath(); ctx.fillPath()
            ctx.beginPath()
            ctx.move(to: CGPoint(x: 15.4, y: 9.0))
            ctx.addLine(to: CGPoint(x: 14.6, y: 16.8))
            ctx.addLine(to: CGPoint(x: 10.0, y: 11.8))
            ctx.closePath(); ctx.fillPath()
            ctx.setBlendMode(.clear)
            ctx.fillEllipse(in: CGRect(x: 5.0, y: 6.2, width: 2.6, height: 2.6))
            ctx.fillEllipse(in: CGRect(x: 10.4, y: 6.2, width: 2.6, height: 2.6))
            return true
        }
        img.isTemplate = true
        return img
    }
}
