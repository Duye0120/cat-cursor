import Cocoa

// =========================================================================
// Breaking the Fourth Wall: Screen-Glass Close-Up + Breath Fog + Paw Print
// - Permanently ignoresMouseEvents = true + .nonactivatingPanel + .statusBar
// - Fixed 340x340 logical pt panel; 0 redraw when hidden
// - Offline-baked 3D close-up portrait via CatSdfRenderer (cached by skin+acc)
// - 3-Beat show (~3.85s):
//   Beat 1 (0.00..0.30s): Smooth zoom & rise close to the glass
//   Beat 2 (0.30..1.80s): Milky breath condensation + pink plum paw print slap
//   Beat 3 (1.80..3.85s): Shy slide down (restores desktop cat @ 2.65s) + fade
// =========================================================================

private final class ScreenGlassView: NSView {
    var portrait: CGImage? = nil
    var elapsed: CGFloat = 0
    var active: Bool = false
    var isDarkFur: Bool = false
    var skin: CatSkin = .siamese

    override var isOpaque: Bool { false }

    override func hitTest(_ point: NSPoint) -> NSView? {
        return nil
    }

    override func draw(_ dirtyRect: NSRect) {
        guard active else { return }
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)

        let w = bounds.width
        let h = bounds.height
        let t = elapsed

        // Beat timing
        let catScale: CGFloat
        let catOffsetY: CGFloat
        let catTiltRad: CGFloat
        let catAlpha: CGFloat

        if t < 0.30 {
            let u = max(0.0, min(1.0, t / 0.30))
            let c1: CGFloat = 1.65
            let c3 = c1 + 1.0
            let d = u - 1.0
            let e = 1.0 + c3 * d * d * d + c1 * d * d
            catScale = 0.42 + 0.58 * e
            catOffsetY = -88.0 * (1.0 - e)
            catTiltRad = -0.04 * (1.0 - u)
            catAlpha = min(1.0, u / 0.14)
        } else if t < 1.80 {
            let breath = sin((t - 0.30) * 3.4)
            catScale = 1.0 + breath * 0.022
            catOffsetY = breath * 2.5
            catTiltRad = sin((t - 0.30) * 2.2) * 0.032
            catAlpha = 1.0
        } else if t < 2.65 {
            let u = max(0.0, min(1.0, (t - 1.80) / 0.85))
            let easeIn = u * u * (2.2 - 1.2 * u)
            catScale = 1.0 - 0.18 * easeIn
            catOffsetY = -245.0 * easeIn
            catTiltRad = 0.14 * easeIn
            catAlpha = max(0.0, 1.0 - pow(u, 2.0))
        } else {
            catScale = 0.82
            catOffsetY = -260.0
            catTiltRad = 0.14
            catAlpha = 0.0
        }

        // 1. Subtle glass contact vignette right behind cat face during close-up
        if catAlpha > 0.02 {
            let cs = CGColorSpaceCreateDeviceRGB()
            let vCenter = CGPoint(x: w * 0.5, y: h * 0.36 + catOffsetY * 0.45)
            let vCols = [
                NSColor(calibratedRed: 0.96, green: 0.97, blue: 0.99, alpha: 0.12 * catAlpha).cgColor,
                NSColor(calibratedRed: 0.96, green: 0.97, blue: 0.99, alpha: 0.0).cgColor
            ] as CFArray
            let vLocs: [CGFloat] = [0.0, 1.0]
            if let grad = CGGradient(colorsSpace: cs, colors: vCols, locations: vLocs) {
                ctx.drawRadialGradient(
                    grad,
                    startCenter: vCenter,
                    startRadius: 10.0,
                    endCenter: vCenter,
                    endRadius: 155.0 * catScale,
                    options: [.drawsBeforeStartLocation]
                )
            }
        }

