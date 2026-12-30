import Cocoa

// =========================================================================
// Minimalist Desktop Micro-Weather Overlay (100% Click-Through, 30fps Cap)
// Modes: off (default) | rain | snow | firefly | auto (2 fireflies at night)
// - Rain: 16 gentle rain streaks; hits cached visible window top bars & floor
//         spawning 0.25s mini splash ripples (ZERO extra IPC!)
// - Snow: 14 soft snowflakes + up to 12 mini plum paw prints (3.0s melt)
// - Firefly: 2~3 softly breathing warm-yellow fireflies in lower corners
// - Hidden/off/paused/fullscreen: orderOut(nil), 0% CPU & 0 redraw
// =========================================================================

private struct WeatherDrop {
    var x: CGFloat
    var y: CGFloat
    var speed: CGFloat
    var lenOrSize: CGFloat
    var driftPhase: CGFloat
    var alpha: CGFloat
}

private struct RainSplash {
    var x: CGFloat
    var y: CGFloat
    var age: CGFloat
    var maxAge: CGFloat
}

private struct SnowPawPrint {
    var x: CGFloat
    var y: CGFloat
    var age: CGFloat
    var maxAge: CGFloat
    var scale: CGFloat
    var rotRad: CGFloat
}

private struct FireflyDot {
    var x: CGFloat
    var y: CGFloat
    var homeX: CGFloat
    var homeY: CGFloat
    var vx: CGFloat
    var vy: CGFloat
    var phase: CGFloat
    var size: CGFloat
}

private final class WeatherOverlayView: NSView {
    var effectiveMode: String = "off"
    var frameOffset: NSPoint = .zero
    var rainDrops: [WeatherDrop] = []
    var splashes: [RainSplash] = []
    var snowFlakes: [WeatherDrop] = []
    var pawPrints: [SnowPawPrint] = []
    var fireflies: [FireflyDot] = []
    var animTime: CGFloat = 0

    override var isOpaque: Bool { false }

    override func hitTest(_ point: NSPoint) -> NSView? {
        return nil
    }

    override func draw(_ dirtyRect: NSRect) {
        guard effectiveMode != "off" else { return }
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)
        ctx.setAllowsAntialiasing(true)
        ctx.setShouldAntialias(true)

        let ox = frameOffset.x
        let oy = frameOffset.y

