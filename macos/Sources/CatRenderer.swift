import Cocoa

// MARK: - Procedural Die-Cut Sticker Cat Renderer (Black Cat & Orange Tabby)

enum CatRenderer {
    private struct Palette {
        let body: NSColor
        let stripe: NSColor
        let belly: NSColor
        let eyeOuter: NSColor
        let eyeInner: NSColor
        let isTabby: Bool
    }

    private static let blackPalette = Palette(
        body: NSColor(calibratedRed: 0.08, green: 0.08, blue: 0.09, alpha: 1),
        stripe: NSColor(calibratedRed: 0.14, green: 0.14, blue: 0.16, alpha: 1),
        belly: NSColor(calibratedRed: 0.08, green: 0.08, blue: 0.09, alpha: 1),
        eyeOuter: NSColor(calibratedRed: 0.96, green: 0.78, blue: 0.22, alpha: 1),
        eyeInner: NSColor(calibratedRed: 0.06, green: 0.06, blue: 0.07, alpha: 1),
        isTabby: false
    )

    private static let orangePalette = Palette(
        body: NSColor(calibratedRed: 0.92, green: 0.55, blue: 0.20, alpha: 1),
        stripe: NSColor(calibratedRed: 0.76, green: 0.37, blue: 0.10, alpha: 1),
        belly: NSColor(calibratedRed: 0.98, green: 0.85, blue: 0.68, alpha: 1),
        eyeOuter: NSColor(calibratedRed: 0.12, green: 0.09, blue: 0.08, alpha: 1),
        eyeInner: NSColor.white,
        isTabby: true
    )

    static func drawCat(
        in ctx: CGContext,
        cx: CGFloat, cy: CGFloat,
        scale: CGFloat,
        skin: CatSkin,
        state: CatState,
        st: CGFloat, gt: CGFloat,
        facingX: CGFloat,
        rollAngle: CGFloat,
        showSpeechMeow: Bool,
        volumeScalar: Float,
        typingHand: Int,
        typingCombo: Int
    ) {
        let pal = (skin == .orange) ? orangePalette : blackPalette

        // Soft ground shadow
        let shadowW: CGFloat = (state == .sleep || state == .lieDown) ? 62 * scale : (state == .roll ? 42 * scale : 54 * scale)
        let shadowH: CGFloat = 13 * scale
        let shadowY: CGFloat = cy - 29 * scale // Cocoa y-up coordinates
        ctx.saveGState()
        ctx.setFillColor(NSColor(calibratedWhite: 0, alpha: 0.15).cgColor)
        ctx.fillEllipse(in: CGRect(x: cx - shadowW * 0.5, y: shadowY - shadowH * 0.5, width: shadowW, height: shadowH))
        ctx.restoreGState()

        // Pose transform (Cocoa coordinates are y-up)
        let flipH = (facingX < -0.15) && state != .roll && state != .bothPaws && state != .typing && state != .loading
        var offsetX: CGFloat = 0
        var offsetY: CGFloat = 0
        var rotDeg: CGFloat = 0
        var squashX: CGFloat = 1
        var squashY: CGFloat = 1

        switch state {
        case .walk, .run:
            let freq: CGFloat = (state == .run) ? 15 : 10
            offsetY = abs(sin(gt * freq)) * (state == .run ? 6 : 3.5) * scale
            rotDeg = sin(gt * freq) * 5
        case .leftPaw, .rightPaw, .bothPaws:
            let p = sin(min(1, st / 0.36) * .pi)
            offsetY = p * 6 * scale
            squashX = 1 + p * 0.07
            squashY = 1 - p * 0.05
            if state == .leftPaw { rotDeg = 5 * p }
            else if state == .rightPaw { rotDeg = -5 * p }
        case .typing:
            let imp = exp(-st * 16)
            if typingHand == 2 {
                offsetY = imp * 7 * scale
            } else {
                offsetY = -imp * 3 * scale
                rotDeg = (typingHand == 0 ? 5 : -5) * imp
                squashX = 1 + imp * 0.05
                squashY = 1 - imp * 0.05
            }
        case .roll:
            rotDeg = -rollAngle
        case .spinAndFall:
            rotDeg = (st < 0.25) ? (st / 0.25) * 180 : 180 + sin(st * 16) * 6
        case .purr:
            rotDeg = sin(gt * 15) * 7
            offsetX = sin(gt * 15) * 3 * scale
        case .meow:
            let p = sin(min(1, st / 0.25) * .pi)
            offsetY = p * 5 * scale
        case .idle, .loading:
            let breath = sin(gt * 2.6) * 0.025
            squashX = 1 + breath
            squashY = 1 - breath
        case .sleep, .lieDown:
            let breath = sin(gt * 1.8) * 0.035
            squashX = 1 + breath
            squashY = 1 - breath
        default:
            break
        }

        ctx.saveGState()
        ctx.translateBy(x: cx + offsetX, y: cy + offsetY)
        if rotDeg != 0 { ctx.rotate(by: rotDeg * .pi / 180) }
        ctx.scaleBy(x: (flipH ? -1 : 1) * squashX, y: squashY)

        // Two-pass die-cut white sticker silhouette + body fill
        let s = scale
        if state == .roll {
            drawRollSilhouette(ctx: ctx, s: s, pal: pal)
        } else if state == .sleep || state == .lieDown {
            drawSleepSilhouette(ctx: ctx, s: s, pal: pal)
        } else if state == .stretch || state == .drag {
            drawStretchSilhouette(ctx: ctx, s: s, pal: pal, gt: gt)
        } else {
            drawStandingOrSitting(ctx: ctx, s: s, pal: pal, state: state, st: st, gt: gt, typingHand: typingHand)
        }
        ctx.restoreGState()

        drawOverlays(
            in: ctx, cx: cx, cy: cy, scale: scale,
            state: state, st: st, gt: gt,
            showSpeechMeow: showSpeechMeow, volumeScalar: volumeScalar,
            typingHand: typingHand, typingCombo: typingCombo
        )
    }

