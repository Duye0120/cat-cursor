import Cocoa

// =========================================================================
// Golden Dried-Fish Tug-of-War Floating Overlay (100% Click-Through)
// Pure CoreGraphics vector 3D warm-gold dried fish (0 images, 0 redraw idle)
// - Whole state: fall & bounce, proud single-cat show, dual-cat tug jitter
// - Split state: snap puff + crumbs, left fish-head & right fish-tail halves
//   anchored near each cat's mouth shrinking bite-by-bite over 1.2s
// - Single NSPanel (440x220 pt, fixed backing store — zero resize thrash)
// =========================================================================

enum FishTugVisualMode {
    case hidden
    case wholeFall
    case wholeLanded
    case wholeTug
    case wholeSingleShow
    case wholeSingleChew
    case splitChew
}

private struct FishCrumb {
    let angle: CGFloat
    let dist: CGFloat
    let size: CGFloat
    let isGold: Bool
}

private final class FishTugView: NSView {
    var mode: FishTugVisualMode = .hidden
    var scale: CGFloat = 0.78
    var animTime: CGFloat = 0
    var chewProgress: CGFloat = 0     // 0 -> 1 over 1.2s
    var snapAge: CGFloat = 99         // seconds since snap burst
    var heightAboveFloor: CGFloat = 0
    var wholeLocalCenter: CGPoint = CGPoint(x: 220, y: 110)
    var leftLocalCenter: CGPoint = CGPoint(x: 160, y: 110)
    var rightLocalCenter: CGPoint = CGPoint(x: 280, y: 110)
    var snapLocalCenter: CGPoint = CGPoint(x: 220, y: 110)
    var crumbs: [FishCrumb] = []

    override var isOpaque: Bool { false }

    override func hitTest(_ point: NSPoint) -> NSView? {
        return nil
    }

    override func draw(_ dirtyRect: NSRect) {
        guard mode != .hidden else { return }
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)

        let s = max(0.50, min(1.50, scale))