        if effectiveMode == "rain" {
            ctx.setLineCap(.round)
            for drop in rainDrops {
                let x = drop.x - ox
                let y = drop.y - oy
                let len = drop.lenOrSize
                ctx.setStrokeColor(NSColor(calibratedRed: 0.72, green: 0.85, blue: 0.98, alpha: drop.alpha).cgColor)
                ctx.setLineWidth(1.25)
                ctx.move(to: CGPoint(x: x + len * 0.14, y: y + len))
                ctx.addLine(to: CGPoint(x: x, y: y))
                ctx.strokePath()
            }

            for sp in splashes {
                let u = max(0.0, min(1.0, sp.age / max(0.01, sp.maxAge)))
                let fade = (1.0 - u) * 0.68
                let sx = sp.x - ox
                let sy = sp.y - oy
                let rx = 2.0 + u * 8.5
                let ry = 0.8 + u * 2.4
                ctx.setStrokeColor(NSColor(calibratedRed: 0.80, green: 0.91, blue: 1.0, alpha: fade).cgColor)
                ctx.setLineWidth(max(0.7, 1.2 * (1.0 - u * 0.4)))
                ctx.strokeEllipse(in: CGRect(x: sx - rx, y: sy - ry * 0.5, width: rx * 2.0, height: ry))

                // Two tiny upward splash droplets
                if u < 0.75 {
                    let lift = sin((u / 0.75) * .pi) * 4.5
                    let dSpread = 2.2 + u * 5.0
                    ctx.setFillColor(NSColor(calibratedRed: 0.88, green: 0.95, blue: 1.0, alpha: fade * 0.9).cgColor)
                    ctx.fillEllipse(in: CGRect(x: sx - dSpread - 1.0, y: sy + lift - 1.0, width: 2.0, height: 2.0))
                    ctx.fillEllipse(in: CGRect(x: sx + dSpread - 1.0, y: sy + lift - 1.0, width: 2.0, height: 2.0))
                }
            }
        } else if effectiveMode == "snow" {
            // Melting mini plum snow paw prints
            for pp in pawPrints {
                let u = max(0.0, min(1.0, pp.age / max(0.01, pp.maxAge)))
                let alpha: CGFloat = (u < 0.25) ? 0.58 : max(0.0, 0.58 * (1.0 - (u - 0.25) / 0.75))
                guard alpha > 0.015 else { continue }
                let px = pp.x - ox
                let py = pp.y - oy
                let s = pp.scale
                ctx.saveGState()
                ctx.translateBy(x: px, y: py)
                ctx.rotate(by: pp.rotRad)
                ctx.setFillColor(NSColor(calibratedRed: 0.86, green: 0.92, blue: 0.99, alpha: alpha).cgColor)
                // Central palm pad + 4 tiny toes
                ctx.fillEllipse(in: CGRect(x: -3.2 * s, y: -2.4 * s, width: 6.4 * s, height: 4.5 * s))
                ctx.fillEllipse(in: CGRect(x: -4.8 * s, y: 1.6 * s, width: 2.4 * s, height: 2.8 * s))
                ctx.fillEllipse(in: CGRect(x: -2.0 * s, y: 3.1 * s, width: 2.4 * s, height: 2.9 * s))
                ctx.fillEllipse(in: CGRect(x: 0.6 * s, y: 3.1 * s, width: 2.4 * s, height: 2.9 * s))
                ctx.fillEllipse(in: CGRect(x: 2.6 * s, y: 1.6 * s, width: 2.4 * s, height: 2.8 * s))
                ctx.restoreGState()
            }

            // Gentle semi-transparent snowflakes
            for fl in snowFlakes {
                let x = fl.x - ox
                let y = fl.y - oy
                let r = fl.lenOrSize
                ctx.setFillColor(NSColor(calibratedRed: 0.97, green: 0.985, blue: 1.0, alpha: fl.alpha).cgColor)
                ctx.fillEllipse(in: CGRect(x: x - r, y: y - r, width: r * 2.0, height: r * 2.0))
                ctx.setFillColor(NSColor(calibratedRed: 0.88, green: 0.93, blue: 1.0, alpha: fl.alpha * 0.45).cgColor)
                let hr = r * 1.65
                ctx.fillEllipse(in: CGRect(x: x - hr, y: y - hr, width: hr * 2.0, height: hr * 2.0))
            }
        } else if effectiveMode == "firefly" {
            let cs = CGColorSpaceCreateDeviceRGB()
            for ff in fireflies {
                let breath = 0.45 + 0.55 * (0.5 + 0.5 * sin(animTime * 2.3 + ff.phase))
                let x = ff.x - ox
                let y = ff.y - oy
                let haloR = ff.size * (3.6 + 1.4 * breath)
                let cols = [
                    NSColor(calibratedRed: 1.0, green: 0.95, blue: 0.55, alpha: 0.72 * breath).cgColor,
                    NSColor(calibratedRed: 1.0, green: 0.85, blue: 0.34, alpha: 0.24 * breath).cgColor,
                    NSColor(calibratedRed: 1.0, green: 0.80, blue: 0.25, alpha: 0.0).cgColor
                ] as CFArray
                let locs: [CGFloat] = [0.0, 0.42, 1.0]
                if let grad = CGGradient(colorsSpace: cs, colors: cols, locations: locs) {
                    ctx.drawRadialGradient(
                        grad,
                        startCenter: CGPoint(x: x, y: y),
                        startRadius: 0.0,
                        endCenter: CGPoint(x: x, y: y),
                        endRadius: haloR,
                        options: [.drawsBeforeStartLocation]
                    )
                }
                let coreR = ff.size * 0.65
                ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.99, blue: 0.84, alpha: 0.94 * breath).cgColor)
                ctx.fillEllipse(in: CGRect(x: x - coreR, y: y - coreR, width: coreR * 2.0, height: coreR * 2.0))
            }
        }
    }
}