        // 2. Offline-baked 3D cat close-up portrait
        if catAlpha > 0.01, let img = portrait {
            ctx.saveGState()
            ctx.setAlpha(catAlpha)
            ctx.interpolationQuality = .high
            let pivot = CGPoint(x: w * 0.5, y: h * 0.04)
            ctx.translateBy(x: pivot.x, y: pivot.y + catOffsetY)
            ctx.rotate(by: catTiltRad)
            ctx.scaleBy(x: catScale, y: catScale)
            ctx.translateBy(x: -pivot.x, y: -pivot.y)
            let drawRect = CGRect(x: 10.0, y: -26.0, width: w - 20.0, height: h - 20.0)
            ctx.draw(img, in: drawRect)
            ctx.restoreGState()
        }

        // 3. Soft milky breath fog cloud on the glass in front of snout (0.30..3.85s)
        if t >= 0.30 {
            let fogIn: CGFloat = min(1.0, (t - 0.30) / 0.55)
            let fogPulse: CGFloat = 1.0 + 0.07 * sin(max(0.0, t - 0.30) * 3.4)
            let fogOut: CGFloat = (t <= 2.65) ? 1.0 : max(0.0, 1.0 - (t - 2.65) / 1.20)
            let fogAlpha = fogIn * fogOut
            if fogAlpha > 0.008 {
                let fogCenter = CGPoint(x: w * 0.50, y: h * 0.41)
                drawBreathFog(in: ctx, center: fogCenter, grow: (0.45 + 0.55 * fogIn) * fogPulse, alpha: fogAlpha)
            }
        }

        // 4. Translucent front paw reaching up to slap the glass (~0.60..1.35s)
        if t >= 0.60 && t <= 1.38 {
            let pX: CGFloat = w * 0.67
            let pTargetY: CGFloat = h * 0.48
            let pawY: CGFloat
            let pawScale: CGFloat
            let pawAlpha: CGFloat
            if t < 0.72 {
                let u = (t - 0.60) / 0.12
                let e = 1.0 - pow(1.0 - u, 3.0)
                pawY = (h * 0.08) + (pTargetY - h * 0.08) * e
                pawScale = 0.85 + 0.20 * e
                pawAlpha = min(1.0, u / 0.45)
            } else if t < 1.05 {
                let pressU = (t - 0.72) / 0.33
                pawY = pTargetY
                pawScale = 1.05 - 0.05 * sin(pressU * .pi)
                pawAlpha = 1.0
            } else {
                let u = (t - 1.05) / 0.33
                let e = u * u
                pawY = pTargetY - (pTargetY - h * 0.06) * e
                pawScale = 1.0 - 0.12 * e
                pawAlpha = max(0.0, 1.0 - e)
            }
            drawReachingPaw(in: ctx, center: CGPoint(x: pX, y: pawY), scale: pawScale, alpha: pawAlpha, skin: skin)
        }

