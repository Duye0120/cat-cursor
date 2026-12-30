import Cocoa

// =========================================================================
// Lightweight 100% Click-Through Autonomous Physics Yarn Ball Overlay
// Pure CoreGraphics vector rendering (zero images, zero idle redraws)
// - Permanently ignoresMouseEvents = true
// - 2D rigid-body bounce with workspace + shared-snapshot window collisions
// - Mouse swipe kick + cat paw batting + 4-node trailing yarn tail
// - Alternating warm coral pink / cream blue palette
// - Smooth 0.9s fade-out then hideImmediate()
// =========================================================================

private struct YarnPalette {
    let base: NSColor
    let deep: NSColor
    let highlight: NSColor
    let strandLight: NSColor
    let strandDark: NSColor
    let outline: NSColor
    let tail: NSColor

    static let coral = YarnPalette(
        base: NSColor(calibratedRed: 0.96, green: 0.47, blue: 0.42, alpha: 1.0),
        deep: NSColor(calibratedRed: 0.74, green: 0.25, blue: 0.24, alpha: 1.0),
        highlight: NSColor(calibratedRed: 1.00, green: 0.80, blue: 0.74, alpha: 0.85),
        strandLight: NSColor(calibratedRed: 1.00, green: 0.87, blue: 0.82, alpha: 0.72),
        strandDark: NSColor(calibratedRed: 0.64, green: 0.20, blue: 0.19, alpha: 0.58),
        outline: NSColor(calibratedRed: 0.46, green: 0.16, blue: 0.15, alpha: 0.86),
        tail: NSColor(calibratedRed: 0.92, green: 0.40, blue: 0.36, alpha: 1.0)
    )

    static let creamBlue = YarnPalette(
        base: NSColor(calibratedRed: 0.48, green: 0.73, blue: 0.91, alpha: 1.0),
        deep: NSColor(calibratedRed: 0.25, green: 0.47, blue: 0.68, alpha: 1.0),
        highlight: NSColor(calibratedRed: 0.86, green: 0.94, blue: 1.00, alpha: 0.88),
        strandLight: NSColor(calibratedRed: 0.93, green: 0.98, blue: 1.00, alpha: 0.74),
        strandDark: NSColor(calibratedRed: 0.20, green: 0.38, blue: 0.56, alpha: 0.58),
        outline: NSColor(calibratedRed: 0.16, green: 0.29, blue: 0.44, alpha: 0.86),
        tail: NSColor(calibratedRed: 0.42, green: 0.67, blue: 0.86, alpha: 1.0)
    )
}

private final class YarnBallView: NSView {
    var scale: CGFloat = 0.78
    var ballLocalCenter: CGPoint = CGPoint(x: 60, y: 60)
    var ballRadius: CGFloat = 12.0
    var ballAngle: CGFloat = 0
    var heightAboveFloor: CGFloat = 0
    var tailLocalPoints: [CGPoint] = []
    var paletteIndex: Int = 0
    var fadeAlpha: CGFloat = 1.0

    override var isOpaque: Bool { false }

    override func hitTest(_ point: NSPoint) -> NSView? {
        return nil // Permanently 100% click-through
    }

    override func draw(_ dirtyRect: NSRect) {
        guard fadeAlpha > 0.01 else { return }
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)

        let s = max(0.50, min(1.50, scale))
        let r = ballRadius
        let cx = ballLocalCenter.x
        let cy = ballLocalCenter.y
        let pal: YarnPalette = (paletteIndex == 0) ? .coral : .creamBlue

        ctx.saveGState()
        ctx.setAlpha(max(0, min(1, fadeAlpha)))

        // 1. Soft grounded contact shadow (decays with height above workspace floor)
        let shadowFalloff = max(0.0, 1.0 - heightAboveFloor / (165.0 * s))
        if shadowFalloff > 0.04 {
            let shY = cy - r - heightAboveFloor
            if shY >= -10.0 {
                let shRx = r * (1.08 + (1.0 - shadowFalloff) * 0.35)
                let shRy = max(2.2 * s, r * 0.30 * (0.65 + 0.35 * shadowFalloff))
                ctx.setFillColor(NSColor(calibratedRed: 0.14, green: 0.11, blue: 0.09, alpha: 0.24 * shadowFalloff).cgColor)
                ctx.fillEllipse(in: CGRect(x: cx - shRx, y: shY - shRy * 0.5, width: shRx * 2, height: shRy))
            }
        }

