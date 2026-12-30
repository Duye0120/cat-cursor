import Cocoa

// =========================================================================
// Lightweight 100% Click-Through Cream Cat-Treat Stick Floating Overlay
// Positioned diagonally down-right from pointer tip (AppKit y-up)
// Never steals focus, never hijacks cursor, shrinks smoothly while licked
// =========================================================================

enum TreatStickTickEvent {
    case none
    case timedOut
    case finished
}

private final class TreatStickView: NSView {
    var progress: CGFloat = 0
    var isLicking: Bool = false
    var animTime: CGFloat = 0
    var popProgress: CGFloat = 0 // 0 = normal, 0...1 = playful pop fade-out

    override var isOpaque: Bool { false }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)

        let p = max(0, min(1, progress))
        let pop = max(0, min(1, popProgress))
        let alpha: CGFloat = (pop > 0) ? max(0, 1.0 - pop * pop) : 1.0
        guard alpha > 0.01 else { return }

        ctx.saveGState()
        ctx.setAlpha(alpha)

        // Anchor squeezed nozzle near (30, 36) in 96x96 y-up canvas, pointing down-left toward cats
        let nozzleX: CGFloat = 30.0
        let nozzleY: CGFloat = 36.0
        ctx.translateBy(x: nozzleX, y: nozzleY)

        if pop > 0 {
            let popScale: CGFloat = (pop < 0.35)
                ? (1.0 + (pop / 0.35) * 0.22)
                : (1.22 - ((pop - 0.35) / 0.65) * 0.35)
            ctx.scaleBy(x: popScale, y: popScale)
        }

        // Playful sparkle dots radiating outward on "pop!" completion
        if pop > 0.01 {
            let sparkAngles: [CGFloat] = [0.25, 1.35, 2.55, 3.85, 5.10]
            ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.78, blue: 0.32, alpha: alpha).cgColor)
            for (idx, a) in sparkAngles.enumerated() {
                let dist = 8.0 + pop * (22.0 + CGFloat(idx % 2) * 6.0)
                let r = max(0.8, (3.2 - pop * 2.4))
                let sx = cos(a) * dist
                let sy = sin(a) * dist
                ctx.fillEllipse(in: CGRect(x: sx - r, y: sy - r, width: r * 2, height: r * 2))
            }
        }

        // Slight playful wiggle while being enthusiastically licked
        let lickWiggle: CGFloat = isLicking ? (sin(animTime * 18.0) * 0.045) : (sin(animTime * 3.0) * 0.018)
        let angle: CGFloat = 0.68 + lickWiggle // ~39 deg up-right
        ctx.rotate(by: angle)

        // Creamy meat puree dollop bulging right at the nozzle tip (x <= 0)
        if pop < 0.85 {
            let creamScale: CGFloat = isLicking ? (1.0 + 0.14 * sin(animTime * 16.0)) : 1.0
            let creamRemain: CGFloat = max(0.28, 1.0 - p * 0.65)
            let crW = 13.5 * creamScale * creamRemain
            let crH = 8.6 * creamScale * (0.85 + 0.15 * creamRemain)

            // Soft white sticker halo behind cream
            ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.92).cgColor)
            ctx.fillEllipse(in: CGRect(x: -crW - 2.0, y: -crH * 0.5 - 2.0, width: crW + 6.0, height: crH + 4.0))

            // Warm creamy puree body
            ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.945, blue: 0.825, alpha: 1.0).cgColor)
            ctx.setStrokeColor(NSColor(calibratedRed: 0.82, green: 0.64, blue: 0.44, alpha: 0.85).cgColor)
            ctx.setLineWidth(1.2)
            let creamRect = CGRect(x: -crW, y: -crH * 0.5, width: crW + 4.2, height: crH)
            let creamPath = CGPath(roundedRect: creamRect, cornerWidth: crH * 0.48, cornerHeight: crH * 0.48, transform: nil)
            ctx.addPath(creamPath)
            ctx.drawPath(using: .fillStroke)

            // Glossy cream highlight
            ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.82).cgColor)
            ctx.fillEllipse(in: CGRect(x: -crW * 0.72, y: crH * 0.08, width: crW * 0.52, height: crH * 0.24))
        }

        // Remaining treat sachet tube shrinks and flattens from tail toward nozzle as p: 0 -> 1
        let fullLen: CGFloat = 54.0
        let activeLen: CGFloat = max(14.0, fullLen * (1.0 - p * 0.68))
        let squeezedLen: CGFloat = fullLen - activeLen
        let tubeH: CGFloat = 17.5

        // Crisp white die-cut sticker border around full silhouette
        let totalRect = CGRect(x: -2.0, y: -tubeH * 0.5 - 2.4, width: activeLen + min(squeezedLen, 16.0) + 6.0, height: tubeH + 4.8)
        let borderPath = CGPath(roundedRect: totalRect, cornerWidth: 5.5, cornerHeight: 5.5, transform: nil)
        ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.96).cgColor)
        ctx.addPath(borderPath)
        ctx.fillPath()

        // Drop shadow edge
        ctx.setStrokeColor(NSColor(calibratedRed: 0.16, green: 0.14, blue: 0.12, alpha: 0.14).cgColor)
        ctx.setLineWidth(1.0)
        ctx.addPath(borderPath)
        ctx.strokePath()

        // Squeezed wrinkled tail section (flattens & collects pleats behind the active cream tube)
        if squeezedLen > 1.5 {
            let sqShow = min(squeezedLen, 15.0)
            let sqH = max(9.5, tubeH - 3.0)
            let sqRect = CGRect(x: activeLen - 1.0, y: -sqH * 0.5, width: sqShow + 2.0, height: sqH)
            let sqPath = CGPath(roundedRect: sqRect, cornerWidth: 2.5, cornerHeight: 2.5, transform: nil)
            ctx.setFillColor(NSColor(calibratedRed: 0.96, green: 0.87, blue: 0.77, alpha: 1.0).cgColor)
            ctx.setStrokeColor(NSColor(calibratedRed: 0.62, green: 0.34, blue: 0.22, alpha: 0.72).cgColor)
            ctx.setLineWidth(1.0)
            ctx.addPath(sqPath)
            ctx.drawPath(using: .fillStroke)

            // Accordion crimp pleats across squeezed tail
            let pleatCount = max(2, min(6, Int(round(p * 6.0))))
            ctx.setStrokeColor(NSColor(calibratedRed: 0.76, green: 0.44, blue: 0.30, alpha: 0.68).cgColor)
            ctx.setLineWidth(1.1)
            for i in 0..<pleatCount {
                let fx = activeLen + (CGFloat(i) + 0.5) / CGFloat(pleatCount) * sqShow
                ctx.move(to: CGPoint(x: fx, y: -sqH * 0.42))
                ctx.addLine(to: CGPoint(x: fx + (i % 2 == 0 ? 1.2 : -1.2), y: sqH * 0.42))
            }
            ctx.strokePath()
        }

        // Main plump cream-and-coral wrapper body
        let bodyRect = CGRect(x: 0.0, y: -tubeH * 0.5, width: activeLen, height: tubeH)
        let bodyPath = CGPath(roundedRect: bodyRect, cornerWidth: 3.8, cornerHeight: 3.8, transform: nil)
        ctx.saveGState()
        ctx.addPath(bodyPath)
        ctx.clip()

        // Warm cream wrapper base
        ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.965, blue: 0.905, alpha: 1.0).cgColor)
        ctx.fill(bodyRect)

        // Coral orange signature stripes
        ctx.setFillColor(NSColor(calibratedRed: 0.97, green: 0.46, blue: 0.30, alpha: 1.0).cgColor)
        ctx.fill(CGRect(x: 0.0, y: -tubeH * 0.5, width: 7.5, height: tubeH))
        ctx.fill(CGRect(x: activeLen * 0.38, y: -tubeH * 0.5, width: max(6.0, activeLen * 0.28), height: tubeH))

        // Soft top cylindrical specular sheen
        ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.38).cgColor)
        ctx.fill(CGRect(x: 0.0, y: tubeH * 0.14, width: activeLen, height: tubeH * 0.22))

        // Tiny dark cream-drop / heart mark on coral band when tube still has enough room
        if activeLen > 24.0 {
            let mx = activeLen * 0.52
            ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.92).cgColor)
            ctx.fillEllipse(in: CGRect(x: mx - 2.6, y: -2.6, width: 5.2, height: 5.2))
        }
        ctx.restoreGState()

        // Crisp wrapper outline
        ctx.setStrokeColor(NSColor(calibratedRed: 0.48, green: 0.24, blue: 0.16, alpha: 0.85).cgColor)
        ctx.setLineWidth(1.3)
        ctx.addPath(bodyPath)
        ctx.strokePath()

        // Crimped foil nozzle lip at x = 0
        ctx.setFillColor(NSColor(calibratedRed: 0.94, green: 0.42, blue: 0.26, alpha: 1.0).cgColor)
        ctx.fill(CGRect(x: -1.6, y: -tubeH * 0.40, width: 2.8, height: tubeH * 0.80))

        // Crimped rear edge seal when barely eaten
        if squeezedLen <= 1.5 {
            let tailX = activeLen - 2.5
            ctx.setStrokeColor(NSColor(calibratedRed: 0.82, green: 0.52, blue: 0.36, alpha: 0.78).cgColor)
            ctx.setLineWidth(1.2)
            ctx.move(to: CGPoint(x: tailX, y: -tubeH * 0.44))
            ctx.addLine(to: CGPoint(x: tailX, y: tubeH * 0.44))
            ctx.strokePath()
        }

        ctx.restoreGState()
    }
}

