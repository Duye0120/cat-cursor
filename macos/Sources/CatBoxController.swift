import Cocoa

// =========================================================================
// Dual-Layer 3D SDF Offline-Baked Cat Bed System ("Cat Bed")
// - Uses CatBedSdfBaker (same blind-box aesthetic, 24-deg camera, interior
//   AO, velvet Fresnel rim, nightWarmth & 3.65pt white sticker outline as
//   CatSdfRenderer.swift — ZERO 2D rounded-rect/wireframe bed drawings!)
// - 4 sculpted 3D skins:
//     CloudCushion / WoodTent / FruitJelly / CatTree
// - Single & Double layouts with calibrated non-overlapping seats
// - backPanel: exact baked 3D alpha-mask hit-test (100% click-through outside)
// - frontPanel: PERMANENTLY ignoresMouseEvents = true foreground occlusion
//   (For CatTree, frontImage ONLY occludes 1F cave & NEVER 2F lookout cat!)
// - Daytime idle strictly 0 redraws; night warm-lamp breathing ~12 FPS
// - AppKit y-up coordinates
// =========================================================================

private final class CatBedGeometry {
    let scale: CGFloat
    let skin: CatBedSkin
    let isDouble: Bool

    let canvasW: CGFloat
    let canvasH: CGFloat
    let bedW: CGFloat
    let frontH: CGFloat
    let bodyTopY: CGFloat   // highest structural point of the bed body (local y-up)
    let baseY: CGFloat      // world origin resting baseline inside canvas (local y-up)
    let leftX: CGFloat
    let rightX: CGFloat
    let centerX: CGFloat
    let frontRimY: CGFloat  // main front entry rim (used for poke paw & head pickup floor)

    // CatTree-specific geometry (matched to CatBedSdfBaker world coords * 0.95 * s)
    let caveCx: CGFloat
    let caveW: CGFloat
    let caveH: CGFloat
    let platCx: CGFloat
    let platW: CGFloat
    let platTopY: CGFloat
    let postCx: CGFloat

    init(scale: CGFloat, skin: CatBedSkin, isDouble: Bool) {
        let s = max(0.50, min(1.50, scale))
        let ws = 0.95 * s
        let cosElev: CGFloat = 0.9135
        self.scale = s
        self.skin = skin
        self.isDouble = isDouble

        let m = CatBedSdfBaker.metrics(skin: skin, isDouble: isDouble, scale: s)
        self.canvasW = m.canvasW
        self.canvasH = m.canvasH
        self.baseY = m.baseY
        self.centerX = m.canvasW * 0.5

        switch skin {
        case .cloudCushion:
            self.bedW = (isDouble ? 180.0 : 124.0) * s
            self.frontH = (isDouble ? 25.0 : 24.0) * s
            self.bodyTopY = self.baseY + (isDouble ? 46.0 : 44.0) * s
            self.caveCx = self.centerX
            self.caveW = 0
            self.caveH = 0
            self.platCx = self.centerX
            self.platW = 0
            self.platTopY = self.baseY + 24.0 * s
            self.postCx = self.centerX
        case .woodTent:
            self.bedW = (isDouble ? 160.0 : 114.0) * s
            self.frontH = 20.0 * s
            self.bodyTopY = self.baseY + (isDouble ? 108.0 : 100.0) * s
            self.caveCx = self.centerX
            self.caveW = 0
            self.caveH = 0
            self.platCx = self.centerX
            self.platW = 0
            self.platTopY = self.baseY + 20.0 * s
            self.postCx = self.centerX
        case .fruitJelly:
            self.bedW = (isDouble ? 158.0 : 110.0) * s
            self.frontH = (isDouble ? 28.0 : 26.0) * s
            self.bodyTopY = self.baseY + (isDouble ? 98.0 : 90.0) * s
            self.caveCx = self.centerX
            self.caveW = 0
            self.caveH = 0
            self.platCx = self.centerX
            self.platW = 0
            self.platTopY = self.baseY + 26.0 * s
            self.postCx = self.centerX
        case .catTree:
            self.bedW = (isDouble ? 160.0 : 118.0) * s
            self.frontH = 38.0 * s
            let cx = self.centerX
            if isDouble {
                self.caveCx = cx - 28.0 * ws
                self.caveW = 80.0 * ws
                self.caveH = 77.0 * ws
                self.postCx = cx + 42.0 * ws
                self.platCx = cx + 28.0 * ws
                self.platW = 80.0 * ws
                self.platTopY = self.baseY + 98.0 * cosElev * ws
            } else {
                self.caveCx = cx
                self.caveW = 78.0 * ws
                self.caveH = 77.0 * ws
                self.postCx = cx - 38.0 * ws
                self.platCx = cx
                self.platW = 84.0 * ws
                self.platTopY = self.baseY + 98.0 * cosElev * ws
            }
            self.bodyTopY = self.platTopY + 12.0 * s
        }

        self.leftX = self.centerX - self.bedW * 0.5
        self.rightX = self.centerX + self.bedW * 0.5
        self.frontRimY = self.baseY + self.frontH
    }

    var maxSlots: Int {
        isDouble ? 2 : 1
    }

    func localSeatPoint(slotIndex: Int) -> CGPoint {
        let s = scale
        let ws = 0.95 * s
        let cosElev: CGFloat = 0.9135
        let sinElev: CGFloat = 0.4067
        let w = CatBedSdfBaker.worldSeat(skin: skin, isDouble: isDouble, slotIndex: slotIndex)
        let projY = (CGFloat(w.y) * cosElev - CGFloat(w.z) * sinElev) * ws
        // CatActor foot plane is located at catY - 32.0 * scale
        return CGPoint(x: centerX + CGFloat(w.x) * ws, y: baseY + projY + 32.0 * s)
    }