    private static func drawStandingOrSitting(ctx: CGContext, s: CGFloat, pal: Palette, state: CatState, st: CGFloat, gt: CGFloat, typingHand: Int) {
        let isWalk = (state == .walk || state == .run)
        let tailWag = sin(gt * (isWalk ? 11 : 4.2)) * 5 * s

        // Build unified silhouette path (body + head + ears + tail + raised paws)
        let drawPass: (Bool) -> Void = { isOutline in
            let border = isOutline ? 7.5 * s : 0
            ctx.setLineCap(.round)
            ctx.setLineJoin(.round)

            if isOutline {
                ctx.setStrokeColor(NSColor.white.cgColor)
                ctx.setFillColor(NSColor.white.cgColor)
            } else {
                ctx.setStrokeColor(pal.body.cgColor)
                ctx.setFillColor(pal.body.cgColor)
            }

            // Tail
            ctx.setLineWidth((isOutline ? 13.5 : 6.0) * s)
            ctx.beginPath()
            ctx.move(to: CGPoint(x: -16 * s, y: -18 * s))
            ctx.addQuadCurve(to: CGPoint(x: -31 * s, y: -2 * s + tailWag), control: CGPoint(x: -32 * s, y: -20 * s))
            ctx.strokePath()

            // Body
            let bodyRect = isWalk
                ? CGRect(x: -20 * s, y: -21 * s, width: 38 * s, height: 22 * s)
                : CGRect(x: -17 * s, y: -25 * s, width: 34 * s, height: 32 * s)
            let bodyPath = CGPath(roundedRect: bodyRect.insetBy(dx: -border * 0.5, dy: -border * 0.5), cornerWidth: 13 * s, cornerHeight: 13 * s, transform: nil)
            ctx.addPath(bodyPath)
            ctx.fillPath()

            // Walking legs
            if isWalk {
                let swing = sin(gt * (state == .run ? 18 : 11)) * 6 * s
                let legW: CGFloat = (isOutline ? 13 : 6.5) * s
                ctx.setLineWidth(legW)
                let legs: [(CGFloat, CGFloat)] = [(-12 * s, swing), (-4 * s, -swing), (8 * s, -swing), (14 * s, swing)]
                for (lx, sw) in legs {
                    ctx.beginPath()
                    ctx.move(to: CGPoint(x: lx, y: -15 * s))
                    ctx.addLine(to: CGPoint(x: lx + sw * 0.5, y: -26 * s))
                    ctx.strokePath()
                }
            }

            // Raised paws for clicks / typing
            let pawW: CGFloat = (isOutline ? 14 : 7.5) * s
            ctx.setLineWidth(pawW)
            if state == .leftPaw || state == .bothPaws {
                ctx.beginPath()
                ctx.move(to: CGPoint(x: -12 * s, y: -4 * s))
                ctx.addLine(to: CGPoint(x: -26 * s, y: 12 * s))
                ctx.strokePath()
            }
            if state == .rightPaw || state == .bothPaws {
                ctx.beginPath()
                ctx.move(to: CGPoint(x: 12 * s, y: -4 * s))
                ctx.addLine(to: CGPoint(x: 26 * s, y: 12 * s))
                ctx.strokePath()
            }
            if state == .typing {
                let lUp: CGFloat = (typingHand == 0 || typingHand == 2) ? -14 * s : 2 * s
                let rUp: CGFloat = (typingHand == 1 || typingHand == 2) ? -14 * s : 2 * s
                ctx.beginPath()
                ctx.move(to: CGPoint(x: -11 * s, y: -5 * s))
                ctx.addLine(to: CGPoint(x: -19 * s, y: lUp))
                ctx.move(to: CGPoint(x: 11 * s, y: -5 * s))
                ctx.addLine(to: CGPoint(x: 19 * s, y: rUp))
                ctx.strokePath()
            }

            // Head
            let headCenter = isWalk ? CGPoint(x: 13 * s, y: 6 * s) : CGPoint(x: 0, y: 11 * s)
            let hr = 16.5 * s + border * 0.5
            ctx.fillEllipse(in: CGRect(x: headCenter.x - hr, y: headCenter.y - hr * 0.92, width: hr * 2, height: hr * 1.84))

            // Ears
            let earBaseY = headCenter.y + 8 * s
            let ears: [[CGPoint]] = [
                [CGPoint(x: headCenter.x - 14 * s, y: earBaseY), CGPoint(x: headCenter.x - 11 * s, y: earBaseY + 18 * s), CGPoint(x: headCenter.x - 2 * s, y: earBaseY + 4 * s)],
                [CGPoint(x: headCenter.x + 14 * s, y: earBaseY), CGPoint(x: headCenter.x + 11 * s, y: earBaseY + 18 * s), CGPoint(x: headCenter.x + 2 * s, y: earBaseY + 4 * s)]
            ]
            for tri in ears {
                ctx.beginPath()
                ctx.move(to: tri[0])
                ctx.addLine(to: tri[1])
                ctx.addLine(to: tri[2])
                ctx.closePath()
                if isOutline {
                    ctx.setLineWidth(border)
                    ctx.drawPath(using: .fillStroke)
                } else {
                    ctx.fillPath()
                }
            }
        }

        drawPass(true)
        drawPass(false)

        // Belly & Tabby stripes for orange cat
        let headCenter = isWalk ? CGPoint(x: 13 * s, y: 6 * s) : CGPoint(x: 0, y: 11 * s)
        if pal.isTabby {
            ctx.setFillColor(pal.belly.cgColor)
            if !isWalk {
                ctx.fillEllipse(in: CGRect(x: -9.5 * s, y: -21 * s, width: 19 * s, height: 15 * s))
            }
            ctx.setStrokeColor(pal.stripe.cgColor)
            ctx.setLineWidth(2.4 * s)
            ctx.setLineCap(.round)
            // Forehead M stripes
            for dx in [-4.5, 0.0, 4.5] {
                ctx.beginPath()
                ctx.move(to: CGPoint(x: headCenter.x + CGFloat(dx) * s, y: headCenter.y + 13 * s))
                ctx.addLine(to: CGPoint(x: headCenter.x + CGFloat(dx) * 0.7 * s, y: headCenter.y + 7.5 * s))
                ctx.strokePath()
            }
        }

        // Eyes & expression
        drawFace(ctx: ctx, headCenter: headCenter, s: s, pal: pal, state: state, gt: gt)
    }