        // 5. Pink cherry-blossom plum paw print left on the misty glass (0.68..3.85s)
        if t >= 0.68 {
            let stampAge = t - 0.68
            let fadeOut: CGFloat = (t <= 2.65) ? 1.0 : max(0.0, 1.0 - (t - 2.65) / 1.20)
            let stampIn = min(1.0, stampAge / 0.08)
            let printCenter = CGPoint(x: w * 0.67, y: h * 0.49)
            drawPinkPawPrint(in: ctx, center: printCenter, stampAge: stampAge, alpha: stampIn * fadeOut)
        }
    }

    private func drawBreathFog(in ctx: CGContext, center: CGPoint, grow: CGFloat, alpha: CGFloat) {
        let cs = CGColorSpaceCreateDeviceRGB()
        let puffs: [(CGFloat, CGFloat, CGFloat, CGFloat)] = [
            (0.0, 0.0, 74.0, 0.56),
            (-26.0, -8.0, 48.0, 0.36),
            (28.0, -6.0, 50.0, 0.34),
            (6.0, 22.0, 46.0, 0.32),
            (-16.0, 18.0, 38.0, 0.24)
        ]
        ctx.saveGState()
        for (ox, oy, rad, op) in puffs {
            let c = CGPoint(x: center.x + ox * grow, y: center.y + oy * grow)
            let r = rad * grow
            let cols = [
                NSColor(calibratedRed: 0.99, green: 0.99, blue: 1.0, alpha: op * alpha).cgColor,
                NSColor(calibratedRed: 0.94, green: 0.96, blue: 0.99, alpha: op * 0.48 * alpha).cgColor,
                NSColor(calibratedRed: 0.94, green: 0.96, blue: 0.99, alpha: 0.0).cgColor
            ] as CFArray
            let locs: [CGFloat] = [0.0, 0.55, 1.0]
            if let grad = CGGradient(colorsSpace: cs, colors: cols, locations: locs) {
                ctx.drawRadialGradient(
                    grad,
                    startCenter: c,
                    startRadius: 0.0,
                    endCenter: c,
                    endRadius: r,
                    options: [.drawsBeforeStartLocation]
                )
            }
        }
        ctx.restoreGState()
    }

    private func drawReachingPaw(in ctx: CGContext, center: CGPoint, scale: CGFloat, alpha: CGFloat, skin: CatSkin) {
        guard alpha > 0.01 else { return }
        ctx.saveGState()
        ctx.setAlpha(alpha)
        ctx.translateBy(x: center.x, y: center.y)
        ctx.rotate(by: -0.18)
        ctx.scaleBy(x: scale, y: scale)

        let furFill: NSColor = (skin == .siamese)
            ? NSColor(calibratedRed: 0.34, green: 0.25, blue: 0.21, alpha: 0.96)
            : NSColor(calibratedRed: 0.24, green: 0.25, blue: 0.28, alpha: 0.96)
        let furEdge: NSColor = NSColor(calibratedRed: 0.14, green: 0.12, blue: 0.12, alpha: 0.92)

        // Plump little forearm reaching from bottom
        let armRect = CGRect(x: -22.0, y: -120.0, width: 44.0, height: 122.0)
        let armR = min(22.0, min(armRect.width, armRect.height) * 0.48)
        let armPath = CGPath(roundedRect: armRect, cornerWidth: armR, cornerHeight: armR, transform: nil)
        ctx.addPath(armPath)
        ctx.setFillColor(furFill.cgColor)
        ctx.fillPath()
        ctx.addPath(armPath)
        ctx.setStrokeColor(furEdge.cgColor)
        ctx.setLineWidth(3.0)
        ctx.strokePath()

        // Cute rounded paw cap facing the glass
        let pawRect = CGRect(x: -27.0, y: -22.0, width: 54.0, height: 48.0)
        ctx.setFillColor(furFill.cgColor)
        ctx.fillEllipse(in: pawRect)
        ctx.setStrokeColor(furEdge.cgColor)
        ctx.setLineWidth(3.0)
        ctx.strokeEllipse(in: pawRect)

        // Pressed-pink toe beans peeking directly against the glass
        let beanFill = NSColor(calibratedRed: 0.97, green: 0.66, blue: 0.72, alpha: 0.92).cgColor
        ctx.setFillColor(beanFill)
        ctx.fillEllipse(in: CGRect(x: -11.5, y: -12.0, width: 23.0, height: 17.0))
        let toes: [(CGFloat, CGFloat, CGFloat, CGFloat)] = [
            (-16.0, 6.0, 8.5, 10.5),
            (-6.5, 13.0, 8.5, 11.0),
            (4.5, 13.0, 8.5, 11.0),
            (13.5, 6.0, 8.5, 10.5)
        ]
        for (tx, ty, tw, th) in toes {
            ctx.fillEllipse(in: CGRect(x: tx - tw * 0.5, y: ty - th * 0.5, width: tw, height: th))
        }
        ctx.restoreGState()
    }

    private func drawPinkPawPrint(in ctx: CGContext, center: CGPoint, stampAge: CGFloat, alpha: CGFloat) {
        guard alpha > 0.01 else { return }
        ctx.saveGState()
        ctx.translateBy(x: center.x, y: center.y)
        ctx.rotate(by: -0.18)

        // Subtle slap ripple ring on glass during first 0.28s
        if stampAge < 0.28 {
            let ru = stampAge / 0.28
            let r = 20.0 + ru * 34.0
            ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.80, blue: 0.84, alpha: (1.0 - ru) * 0.62).cgColor)
            ctx.setLineWidth(2.4 * (1.0 - ru * 0.5))
            ctx.strokeEllipse(in: CGRect(x: -r, y: -r, width: r * 2.0, height: r * 2.0))
        }

        // Misty halo under the pink paw print
        let cs = CGColorSpaceCreateDeviceRGB()
        let haloCols = [
            NSColor(calibratedRed: 1.0, green: 0.88, blue: 0.90, alpha: 0.42 * alpha).cgColor,
            NSColor(calibratedRed: 1.0, green: 0.92, blue: 0.94, alpha: 0.0).cgColor
        ] as CFArray
        let haloLocs: [CGFloat] = [0.0, 1.0]
        if let grad = CGGradient(colorsSpace: cs, colors: haloCols, locations: haloLocs) {
            ctx.drawRadialGradient(
                grad,
                startCenter: .zero,
                startRadius: 4.0,
                endCenter: .zero,
                endRadius: 38.0,
                options: [.drawsBeforeStartLocation]
            )
        }

        // 1 plump central metacarpal pad + 4 soft plum/sakura toe pads
        let beanOuter = NSColor(calibratedRed: 0.96, green: 0.58, blue: 0.66, alpha: 0.42 * alpha).cgColor
        let beanCore = NSColor(calibratedRed: 0.98, green: 0.66, blue: 0.73, alpha: 0.78 * alpha).cgColor
        let beanHighlight = NSColor(calibratedRed: 1.0, green: 0.88, blue: 0.91, alpha: 0.48 * alpha).cgColor

        func drawPad(x: CGFloat, y: CGFloat, w: CGFloat, h: CGFloat, rot: CGFloat) {
            ctx.saveGState()
            ctx.translateBy(x: x, y: y)
            ctx.rotate(by: rot)
            ctx.setFillColor(beanOuter)
            ctx.fillEllipse(in: CGRect(x: -w * 0.62, y: -h * 0.62, width: w * 1.24, height: h * 1.24))
            ctx.setFillColor(beanCore)
            ctx.fillEllipse(in: CGRect(x: -w * 0.5, y: -h * 0.5, width: w, height: h))
            ctx.setFillColor(beanHighlight)
            ctx.fillEllipse(in: CGRect(x: -w * 0.24, y: h * 0.06, width: w * 0.36, height: h * 0.26))
            ctx.restoreGState()
        }

        // Central palm pad (softly wider heart/bean silhouette)
        drawPad(x: 0.0, y: -7.5, w: 26.0, h: 19.5, rot: 0.0)
        // 4 curved plum-blossom toe beans
        drawPad(x: -17.0, y: 7.0, w: 10.2, h: 12.6, rot: 0.36)
        drawPad(x: -6.4, y: 15.2, w: 10.4, h: 13.4, rot: 0.12)
        drawPad(x: 6.4, y: 15.2, w: 10.4, h: 13.4, rot: -0.12)
        drawPad(x: 17.0, y: 7.0, w: 10.2, h: 12.6, rot: -0.36)

        ctx.restoreGState()
    }
}