final class WeatherOverlayController {
    private let panel: NSPanel
    private let view: WeatherOverlayView

    private(set) var effectiveMode: String = "off" // "off" | "rain" | "snow" | "firefly"
    private(set) var isVisible: Bool = false
    private var activeScreenFrame: NSRect = .zero
    private var activeVisFrame: NSRect = .zero
    private var frameAccum: CGFloat = 0
    private var animTime: CGFloat = 0

    private static let rainCount: Int = 16
    private static let snowCount: Int = 14
    private static let maxPawPrints: Int = 12
    private static let targetInterval: CGFloat = 1.0 / 30.0

    init() {
        let p = NSPanel(
            contentRect: NSRect(x: -1000, y: -1000, width: 100, height: 100),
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

        let v = WeatherOverlayView(frame: NSRect(x: 0, y: 0, width: 100, height: 100))
        p.contentView = v
        self.panel = p
        self.view = v
    }

    static func resolveEffectiveMode(setting: String, nightWarmth: Float) -> String {
        switch setting {
        case "rain": return "rain"
        case "snow": return "snow"
        case "firefly": return "firefly"
        case "auto": return (nightWarmth >= 0.85) ? "firefly" : "off"
        default: return "off"
        }
    }

    func hideImmediate() {
        effectiveMode = "off"
        isVisible = false
        frameAccum = 0
        view.effectiveMode = "off"
        view.rainDrops.removeAll()
        view.splashes.removeAll()
        view.snowFlakes.removeAll()
        view.pawPrints.removeAll()
        view.fireflies.removeAll()
        panel.orderOut(nil)
    }

    func refreshScreenGeometry() {
        guard isVisible, let scr = NSScreen.main ?? NSScreen.screens.first else { return }
        if scr.frame != activeScreenFrame || scr.visibleFrame != activeVisFrame {
            activeScreenFrame = scr.frame
            activeVisFrame = scr.visibleFrame
            panel.setFrame(scr.frame, display: false)
            view.frame = NSRect(origin: .zero, size: scr.frame.size)
            view.frameOffset = scr.frame.origin
            seedParticles(mode: effectiveMode, countOverride: nil)
        }
    }

    func addPawPrint(at worldPt: NSPoint, scale: CGFloat) {
        guard effectiveMode == "snow", isVisible else { return }
        // Avoid spamming footprints right on top of the previous one
        if let last = view.pawPrints.last, hypot(last.x - worldPt.x, last.y - worldPt.y) < 16.0 * scale {
            return
        }
        view.pawPrints.append(SnowPawPrint(
            x: worldPt.x,
            y: worldPt.y,
            age: 0,
            maxAge: 3.0,
            scale: max(0.65, min(1.45, scale)),
            rotRad: CGFloat.random(in: -0.22...0.22)
        ))
        if view.pawPrints.count > Self.maxPawPrints {
            view.pawPrints.removeFirst(view.pawPrints.count - Self.maxPawPrints)
        }
    }

    func nearestFirefly(to pt: NSPoint, maxDist: CGFloat) -> NSPoint? {
        guard effectiveMode == "firefly", isVisible, !view.fireflies.isEmpty else { return nil }
        var best: NSPoint? = nil
        var bestD = maxDist
        for ff in view.fireflies {
            let d = hypot(ff.x - pt.x, ff.y - pt.y)
            if d < bestD {
                bestD = d
                best = NSPoint(x: ff.x, y: ff.y)
            }
        }
        return best
    }

    func update(
        dt: CGFloat,
        weatherSetting: String,
        nightWarmth: Float,
        hostHidden: Bool,
        cachedWindows: [VisibleWindowInfo],
        ownPid: pid_t
    ) {
        if hostHidden {
            if isVisible { hideImmediate() }
            return
        }

        let desired = Self.resolveEffectiveMode(setting: weatherSetting, nightWarmth: nightWarmth)
        if desired == "off" {
            if isVisible { hideImmediate() }
            return
        }

        guard let scr = NSScreen.main ?? NSScreen.screens.first else {
            if isVisible { hideImmediate() }
            return
        }

        let desiredFireflyCount = (weatherSetting == "auto") ? 2 : 3
        let modeChanged = (desired != effectiveMode)
        let screenChanged = (scr.frame != activeScreenFrame || scr.visibleFrame != activeVisFrame)

        if modeChanged || screenChanged || !isVisible {
            effectiveMode = desired
            activeScreenFrame = scr.frame
            activeVisFrame = scr.visibleFrame
            panel.setFrame(scr.frame, display: false)
            view.frame = NSRect(origin: .zero, size: scr.frame.size)
            view.frameOffset = scr.frame.origin
            view.effectiveMode = desired
            seedParticles(mode: desired, countOverride: desiredFireflyCount)
            isVisible = true
            frameAccum = 0
            panel.orderFrontRegardless()
            view.needsDisplay = true
        } else if desired == "firefly" && view.fireflies.count != desiredFireflyCount {
            seedParticles(mode: desired, countOverride: desiredFireflyCount)
        }

        // 30fps throttle for ultra-low CPU
        frameAccum += dt
        guard frameAccum >= Self.targetInterval else { return }
        let stepDt = min(0.08, frameAccum)
        frameAccum = 0
        animTime += stepDt
        view.animTime = animTime

        let vis = activeVisFrame
        if effectiveMode == "rain" {
            updateRain(dt: stepDt, vis: vis, cachedWindows: cachedWindows, ownPid: ownPid)
        } else if effectiveMode == "snow" {
            updateSnow(dt: stepDt, vis: vis)
        } else if effectiveMode == "firefly" {
            updateFireflies(dt: stepDt, vis: vis)
        }

        view.needsDisplay = true
    }

    private func seedParticles(mode: String, countOverride: Int?) {
        let vis = activeVisFrame
        view.rainDrops.removeAll()
        view.splashes.removeAll()
        view.snowFlakes.removeAll()
        view.pawPrints.removeAll()
        view.fireflies.removeAll()

        if mode == "rain" {
            for _ in 0..<Self.rainCount {
                view.rainDrops.append(WeatherDrop(
                    x: CGFloat.random(in: vis.minX...vis.maxX),
                    y: CGFloat.random(in: vis.minY...vis.maxY),
                    speed: CGFloat.random(in: 360.0...520.0),
                    lenOrSize: CGFloat.random(in: 13.0...22.0),
                    driftPhase: 0,
                    alpha: CGFloat.random(in: 0.28...0.48)
                ))
            }
        } else if mode == "snow" {
            for _ in 0..<Self.snowCount {
                view.snowFlakes.append(WeatherDrop(
                    x: CGFloat.random(in: vis.minX...vis.maxX),
                    y: CGFloat.random(in: vis.minY...vis.maxY),
                    speed: CGFloat.random(in: 34.0...58.0),
                    lenOrSize: CGFloat.random(in: 2.2...4.0),
                    driftPhase: CGFloat.random(in: 0...(2.0 * .pi)),
                    alpha: CGFloat.random(in: 0.48...0.78)
                ))
            }
        } else if mode == "firefly" {
            let count = max(2, min(3, countOverride ?? 3))
            for i in 0..<count {
                let onLeft = (i % 2 == 0)
                let hx = onLeft
                    ? CGFloat.random(in: (vis.minX + 48)...(vis.minX + max(90, vis.width * 0.28)))
                    : CGFloat.random(in: (vis.maxX - max(90, vis.width * 0.28))...(vis.maxX - 48))
                let hy = CGFloat.random(in: (vis.minY + 34)...(vis.minY + max(80, vis.height * 0.34)))
                view.fireflies.append(FireflyDot(
                    x: hx,
                    y: hy,
                    homeX: hx,
                    homeY: hy,
                    vx: CGFloat.random(in: -14.0...14.0),
                    vy: CGFloat.random(in: -10.0...10.0),
                    phase: CGFloat.random(in: 0...(2.0 * .pi)),
                    size: CGFloat.random(in: 2.8...3.8)
                ))
            }
        }
    }

    private func updateRain(dt: CGFloat, vis: NSRect, cachedWindows: [VisibleWindowInfo], ownPid: pid_t) {
        let visArea = max(1.0, vis.width * vis.height)
        for i in 0..<view.rainDrops.count {
            let prevY = view.rainDrops[i].y
            let spd = view.rainDrops[i].speed
            let nx = view.rainDrops[i].x - spd * 0.14 * dt
            let ny = prevY - spd * dt

            var hitY: CGFloat? = nil
            // Check visible floating window top bars (AppKit y-up maxY) from cached snapshot (0 extra IPC!)
            for w in cachedWindows {
                if w.ownerPid == ownPid { continue }
                let wr = w.cocoaRect
                if wr.width < 120.0 || wr.height < 60.0 { continue }
                let inter = wr.intersection(vis)
                if !inter.isNull && (inter.width * inter.height) > visArea * 0.85 { continue }
                if nx >= wr.minX + 6.0 && nx <= wr.maxX - 6.0 && prevY >= wr.maxY && ny < wr.maxY {
                    hitY = wr.maxY
                    break
                }
            }
            if hitY == nil && ny <= vis.minY {
                hitY = vis.minY + 1.0
            }

            if let sy = hitY {
                if view.splashes.count < 24 {
                    view.splashes.append(RainSplash(x: nx, y: sy, age: 0, maxAge: 0.25))
                }
                view.rainDrops[i].x = CGFloat.random(in: vis.minX...(vis.maxX + vis.width * 0.10))
                view.rainDrops[i].y = vis.maxY + CGFloat.random(in: 8.0...90.0)
            } else {
                view.rainDrops[i].x = nx < vis.minX - 20.0 ? vis.maxX + 10.0 : nx
                view.rainDrops[i].y = ny
            }
        }

        for i in stride(from: view.splashes.count - 1, through: 0, by: -1) {
            view.splashes[i].age += dt
            if view.splashes[i].age >= view.splashes[i].maxAge {
                view.splashes.remove(at: i)
            }
        }
    }

    private func updateSnow(dt: CGFloat, vis: NSRect) {
        for i in 0..<view.snowFlakes.count {
            let phase = view.snowFlakes[i].driftPhase
            let nx = view.snowFlakes[i].x + sin(animTime * 1.15 + phase) * 16.0 * dt
            let ny = view.snowFlakes[i].y - view.snowFlakes[i].speed * dt
            if ny < vis.minY - 6.0 {
                view.snowFlakes[i].x = CGFloat.random(in: vis.minX...vis.maxX)
                view.snowFlakes[i].y = vis.maxY + CGFloat.random(in: 6.0...38.0)
            } else {
                view.snowFlakes[i].x = (nx < vis.minX - 10.0) ? vis.maxX + 6.0 : ((nx > vis.maxX + 10.0) ? vis.minX - 6.0 : nx)
                view.snowFlakes[i].y = ny
            }
        }

        for i in stride(from: view.pawPrints.count - 1, through: 0, by: -1) {
            view.pawPrints[i].age += dt
            if view.pawPrints[i].age >= view.pawPrints[i].maxAge {
                view.pawPrints.remove(at: i)
            }
        }
    }

    private func updateFireflies(dt: CGFloat, vis: NSRect) {
        let minY = vis.minY + 26.0
        let maxY = vis.minY + max(88.0, vis.height * 0.40)
        for i in 0..<view.fireflies.count {
            var ff = view.fireflies[i]
            let swayX = sin(animTime * 0.8 + ff.phase) * 18.0
            let swayY = cos(animTime * 1.1 + ff.phase * 1.3) * 14.0
            ff.vx += ((ff.homeX + swayX) - ff.x) * 0.8 * dt
            ff.vy += ((ff.homeY + swayY) - ff.y) * 0.8 * dt
            ff.vx *= exp(-1.2 * dt)
            ff.vy *= exp(-1.2 * dt)
            ff.x = max(vis.minX + 24.0, min(vis.maxX - 24.0, ff.x + ff.vx * dt))
            ff.y = max(minY, min(maxY, ff.y + ff.vy * dt))
            view.fireflies[i] = ff
        }
    }
}