    private static func drawStretchSilhouette(ctx: CGContext, s: CGFloat, pal: Palette, gt: CGFloat) {
        for isOutline in [true, false] {
            let b: CGFloat = isOutline ? 7.5 * s : 0
            ctx.setFillColor(isOutline ? NSColor.white.cgColor : pal.body.cgColor)
            ctx.setStrokeColor(isOutline ? NSColor.white.cgColor : pal.body.cgColor)
            ctx.setLineCap(.round)
            ctx.setLineJoin(.round)

            // High tail
            ctx.setLineWidth((isOutline ? 13 : 6) * s)
            ctx.beginPath()
            ctx.move(to: CGPoint(x: -18 * s, y: -4 * s))
            ctx.addQuadCurve(to: CGPoint(x: -24 * s, y: 22 * s), control: CGPoint(x: -28 * s, y: 10 * s))
            ctx.strokePath()

            // Sloped stretching body
            let body = CGPath(roundedRect: CGRect(x: -22 * s, y: -18 * s, width: 42 * s, height: 18 * s).insetBy(dx: -b * 0.5, dy: -b * 0.5), cornerWidth: 9 * s, cornerHeight: 9 * s, transform: nil)
            ctx.addPath(body)
            ctx.fillPath()

            // Extended front paws
            ctx.setLineWidth((isOutline ? 13.5 : 6.5) * s)
            ctx.beginPath()
            ctx.move(to: CGPoint(x: 12 * s, y: -14 * s))
            ctx.addLine(to: CGPoint(x: 28 * s, y: -22 * s))
            ctx.move(to: CGPoint(x: -14 * s, y: -12 * s))
            ctx.addLine(to: CGPoint(x: -16 * s, y: -25 * s))
            ctx.strokePath()

            // Low head
            let hc = CGPoint(x: 14 * s, y: -4 * s)
            let hr = 14 * s + b * 0.5
            ctx.fillEllipse(in: CGRect(x: hc.x - hr, y: hc.y - hr * 0.9, width: hr * 2, height: hr * 1.8))
            for side: CGFloat in [-1, 1] {
                ctx.beginPath()
                ctx.move(to: CGPoint(x: hc.x + side * 11 * s, y: hc.y + 6 * s))
                ctx.addLine(to: CGPoint(x: hc.x + side * 9 * s, y: hc.y + 20 * s))
                ctx.addLine(to: CGPoint(x: hc.x + side * 2 * s, y: hc.y + 9 * s))
                ctx.closePath()
                if isOutline { ctx.setLineWidth(b); ctx.drawPath(using: .fillStroke) } else { ctx.fillPath() }
            }
        }
        drawFace(ctx: ctx, headCenter: CGPoint(x: 14 * s, y: -4 * s), s: s, pal: pal, state: .stretch, gt: gt)
    }