    var fallbackHitRect: CGRect {
        let s = scale
        return CGRect(
            x: leftX - 4 * s,
            y: baseY - 2 * s,
            width: bedW + 8 * s,
            height: max(30 * s, bodyTopY - baseY + 10 * s)
        )
    }
}

private struct CatBedAnimState {
    var wobbleX: CGFloat = 0
    var wobbleRot: CGFloat = 0
    var bulgeX: CGFloat = 0
    var bulgeY: CGFloat = 0
    var sinkPress: CGFloat = 0
    var magnetScale: CGFloat = 1.0
    var magnetGlow: CGFloat = 0
    var pokeProgress: CGFloat = 0
    var pokeAngle: CGFloat = 0
    var pokeOriginX: CGFloat = 0
    var pokeOriginY: CGFloat = 0
    var pokeSkin: CatSkin = .siamese
    var nightWarmth: CGFloat = 0
    var lampPhase: CGFloat = 0
}

private func applyBedDeform(_ ctx: CGContext, geom: CatBedGeometry, anim: CatBedAnimState) {
    let pivotX = geom.centerX
    let pivotY = geom.baseY
    ctx.translateBy(x: pivotX + anim.wobbleX, y: pivotY)
    if abs(anim.wobbleRot) > 0.0005 {
        ctx.rotate(by: anim.wobbleRot)
    }
    let sx = (1.0 + anim.bulgeX + anim.sinkPress * 0.025) * anim.magnetScale
    let sy = (1.0 + anim.bulgeY - anim.sinkPress * 0.045) * anim.magnetScale
    if abs(sx - 1.0) > 0.0005 || abs(sy - 1.0) > 0.0005 {
        ctx.scaleBy(x: sx, y: sy)
    }
    ctx.translateBy(x: -pivotX, y: -pivotY)
}

private func safeRoundedRectPath(_ rect: CGRect, rx: CGFloat, ry: CGFloat) -> CGPath {
    let cw = max(0, min(rx, rect.width * 0.48))
    let ch = max(0, min(ry, rect.height * 0.48))
    return CGPath(roundedRect: rect, cornerWidth: cw, cornerHeight: ch, transform: nil)
}

private func drawMagnetHalo(_ ctx: CGContext, geom g: CatBedGeometry, glow: CGFloat, phase: CGFloat) {
    guard glow > 0.01 else { return }
    let s = g.scale
    let pulse: CGFloat = 0.86 + 0.14 * sin(phase * 4.5)
    let alpha = min(1.0, glow) * pulse
    let rx = g.bedW * 0.56 + 14.0 * s
    let ry = (g.skin == .catTree ? 22.0 : 18.0) * s
    let cy = g.baseY + (g.skin == .catTree ? 4.0 : 6.0) * s
    let haloRect = CGRect(x: g.centerX - rx, y: cy - ry, width: rx * 2, height: ry * 2)

    ctx.saveGState()
    let cs = CGColorSpaceCreateDeviceRGB()
    let colors = [
        NSColor(calibratedRed: 1.0, green: 0.90, blue: 0.56, alpha: 0.34 * alpha).cgColor,
        NSColor(calibratedRed: 1.0, green: 0.78, blue: 0.34, alpha: 0.14 * alpha).cgColor,
        NSColor(calibratedRed: 1.0, green: 0.72, blue: 0.28, alpha: 0.0).cgColor
    ] as CFArray
    let center = CGPoint(x: g.centerX, y: cy)
    if let grad = CGGradient(colorsSpace: cs, colors: colors, locations: [0.0, 0.55, 1.0]) {
        ctx.saveGState()
        ctx.translateBy(x: center.x, y: center.y)
        ctx.scaleBy(x: 1.0, y: ry / max(1.0, rx))
        ctx.drawRadialGradient(grad, startCenter: .zero, startRadius: 0, endCenter: .zero, endRadius: rx * 1.15, options: [.drawsBeforeStartLocation])
        ctx.restoreGState()
    }
    ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.86, blue: 0.44, alpha: 0.58 * alpha).cgColor)
    ctx.setLineWidth(max(1.2, 1.8 * s))
    ctx.setLineDash(phase: phase * 10.0, lengths: [6.0 * s, 4.5 * s])
    ctx.strokeEllipse(in: haloRect.insetBy(dx: 5.0 * s, dy: 2.0 * s))
    ctx.restoreGState()
}