        switch mode {
        case .hidden:
            return
        case .wholeFall, .wholeLanded:
            drawContactShadow(in: ctx, x: wholeLocalCenter.x, y: wholeLocalCenter.y - 11.0 * s - heightAboveFloor, halfW: 38.0 * s, scale: s, falloffHeight: heightAboveFloor)
            let tilt: CGFloat = (mode == .wholeFall) ? sin(animTime * 11.0) * 0.14 : sin(animTime * 2.4) * 0.02
            drawGoldenFishWhole(in: ctx, center: wholeLocalCenter, scale: s, angle: tilt, stretchX: 1.0, biteProgress: 0.0, alpha: 1.0)

        case .wholeTug:
            drawContactShadow(in: ctx, x: wholeLocalCenter.x, y: wholeLocalCenter.y - 13.0 * s, halfW: 42.0 * s, scale: s, falloffHeight: 0)
            let jitterX = sin(animTime * 54.0) * 1.9 * s
            let jitterY = cos(animTime * 41.0) * 0.85 * s
            let stretchX: CGFloat = 1.06 + 0.055 * (0.5 + 0.5 * sin(animTime * 26.0))
            let tilt = sin(animTime * 19.0) * 0.045
            let c = CGPoint(x: wholeLocalCenter.x + jitterX, y: wholeLocalCenter.y + jitterY)
            drawGoldenFishWhole(in: ctx, center: c, scale: s, angle: tilt, stretchX: stretchX, biteProgress: 0.0, alpha: 1.0)
            drawTensionSparks(in: ctx, center: c, scale: s, t: animTime)

        case .wholeSingleShow:
            let bob = sin(animTime * 9.0) * 2.2 * s
            let sway = sin(animTime * 7.2) * 0.12
            let c = CGPoint(x: wholeLocalCenter.x, y: wholeLocalCenter.y + bob)
            drawGoldenFishWhole(in: ctx, center: c, scale: s * 0.94, angle: sway, stretchX: 1.0, biteProgress: 0.0, alpha: 1.0)

        case .wholeSingleChew:
            let u = max(0.0, min(1.0, chewProgress))
            let stepU = floor(u * 5.0) / 5.0 * 0.35 + u * 0.65
            let alpha: CGFloat = (u > 0.78) ? max(0.0, 1.0 - (u - 0.78) / 0.22) : 1.0
            let wobble = sin(animTime * 24.0) * 0.09
            drawGoldenFishWhole(in: ctx, center: wholeLocalCenter, scale: s * 0.92, angle: wobble, stretchX: 1.0, biteProgress: stepU, alpha: alpha)

        case .splitChew:
            let u = max(0.0, min(1.0, chewProgress))
            let biteFrac = max(0.0, 1.0 - u)
            let alpha: CGFloat = (u > 0.78) ? max(0.0, 1.0 - (u - 0.78) / 0.22) : 1.0
            let chompScale = max(0.18, 0.22 + 0.78 * biteFrac)
            let pulse = 1.0 + 0.08 * sin(animTime * 26.0)
            let leftTilt = 0.08 + sin(animTime * 21.0) * 0.09
            let rightTilt = -0.08 - cos(animTime * 21.0) * 0.09

            drawGoldenFishHalf(in: ctx, center: leftLocalCenter, scale: s * chompScale * pulse, angle: leftTilt, isHeadHalf: true, alpha: alpha)
            drawGoldenFishHalf(in: ctx, center: rightLocalCenter, scale: s * chompScale * pulse, angle: rightTilt, isHeadHalf: false, alpha: alpha)

            if snapAge >= 0 && snapAge < 0.34 {
                drawSnapBurst(in: ctx, center: snapLocalCenter, scale: s, u: min(1.0, snapAge / 0.34))
            }
        }
    }

    private func drawContactShadow(in ctx: CGContext, x: CGFloat, y: CGFloat, halfW: CGFloat, scale s: CGFloat, falloffHeight: CGFloat) {
        let falloff = max(0.0, 1.0 - falloffHeight / (180.0 * s))
        guard falloff > 0.04 else { return }
        let rx = halfW * (1.0 + (1.0 - falloff) * 0.28)
        let ry = max(2.4 * s, 6.2 * s * (0.65 + 0.35 * falloff))
        ctx.saveGState()
        ctx.setFillColor(NSColor(calibratedRed: 0.16, green: 0.11, blue: 0.06, alpha: 0.24 * falloff).cgColor)
        ctx.fillEllipse(in: CGRect(x: x - rx, y: y - ry * 0.5, width: rx * 2.0, height: ry))
        ctx.restoreGState()
    }

    private func buildFishSilhouettePath(len: CGFloat, bodyH: CGFloat, headOnly: Bool, tailOnly: Bool) -> CGPath {
        let path = CGMutablePath()
        let halfL = len * 0.5
        let halfH = bodyH * 0.5

        if headOnly {
            // Left half: plump golden fish head + jagged snap seam on right (+x)
            path.move(to: CGPoint(x: -halfL, y: 0))
            path.addCurve(
                to: CGPoint(x: 2.0, y: halfH),
                control1: CGPoint(x: -halfL * 0.92, y: halfH * 0.92),
                control2: CGPoint(x: -halfL * 0.35, y: halfH * 1.12)
            )
            // Zigzag tasty snap edge
            path.addLine(to: CGPoint(x: 6.5, y: halfH * 0.34))
            path.addLine(to: CGPoint(x: -1.5, y: -halfH * 0.06))
            path.addLine(to: CGPoint(x: 5.5, y: -halfH * 0.56))
            path.addLine(to: CGPoint(x: 1.5, y: -halfH))
            path.addCurve(
                to: CGPoint(x: -halfL, y: 0),
                control1: CGPoint(x: -halfL * 0.35, y: -halfH * 1.12),
                control2: CGPoint(x: -halfL * 0.92, y: -halfH * 0.92)
            )
            path.closeSubpath()
            return path
        }

        if tailOnly {
            // Right half: jagged snap seam on left (-x) + tapered rear + fanned tail fin
            path.move(to: CGPoint(x: -2.0, y: halfH))
            path.addCurve(
                to: CGPoint(x: halfL * 0.62, y: halfH * 0.24),
                control1: CGPoint(x: halfL * 0.24, y: halfH * 0.95),
                control2: CGPoint(x: halfL * 0.48, y: halfH * 0.48)
            )
            path.addQuadCurve(
                to: CGPoint(x: halfL * 1.06, y: halfH * 0.88),
                control: CGPoint(x: halfL * 0.88, y: halfH * 0.72)
            )
            path.addQuadCurve(
                to: CGPoint(x: halfL * 0.92, y: 0.0),
                control: CGPoint(x: halfL * 1.00, y: halfH * 0.28)
            )
            path.addQuadCurve(
                to: CGPoint(x: halfL * 1.06, y: -halfH * 0.88),
                control: CGPoint(x: halfL * 1.00, y: -halfH * 0.28)
            )
            path.addQuadCurve(
                to: CGPoint(x: halfL * 0.62, y: -halfH * 0.24),
                control: CGPoint(x: halfL * 0.88, y: -halfH * 0.72)
            )
            path.addCurve(
                to: CGPoint(x: -2.0, y: -halfH),
                control1: CGPoint(x: halfL * 0.48, y: -halfH * 0.48),
                control2: CGPoint(x: halfL * 0.24, y: -halfH * 0.95)
            )
            // Zigzag snap seam
            path.addLine(to: CGPoint(x: 2.5, y: -halfH * 0.44))
            path.addLine(to: CGPoint(x: -5.5, y: halfH * 0.05))
            path.addLine(to: CGPoint(x: 2.2, y: halfH * 0.48))
            path.closeSubpath()
            return path
        }

        // Full whole golden dried fish facing left (-x = head, +x = fanned tail)
        path.move(to: CGPoint(x: -halfL, y: 0))
        path.addCurve(
            to: CGPoint(x: -halfL * 0.12, y: halfH),
            control1: CGPoint(x: -halfL * 0.92, y: halfH * 0.92),
            control2: CGPoint(x: -halfL * 0.50, y: halfH * 1.12)
        )
        path.addCurve(
            to: CGPoint(x: halfL * 0.56, y: halfH * 0.24),
            control1: CGPoint(x: halfL * 0.20, y: halfH * 0.94),
            control2: CGPoint(x: halfL * 0.44, y: halfH * 0.48)
        )
        path.addQuadCurve(
            to: CGPoint(x: halfL * 1.04, y: halfH * 0.88),
            control: CGPoint(x: halfL * 0.86, y: halfH * 0.70)
        )
        path.addQuadCurve(
            to: CGPoint(x: halfL * 0.88, y: 0.0),
            control: CGPoint(x: halfL * 0.98, y: halfH * 0.28)
        )
        path.addQuadCurve(
            to: CGPoint(x: halfL * 1.04, y: -halfH * 0.88),
            control: CGPoint(x: halfL * 0.98, y: -halfH * 0.28)
        )
        path.addQuadCurve(
            to: CGPoint(x: halfL * 0.56, y: -halfH * 0.24),
            control: CGPoint(x: halfL * 0.86, y: -halfH * 0.70)
        )
        path.addCurve(
            to: CGPoint(x: -halfL * 0.12, y: -halfH),
            control1: CGPoint(x: halfL * 0.44, y: -halfH * 0.48),
            control2: CGPoint(x: halfL * 0.20, y: -halfH * 0.94)
        )
        path.addCurve(
            to: CGPoint(x: -halfL, y: 0),
            control1: CGPoint(x: -halfL * 0.50, y: -halfH * 1.12),
            control2: CGPoint(x: -halfL * 0.92, y: -halfH * 0.92)
        )
        path.closeSubpath()
        return path
    }

    private func drawGoldenFishWhole(in ctx: CGContext, center: CGPoint, scale s: CGFloat, angle: CGFloat, stretchX: CGFloat, biteProgress: CGFloat, alpha: CGFloat) {
        guard alpha > 0.01 else { return }
        let len: CGFloat = 78.0 * s
        let bodyH: CGFloat = 29.0 * s
        let shrink = max(0.18, 1.0 - biteProgress * 0.82)

        ctx.saveGState()
        ctx.setAlpha(max(0.0, min(1.0, alpha)))
        ctx.translateBy(x: center.x, y: center.y)
        ctx.rotate(by: angle)
        ctx.scaleBy(x: stretchX * shrink, y: shrink)

        // Subtle curved dorsal fin
        let finPath = CGMutablePath()
        finPath.move(to: CGPoint(x: -len * 0.16, y: bodyH * 0.40))
        finPath.addQuadCurve(to: CGPoint(x: len * 0.16, y: bodyH * 0.34), control: CGPoint(x: -len * 0.02, y: bodyH * 0.82))
        finPath.closeSubpath()

        let bodyPath = buildFishSilhouettePath(len: len, bodyH: bodyH, headOnly: false, tailOnly: false)

        // Die-cut white sticker halo
        ctx.saveGState()
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)
        ctx.setStrokeColor(NSColor(calibratedWhite: 1.0, alpha: 0.94).cgColor)
        ctx.setLineWidth(max(4.0, 5.2 * s))
        ctx.addPath(finPath)
        ctx.strokePath()
        ctx.addPath(bodyPath)
        ctx.strokePath()
        ctx.restoreGState()

        // Dorsal fin golden fill
        ctx.addPath(finPath)
        ctx.setFillColor(NSColor(calibratedRed: 0.88, green: 0.56, blue: 0.16, alpha: 1.0).cgColor)
        ctx.fillPath()

        // 3D warm-gold gradient body fill
        ctx.saveGState()
        ctx.addPath(bodyPath)
        ctx.clip()
        let cs = CGColorSpaceCreateDeviceRGB()
        let cols = [
            NSColor(calibratedRed: 1.00, green: 0.91, blue: 0.52, alpha: 1.0).cgColor,
            NSColor(calibratedRed: 0.96, green: 0.72, blue: 0.24, alpha: 1.0).cgColor,
            NSColor(calibratedRed: 0.76, green: 0.45, blue: 0.12, alpha: 1.0).cgColor
        ] as CFArray
        let locs: [CGFloat] = [0.0, 0.48, 1.0]
        if let grad = CGGradient(colorsSpace: cs, colors: cols, locations: locs) {
            ctx.drawLinearGradient(
                grad,
                start: CGPoint(x: 0, y: bodyH * 0.58),
                end: CGPoint(x: 0, y: -bodyH * 0.58),
                options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
            )
        } else {
            ctx.setFillColor(NSColor(calibratedRed: 0.96, green: 0.72, blue: 0.24, alpha: 1.0).cgColor)
            ctx.fill(CGRect(x: -len, y: -bodyH, width: len * 2, height: bodyH * 2))
        }

        // Roasted criss-cross grill sheen marks along mid-body
        ctx.setStrokeColor(NSColor(calibratedRed: 0.66, green: 0.36, blue: 0.08, alpha: 0.42).cgColor)
        ctx.setLineWidth(max(1.0, 1.5 * s))
        ctx.setLineCap(.round)
        for gx: CGFloat in [-0.14, 0.04, 0.22] {
            let xPos = len * gx
            ctx.move(to: CGPoint(x: xPos - 4.0 * s, y: bodyH * 0.34))
            ctx.addLine(to: CGPoint(x: xPos + 4.0 * s, y: -bodyH * 0.26))
        }
        ctx.strokePath()

        // Glossy top specular ridge
        ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.97, blue: 0.80, alpha: 0.76).cgColor)
        ctx.setLineWidth(max(1.6, 2.4 * s))
        ctx.move(to: CGPoint(x: -len * 0.34, y: bodyH * 0.24))
        ctx.addQuadCurve(to: CGPoint(x: len * 0.34, y: bodyH * 0.16), control: CGPoint(x: 0.0, y: bodyH * 0.36))
        ctx.strokePath()

        // Warm gill curve
        ctx.setStrokeColor(NSColor(calibratedRed: 0.56, green: 0.30, blue: 0.08, alpha: 0.74).cgColor)
        ctx.setLineWidth(max(1.1, 1.5 * s))
        ctx.move(to: CGPoint(x: -len * 0.23, y: bodyH * 0.30))
        ctx.addQuadCurve(to: CGPoint(x: -len * 0.23, y: -bodyH * 0.30), control: CGPoint(x: -len * 0.14, y: 0.0))
        ctx.strokePath()

        // Little toasted side pectoral fin
        ctx.setFillColor(NSColor(calibratedRed: 0.90, green: 0.60, blue: 0.19, alpha: 0.90).cgColor)
        ctx.beginPath()
        ctx.move(to: CGPoint(x: -len * 0.16, y: -bodyH * 0.08))
        ctx.addQuadCurve(to: CGPoint(x: -len * 0.02, y: -bodyH * 0.26), control: CGPoint(x: -len * 0.06, y: -bodyH * 0.02))
        ctx.addQuadCurve(to: CGPoint(x: -len * 0.16, y: -bodyH * 0.08), control: CGPoint(x: -len * 0.12, y: -bodyH * 0.30))
        ctx.closePath()
        ctx.fillPath()

        ctx.restoreGState()

        // Crisp dark-amber outline
        ctx.setLineJoin(.round)
        ctx.setLineCap(.round)
        ctx.setStrokeColor(NSColor(calibratedRed: 0.45, green: 0.24, blue: 0.06, alpha: 0.88).cgColor)
        ctx.setLineWidth(max(1.1, 1.5 * s))
        ctx.addPath(bodyPath)
        ctx.strokePath()

        // Cute tiny eye dot
        let eyeR = max(1.6, 2.5 * s)
        let eyeX = -len * 0.35
        let eyeY = bodyH * 0.12
        ctx.setFillColor(NSColor(calibratedRed: 0.28, green: 0.16, blue: 0.06, alpha: 0.95).cgColor)
        ctx.fillEllipse(in: CGRect(x: eyeX - eyeR, y: eyeY - eyeR, width: eyeR * 2.0, height: eyeR * 2.0))
        ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.90).cgColor)
        let glR = eyeR * 0.38
        ctx.fillEllipse(in: CGRect(x: eyeX - glR * 1.4, y: eyeY + glR * 0.25, width: glR * 2.0, height: glR * 2.0))

        ctx.restoreGState()
    }

    private func drawGoldenFishHalf(in ctx: CGContext, center: CGPoint, scale s: CGFloat, angle: CGFloat, isHeadHalf: Bool, alpha: CGFloat) {
        guard alpha > 0.01 else { return }
        let len: CGFloat = 72.0 * s
        let bodyH: CGFloat = 29.0 * s
        let shiftX: CGFloat = isHeadHalf ? 15.0 * s : -14.0 * s

        ctx.saveGState()
        ctx.setAlpha(max(0.0, min(1.0, alpha)))
        ctx.translateBy(x: center.x, y: center.y)
        ctx.rotate(by: angle)
        ctx.translateBy(x: shiftX, y: 0)

        let halfPath = buildFishSilhouettePath(len: len, bodyH: bodyH, headOnly: isHeadHalf, tailOnly: !isHeadHalf)

        // Sticker halo
        ctx.saveGState()
        ctx.setLineJoin(.round)
        ctx.setLineCap(.round)
        ctx.setStrokeColor(NSColor(calibratedWhite: 1.0, alpha: 0.94).cgColor)
        ctx.setLineWidth(max(3.6, 4.8 * s))
        ctx.addPath(halfPath)
        ctx.strokePath()
        ctx.restoreGState()

        ctx.saveGState()
        ctx.addPath(halfPath)
        ctx.clip()
        let cs = CGColorSpaceCreateDeviceRGB()
        let cols = [
            NSColor(calibratedRed: 1.00, green: 0.92, blue: 0.56, alpha: 1.0).cgColor,
            NSColor(calibratedRed: 0.96, green: 0.72, blue: 0.24, alpha: 1.0).cgColor,
            NSColor(calibratedRed: 0.76, green: 0.45, blue: 0.12, alpha: 1.0).cgColor
        ] as CFArray
        let locs: [CGFloat] = [0.0, 0.50, 1.0]
        if let grad = CGGradient(colorsSpace: cs, colors: cols, locations: locs) {
            ctx.drawLinearGradient(
                grad,
                start: CGPoint(x: 0, y: bodyH * 0.55),
                end: CGPoint(x: 0, y: -bodyH * 0.55),
                options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
            )
        }
        // Highlighted pale-ivory meat interior near snap seam
        let seamX: CGFloat = isHeadHalf ? 2.5 : -2.5
        ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.95, blue: 0.78, alpha: 0.65).cgColor)
        ctx.fillEllipse(in: CGRect(x: seamX - 6.0 * s, y: -bodyH * 0.34, width: 12.0 * s, height: bodyH * 0.68))

        // Glossy sheen
        ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.97, blue: 0.80, alpha: 0.70).cgColor)
        ctx.setLineWidth(max(1.4, 2.1 * s))
        if isHeadHalf {
            ctx.move(to: CGPoint(x: -len * 0.34, y: bodyH * 0.22))
            ctx.addLine(to: CGPoint(x: -len * 0.04, y: bodyH * 0.26))
        } else {
            ctx.move(to: CGPoint(x: len * 0.02, y: bodyH * 0.24))
            ctx.addLine(to: CGPoint(x: len * 0.34, y: bodyH * 0.14))
        }
        ctx.strokePath()
        ctx.restoreGState()

        ctx.setLineJoin(.round)
        ctx.setLineCap(.round)
        ctx.setStrokeColor(NSColor(calibratedRed: 0.45, green: 0.24, blue: 0.06, alpha: 0.88).cgColor)
        ctx.setLineWidth(max(1.0, 1.45 * s))
        ctx.addPath(halfPath)
        ctx.strokePath()

        if isHeadHalf {
            let eyeR = max(1.5, 2.4 * s)
            let eyeX = -len * 0.34
            let eyeY = bodyH * 0.12
            ctx.setFillColor(NSColor(calibratedRed: 0.28, green: 0.16, blue: 0.06, alpha: 0.95).cgColor)
            ctx.fillEllipse(in: CGRect(x: eyeX - eyeR, y: eyeY - eyeR, width: eyeR * 2.0, height: eyeR * 2.0))
        }

        ctx.restoreGState()
    }

    private func drawTensionSparks(in ctx: CGContext, center: CGPoint, scale s: CGFloat, t: CGFloat) {
        ctx.saveGState()
        ctx.translateBy(x: center.x, y: center.y)
        ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.90, blue: 0.45, alpha: 0.86).cgColor)
        ctx.setLineWidth(max(1.2, 1.8 * s))
        ctx.setLineCap(.round)
        let phase = sin(t * 28.0) * 0.5 + 0.5
        let baseR = (16.0 + phase * 6.0) * s
        let lenR = (6.0 + phase * 3.5) * s
        for i in 0..<4 {
            let ang = CGFloat(i) * (.pi * 0.5) + .pi * 0.25
            ctx.move(to: CGPoint(x: cos(ang) * baseR, y: sin(ang) * baseR))
            ctx.addLine(to: CGPoint(x: cos(ang) * (baseR + lenR), y: sin(ang) * (baseR + lenR)))
        }
        ctx.strokePath()
        ctx.restoreGState()
    }

    private func drawSnapBurst(in ctx: CGContext, center: CGPoint, scale s: CGFloat, u: CGFloat) {
        let easeOut = 1.0 - pow(1.0 - u, 3.0)
        let fade = max(0.0, 1.0 - u * u)

        ctx.saveGState()
        let ringR = (8.0 + easeOut * 34.0) * s
        ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.89, blue: 0.50, alpha: 0.72 * fade).cgColor)
        ctx.setLineWidth(max(1.0, (2.6 - 1.6 * easeOut) * s))
        ctx.strokeEllipse(in: CGRect(x: center.x - ringR, y: center.y - ringR, width: ringR * 2.0, height: ringR * 2.0))

        for cr in crumbs {
            let d = cr.dist * easeOut * s
            let sx = center.x + cos(cr.angle) * d
            let sy = center.y + sin(cr.angle) * d - (u * u * 16.0 * s)
            let r = max(0.8, cr.size * s * (1.0 - u * 0.4))
            ctx.setFillColor((cr.isGold
                ? NSColor(calibratedRed: 0.99, green: 0.82, blue: 0.34, alpha: 0.95 * fade)
                : NSColor(calibratedRed: 1.0, green: 0.96, blue: 0.82, alpha: 0.95 * fade)).cgColor)
            ctx.fillEllipse(in: CGRect(x: sx - r, y: sy - r, width: r * 2.0, height: r * 2.0))
        }
        ctx.restoreGState()
    }
}

