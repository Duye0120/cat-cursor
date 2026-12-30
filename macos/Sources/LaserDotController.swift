import Cocoa

// =========================================================================
// Lightweight 100% Click-Through Laser Pointer Red-Dot Floating Overlay
// Renders a crisp crimson dot with breathing halo & 3-4 fading trail echoes
// Never steals focus, never hijacks cursor, auto-clamped to active screen
// =========================================================================

private final class LaserDotView: NSView {
    var dotLocalPoint: CGPoint = CGPoint(x: 64, y: 64)
    var trailLocalPoints: [CGPoint] = []
    var animTime: CGFloat = 0
    var idleBreath: CGFloat = 0 // 0 = moving, 1 = resting breathe

    override var isOpaque: Bool { false }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)

        let cs = CGColorSpaceCreateDeviceRGB()

        // 1. Short fading crimson afterimage trail (oldest -> newest)
        let count = trailLocalPoints.count
        if count > 0 {
            for (idx, pt) in trailLocalPoints.enumerated() {
                let frac = CGFloat(idx + 1) / CGFloat(count + 1) // ~0.2..0.8
                let nextPt = (idx + 1 < count) ? trailLocalPoints[idx + 1] : dotLocalPoint
                let segDist = hypot(nextPt.x - pt.x, nextPt.y - pt.y)
                if segDist < 0.8 { continue }

                // Subtle connecting crimson streak for fast flicks
                ctx.saveGState()
                ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.122, blue: 0.239, alpha: 0.26 * frac).cgColor)
                ctx.setLineWidth(max(1.4, 5.2 * frac))
                ctx.setLineCap(.round)
                ctx.move(to: pt)
                ctx.addLine(to: nextPt)
                ctx.strokePath()
                ctx.restoreGState()

                // Soft fading trail dot
                let dotR = max(1.6, 3.8 * frac)
                ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.122, blue: 0.239, alpha: 0.42 * frac).cgColor)
                ctx.fillEllipse(in: CGRect(x: pt.x - dotR, y: pt.y - dotR, width: dotR * 2, height: dotR * 2))
            }
        }

        let breathPulse: CGFloat = 1.0 + sin(animTime * 9.5) * 0.08 * idleBreath
        let flickerAlpha: CGFloat = 1.0 - (0.08 * (0.5 + 0.5 * sin(animTime * 23.0)) * idleBreath)

        // 2. Soft outer red radial halo (~13pt radius)
        let haloR: CGFloat = 13.0 * breathPulse
        let haloColors = [
            NSColor(calibratedRed: 1.0, green: 0.122, blue: 0.239, alpha: 0.52 * flickerAlpha).cgColor,
            NSColor(calibratedRed: 1.0, green: 0.122, blue: 0.239, alpha: 0.18 * flickerAlpha).cgColor,
            NSColor(calibratedRed: 1.0, green: 0.122, blue: 0.239, alpha: 0.0).cgColor
        ] as CFArray
        let haloLocs: [CGFloat] = [0.0, 0.48, 1.0]
        if let grad = CGGradient(colorsSpace: cs, colors: haloColors, locations: haloLocs) {
            ctx.drawRadialGradient(
                grad,
                startCenter: dotLocalPoint,
                startRadius: 0.0,
                endCenter: dotLocalPoint,
                endRadius: haloR,
                options: [.drawsBeforeStartLocation]
            )
        }

        // 3. Bright crimson core (#FF1F3D, ~4.5pt radius)
        let coreR: CGFloat = 4.5 * (1.0 + 0.04 * (breathPulse - 1.0))
        ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.122, blue: 0.239, alpha: 0.96 * flickerAlpha).cgColor)
        ctx.fillEllipse(in: CGRect(
            x: dotLocalPoint.x - coreR,
            y: dotLocalPoint.y - coreR,
            width: coreR * 2,
            height: coreR * 2
        ))

        // 4. Incandescent white center highlight (~2.2pt radius)
        let hotR: CGFloat = 2.2 * (1.0 + 0.06 * sin(animTime * 17.0) * idleBreath)
        ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.96, blue: 0.97, alpha: 0.98 * flickerAlpha).cgColor)
        ctx.fillEllipse(in: CGRect(
            x: dotLocalPoint.x - hotR,
            y: dotLocalPoint.y - hotR,
            width: hotR * 2,
            height: hotR * 2
        ))
    }
}