        // 2. Trailing 4-node supple yarn tail (white backing + colored strand)
        if tailLocalPoints.count >= 2 {
            let path = CGMutablePath()
            path.move(to: tailLocalPoints[0])
            for i in 1..<(tailLocalPoints.count - 1) {
                let curr = tailLocalPoints[i]
                let next = tailLocalPoints[i + 1]
                let mid = CGPoint(x: (curr.x + next.x) * 0.5, y: (curr.y + next.y) * 0.5)
                path.addQuadCurve(to: mid, control: curr)
            }
            if let last = tailLocalPoints.last {
                path.addLine(to: last)
            }

            ctx.setLineCap(.round)
            ctx.setLineJoin(.round)
            ctx.addPath(path)
            ctx.setStrokeColor(NSColor(calibratedWhite: 1.0, alpha: 0.86).cgColor)
            ctx.setLineWidth(max(3.0, 4.4 * s))
            ctx.strokePath()

            ctx.addPath(path)
            ctx.setStrokeColor(pal.tail.cgColor)
            ctx.setLineWidth(max(1.5, 2.3 * s))
            ctx.strokePath()
        }

        // 3. White die-cut sticker halo behind ball for crisp visibility on dark & light backgrounds
        let haloR = r + 2.2 * s
        ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.92).cgColor)
        ctx.fillEllipse(in: CGRect(x: cx - haloR, y: cy - haloR, width: haloR * 2, height: haloR * 2))

        // 4. Shaded 3D yarn sphere body
        let ballRect = CGRect(x: cx - r, y: cy - r, width: r * 2, height: r * 2)
        ctx.saveGState()
        ctx.addEllipse(in: ballRect)
        ctx.clip()

        let cs = CGColorSpaceCreateDeviceRGB()
        let gradColors = [pal.highlight.cgColor, pal.base.cgColor, pal.deep.cgColor] as CFArray
        let gradLocs: [CGFloat] = [0.0, 0.46, 1.0]
        if let grad = CGGradient(colorsSpace: cs, colors: gradColors, locations: gradLocs) {
            let lightCenter = CGPoint(x: cx - r * 0.34, y: cy + r * 0.38)
            ctx.drawRadialGradient(
                grad,
                startCenter: lightCenter,
                startRadius: r * 0.08,
                endCenter: CGPoint(x: cx, y: cy),
                endRadius: r * 1.18,
                options: [.drawsBeforeStartLocation, .drawsAfterEndLocation]
            )
        } else {
            ctx.setFillColor(pal.base.cgColor)
            ctx.fill(ballRect)
        }

        // 5. Rotating cross-wound yarn arcs
        ctx.saveGState()
        ctx.translateBy(x: cx, y: cy)
        ctx.rotate(by: ballAngle)
        ctx.setLineCap(.round)

        let strandAngles: [CGFloat] = [0.0, 1.08, 2.15]
        for (idx, a) in strandAngles.enumerated() {
            ctx.saveGState()
            ctx.rotate(by: a)

            // Dark crease shadow line
            ctx.setStrokeColor(pal.strandDark.cgColor)
            ctx.setLineWidth(max(1.0, 1.55 * s))
            for offset: CGFloat in [-0.46, 0.0, 0.46] {
                let yOff = offset * r
                let bulge = (idx % 2 == 0 ? 0.34 : -0.34) * r
                ctx.move(to: CGPoint(x: -r * 1.15, y: yOff))
                ctx.addQuadCurve(to: CGPoint(x: r * 1.15, y: yOff + 0.08 * r), control: CGPoint(x: 0, y: yOff + bulge))
            }
            ctx.strokePath()

            // Crisp lighter fiber crest beside each shadow
            ctx.setStrokeColor(pal.strandLight.cgColor)
            ctx.setLineWidth(max(0.8, 1.15 * s))
            for offset: CGFloat in [-0.40, 0.06, 0.52] {
                let yOff = offset * r
                let bulge = (idx % 2 == 0 ? 0.34 : -0.34) * r
                ctx.move(to: CGPoint(x: -r * 1.15, y: yOff))
                ctx.addQuadCurve(to: CGPoint(x: r * 1.15, y: yOff + 0.08 * r), control: CGPoint(x: 0, y: yOff + bulge))
            }
            ctx.strokePath()

            ctx.restoreGState()
        }
        ctx.restoreGState()

        // 6. Soft top-left specular dot (stays stationary relative to overhead room light)
        let spW = r * 0.56
        let spH = r * 0.34
        ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.34).cgColor)
        ctx.fillEllipse(in: CGRect(x: cx - r * 0.54, y: cy + r * 0.24, width: spW, height: spH))

        ctx.restoreGState() // end clip

        // 7. Crisp outer rim outline
        ctx.setStrokeColor(pal.outline.cgColor)
        ctx.setLineWidth(max(1.0, 1.35 * s))
        ctx.strokeEllipse(in: ballRect)

        ctx.restoreGState()
    }
}

