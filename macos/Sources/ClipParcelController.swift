import Cocoa

// =========================================================================
// Lightweight 100% Click-Through Mini Dried-Fish Clip Parcel Overlay
// Animates Cmd+V fish toss from cat mouth to caret/cursor target:
// - Phase 1 (0.00..0.28s): parabolic arc flight with spinning mini fish
// - Phase 2 (0.28..0.60s): 7-speck soft stardust pop & fade out
// - Hidden when idle: 0 redraw, permanently ignoresMouseEvents = true
// - Strictly zero NSPasteboard access anywhere
// =========================================================================

private struct ParcelStardust {
    let angle: CGFloat
    let dist: CGFloat
    let size: CGFloat
    let isGold: Bool
    let phase: CGFloat
}

private final class ClipParcelView: NSView {
    var parcelLocalCenter: CGPoint = CGPoint(x: 100, y: 100)
    var trailLocalPoints: [CGPoint] = []
    var scale: CGFloat = 0.78
    var phase: Int = 0 // 0=hidden, 1=flight, 2=burst
    var progress: CGFloat = 0 // 0..1 within current phase
    var spinAngle: CGFloat = 0
    var dust: [ParcelStardust] = []

    override var isOpaque: Bool { false }

    override func hitTest(_ point: NSPoint) -> NSView? {
        return nil
    }

    override func draw(_ dirtyRect: NSRect) {
        guard phase != 0 else { return }
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)

        let s = max(0.50, min(1.50, scale))