final class LaserDotController {
    private let panel: NSPanel
    private let view: LaserDotView
    private static let panelSize: CGFloat = 128.0
    private static let halfPanel: CGFloat = 64.0
    private static let maxHistoryCount: Int = 4
    private static let maxTrailSpan: CGFloat = 48.0
    static let idleTimeoutSeconds: CGFloat = 45.0

    private(set) var isActive: Bool = false
    private(set) var dotPoint: NSPoint = .zero
    private(set) var idleTime: CGFloat = 0

    private var history: [NSPoint] = []
    private var lastMousePoint: NSPoint = .zero
    private var animTime: CGFloat = 0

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

        let v = LaserDotView(frame: NSRect(x: 0, y: 0, width: Self.panelSize, height: Self.panelSize))
        p.contentView = v
        self.panel = p
        self.view = v
    }

    func show(at mousePoint: NSPoint) {
        isActive = true
        idleTime = 0
        animTime = 0
        lastMousePoint = mousePoint
        let target = clampedDotPoint(for: mousePoint)
        dotPoint = target
        history.removeAll()
        applyPanelPosition(for: target)
        view.dotLocalPoint = CGPoint(x: Self.halfPanel, y: Self.halfPanel)
        view.trailLocalPoints = []
        view.animTime = 0
        view.idleBreath = 1.0
        view.needsDisplay = true
        panel.orderFrontRegardless()
    }

    func update(mousePoint: NSPoint, dt: CGFloat) {
        guard isActive else { return }
        animTime += dt
        let moveDist = hypot(mousePoint.x - lastMousePoint.x, mousePoint.y - lastMousePoint.y)
        if moveDist > 1.8 {
            idleTime = 0
            lastMousePoint = mousePoint
        } else {
            idleTime += dt
        }

        let prevDot = dotPoint
        let target = clampedDotPoint(for: mousePoint)
        let dotStep = hypot(target.x - prevDot.x, target.y - prevDot.y)
        if dotStep > 1.2 {
            history.append(prevDot)
            if history.count > Self.maxHistoryCount {
                history.removeFirst(history.count - Self.maxHistoryCount)
            }
        } else if !history.isEmpty {
            // Smoothly collapse trail into current dot when resting
            history.removeFirst()
        }

        dotPoint = target
        applyPanelPosition(for: target)

        let center = CGPoint(x: Self.halfPanel, y: Self.halfPanel)
        var localTrail: [CGPoint] = []
        localTrail.reserveCapacity(history.count)
        for pt in history {
            var ox = pt.x - target.x
            var oy = pt.y - target.y
            let d = hypot(ox, oy)
            if d > Self.maxTrailSpan {
                let s = Self.maxTrailSpan / d
                ox *= s
                oy *= s
            }
            localTrail.append(CGPoint(x: center.x + ox, y: center.y + oy))
        }

        view.dotLocalPoint = center
        view.trailLocalPoints = localTrail
        view.animTime = animTime
        view.idleBreath = (idleTime > 0.12) ? min(1.0, (idleTime - 0.12) / 0.25) : 0.0
        view.needsDisplay = true
    }

    func hideImmediate() {
        isActive = false
        idleTime = 0
        animTime = 0
        history.removeAll()
        view.trailLocalPoints = []
        view.idleBreath = 0
        panel.orderOut(nil)
    }

    private func screenForMouse(_ mouse: NSPoint) -> NSScreen? {
        if let hit = NSScreen.screens.first(where: { $0.frame.contains(mouse) }) {
            return hit
        }
        return NSScreen.screens.min(by: {
            hypot($0.frame.midX - mouse.x, $0.frame.midY - mouse.y)
                < hypot($1.frame.midX - mouse.x, $1.frame.midY - mouse.y)
        }) ?? NSScreen.main
    }

    private func clampedDotPoint(for mouse: NSPoint) -> NSPoint {
        let vis = screenForMouse(mouse)?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        // Offset down-right from pointer tip (AppKit y-up) so the cursor body never covers the dot
        let rawX = mouse.x + 16.0
        let rawY = mouse.y - 16.0
        let pad: CGFloat = 6.0
        let cx = max(vis.minX + pad, min(vis.maxX - pad, rawX))
        let cy = max(vis.minY + pad, min(vis.maxY - pad, rawY))
        return NSPoint(x: round(cx), y: round(cy))
    }

    private func applyPanelPosition(for target: NSPoint) {
        let origin = NSPoint(x: round(target.x - Self.halfPanel), y: round(target.y - Self.halfPanel))
        if panel.frame.origin != origin {
            panel.setFrameOrigin(origin)
        }
    }
}