private func drawMiniNightLamp(
    _ ctx: CGContext,
    x lx: CGFloat,
    y ly: CGFloat,
    scale s: CGFloat,
    warmth: CGFloat,
    phase: CGFloat
) {
    let nw = max(0, min(1, warmth))
    guard nw > 0.05 else { return }
    let pulse: CGFloat = 0.88 + 0.12 * sin(phase * 1.9)
    let bulbCenter = CGPoint(x: lx, y: ly + 15.5 * s)

    ctx.saveGState()
    let glowR = 22.0 * s * (0.94 + 0.06 * pulse)
    let cs = CGColorSpaceCreateDeviceRGB()
    let glowColors = [
        NSColor(calibratedRed: 1.0, green: 0.90, blue: 0.58, alpha: 0.34 * nw * pulse).cgColor,
        NSColor(calibratedRed: 1.0, green: 0.78, blue: 0.36, alpha: 0.14 * nw * pulse).cgColor,
        NSColor(calibratedRed: 1.0, green: 0.70, blue: 0.28, alpha: 0.0).cgColor
    ] as CFArray
    if let grad = CGGradient(colorsSpace: cs, colors: glowColors, locations: [0.0, 0.45, 1.0]) {
        ctx.drawRadialGradient(grad, startCenter: bulbCenter, startRadius: 0.0, endCenter: bulbCenter, endRadius: glowR, options: [.drawsBeforeStartLocation])
    }

    ctx.setFillColor(NSColor(calibratedRed: 0.16, green: 0.12, blue: 0.08, alpha: 0.18 * nw).cgColor)
    ctx.fillEllipse(in: CGRect(x: lx - 5.5 * s, y: ly - 1.6 * s, width: 11.0 * s, height: 3.4 * s))

    let basePath = safeRoundedRectPath(CGRect(x: lx - 4.8 * s, y: ly, width: 9.6 * s, height: 3.6 * s), rx: 1.8 * s, ry: 1.8 * s)
    ctx.addPath(basePath)
    ctx.setFillColor(NSColor(calibratedRed: 0.46, green: 0.33, blue: 0.21, alpha: 0.95 * nw).cgColor)
    ctx.fillPath()

    ctx.setStrokeColor(NSColor(calibratedRed: 0.58, green: 0.44, blue: 0.29, alpha: 0.95 * nw).cgColor)
    ctx.setLineWidth(max(1.1, 1.6 * s))
    ctx.move(to: CGPoint(x: lx, y: ly + 3.2 * s))
    ctx.addLine(to: CGPoint(x: lx, y: ly + 11.5 * s))
    ctx.strokePath()

    let domeRect = CGRect(x: lx - 5.8 * s, y: ly + 10.5 * s, width: 11.6 * s, height: 9.2 * s)
    let domePath = safeRoundedRectPath(domeRect, rx: 4.4 * s, ry: 4.4 * s)
    ctx.addPath(domePath)
    ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.95, blue: 0.78, alpha: 0.96 * nw).cgColor)
    ctx.setStrokeColor(NSColor(calibratedRed: 0.78, green: 0.58, blue: 0.30, alpha: 0.72 * nw).cgColor)
    ctx.setLineWidth(max(0.8, 1.0 * s))
    ctx.drawPath(using: .fillStroke)

    let coreR = 2.1 * s * (0.95 + 0.05 * pulse)
    ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.99, blue: 0.90, alpha: 0.96 * nw).cgColor)
    ctx.fillEllipse(in: CGRect(x: bulbCenter.x - coreR, y: bulbCenter.y - coreR - 0.8 * s, width: coreR * 2, height: coreR * 2))
    ctx.restoreGState()
}

private func drawTentNightGlow(_ ctx: CGContext, geom g: CatBedGeometry, warmth: CGFloat, phase: CGFloat) {
    let nw = max(0, min(1, warmth))
    guard nw > 0.05 else { return }
    let s = g.scale
    let pulse: CGFloat = 0.88 + 0.12 * sin(phase * 1.9)
    let bulbPt = CGPoint(x: g.centerX, y: g.baseY + (g.isDouble ? 56.0 : 53.0) * s)

    ctx.saveGState()
    let cs = CGColorSpaceCreateDeviceRGB()
    let glowCols = [
        NSColor(calibratedRed: 1.0, green: 0.90, blue: 0.56, alpha: 0.36 * nw * pulse).cgColor,
        NSColor(calibratedRed: 1.0, green: 0.74, blue: 0.32, alpha: 0.14 * nw * pulse).cgColor,
        NSColor(calibratedRed: 1.0, green: 0.68, blue: 0.24, alpha: 0.0).cgColor
    ] as CFArray
    if let grad = CGGradient(colorsSpace: cs, colors: glowCols, locations: [0.0, 0.45, 1.0]) {
        ctx.drawRadialGradient(grad, startCenter: bulbPt, startRadius: 0, endCenter: bulbPt, endRadius: 34 * s * (0.95 + 0.05 * pulse), options: [.drawsBeforeStartLocation])
    }
    let br = 2.6 * s * (0.94 + 0.06 * pulse)
    ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.98, blue: 0.86, alpha: 0.92 * nw).cgColor)
    ctx.fillEllipse(in: CGRect(x: bulbPt.x - br, y: bulbPt.y - br, width: br * 2, height: br * 2))
    ctx.restoreGState()
}

private final class CatBedBackView: NSView {
    var geom: CatBedGeometry = CatBedGeometry(scale: 0.78, skin: .cloudCushion, isDouble: false)
    var bakedBed: BakedCatBed?
    var anim: CatBedAnimState = CatBedAnimState()
    var hitInteractive: Bool = true
    var onMouseDownAt: ((NSPoint) -> Void)?
    var onMouseDraggedTo: ((NSPoint) -> Void)?
    var onMouseUpAt: ((NSPoint, Int) -> Void)?
    var onRightClickAt: ((NSPoint) -> Void)?
    var onBuildContextMenu: (() -> NSMenu?)?

    override var isOpaque: Bool { false }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func hitTest(_ point: NSPoint) -> NSView? {
        guard hitInteractive, !isHidden else { return nil }
        let local = convert(point, from: superview)
        if let baked = bakedBed {
            return baked.containsOpaque(localPoint: local, padPx: 2) ? self : nil
        }
        return geom.fallbackHitRect.contains(local) ? self : nil
    }