final class ScreenGlassController {
    private let panel: NSPanel
    private let view: ScreenGlassView
    private let renderer = CatSdfRenderer()
    private var portraitCache: [String: CGImage] = [:]

    static let panelSize: CGFloat = 340.0
    static let totalDuration: CGFloat = 3.85
    static let restoreCatTime: CGFloat = 2.65

    private(set) var isActive: Bool = false
    private(set) var activeCatSlot: Int = -1
    private var elapsed: CGFloat = 0
    private var didFireRestore: Bool = false
    private var didFirePawSlap: Bool = false
    var onCatRestored: ((Int) -> Void)?
    var onPawSlapped: (() -> Void)?
    var onEnded: (() -> Void)?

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

        let v = ScreenGlassView(frame: NSRect(x: 0, y: 0, width: Self.panelSize, height: Self.panelSize))
        p.contentView = v
        self.panel = p
        self.view = v
    }

    @discardableResult
    func start(
        catSlot: Int,
        skin: CatSkin,
        accessory: CatAccessory,
        customSkin: CustomSkinPack?,
        screen: NSScreen
    ) -> Bool {
        let vis = screen.visibleFrame
        let px = round(vis.midX - Self.panelSize * 0.5 + CGFloat.random(in: -38.0...38.0))
        let py = round(vis.minY - 6.0)
        panel.setFrameOrigin(NSPoint(x: px, y: py))

        view.portrait = getOrBakePortrait(skin: skin, accessory: accessory, customSkin: customSkin)
        view.skin = skin
        view.isDarkFur = (skin == .darkTabby)
        view.elapsed = 0
        view.active = true
        view.needsDisplay = true

        elapsed = 0
        didFireRestore = false
        didFirePawSlap = false
        activeCatSlot = catSlot
        isActive = true
        panel.orderFrontRegardless()
        return true
    }

    func update(dt: CGFloat) {
        guard isActive else { return }
        elapsed += dt
        view.elapsed = elapsed
        view.needsDisplay = true

        if !didFirePawSlap && elapsed >= 0.68 {
            didFirePawSlap = true
            onPawSlapped?()
        }

        if !didFireRestore && elapsed >= Self.restoreCatTime {
            didFireRestore = true
            let slot = activeCatSlot
            onCatRestored?(slot)
        }

        if elapsed >= Self.totalDuration {
            hideImmediate()
        }
    }

    func cancelImmediate() {
        let wasActive = isActive
        let wasSlot = activeCatSlot
        let needRestore = isActive && !didFireRestore
        hideImmediate(notifyEnded: false)
        if needRestore && wasSlot >= 0 {
            onCatRestored?(wasSlot)
        }
        if wasActive {
            onEnded?()
        }
    }

    func hideImmediate(notifyEnded: Bool = true) {
        let wasActive = isActive
        isActive = false
        activeCatSlot = -1
        elapsed = 0
        didFireRestore = false
        didFirePawSlap = false
        view.active = false
        view.elapsed = 0
        panel.orderOut(nil)
        if notifyEnded && wasActive {
            onEnded?()
        }
    }

    func orderFront() {
        guard isActive else { return }
        panel.orderFrontRegardless()
    }

    private func getOrBakePortrait(skin: CatSkin, accessory: CatAccessory, customSkin: CustomSkinPack?) -> CGImage? {
        if let custom = customSkin, let frame = custom.fallback?.frames.first {
            return frame
        }
        let key = "\(skin.rawValue)_\(accessory.rawValue)"
        if let hit = portraitCache[key] {
            return hit
        }

        let size = 220
        let cs = CGColorSpaceCreateDeviceRGB()
        guard let ctx = CGContext(
            data: nil,
            width: size,
            height: size,
            bitsPerComponent: 8,
            bytesPerRow: size * 4,
            space: cs,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return nil
        }

        var pose = CatRig3D.evaluateClip(
            state: .sit,
            stateTime: 0.35,
            globalTime: 0.35,
            walkPhase: 0,
            rollAngleDeg: 0,
            lookX: 0.0,
            lookY: -0.05,
            showMeowBubble: false,
            volumeScalar: 0.5,
            typingHand: 0,
            typingCombo: 0
        )
        // Big curious wide eyes staring right through the screen glass
        pose.headPitch = -0.06
        pose.headYaw = 0.0
        pose.headRoll = 0.0
        pose.eyeOpen = 1.08
        pose.eyeHappy = 0.16
        pose.earLPitch = 0.24
        pose.earRPitch = 0.24
        pose.shadowAlpha = 0.0

        renderer.render(
            in: ctx,
            bounds: CGRect(x: 0, y: 0, width: size, height: size),
            scale: 2.05,
            skin: skin,
            pose: pose,
            baseYawDeg: 0.0,
            showBones: false,
            accessory: accessory
        )
        guard let fullImg = ctx.makeImage() else { return nil }
        portraitCache[key] = fullImg
        return fullImg
    }
}