final class TreatStickController {
    private let panel: NSPanel
    private let view: TreatStickView

    private(set) var isActive: Bool = false
    private(set) var isPopping: Bool = false
    private(set) var startedEating: Bool = false
    private(set) var progress: CGFloat = 0
    private(set) var elapsedUnfed: CGFloat = 0
    private(set) var nozzlePoint: NSPoint = .zero
    private var popTimer: CGFloat = 0
    private var animTime: CGFloat = 0

    static let treatCost: Int = 2
    private static let singleCatDuration: CGFloat = 3.4
    private static let dualCatDuration: CGFloat = 2.5
    private static let idleTimeoutSec: CGFloat = 25.0
    private static let popDurationSec: CGFloat = 0.28

    init() {
        let p = NSPanel(
            contentRect: NSRect(x: -1000, y: -1000, width: 96, height: 96),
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

        let v = TreatStickView(frame: NSRect(x: 0, y: 0, width: 96, height: 96))
        p.contentView = v
        self.panel = p
        self.view = v
    }

    func show(at mouse: NSPoint) {
        isActive = true
        isPopping = false
        startedEating = false
        progress = 0
        elapsedUnfed = 0
        popTimer = 0
        animTime = 0

        updatePosition(forMouse: mouse)
        view.progress = 0
        view.isLicking = false
        view.animTime = 0
        view.popProgress = 0
        view.needsDisplay = true
        panel.orderFrontRegardless()
    }

    func markStartedEating() {
        startedEating = true
    }

    func update(dt: CGFloat, mouse: NSPoint, isLicking: Bool, lickingCount: Int) -> TreatStickTickEvent {
        guard isActive else { return .none }
        animTime += dt
        view.animTime = animTime

        if isPopping {
            popTimer += dt
            let u = min(1.0, popTimer / Self.popDurationSec)
            view.popProgress = u
            view.isLicking = false
            view.needsDisplay = true
            if u >= 1.0 {
                isActive = false
                isPopping = false
                panel.orderOut(nil)
            }
            return .none
        }

        updatePosition(forMouse: mouse)
        view.isLicking = isLicking

        if isLicking && lickingCount > 0 {
            startedEating = true
            let dur = (lickingCount >= 2) ? Self.dualCatDuration : Self.singleCatDuration
            progress = min(1.0, progress + dt / dur)
            view.progress = progress
            view.needsDisplay = true
            if progress >= 1.0 {
                return .finished
            }
        } else {
            elapsedUnfed += dt
            view.needsDisplay = true
            if elapsedUnfed >= Self.idleTimeoutSec {
                return .timedOut
            }
        }
        return .none
    }

    func hideImmediate() {
        isActive = false
        isPopping = false
        startedEating = false
        progress = 0
        elapsedUnfed = 0
        popTimer = 0
        view.isLicking = false
        view.popProgress = 0
        panel.orderOut(nil)
    }

    func hide(popOut: Bool) {
        guard isActive else { return }
        if popOut {
            isPopping = true
            popTimer = 0
            view.isLicking = false
            view.progress = 1.0
            view.popProgress = 0.01
            view.needsDisplay = true
        } else {
            hideImmediate()
        }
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

    private func updatePosition(forMouse mouse: NSPoint) {
        // Clamp entire 96x96 panel inside active screen visibleFrame so neither stick nor cream nozzle clips off-screen
        let vis = screenForMouse(mouse)?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let pad: CGFloat = 4.0
        let panelW: CGFloat = 96.0
        let panelH: CGFloat = 96.0
        let nozzleLocalX: CGFloat = 30.0
        let nozzleLocalY: CGFloat = 36.0
        let minOx = vis.minX + pad
        let maxOx = max(minOx, vis.maxX - panelW - pad)
        let minOy = vis.minY + pad
        let maxOy = max(minOy, vis.maxY - panelH - pad)
        let rawOx = (mouse.x + 26.0) - nozzleLocalX
        let rawOy = (mouse.y - 24.0) - nozzleLocalY
        let ox = round(max(minOx, min(maxOx, rawOx)))
        let oy = round(max(minOy, min(maxOy, rawOy)))
        // Recompute real on-screen nozzle coordinate strictly from clamped panel origin
        nozzlePoint = NSPoint(x: ox + nozzleLocalX, y: oy + nozzleLocalY)
        let origin = NSPoint(x: ox, y: oy)
        if panel.frame.origin != origin {
            panel.setFrameOrigin(origin)
        }
    }
}