    override func mouseDown(with event: NSEvent) {
        onMouseDownAt?(NSEvent.mouseLocation)
    }

    override func mouseDragged(with event: NSEvent) {
        onMouseDraggedTo?(NSEvent.mouseLocation)
    }

    override func mouseUp(with event: NSEvent) {
        onMouseUpAt?(NSEvent.mouseLocation, event.clickCount)
    }

    override func rightMouseDown(with event: NSEvent) {
        onRightClickAt?(NSEvent.mouseLocation)
    }

    override func menu(for event: NSEvent) -> NSMenu? {
        return onBuildContextMenu?()
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)
        ctx.interpolationQuality = .high

        let g = geom

        // Soft warm magnetic drop halo ring underneath the bed
        if anim.magnetGlow > 0.01 {
            drawMagnetHalo(ctx, geom: g, glow: anim.magnetGlow, phase: anim.lampPhase)
        }

        ctx.saveGState()
        applyBedDeform(ctx, geom: g, anim: anim)

        if let baked = bakedBed, let backImg = baked.backImage {
            ctx.draw(backImg, in: bounds)
        }

        // Subtle warm pulsing fairy-bead glow inside woodTent cavity at night
        if g.skin == .woodTent && anim.nightWarmth > 0.05 {
            drawTentNightGlow(ctx, geom: g, warmth: anim.nightWarmth, phase: anim.lampPhase)
        }

        ctx.restoreGState()
    }
}

private final class CatBedFrontView: NSView {
    var geom: CatBedGeometry = CatBedGeometry(scale: 0.78, skin: .cloudCushion, isDouble: false)
    var bakedBed: BakedCatBed?
    var anim: CatBedAnimState = CatBedAnimState()

    override var isOpaque: Bool { false }

    override func hitTest(_ point: NSPoint) -> NSView? {
        return nil // Permanently 100% click-through!
    }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)
        ctx.interpolationQuality = .high

        let g = geom
        let s = g.scale

        ctx.saveGState()
        applyBedDeform(ctx, geom: g, anim: anim)

        if let baked = bakedBed, let frontImg = baked.frontImage {
            ctx.draw(frontImg, in: bounds)
        }

        // Quick poke lightning paw animation
        if anim.pokeProgress > 0.005 {
            drawPokeLightningPaw(ctx, geom: g, anim: anim)
        }

        ctx.restoreGState()

        // Mini cozy night-lamp beside the bed (woodTent uses its glowing inner arch!)
        if anim.nightWarmth > 0.05 && g.skin != .woodTent {
            let lampX = min(g.canvasW - 18.0 * s, g.rightX + 14.0 * s)
            drawMiniNightLamp(ctx, x: lampX, y: g.baseY + 2.5 * s, scale: s, warmth: anim.nightWarmth, phase: anim.lampPhase)
        }
    }

    private func drawPokeLightningPaw(_ ctx: CGContext, geom g: CatBedGeometry, anim: CatBedAnimState) {
        let s = g.scale
        let u = max(0, min(1, anim.pokeProgress))
        let extend: CGFloat
        if u < 0.30 {
            let t = u / 0.30
            extend = 1.0 - pow(1.0 - t, 3.0)
        } else if u < 0.55 {
            extend = 1.0
        } else {
            let t = (u - 0.55) / 0.45
            extend = max(0.0, 1.0 - t * t)
        }
        guard extend > 0.02 else { return }

        let furColor: NSColor
        let outlineColor = NSColor(calibratedRed: 0.22, green: 0.16, blue: 0.14, alpha: 0.90)
        switch anim.pokeSkin {
        case .siamese:
            furColor = NSColor(calibratedRed: 0.38, green: 0.28, blue: 0.22, alpha: 1.0)
        case .darkTabby:
            furColor = NSColor(calibratedRed: 0.26, green: 0.27, blue: 0.30, alpha: 1.0)
        }
        let pinkPad = NSColor(calibratedRed: 0.96, green: 0.64, blue: 0.68, alpha: 1.0)

        ctx.saveGState()
        ctx.translateBy(x: anim.pokeOriginX, y: anim.pokeOriginY)
        ctx.rotate(by: anim.pokeAngle - .pi * 0.5)

        let reach = extend * 38.0 * s
        let armW = 14.0 * s
        let haloRect = CGRect(x: -armW * 0.5 - 2.2 * s, y: -4.0 * s, width: armW + 4.4 * s, height: reach + 10.0 * s)
        let haloR = armW * 0.5 + 2.2 * s
        let haloPath = safeRoundedRectPath(haloRect, rx: haloR, ry: haloR)
        ctx.addPath(haloPath)
        ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.94).cgColor)
        ctx.fillPath()

        let armRect = CGRect(x: -armW * 0.5, y: -2.0 * s, width: armW, height: reach + 6.0 * s)
        let armPath = safeRoundedRectPath(armRect, rx: armW * 0.5, ry: armW * 0.5)
        ctx.addPath(armPath)
        ctx.setFillColor(furColor.cgColor)
        ctx.setStrokeColor(outlineColor.cgColor)
        ctx.setLineWidth(max(1.0, 1.2 * s))
        ctx.drawPath(using: .fillStroke)

        let tipY = reach - 2.0 * s
        ctx.setFillColor(pinkPad.cgColor)
        ctx.fillEllipse(in: CGRect(x: -3.2 * s, y: tipY - 3.6 * s, width: 6.4 * s, height: 4.8 * s))
        let tr = 1.45 * s
        ctx.fillEllipse(in: CGRect(x: -3.9 * s - tr, y: tipY + 1.4 * s - tr, width: tr * 2, height: tr * 2))
        ctx.fillEllipse(in: CGRect(x: -tr, y: tipY + 2.8 * s - tr, width: tr * 2, height: tr * 2))
        ctx.fillEllipse(in: CGRect(x: 3.9 * s - tr, y: tipY + 1.4 * s - tr, width: tr * 2, height: tr * 2))

        if u > 0.25 && u < 0.62 {
            let alpha = sin(((u - 0.25) / 0.37) * .pi) * 0.85
            ctx.setStrokeColor(NSColor(calibratedRed: 0.95, green: 0.66, blue: 0.24, alpha: alpha).cgColor)
            ctx.setLineWidth(max(1.1, 1.5 * s))
            ctx.setLineCap(.round)
            for dx: CGFloat in [-1.0, 0.0, 1.0] {
                let x0 = dx * 7.5 * s
                let y0 = reach + 7.5 * s
                ctx.move(to: CGPoint(x: x0, y: y0))
                ctx.addLine(to: CGPoint(x: x0 + dx * 3.5 * s, y: y0 + 5.0 * s))
            }
            ctx.strokePath()
        }

        ctx.restoreGState()
    }
}