        if phase == 1 {
            // Soft luminous arc trail
            if trailLocalPoints.count >= 2 {
                for i in 0..<(trailLocalPoints.count - 1) {
                    let frac = CGFloat(i + 1) / CGFloat(trailLocalPoints.count)
                    let p0 = trailLocalPoints[i]
                    let p1 = trailLocalPoints[i + 1]
                    ctx.saveGState()
                    ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.87, blue: 0.56, alpha: 0.36 * frac).cgColor)
                    ctx.setLineWidth(max(1.2, 4.0 * s * frac))
                    ctx.setLineCap(.round)
                    ctx.move(to: p0)
                    ctx.addLine(to: p1)
                    ctx.strokePath()
                    ctx.restoreGState()
                }
            }

            ClipParcelController.drawMiniFish(in: ctx, center: parcelLocalCenter, size: 10.5 * s, angle: spinAngle, alpha: 1.0)
        } else if phase == 2 {
            let u = max(0.0, min(1.0, progress))
            let easeOut = 1.0 - pow(1.0 - u, 3.0)
            let fade = max(0.0, 1.0 - pow(u, 1.6))

            // Delicate pop ring
            let ringR = (6.0 + easeOut * 28.0) * s
            ctx.saveGState()
            ctx.setStrokeColor(NSColor(calibratedRed: 0.82, green: 0.92, blue: 1.0, alpha: 0.62 * fade).cgColor)
            ctx.setLineWidth(max(1.0, (2.4 - 1.6 * easeOut) * s))
            ctx.strokeEllipse(in: CGRect(
                x: parcelLocalCenter.x - ringR,
                y: parcelLocalCenter.y - ringR,
                width: ringR * 2.0,
                height: ringR * 2.0
            ))
            ctx.restoreGState()

            // Soft center flash
            if u < 0.45 {
                let flashA = (1.0 - u / 0.45) * 0.75
                let flashR = (10.0 + u * 16.0) * s
                let cs = CGColorSpaceCreateDeviceRGB()
                let cols = [
                    NSColor(calibratedRed: 1.0, green: 0.99, blue: 0.95, alpha: flashA).cgColor,
                    NSColor(calibratedRed: 0.72, green: 0.88, blue: 1.0, alpha: 0.0).cgColor
                ] as CFArray
                let locs: [CGFloat] = [0.0, 1.0]
                if let grad = CGGradient(colorsSpace: cs, colors: cols, locations: locs) {
                    ctx.drawRadialGradient(
                        grad,
                        startCenter: parcelLocalCenter,
                        startRadius: 0.0,
                        endCenter: parcelLocalCenter,
                        endRadius: flashR,
                        options: [.drawsBeforeStartLocation]
                    )
                }
            }

            // 6~8 delicate luminous stardust sparks
            for sp in dust {
                let d = sp.dist * easeOut * s
                let sx = parcelLocalCenter.x + cos(sp.angle) * d
                let sy = parcelLocalCenter.y + sin(sp.angle) * d - (u * u * 7.0 * s)
                let sr = sp.size * s * (1.0 - u * 0.45)
                let col: NSColor = sp.isGold
                    ? NSColor(calibratedRed: 1.0, green: 0.89, blue: 0.56, alpha: 0.92 * fade)
                    : NSColor(calibratedRed: 0.74, green: 0.90, blue: 1.0, alpha: 0.92 * fade)
                ctx.saveGState()
                ctx.translateBy(x: sx, y: sy)
                ctx.rotate(by: sp.phase + u * 1.4)
                ctx.setFillColor(col.cgColor)
                ctx.beginPath()
                for j in 0..<8 {
                    let a = CGFloat(j) * (.pi / 4.0)
                    let rad = (j % 2 == 0) ? sr : sr * 0.34
                    let pt = CGPoint(x: cos(a) * rad, y: sin(a) * rad)
                    if j == 0 { ctx.move(to: pt) } else { ctx.addLine(to: pt) }
                }
                ctx.closePath()
                ctx.fillPath()
                ctx.restoreGState()
            }
        }
    }

    static func drawMiniFish(in ctx: CGContext, center: CGPoint, size: CGFloat, angle: CGFloat, alpha: CGFloat) {
        guard alpha > 0.01 else { return }
        ctx.saveGState()
        ctx.setAlpha(max(0.0, min(1.0, alpha)))

        // Subtle warm golden-ivory halo so the mini dried fish reads cleanly on dark & light editors
        let glowR = size * 1.25
        let cs = CGColorSpaceCreateDeviceRGB()
        let glowColors = [
            NSColor(calibratedRed: 1.0, green: 0.90, blue: 0.58, alpha: 0.42).cgColor,
            NSColor(calibratedRed: 0.78, green: 0.90, blue: 1.0, alpha: 0.16).cgColor,
            NSColor(calibratedRed: 1.0, green: 0.92, blue: 0.68, alpha: 0.0).cgColor
        ] as CFArray
        let glowLocs: [CGFloat] = [0.0, 0.50, 1.0]
        if let grad = CGGradient(colorsSpace: cs, colors: glowColors, locations: glowLocs) {
            ctx.drawRadialGradient(
                grad,
                startCenter: center,
                startRadius: 0.0,
                endCenter: center,
                endRadius: glowR,
                options: [.drawsBeforeStartLocation]
            )
        }

        ctx.translateBy(x: center.x, y: center.y)
        ctx.rotate(by: angle)

        // Proportions: horizontal mini fish (head on -x, forked tail on +x)
        let len = size * 2.08
        let halfL = len * 0.5
        let bodyH = size * 0.76
        let halfH = bodyH * 0.5

        // Build crisp silhouette: plump little fish body + playful fanned forked tail
        let bodyPath = CGMutablePath()
        bodyPath.move(to: CGPoint(x: -halfL, y: 0.0))
        bodyPath.addCurve(
            to: CGPoint(x: -halfL * 0.10, y: halfH),
            control1: CGPoint(x: -halfL * 0.90, y: halfH * 0.92),
            control2: CGPoint(x: -halfL * 0.48, y: halfH * 1.12)
        )
        bodyPath.addCurve(
            to: CGPoint(x: halfL * 0.50, y: halfH * 0.24),
            control1: CGPoint(x: halfL * 0.18, y: halfH * 0.92),
            control2: CGPoint(x: halfL * 0.38, y: halfH * 0.44)
        )
        // Upper fork of tail
        bodyPath.addQuadCurve(
            to: CGPoint(x: halfL * 1.02, y: halfH * 0.96),
            control: CGPoint(x: halfL * 0.80, y: halfH * 0.72)
        )
        // Crisp center notch of forked tail
        bodyPath.addQuadCurve(
            to: CGPoint(x: halfL * 0.78, y: 0.0),
            control: CGPoint(x: halfL * 0.92, y: halfH * 0.30)
        )
        // Lower fork of tail
        bodyPath.addQuadCurve(
            to: CGPoint(x: halfL * 1.02, y: -halfH * 0.96),
            control: CGPoint(x: halfL * 0.92, y: -halfH * 0.30)
        )
        bodyPath.addQuadCurve(
            to: CGPoint(x: halfL * 0.50, y: -halfH * 0.24),
            control: CGPoint(x: halfL * 0.80, y: -halfH * 0.72)
        )
        bodyPath.addCurve(
            to: CGPoint(x: -halfL * 0.10, y: -halfH),
            control1: CGPoint(x: halfL * 0.38, y: -halfH * 0.44),
            control2: CGPoint(x: halfL * 0.18, y: -halfH * 0.92)
        )
        bodyPath.addCurve(
            to: CGPoint(x: -halfL, y: 0.0),
            control1: CGPoint(x: -halfL * 0.48, y: -halfH * 1.12),
            control2: CGPoint(x: -halfL * 0.90, y: -halfH * 0.92)
        )
        bodyPath.closeSubpath()

        // Cute small dorsal fin
        let finPath = CGMutablePath()
        finPath.move(to: CGPoint(x: -halfL * 0.22, y: halfH * 0.72))
        finPath.addQuadCurve(
            to: CGPoint(x: halfL * 0.18, y: halfH * 0.62),
            control: CGPoint(x: -halfL * 0.02, y: halfH * 1.48)
        )
        finPath.closeSubpath()

        // 1. Soft crisp die-cut white outline halo
        ctx.saveGState()
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)
        ctx.setStrokeColor(NSColor(calibratedWhite: 1.0, alpha: 0.94).cgColor)
        ctx.setLineWidth(max(2.6, size * 0.22))
        ctx.addPath(finPath)
        ctx.strokePath()
        ctx.addPath(bodyPath)
        ctx.strokePath()
        ctx.restoreGState()

        // 2. Dorsal fin fill (toasted amber-gold)
        ctx.addPath(finPath)
        ctx.setFillColor(NSColor(calibratedRed: 0.90, green: 0.62, blue: 0.24, alpha: 1.0).cgColor)
        ctx.fillPath()

        // 3. Body gradient: warm roasted golden-back fading gently into creamy silver-blue belly
        ctx.saveGState()
        ctx.addPath(bodyPath)
        ctx.clip()
        let bodyCols = [
            NSColor(calibratedRed: 0.99, green: 0.86, blue: 0.48, alpha: 1.0).cgColor,
            NSColor(calibratedRed: 0.95, green: 0.71, blue: 0.28, alpha: 1.0).cgColor,
            NSColor(calibratedRed: 0.80, green: 0.88, blue: 0.95, alpha: 0.96).cgColor
        ] as CFArray
        let bodyLocs: [CGFloat] = [0.0, 0.56, 1.0]
        if let grad = CGGradient(colorsSpace: cs, colors: bodyCols, locations: bodyLocs) {
            ctx.drawLinearGradient(
                grad,
                start: CGPoint(x: 0.0, y: halfH),
                end: CGPoint(x: 0.0, y: -halfH),
                options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
            )
        } else {
            ctx.setFillColor(NSColor(calibratedRed: 0.95, green: 0.71, blue: 0.28, alpha: 1.0).cgColor)
            ctx.fill(CGRect(x: -halfL, y: -halfH, width: len, height: bodyH))
        }

        // Delicate glossy dorsal highlight
        ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.98, blue: 0.86, alpha: 0.82).cgColor)
        ctx.setLineWidth(max(1.0, size * 0.11))
        ctx.setLineCap(.round)
        ctx.move(to: CGPoint(x: -halfL * 0.58, y: halfH * 0.36))
        ctx.addQuadCurve(to: CGPoint(x: halfL * 0.28, y: halfH * 0.26), control: CGPoint(x: -halfL * 0.14, y: halfH * 0.58))
        ctx.strokePath()

        // Cute tiny gill arc
        ctx.setStrokeColor(NSColor(calibratedRed: 0.52, green: 0.31, blue: 0.14, alpha: 0.68).cgColor)
        ctx.setLineWidth(max(0.8, size * 0.075))
        ctx.move(to: CGPoint(x: -halfL * 0.42, y: halfH * 0.44))
        ctx.addQuadCurve(to: CGPoint(x: -halfL * 0.42, y: -halfH * 0.42), control: CGPoint(x: -halfL * 0.24, y: 0.0))
        ctx.strokePath()

        // Two subtle toasted dorsal stripe marks
        ctx.setStrokeColor(NSColor(calibratedRed: 0.68, green: 0.42, blue: 0.14, alpha: 0.40).cgColor)
        ctx.setLineWidth(max(0.75, size * 0.07))
        for gx: CGFloat in [-0.10, 0.16] {
            let xPos = halfL * gx
            ctx.move(to: CGPoint(x: xPos - size * 0.08, y: halfH * 0.56))
            ctx.addLine(to: CGPoint(x: xPos + size * 0.08, y: -halfH * 0.14))
        }
        ctx.strokePath()
        ctx.restoreGState()

        // 4. Crisp slender warm-brown outer outline
        ctx.setLineJoin(.round)
        ctx.setLineCap(.round)
        ctx.setStrokeColor(NSColor(calibratedRed: 0.44, green: 0.25, blue: 0.10, alpha: 0.86).cgColor)
        ctx.setLineWidth(max(0.85, size * 0.08))
        ctx.addPath(bodyPath)
        ctx.strokePath()

        // 5. Tiny crisp fish eye with specular pinpoint
        let eyeR = max(1.15, size * 0.115)
        let eyeX = -halfL * 0.66
        let eyeY = halfH * 0.14
        ctx.setFillColor(NSColor(calibratedRed: 0.24, green: 0.14, blue: 0.08, alpha: 0.95).cgColor)
        ctx.fillEllipse(in: CGRect(x: eyeX - eyeR, y: eyeY - eyeR, width: eyeR * 2.0, height: eyeR * 2.0))
        let glR = eyeR * 0.38
        ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.92).cgColor)
        ctx.fillEllipse(in: CGRect(x: eyeX - glR * 1.3, y: eyeY + glR * 0.25, width: glR * 2.0, height: glR * 2.0))

        ctx.restoreGState()
    }
}