    private static func drawSleepSilhouette(ctx: CGContext, s: CGFloat, pal: Palette) {
        for isOutline in [true, false] {
            let b: CGFloat = isOutline ? 7.5 * s : 0
            ctx.setFillColor(isOutline ? NSColor.white.cgColor : pal.body.cgColor)
            ctx.setStrokeColor(isOutline ? NSColor.white.cgColor : pal.body.cgColor)
            ctx.setLineJoin(.round)
            let loaf = CGRect(x: -26 * s, y: -24 * s, width: 52 * s, height: 26 * s).insetBy(dx: -b * 0.5, dy: -b * 0.5)
            ctx.fillEllipse(in: loaf)
            let hc = CGPoint(x: 10 * s, y: -11 * s)
            for side: CGFloat in [-1, 1] {
                ctx.beginPath()
                ctx.move(to: CGPoint(x: hc.x + side * 11 * s, y: hc.y + 6 * s))
                ctx.addLine(to: CGPoint(x: hc.x + side * 9 * s, y: hc.y + 18 * s))
                ctx.addLine(to: CGPoint(x: hc.x + side * 2 * s, y: hc.y + 8 * s))
                ctx.closePath()
                if isOutline { ctx.setLineWidth(b); ctx.drawPath(using: .fillStroke) } else { ctx.fillPath() }
            }
        }
        // Sleeping closed arc eyes
        ctx.setStrokeColor(pal.isTabby ? NSColor(calibratedRed: 0.15, green: 0.1, blue: 0.08, alpha: 1).cgColor : pal.eyeOuter.cgColor)
        ctx.setLineWidth(2.2 * s)
        ctx.setLineCap(.round)
        for ex: CGFloat in [4 * s, 16 * s] {
            ctx.beginPath()
            ctx.addArc(center: CGPoint(x: ex, y: -11 * s), radius: 3.8 * s, startAngle: .pi * 1.15, endAngle: .pi * 1.85, clockwise: false)
            ctx.strokePath()
        }
    }