final class CatBoxController {
    let backPanel: NSPanel
    let frontPanel: NSPanel
    private let backView: CatBedBackView
    private let frontView: CatBedFrontView

    private(set) var isEnabled: Bool = true
    private(set) var xRatio: CGFloat = 0.80
    private(set) var scale: CGFloat = 0.78
    private(set) var skin: CatBedSkin = .cloudCushion
    private(set) var layout: CatBedLayout = .auto
    private(set) var isDouble: Bool = false
    private(set) var isVisible: Bool = false
    private(set) var isDragging: Bool = false
    private(set) var isMagnetHighlighted: Bool = false

    private(set) var centerWorldX: CGFloat = 0
    private(set) var groundWorldY: CGFloat = 0
    private(set) var rimWorldY: CGFloat = 0
    private(set) var seatWorldY: CGFloat = 0
    private(set) var bedWidthWorld: CGFloat = 116 * 0.78
    private(set) var bedTopWorldY: CGFloat = 0

    var maxSlots: Int { geom.maxSlots }

    var onBoxMoved: (() -> Void)?
    var onBoxDragEnded: ((CGFloat) -> Void)?
    var onBoxClicked: ((NSPoint) -> Void)?
    var onDoubleClickWakeAll: (() -> Void)?
    var onRightClickMenu: ((NSPoint) -> Void)?
    var onBuildContextMenu: (() -> NSMenu?)?

    private var geom: CatBedGeometry = CatBedGeometry(scale: 0.78, skin: .cloudCushion, isDouble: false)
    private var bakedBed: BakedCatBed?
    private var anim: CatBedAnimState = CatBedAnimState()

    private var dragDownMouse: NSPoint = .zero
    private var dragStartCenterX: CGFloat = 0
    private var pointerIsDown: Bool = false

    private var wobbleTimer: CGFloat = 0
    private var wobbleDuration: CGFloat = 0
    private var wobbleStrength: CGFloat = 0
    private var bulgeTimer: CGFloat = 0
    private var bulgeDuration: CGFloat = 0.85
    private var sinkTimer: CGFloat = 0
    private var sinkDuration: CGFloat = 0.36
    private var pokeTimer: CGFloat = 0
    private var pokeDuration: CGFloat = 0.28
    private var isAnimating: Bool = false
    private(set) var nightWarmth: CGFloat = 0
    private var lampPhase: CGFloat = 0
    private var lampRedrawAccum: CGFloat = 0