final class ClipParcelController {
    private let panel: NSPanel
    private let view: ClipParcelView
    private static let panelSize: CGFloat = 200.0
    private static let halfPanel: CGFloat = 100.0
    static let flightDuration: CGFloat = 0.28
    static let burstDuration: CGFloat = 0.32

    private(set) var isActive: Bool = false
    private var phase: Int = 0 // 0=idle, 1=flight, 2=burst
    private var timer: CGFloat = 0
    private var startPt: NSPoint = .zero
    private var targetPt: NSPoint = .zero
    private var arcHeight: CGFloat = 68.0
    private var currentPt: NSPoint = .zero
    private var history: [NSPoint] = []
    private var scale: CGFloat = 0.78

    init() {
        let p = NSPanel(
            contentRect: NSRect(x: -1000, y: -1000, width: Self.panelSize, height: Self.panelSize),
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

        let v = ClipParcelView(frame: NSRect(x: 0, y: 0, width: Self.panelSize, height: Self.panelSize))
        p.contentView = v
        self.panel = p
        self.view = v
    }

    func launch(from start: NSPoint, to target: NSPoint, scale newScale: CGFloat) {
        scale = max(0.50, min(1.50, newScale))
        startPt = start
        targetPt = target
        let dist = hypot(target.x - start.x, target.y - start.y)
        arcHeight = max(44.0 * scale, min(135.0, dist * 0.28))
        currentPt = start
        history = [start]
        phase = 1
        timer = 0
        isActive = true

        // Prepare 7 balanced stardust sparks
        let count = 7
        var list: [ParcelStardust] = []
        list.reserveCapacity(count)
        for i in 0..<count {
            let baseAngle = CGFloat(i) * (2.0 * .pi / CGFloat(count))
            let angle = baseAngle + CGFloat.random(in: -0.22...0.22)
            let dustDist = CGFloat.random(in: 22.0...44.0)
            let size = CGFloat.random(in: 4.0...6.6)
            list.append(ParcelStardust(
                angle: angle,
                dist: dustDist,
                size: size,
                isGold: (i % 2 == 0),
                phase: CGFloat.random(in: 0...(.pi))
            ))
        }
        view.dust = list
        view.scale = scale
        view.phase = 1
        view.progress = 0
        view.spinAngle = 0
        applyPanelPosition(centeredAt: start)
        view.parcelLocalCenter = CGPoint(x: Self.halfPanel, y: Self.halfPanel)
        view.trailLocalPoints = []
        view.needsDisplay = true
        panel.orderFrontRegardless()
    }

    func update(dt: CGFloat) {
        guard isActive else { return }
        timer += dt

        if phase == 1 {
            let u = min(1.0, timer / Self.flightDuration)
            // Ease out cubic horizontally & slight snappy arc vertically
            let ex = 1.0 - pow(1.0 - u, 2.2)
            let nx = startPt.x + (targetPt.x - startPt.x) * ex
            let ny = startPt.y + (targetPt.y - startPt.y) * ex + sin(u * .pi) * arcHeight
            let pt = NSPoint(x: nx, y: ny)
            history.append(currentPt)
            if history.count > 6 {
                history.removeFirst(history.count - 6)
            }
            currentPt = pt
            applyPanelPosition(centeredAt: pt)

            let center = CGPoint(x: Self.halfPanel, y: Self.halfPanel)
            var localTrail: [CGPoint] = []
            localTrail.reserveCapacity(history.count + 1)
            for hp in history {
                localTrail.append(CGPoint(
                    x: max(4, min(Self.panelSize - 4, center.x + (hp.x - pt.x))),
                    y: max(4, min(Self.panelSize - 4, center.y + (hp.y - pt.y)))
                ))
            }
            localTrail.append(center)

            view.phase = 1
            view.progress = u
            view.spinAngle = u * .pi * 2.15
            view.parcelLocalCenter = center
            view.trailLocalPoints = localTrail
            view.needsDisplay = true

            if timer >= Self.flightDuration {
                phase = 2
                timer = 0
                currentPt = targetPt
                history.removeAll()
                applyPanelPosition(centeredAt: targetPt)
                view.phase = 2
                view.progress = 0
                view.trailLocalPoints = []
                view.parcelLocalCenter = center
                view.needsDisplay = true
            }
        } else if phase == 2 {
            let u = min(1.0, timer / Self.burstDuration)
            view.phase = 2
            view.progress = u
            view.needsDisplay = true
            if timer >= Self.burstDuration {
                hideImmediate()
            }
        }
    }

    func orderFront() {
        guard isActive else { return }
        panel.orderFrontRegardless()
    }

    func hideImmediate() {
        isActive = false
        phase = 0
        timer = 0
        history.removeAll()
        view.phase = 0
        view.progress = 0
        view.trailLocalPoints = []
        panel.orderOut(nil)
    }

    static func drawMiniFish(in ctx: CGContext, center: CGPoint, size: CGFloat, angle: CGFloat, alpha: CGFloat) {
        ClipParcelView.drawMiniFish(in: ctx, center: center, size: size, angle: angle, alpha: alpha)
    }

    private func applyPanelPosition(centeredAt pt: NSPoint) {
        let origin = NSPoint(x: round(pt.x - Self.halfPanel), y: round(pt.y - Self.halfPanel))
        if panel.frame.origin != origin {
            panel.setFrameOrigin(origin)
        }
    }
}