    private static func drawRollSilhouette(ctx: CGContext, s: CGFloat, pal: Palette) {
        for isOutline in [true, false] {
            let b: CGFloat = isOutline ? 7.5 * s : 0
            ctx.setFillColor(isOutline ? NSColor.white.cgColor : pal.body.cgColor)
            let r = 21 * s + b * 0.5
            ctx.fillEllipse(in: CGRect(x: -r, y: -r, width: r * 2, height: r * 2))
        }
        drawFace(ctx: ctx, headCenter: CGPoint(x: 0, y: 0), s: s, pal: pal, state: .roll, gt: 0)
    }

    private static func drawFace(ctx: CGContext, headCenter: CGPoint, s: CGFloat, pal: Palette, state: CatState, gt: CGFloat) {
        let blink = (sin(gt * 0.9) > 0.985) && state == .idle
        let eyeY = headCenter.y + 1.5 * s
        let exL = headCenter.x - 6.2 * s
        let exR = headCenter.x + 6.2 * s

        if state == .purr || blink {
            ctx.setStrokeColor(pal.isTabby ? NSColor(calibratedRed: 0.14, green: 0.1, blue: 0.08, alpha: 1).cgColor : pal.eyeOuter.cgColor)
            ctx.setLineWidth(2.4 * s)
            ctx.setLineCap(.round)
            for ex in [exL, exR] {
                ctx.beginPath()
                ctx.addArc(center: CGPoint(x: ex, y: eyeY - 1.5 * s), radius: 4 * s, startAngle: .pi * 0.15, endAngle: .pi * 0.85, clockwise: false)
                ctx.strokePath()
            }
        } else if state == .spinAndFall {
            // Dizzy X eyes
            ctx.setStrokeColor(pal.isTabby ? NSColor(calibratedRed: 0.14, green: 0.1, blue: 0.08, alpha: 1).cgColor : pal.eyeOuter.cgColor)
            ctx.setLineWidth(2.4 * s)
            ctx.setLineCap(.round)
            let d = 3.5 * s
            for ex in [exL, exR] {
                ctx.beginPath()
                ctx.move(to: CGPoint(x: ex - d, y: eyeY - d))
                ctx.addLine(to: CGPoint(x: ex + d, y: eyeY + d))
                ctx.move(to: CGPoint(x: ex - d, y: eyeY + d))
                ctx.addLine(to: CGPoint(x: ex + d, y: eyeY - d))
                ctx.strokePath()
            }
        } else {
            let er = 4.5 * s
            for ex in [exL, exR] {
                ctx.setFillColor(pal.eyeOuter.cgColor)
                ctx.fillEllipse(in: CGRect(x: ex - er, y: eyeY - er, width: er * 2, height: er * 2))
                let pr = pal.isTabby ? 1.8 * s : 2.3 * s
                let off = pal.isTabby ? CGPoint(x: 1.2 * s, y: 1.2 * s) : .zero
                ctx.setFillColor(pal.eyeInner.cgColor)
                ctx.fillEllipse(in: CGRect(x: ex - pr + off.x, y: eyeY - pr + off.y, width: pr * 2, height: pr * 2))
            }
        }

        // Open mouth for meow
        if state == .meow {
            ctx.setFillColor(NSColor(calibratedRed: 0.96, green: 0.48, blue: 0.56, alpha: 1).cgColor)
            ctx.fillEllipse(in: CGRect(x: headCenter.x - 3.2 * s, y: headCenter.y - 8 * s, width: 6.4 * s, height: 5.5 * s))
        }
    }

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
        let s = scale