final class FishTugController {
    private let panel: NSPanel
    private let view: FishTugView
    private static let panelW: CGFloat = 440.0
    private static let panelH: CGFloat = 220.0

    private(set) var isActive: Bool = false
    private(set) var mode: FishTugVisualMode = .hidden
    private(set) var fishPoint: NSPoint = .zero
    private(set) var floorY: CGFloat = 34.0
    private(set) var hasLanded: Bool = false
    private(set) var scale: CGFloat = 0.78

    private var vy: CGFloat = 0
    private var animTime: CGFloat = 0
    private var chewTimer: CGFloat = 0
    private var chewDuration: CGFloat = 1.2
    private var chewActive: Bool = false
    private var snapAge: CGFloat = 99
    private var snapPoint: NSPoint = .zero
    private var leftMouthPoint: NSPoint = .zero
    private var rightMouthPoint: NSPoint = .zero

    init() {
        let p = NSPanel(
            contentRect: NSRect(x: -1000, y: -1000, width: Self.panelW, height: Self.panelH),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = false
        p.ignoresMouseEvents = true
        p.level = .statusBar
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        p.hidesOnDeactivate = false

        let v = FishTugView(frame: NSRect(x: 0, y: 0, width: Self.panelW, height: Self.panelH))
        p.contentView = v
        self.panel = p
        self.view = v
    }

    func dropFish(near refPoint: NSPoint, work: NSRect, scale newScale: CGFloat) {
        scale = max(0.50, min(1.50, newScale))
        let padX = 110.0 * scale
        let minX = work.minX + padX
        let maxX = max(minX, work.maxX - padX)
        let fx = max(minX, min(maxX, refPoint.x + CGFloat.random(in: -30.0...30.0) * scale))
        floorY = work.minY + 34.0 * scale
        let startY = min(work.maxY - 60.0 * scale, floorY + 220.0 * scale)

        fishPoint = NSPoint(x: fx, y: startY)
        vy = -80.0 * scale
        hasLanded = false
        animTime = 0
        chewTimer = 0
        chewActive = false
        snapAge = 99
        mode = .wholeFall
        isActive = true

        view.scale = scale
        view.mode = .wholeFall
        view.chewProgress = 0
        view.snapAge = 99
        view.crumbs = []
        syncPanelAndView()
        panel.orderFrontRegardless()
    }

    func beginTug(at point: NSPoint) {
        guard isActive else { return }
        fishPoint = point
        hasLanded = true
        vy = 0
        mode = .wholeTug
        view.mode = .wholeTug
        syncPanelAndView()
    }

    func beginSplitChew(snapCenter: NSPoint, leftMouth: NSPoint, rightMouth: NSPoint, duration: CGFloat = 1.2, startShrinking: Bool = false) {
        guard isActive else { return }
        mode = .splitChew
        chewTimer = 0
        chewDuration = max(0.4, duration)
        chewActive = startShrinking
        snapAge = 0
        snapPoint = snapCenter
        leftMouthPoint = leftMouth
        rightMouthPoint = rightMouth
        fishPoint = snapCenter

        var sparks: [FishCrumb] = []
        sparks.reserveCapacity(9)
        for i in 0..<9 {
            let ang = CGFloat(i) * (2.0 * .pi / 9.0) + CGFloat.random(in: -0.18...0.18)
            sparks.append(FishCrumb(
                angle: ang,
                dist: CGFloat.random(in: 24.0...52.0),
                size: CGFloat.random(in: 2.2...4.4),
                isGold: (i % 2 == 0)
            ))
        }
        view.crumbs = sparks
        view.mode = .splitChew
        view.chewProgress = 0
        view.snapAge = 0
        syncPanelAndView()
    }

    func startSplitShrinking(duration: CGFloat = 1.2) {
        guard isActive, mode == .splitChew else { return }
        chewTimer = 0
        chewDuration = max(0.4, duration)
        chewActive = true
    }

    func beginSingleShow(at mouth: NSPoint) {
        guard isActive else { return }
        mode = .wholeSingleShow
        fishPoint = mouth
        hasLanded = true
        vy = 0
        view.mode = .wholeSingleShow
        syncPanelAndView()
    }

    func beginSingleChew(at mouth: NSPoint, duration: CGFloat = 1.2) {
        guard isActive else { return }
        mode = .wholeSingleChew
        fishPoint = mouth
        chewTimer = 0
        chewDuration = max(0.4, duration)
        view.mode = .wholeSingleChew
        view.chewProgress = 0
        syncPanelAndView()
    }

    func update(dt: CGFloat, leftMouth: NSPoint? = nil, rightMouth: NSPoint? = nil, singleMouth: NSPoint? = nil) {
        guard isActive else { return }
        animTime += dt

        switch mode {
        case .hidden:
            return
        case .wholeFall:
            vy -= 1480.0 * scale * dt
            var ny = fishPoint.y + vy * dt
            if ny <= floorY {
                ny = floorY
                if abs(vy) > 130.0 * scale {
                    vy = abs(vy) * 0.36
                } else {
                    vy = 0
                    hasLanded = true
                    mode = .wholeLanded
                    view.mode = .wholeLanded
                }
            }
            fishPoint.y = ny
        case .wholeLanded, .wholeTug:
            break
        case .wholeSingleShow:
            if let m = singleMouth {
                fishPoint = m
            }
        case .wholeSingleChew:
            chewTimer += dt
            if let m = singleMouth {
                fishPoint = m
            }
            view.chewProgress = min(1.0, chewTimer / chewDuration)
        case .splitChew:
            if chewActive {
                chewTimer += dt
                view.chewProgress = min(1.0, chewTimer / chewDuration)
            }
            snapAge += dt
            if let lm = leftMouth { leftMouthPoint = lm }
            if let rm = rightMouth { rightMouthPoint = rm }
            fishPoint = NSPoint(
                x: (leftMouthPoint.x + rightMouthPoint.x) * 0.5,
                y: (leftMouthPoint.y + rightMouthPoint.y) * 0.5
            )
            view.snapAge = snapAge
        }

        syncPanelAndView()
    }

    func orderFront() {
        guard isActive else { return }
        panel.orderFrontRegardless()
    }

    func hideImmediate() {
        isActive = false
        mode = .hidden
        hasLanded = false
        vy = 0
        animTime = 0
        chewTimer = 0
        chewActive = false
        snapAge = 99
        view.mode = .hidden
        view.crumbs = []
        panel.orderOut(nil)
    }

    private func syncPanelAndView() {
        let origin = NSPoint(
            x: round(fishPoint.x - Self.panelW * 0.5),
            y: round(fishPoint.y - Self.panelH * 0.5)
        )
        if panel.frame.origin != origin {
            panel.setFrameOrigin(origin)
        }
        view.animTime = animTime
        view.heightAboveFloor = max(0.0, fishPoint.y - floorY)
        view.wholeLocalCenter = CGPoint(x: fishPoint.x - origin.x, y: fishPoint.y - origin.y)
        view.leftLocalCenter = CGPoint(x: leftMouthPoint.x - origin.x, y: leftMouthPoint.y - origin.y)
        view.rightLocalCenter = CGPoint(x: rightMouthPoint.x - origin.x, y: rightMouthPoint.y - origin.y)
        view.snapLocalCenter = CGPoint(x: snapPoint.x - origin.x, y: snapPoint.y - origin.y)
        view.needsDisplay = true
    }
}