final class YarnBallController {
    let panel: NSPanel
    private let view: YarnBallView

    static let durationSec: CGFloat = 22.0
    static let fadeOutDurationSec: CGFloat = 0.90

    private(set) var isActive: Bool = false
    private(set) var isFadingOut: Bool = false
    private(set) var ballPoint: NSPoint = .zero
    private(set) var scale: CGFloat = 0.78
    private var canvasSize: CGFloat = 120.0

    private var activeWorkArea: NSRect = NSRect(x: 0, y: 0, width: 1440, height: 900)
    private var vx: CGFloat = 0
    private var vy: CGFloat = 0
    private var ballAngle: CGFloat = 0
    private var ballAngVel: CGFloat = 0
    private var elapsed: CGFloat = 0
    private var fadeTimer: CGFloat = 0
    private var mouseKickCooldown: CGFloat = 0
    private var colorVariant: Int = 1 // First throw switches to 0 (coral)
    private var tailNodes: [NSPoint] = []

    var ballRadius: CGFloat { 15.5 * scale }

    init() {
        let initSize: CGFloat = 120.0
        let p = NSPanel(
            contentRect: NSRect(x: -1000, y: -1000, width: initSize, height: initSize),
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = false
        p.ignoresMouseEvents = true // Permanently 100% click-through!
        p.level = .statusBar
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        p.hidesOnDeactivate = false

        let v = YarnBallView(frame: NSRect(x: 0, y: 0, width: initSize, height: initSize))
        p.contentView = v
        self.panel = p
        self.view = v
    }

    private func applyScale(_ newScale: CGFloat) {
        let s = max(0.50, min(1.50, newScale))
        self.scale = s
        let sz = round(120.0 * max(0.85, s))
        if abs(sz - canvasSize) > 0.5 {
            canvasSize = sz
            let newSz = NSSize(width: sz, height: sz)
            panel.setContentSize(newSz)
            view.frame = NSRect(origin: .zero, size: newSz)
        }
        view.scale = s
        view.ballRadius = 15.5 * s
    }

    private func screenForPoint(_ pt: NSPoint) -> NSScreen? {
        if let hit = NSScreen.screens.first(where: { $0.frame.contains(pt) }) {
            return hit
        }
        return NSScreen.screens.min(by: {
            hypot($0.frame.midX - pt.x, $0.frame.midY - pt.y)
                < hypot($1.frame.midX - pt.x, $1.frame.midY - pt.y)
        }) ?? NSScreen.main
    }

    func throwBall(near refPoint: NSPoint, scale newScale: CGFloat) {
        applyScale(newScale)
        let vis = screenForPoint(refPoint)?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        activeWorkArea = vis
        colorVariant = (colorVariant + 1) % 2

        let r = ballRadius
        let startX = vis.midX + CGFloat.random(in: -0.22...0.22) * vis.width
        let startY = vis.minY + vis.height * CGFloat.random(in: 0.56...0.72)
        ballPoint = NSPoint(
            x: max(vis.minX + r + 8, min(vis.maxX - r - 8, startX)),
            y: max(vis.minY + r + 24, min(vis.maxY - r - 12, startY))
        )

        let dirSign: CGFloat = Bool.random() ? 1.0 : -1.0
        vx = dirSign * CGFloat.random(in: 170.0...310.0) * scale
        vy = CGFloat.random(in: 180.0...320.0) * scale
        ballAngle = CGFloat.random(in: 0...(2.0 * .pi))
        ballAngVel = -vx / max(r, 1.0)
        elapsed = 0
        fadeTimer = 0
        isFadingOut = false
        mouseKickCooldown = 0.25
        isActive = true

        // Initialize 4 supple tail nodes trailing opposite initial horizontal motion
        let segLen = 7.5 * scale
        tailNodes = (0..<4).map { idx in
            NSPoint(x: ballPoint.x - dirSign * (r + CGFloat(idx) * segLen), y: ballPoint.y + CGFloat(idx) * 2.0 * scale)
        }

        syncPanelAndView(alpha: 1.0)
        panel.orderFrontRegardless()
    }

    func batByCat(fromCatX: CGFloat, fromCatY: CGFloat, catSlot: Int) {
        guard isActive, !isFadingOut else { return }
        let r = ballRadius
        let dx = ballPoint.x - fromCatX
        let dirX: CGFloat
        if abs(dx) < 3.0 {
            dirX = (catSlot == 0) ? 1.0 : -1.0
        } else {
            dirX = (dx >= 0) ? 1.0 : -1.0
        }
        vx = dirX * CGFloat.random(in: 380.0...620.0) * scale
        vy = CGFloat.random(in: 260.0...420.0) * scale
        ballAngVel = -vx / max(r, 1.0) * 1.15
    }

    func startFadeOut() {
        guard isActive, !isFadingOut else { return }
        isFadingOut = true
        fadeTimer = 0
        // Give a gentle final roll nudge toward nearest exit edge
        let dir: CGFloat = (ballPoint.x >= activeWorkArea.midX) ? 1.0 : -1.0
        if abs(vx) < 160 * scale {
            vx = dir * 210 * scale
            ballAngVel = -vx / max(ballRadius, 1.0)
        }
    }

    func orderFront() {
        guard isActive else { return }
        panel.orderFrontRegardless()
    }

    func hideImmediate() {
        isActive = false
        isFadingOut = false
        elapsed = 0
        fadeTimer = 0
        mouseKickCooldown = 0
        vx = 0
        vy = 0
        tailNodes.removeAll()
        view.tailLocalPoints = []
        view.fadeAlpha = 0
        panel.orderOut(nil)
    }

    // Returns true if still active, false once fade-out completed and hidden
    func update(
        dt: CGFloat,
        mouse: NSPoint,
        mouseVx: CGFloat,
        mouseVy: CGFloat,
        cachedWindows: [VisibleWindowInfo],
        ownPid: pid_t
    ) -> Bool {
        guard isActive else { return false }

        elapsed += dt
        if mouseKickCooldown > 0 {
            mouseKickCooldown = max(0, mouseKickCooldown - dt)
        }
        if !isFadingOut && elapsed >= Self.durationSec {
            startFadeOut()
        }

        var alpha: CGFloat = 1.0
        if isFadingOut {
            fadeTimer += dt
            let u = min(1.0, fadeTimer / Self.fadeOutDurationSec)
            alpha = max(0.0, 1.0 - u * u)
            if fadeTimer >= Self.fadeOutDurationSec {
                hideImmediate()
                return false
            }
        }

        let vis = activeWorkArea
        let r = ballRadius

        // 1. Real mouse swipe kick
        if !isFadingOut && mouseKickCooldown <= 0 {
            let mSpd = hypot(mouseVx, mouseVy)
            let dMouse = hypot(ballPoint.x - mouse.x, ballPoint.y - mouse.y)
            if mSpd > 260.0 * scale && dMouse <= r + 24.0 * scale {
                let awayBiasX: CGFloat = (ballPoint.x >= mouse.x) ? 140.0 * scale : -140.0 * scale
                let kickVx = mouseVx * 0.62 + awayBiasX
                vx = max(-680.0 * scale, min(680.0 * scale, vx * 0.35 + kickVx))
                vy = max(vy, 230.0 * scale) + min(190.0 * scale, abs(mouseVy) * 0.25)
                ballAngVel = -vx / max(r, 1.0) * 1.1
                mouseKickCooldown = 0.18
            }
        }

        // 2. Gravity + integration (AppKit y-up!)
        let prevX = ballPoint.x
        let prevY = ballPoint.y
        vy -= 1650.0 * scale * dt
        vx *= exp(-0.18 * dt)
        var nx = prevX + vx * dt
        var ny = prevY + vy * dt

        // 3. Shared-snapshot window collisions (zero extra IPC, skip own process & >85% maximized windows)
        let visArea = max(1.0, vis.width * vis.height)
        for w in cachedWindows {
            if w.ownerPid == ownPid { continue }
            let wr = w.cocoaRect
            if wr.width < 80.0 || wr.height < 60.0 { continue }
            let inter = wr.intersection(vis)
            if !inter.isNull && (inter.width * inter.height) > visArea * 0.85 {
                continue
            }
            // Only collide if ball crosses from outside across top bar or left/right walls (never trap inside!)
            let wasAboveTop = (prevY - r) >= (wr.maxY - 2.5)
            let hitTop = wasAboveTop && (ny - r) < wr.maxY && vy < 0 && (nx + r) > wr.minX && (nx - r) < wr.maxX
            if hitTop {
                ny = wr.maxY + r
                if abs(vy) > 95.0 * scale {
                    vy = abs(vy) * 0.56
                } else {
                    vy = 0
                }
                vx *= exp(-1.85 * dt)
                ballAngVel = -vx / max(r, 1.0)
                continue
            }

            let overlapsVert = (ny + r) > wr.minY && (ny - r) < wr.maxY
            if overlapsVert {
                let wasLeft = (prevX + r) <= (wr.minX + 2.5)
                if wasLeft && (nx + r) > wr.minX && vx > 0 {
                    nx = wr.minX - r
                    vx = -abs(vx) * 0.72
                    ballAngVel = -vx / max(r, 1.0)
                    continue
                }
                let wasRight = (prevX - r) >= (wr.maxX - 2.5)
                if wasRight && (nx - r) < wr.maxX && vx < 0 {
                    nx = wr.maxX + r
                    vx = abs(vx) * 0.72
                    ballAngVel = -vx / max(r, 1.0)
                    continue
                }
            }
        }

        // 4. Workspace boundary bounces
        if ny - r <= vis.minY {
            ny = vis.minY + r
            if abs(vy) > 95.0 * scale {
                vy = abs(vy) * 0.56
            } else {
                vy = 0
            }
            // Ground rolling friction
            vx *= exp(-1.85 * dt)
            ballAngVel = -vx / max(r, 1.0)
        } else if ny + r >= vis.maxY {
            ny = vis.maxY - r
            vy = -abs(vy) * 0.72
        }

        if nx - r <= vis.minX {
            nx = vis.minX + r
            vx = abs(vx) * 0.72
            ballAngVel = -vx / max(r, 1.0)
        } else if nx + r >= vis.maxX {
            nx = vis.maxX - r
            vx = -abs(vx) * 0.72
            ballAngVel = -vx / max(r, 1.0)
        }

        ballPoint = NSPoint(x: nx, y: ny)
        ballAngle += ballAngVel * dt

        // 5. Update 4-node supple yarn tail
        if tailNodes.count < 4 {
            let segLen = 7.5 * scale
            tailNodes = (0..<4).map { idx in
                NSPoint(x: nx - CGFloat(idx) * segLen, y: ny)
            }
        }
        // Anchor node 0 on ball rim opposite spin/velocity direction
        let anchorAng = ballAngle + .pi
        tailNodes[0] = NSPoint(x: nx + cos(anchorAng) * (r * 0.86), y: ny + sin(anchorAng) * (r * 0.86))
        let segLen = 7.5 * scale
        let floorTailY = vis.minY + 1.8 * scale
        for i in 1..<tailNodes.count {
            var px = tailNodes[i].x - vx * dt * 0.14
            var py = tailNodes[i].y - 110.0 * scale * dt * dt
            let prev = tailNodes[i - 1]
            let dx = px - prev.x
            let dy = py - prev.y
            let d = hypot(dx, dy)
            if d > 0.001 {
                let targetX = prev.x + (dx / d) * segLen
                let targetY = prev.y + (dy / d) * segLen
                px += (targetX - px) * 0.78
                py += (targetY - py) * 0.78
            }
            if py < floorTailY { py = floorTailY }
            tailNodes[i] = NSPoint(x: px, y: py)
        }

        syncPanelAndView(alpha: alpha)
        return true
    }

    private func syncPanelAndView(alpha: CGFloat) {
        let half = canvasSize * 0.5
        let origin = NSPoint(x: round(ballPoint.x - half), y: round(ballPoint.y - half))
        if panel.frame.origin != origin {
            panel.setFrameOrigin(origin)
        }
        let localBall = CGPoint(x: ballPoint.x - origin.x, y: ballPoint.y - origin.y)
        let localTail = tailNodes.map { pt in
            CGPoint(x: pt.x - origin.x, y: pt.y - origin.y)
        }
        view.ballLocalCenter = localBall
        view.ballAngle = ballAngle
        view.heightAboveFloor = max(0, (ballPoint.y - ballRadius) - activeWorkArea.minY)
        view.tailLocalPoints = localTail
        view.paletteIndex = colorVariant
        view.fadeAlpha = alpha
        view.needsDisplay = true
    }
}