        // MEOW! speech bubble (y-up: above head)
        if showSpeechMeow || state == .meow {
            let bw: CGFloat = 62 * s
            let bh: CGFloat = 22 * s
            let bx = cx - bw * 0.5
            let by = cy + 38 * s
            let rect = CGRect(x: bx, y: by, width: bw, height: bh)
            let path = CGPath(roundedRect: rect, cornerWidth: bh * 0.5, cornerHeight: bh * 0.5, transform: nil)
            ctx.saveGState()
            ctx.setFillColor(NSColor.white.cgColor)
            ctx.setStrokeColor(NSColor(calibratedWhite: 0.12, alpha: 1).cgColor)
            ctx.setLineWidth(2.0 * s)
            ctx.addPath(path)
            ctx.drawPath(using: .fillStroke)
            ctx.restoreGState()

            let attrs: [NSAttributedString.Key: Any] = [
                .font: NSFont.boldSystemFont(ofSize: max(8, 10.5 * s)),
                .foregroundColor: NSColor(calibratedWhite: 0.1, alpha: 1)
            ]
            let label = volumeScalar < 0.02 ? "MUTE!" : "MEOW!"
            let nsStr = label as NSString
            let sz = nsStr.size(withAttributes: attrs)
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
            nsStr.draw(at: CGPoint(x: cx - sz.width * 0.5, y: by + (bh - sz.height) * 0.5), withAttributes: attrs)
            NSGraphicsContext.restoreGraphicsState()
        }

        // Sleep Z z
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
                let x = cx + (18 + phase * 12) * s
                let y = cy + (12 + phase * 24) * s
                ("Z" as NSString).draw(at: CGPoint(x: x, y: y), withAttributes: attrs)
            }
            NSGraphicsContext.restoreGraphicsState()
        }

        // Purr hearts
        if state == .purr {
            let gold = NSColor(calibratedRed: 0.98, green: 0.76, blue: 0.25, alpha: 0.92).cgColor
            ctx.setFillColor(gold)
            for side: CGFloat in [-1, 1] {
                let floatY = sin(gt * 5 + side) * 5 * s
                let hx = cx + side * 30 * s
                let hy = cy + 26 * s + floatY
                ctx.fillEllipse(in: CGRect(x: hx - 4 * s, y: hy - 4 * s, width: 8 * s, height: 8 * s))
            }
        }

        // Dizzy stars
        if state == .spinAndFall {
            let gold = NSColor(calibratedRed: 0.98, green: 0.80, blue: 0.22, alpha: 1).cgColor
            ctx.setFillColor(gold)
            for i in 0..<3 {
                let ang = gt * 4.5 + CGFloat(i) * (.pi * 2 / 3)
                let sx = cx + cos(ang) * 24 * s
                let sy = cy + 28 * s + sin(ang) * 7 * s
                ctx.fillEllipse(in: CGRect(x: sx - 3.5 * s, y: sy - 3.5 * s, width: 7 * s, height: 7 * s))
            }
        }

        // Typing sparks
        if state == .typing && st < 0.22 {
            let a = max(0, 1 - st / 0.22)
            ctx.setFillColor(NSColor(calibratedRed: 0.98, green: 0.80, blue: 0.24, alpha: a).cgColor)
            let sx = cx + (typingHand == 0 ? -18 : (typingHand == 1 ? 18 : 0)) * s
            let sy = cy - 18 * s
            for i in 0..<3 {
                let ang = CGFloat(i) * 1.1 + 0.4
                let r = (6 + st * 48) * s
                ctx.fillEllipse(in: CGRect(x: sx + cos(ang) * r - 2.2 * s, y: sy + sin(ang) * r - 2.2 * s, width: 4.4 * s, height: 4.4 * s))
            }
            if typingCombo >= 8 {
                let syTop = cy + 34 * s
                ctx.fillEllipse(in: CGRect(x: cx - 3 * s, y: syTop - 3 * s, width: 6 * s, height: 6 * s))
            }
        }
    }

    static func createMenuBarIcon(skin: CatSkin, customFrame: CGImage? = nil) -> NSImage {
        let size = NSSize(width: 22, height: 22)
        let img = NSImage(size: size)
        img.lockFocus()
        if let ctx = NSGraphicsContext.current?.cgContext {
            if let cg = customFrame {
                ctx.interpolationQuality = .high
                ctx.draw(cg, in: CGRect(x: 1, y: 1, width: 20, height: 20))
            } else {
                drawCat(in: ctx, cx: 11, cy: 10, scale: 0.27, skin: skin, state: .idle, st: 0, gt: 0, facingX: 1, rollAngle: 0, showSpeechMeow: false, volumeScalar: 0.5, typingHand: 0, typingCombo: 0)
            }
        }
        img.unlockFocus()
        img.isTemplate = false
        return img
    }
}