    init() {
        let g = CatBedGeometry(scale: 0.78, skin: .cloudCushion, isDouble: false)
        self.geom = g
        let initRect = NSRect(x: -1000, y: -1000, width: g.canvasW, height: g.canvasH)

        let bp = NSPanel(
            contentRect: initRect,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        bp.isOpaque = false
        bp.backgroundColor = .clear
        bp.hasShadow = false
        bp.ignoresMouseEvents = false
        bp.level = .statusBar
        bp.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        bp.hidesOnDeactivate = false

        let fp = NSPanel(
            contentRect: initRect,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        fp.isOpaque = false
        fp.backgroundColor = .clear
        fp.hasShadow = false
        fp.ignoresMouseEvents = true // Permanently click-through!
        fp.level = .statusBar
        fp.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .ignoresCycle]
        fp.hidesOnDeactivate = false

        let bv = CatBedBackView(frame: NSRect(x: 0, y: 0, width: g.canvasW, height: g.canvasH))
        bv.geom = g
        let fv = CatBedFrontView(frame: NSRect(x: 0, y: 0, width: g.canvasW, height: g.canvasH))
        fv.geom = g

        bp.contentView = bv
        fp.contentView = fv

        self.backPanel = bp
        self.frontPanel = fp
        self.backView = bv
        self.frontView = fv

        bv.onMouseDownAt = { [weak self] pt in self?.handleMouseDown(at: pt) }
        bv.onMouseDraggedTo = { [weak self] pt in self?.handleMouseDragged(to: pt) }
        bv.onMouseUpAt = { [weak self] pt, clicks in self?.handleMouseUp(at: pt, clickCount: clicks) }
        bv.onRightClickAt = { [weak self] pt in self?.onRightClickMenu?(pt) }
        bv.onBuildContextMenu = { [weak self] in self?.onBuildContextMenu?() }
    }

    private func ensureBakedBed() {
        let nightOn = nightWarmth > 0.05
        let bucket = Int((max(0.50, min(1.50, scale)) * 20.0).rounded())
        if let current = bakedBed,
           current.skin == skin,
           current.isDouble == isDouble,
           current.scaleBucket == bucket,
           current.nightLampOn == nightOn {
            return
        }
        let baked = CatBedSdfBaker.getBaked(skin: skin, isDouble: isDouble, scale: scale, nightLampOn: nightOn)
        bakedBed = baked
        backView.bakedBed = baked
        frontView.bakedBed = baked
    }

    func configure(
        enabled: Bool,
        xRatio: CGFloat,
        scale: CGFloat,
        skin: CatBedSkin,
        layout: CatBedLayout,
        dualCatEnabled: Bool,
        pawSkin: CatSkin,
        hostHidden: Bool,
        interactiveBlocked: Bool
    ) {
        let clampedRatio = max(0.04, min(0.96, xRatio))
        let clampedScale = max(0.50, min(1.50, scale))
        let resolvedDouble = (layout == .double) || (layout == .auto && dualCatEnabled)

        let scaleChanged = abs(self.scale - clampedScale) > 0.001
        let ratioChanged = abs(self.xRatio - clampedRatio) > 0.0005
        let skinChanged = (self.skin != skin)
        let doubleChanged = (self.isDouble != resolvedDouble)

        self.isEnabled = enabled
        self.xRatio = clampedRatio
        self.scale = clampedScale
        self.skin = skin
        self.layout = layout
        self.isDouble = resolvedDouble
        self.anim.pokeSkin = pawSkin

        let shouldShow = enabled && !hostHidden
        let allowMouse = shouldShow && !interactiveBlocked
        backView.hitInteractive = allowMouse
        if backPanel.ignoresMouseEvents != !allowMouse {
            backPanel.ignoresMouseEvents = !allowMouse
        }

        if scaleChanged || skinChanged || doubleChanged {
            self.geom = CatBedGeometry(scale: clampedScale, skin: skin, isDouble: resolvedDouble)
            backView.geom = self.geom
            frontView.geom = self.geom
            let newSize = NSSize(width: self.geom.canvasW, height: self.geom.canvasH)
            backPanel.setContentSize(newSize)
            frontPanel.setContentSize(newSize)
            backView.frame = NSRect(origin: .zero, size: newSize)
            frontView.frame = NSRect(origin: .zero, size: newSize)
        }

        if shouldShow {
            let wasHidden = !isVisible
            isVisible = true
            ensureBakedBed()
            if wasHidden || scaleChanged || ratioChanged || skinChanged || doubleChanged {
                refreshPlacement()
                syncViewsAndRedraw()
            }
        } else {
            hideImmediate()
        }
    }

    func setInteractiveBlocked(_ blocked: Bool) {
        let allowMouse = isVisible && isEnabled && !blocked
        backView.hitInteractive = allowMouse
        if backPanel.ignoresMouseEvents != !allowMouse {
            backPanel.ignoresMouseEvents = !allowMouse
        }
    }

    func setMagnetHighlight(_ active: Bool) {
        guard isMagnetHighlighted != active else { return }
        isMagnetHighlighted = active
        if active {
            lampRedrawAccum = 0
        }
        if isVisible {
            syncViewsAndRedraw()
        }
    }

    func slotSeat(slotIndex: Int) -> NSPoint {
        let local = geom.localSeatPoint(slotIndex: slotIndex)
        let origin = backPanel.frame.origin
        return NSPoint(x: origin.x + local.x, y: origin.y + local.y)
    }

    func pickDropSlot(dropPoint: NSPoint, occupiedSlots: Set<Int>) -> Int? {
        var freeSlots: [Int] = []
        for idx in 0..<maxSlots {
            if !occupiedSlots.contains(idx) {
                freeSlots.append(idx)
            }
        }
        guard !freeSlots.isEmpty else { return nil }
        if freeSlots.count == 1 { return freeSlots[0] }

        if skin == .catTree {
            let highY = slotSeat(slotIndex: 0).y
            let lowY = slotSeat(slotIndex: 1).y
            let midY = (highY + lowY) * 0.5
            return (dropPoint.y >= midY) ? 0 : 1
        }

        var bestSlot = freeSlots[0]
        var bestDist = abs(dropPoint.x - slotSeat(slotIndex: bestSlot).x)
        for idx in freeSlots.dropFirst() {
            let d = abs(dropPoint.x - slotSeat(slotIndex: idx).x)
            if d < bestDist {
                bestDist = d
                bestSlot = idx
            }
        }
        return bestSlot
    }

    private func primaryVisibleFrame() -> NSRect {
        let scr = NSScreen.screens.first(where: { $0.frame.origin == .zero })
            ?? NSScreen.main
            ?? NSScreen.screens.first
        return scr?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
    }

    func refreshPlacement(forScreen screen: NSScreen? = nil) {
        let vis = screen?.visibleFrame ?? primaryVisibleFrame()
        let g = geom
        let bedHalfW = g.bedW * 0.5 + 10.0 * g.scale
        let minCx = vis.minX + bedHalfW
        let maxCx = max(minCx, vis.maxX - bedHalfW)
        let rawCx = vis.minX + vis.width * xRatio
        let cx = max(minCx, min(maxCx, rawCx))
        let ox = round(cx - g.centerX)
        let oy = round(vis.minY - g.baseY + 2.0 * g.scale)
        let origin = NSPoint(x: ox, y: oy)

        if backPanel.frame.origin != origin {
            backPanel.setFrameOrigin(origin)
        }
        if frontPanel.frame.origin != origin {
            frontPanel.setFrameOrigin(origin)
        }

        centerWorldX = ox + g.centerX
        groundWorldY = oy + g.baseY
        rimWorldY = oy + g.frontRimY
        bedWidthWorld = g.bedW
        bedTopWorldY = oy + g.bodyTopY
        seatWorldY = oy + g.localSeatPoint(slotIndex: 0).y
    }

    func hideImmediate() {
        isVisible = false
        pointerIsDown = false
        isDragging = false
        isMagnetHighlighted = false
        wobbleTimer = 0
        wobbleDuration = 0
        bulgeTimer = 0
        sinkTimer = 0
        pokeTimer = 0
        isAnimating = false
        lampRedrawAccum = 0
        anim.wobbleX = 0
        anim.wobbleRot = 0
        anim.bulgeX = 0
        anim.bulgeY = 0
        anim.sinkPress = 0
        anim.magnetScale = 1.0
        anim.magnetGlow = 0
        anim.pokeProgress = 0
        backPanel.orderOut(nil)
        frontPanel.orderOut(nil)
    }

    func triggerPokePaw(toward worldPoint: NSPoint, skin: CatSkin, upperPerch: Bool = false) {
        anim.pokeSkin = skin
        let useUpper = (self.skin == .catTree) && (!isDouble || upperPerch)
        let originX: CGFloat = useUpper ? geom.platCx : ((self.skin == .catTree && isDouble) ? geom.caveCx : geom.centerX)
        let originY: CGFloat = useUpper ? (geom.platTopY - 2.0 * scale) : (geom.frontRimY - 2.0 * scale)
        anim.pokeOriginX = originX
        anim.pokeOriginY = originY

        let worldOriginX = backPanel.frame.origin.x + originX
        let worldOriginY = backPanel.frame.origin.y + originY
        let dx = worldPoint.x - worldOriginX
        let dy = max(8.0, worldPoint.y - worldOriginY)
        let ang = atan2(dy, dx)
        anim.pokeAngle = max(.pi * 0.16, min(.pi * 0.84, ang))
        pokeTimer = pokeDuration
        anim.pokeProgress = 0.01
        wobbleDuration = 0.42
        wobbleTimer = 0.42
        wobbleStrength = 1.0
        isAnimating = true
        syncViewsAndRedraw()
    }

    func triggerEmptyWobble() {
        wobbleDuration = 0.56
        wobbleTimer = 0.56
        wobbleStrength = 0.82
        isAnimating = true
        syncViewsAndRedraw()
    }

    func triggerSqueezeBulge() {
        sinkDuration = 0.36
        sinkTimer = 0.36
        bulgeDuration = 0.72
        bulgeTimer = 0.72
        wobbleDuration = 0.58
        wobbleTimer = 0.58
        wobbleStrength = 0.95
        isAnimating = true
        syncViewsAndRedraw()
    }

    func setNightWarmth(_ warmth: CGFloat) {
        let w = max(0, min(1, warmth))
        let crossedThreshold = (nightWarmth <= 0.05 && w > 0.05) || (nightWarmth > 0.05 && w <= 0.05)
        let changed = abs(w - nightWarmth) > 0.008 || crossedThreshold
        nightWarmth = w
        anim.nightWarmth = w
        if w <= 0.01 {
            lampRedrawAccum = 0
        }
        if isVisible && changed {
            ensureBakedBed()
            backView.anim = anim
            frontView.anim = anim
            if crossedThreshold || skin == .woodTent || skin == .catTree {
                backView.needsDisplay = true
            }
            frontView.needsDisplay = true
        }
    }

    func update(dt: CGFloat) {
        guard isVisible else { return }

        let targetMagScale: CGFloat = isMagnetHighlighted ? 1.05 : 1.0
        let targetMagGlow: CGFloat = isMagnetHighlighted ? 1.0 : 0.0
        let magBlend = 1.0 - exp(-14.0 * dt)
        let prevMagScale = anim.magnetScale
        let prevMagGlow = anim.magnetGlow
        anim.magnetScale += (targetMagScale - anim.magnetScale) * magBlend
        anim.magnetGlow += (targetMagGlow - anim.magnetGlow) * magBlend
        if abs(anim.magnetScale - targetMagScale) < 0.001 { anim.magnetScale = targetMagScale }
        if abs(anim.magnetGlow - targetMagGlow) < 0.005 { anim.magnetGlow = targetMagGlow }
        let magnetTransitioning = abs(anim.magnetScale - prevMagScale) > 0.0005 || abs(anim.magnetGlow - prevMagGlow) > 0.002

        let lampActive = (nightWarmth > 0.05) || isMagnetHighlighted
        if lampActive {
            lampPhase += dt
        }

        // Daytime idle strictly 0 redraws!
        guard isAnimating || magnetTransitioning else {
            if lampActive {
                lampRedrawAccum += dt
                if lampRedrawAccum >= 0.085 {
                    lampRedrawAccum = 0
                    anim.lampPhase = lampPhase
                    backView.anim = anim
                    frontView.anim = anim
                    if isMagnetHighlighted || skin == .woodTent {
                        backView.needsDisplay = true
                    }
                    if nightWarmth > 0.05 && skin != .woodTent {
                        frontView.needsDisplay = true
                    }
                }
            }
            return
        }

        anim.lampPhase = lampPhase

        var stillActive = false

        if sinkTimer > 0 {
            sinkTimer = max(0, sinkTimer - dt)
            let p = 1.0 - (sinkTimer / max(0.001, sinkDuration))
            anim.sinkPress = sin(p * .pi)
            stillActive = stillActive || (sinkTimer > 0)
        } else {
            anim.sinkPress = 0
        }

        if wobbleTimer > 0 {
            wobbleTimer = max(0, wobbleTimer - dt)
            let dur = max(0.001, wobbleDuration)
            let elapsed = dur - wobbleTimer
            let decay = pow(wobbleTimer / dur, 1.45)
            anim.wobbleX = sin(elapsed * 32.0) * 3.8 * scale * wobbleStrength * decay
            anim.wobbleRot = sin(elapsed * 26.0) * 0.048 * wobbleStrength * decay
            stillActive = stillActive || (wobbleTimer > 0)
        } else {
            anim.wobbleX = 0
            anim.wobbleRot = 0
        }

        if bulgeTimer > 0 {
            bulgeTimer = max(0, bulgeTimer - dt)
            let dur = max(0.001, bulgeDuration)
            let elapsed = dur - bulgeTimer
            let decay = pow(bulgeTimer / dur, 1.2)
            let pulse = abs(sin(elapsed * 16.0))
            anim.bulgeX = (0.08 + 0.06 * pulse) * decay
            anim.bulgeY = -(0.06 + 0.04 * pulse) * decay
            stillActive = stillActive || (bulgeTimer > 0)
        } else {
            anim.bulgeX = 0
            anim.bulgeY = 0
        }

        if pokeTimer > 0 {
            pokeTimer = max(0, pokeTimer - dt)
            let u = 1.0 - (pokeTimer / max(0.001, pokeDuration))
            anim.pokeProgress = (pokeTimer > 0) ? u : 0
            stillActive = stillActive || (pokeTimer > 0)
        } else {
            anim.pokeProgress = 0
        }

        isAnimating = stillActive
        syncViewsAndRedraw()
    }

    private func syncViewsAndRedraw() {
        ensureBakedBed()
        backView.anim = anim
        frontView.anim = anim
        backView.needsDisplay = true
        frontView.needsDisplay = true
    }

    private func handleMouseDown(at pt: NSPoint) {
        guard isVisible, isEnabled else { return }
        pointerIsDown = true
        isDragging = false
        dragDownMouse = pt
        dragStartCenterX = centerWorldX
    }

    private func handleMouseDragged(to pt: NSPoint) {
        guard pointerIsDown else { return }
        let dx = pt.x - dragDownMouse.x
        let dy = pt.y - dragDownMouse.y
        if !isDragging && hypot(dx, dy) > 6.0 {
            isDragging = true
        }
        guard isDragging else { return }

        let vis = primaryVisibleFrame()
        let rawRatio = (dragStartCenterX + dx - vis.minX) / max(1.0, vis.width)
        xRatio = max(0.04, min(0.96, rawRatio))
        refreshPlacement()
        onBoxMoved?()
    }

    private func handleMouseUp(at pt: NSPoint, clickCount: Int) {
        guard pointerIsDown else { return }
        pointerIsDown = false
        if isDragging {
            isDragging = false
            onBoxDragEnded?(xRatio)
        } else if clickCount >= 2 {
            onDoubleClickWakeAll?()
        } else {
            onBoxClicked?(pt)
        }
    }

    // Called ONLY on state transitions (never per-frame!) to maintain crisp sandwich Z-order:
    //   backPanel < recessedInBedCats < frontPanel < upperLookoutCat(CatTree slot 0) & freeCats
    func ensureZOrder(cats: [CatActor], topCat: CatActor?, treatOrLaserActive: Bool) {
        guard isVisible, isEnabled else { return }
        let visibleCats = cats.filter { $0.isVisible }

        if treatOrLaserActive {
            backPanel.orderFrontRegardless()
            frontPanel.order(.above, relativeTo: backPanel.windowNumber)
            for c in visibleCats {
                c.panel.order(.above, relativeTo: frontPanel.windowNumber)
            }
            return
        }

        // For CatTree, slot 0 is the elevated 2F lookout platform -> stays ABOVE frontPanel!
        let recessedCats = visibleCats.filter {
            let inBed = ($0.boxPhase == 2 || $0.boxPhase == 3)
            return inBed && !(skin == .catTree && $0.boxSlotIndex == 0)
        }
        let upperCats = visibleCats.filter {
            let inBed = ($0.boxPhase == 2 || $0.boxPhase == 3)
            return !inBed || (skin == .catTree && $0.boxSlotIndex == 0)
        }

        backPanel.orderFrontRegardless()
        var anchorWinNum = backPanel.windowNumber

        if !recessedCats.isEmpty {
            let orderedRecessed = recessedCats.sorted { a, b in
                if topCat === a { return false }
                if topCat === b { return true }
                return a.slotIndex < b.slotIndex
            }
            for c in orderedRecessed {
                c.panel.order(.above, relativeTo: anchorWinNum)
                anchorWinNum = c.panel.windowNumber
            }
        }

        frontPanel.order(.above, relativeTo: anchorWinNum)
        anchorWinNum = frontPanel.windowNumber

        if !upperCats.isEmpty {
            let orderedUpper = upperCats.sorted { a, b in
                if topCat === a { return false }
                if topCat === b { return true }
                return a.slotIndex < b.slotIndex
            }
            for c in orderedUpper {
                c.panel.order(.above, relativeTo: anchorWinNum)
                anchorWinNum = c.panel.windowNumber
            }
        }
    }
}
