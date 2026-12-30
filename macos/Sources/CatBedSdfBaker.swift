import Cocoa

// =========================================================================
// True 3D SDF Offline Raymarching Baker for Cat Beds (Pure Swift, 0 assets)
// - Same blind-box figurine aesthetic, 24-deg micro-top-down camera,
//   lighting, velvet Fresnel rim, nightWarmth & 3.65pt pure-white outer
//   sticker outline as CatSdfRenderer.swift
// - Parallel CPU raymarching via DispatchQueue.concurrentPerform + 2x2 SSAA
// - Outputs dual premultiplied RGBA layers:
//     backImage  : full 3D bed + contact shadow + 3.65pt white sticker outline
//     frontImage : crisp opaque Z-depth front occlusion ONLY (hit.z > zSplit
//                  with narrow 2-unit AA, NO vertical mist cutting cat shoulders;
//                  woodTent keeps full front pillars & roof overhang; catTree
//                  strictly clamps hit.y < secondFloorY so 2F cat is NEVER
//                  occluded; inner floor cushions matId == 2 stay on backImage)
// - Cached by (skin, isDouble, scaleBucket, nightLampOn) with NSLock
// =========================================================================

final class BakedCatBed {
    let skin: CatBedSkin
    let isDouble: Bool
    let scaleBucket: Int
    let nightLampOn: Bool
    let canvasW: CGFloat
    let canvasH: CGFloat
    let baseY: CGFloat
    let backImage: CGImage?
    let frontImage: CGImage?
    let hitWidth: Int
    let hitHeight: Int
    private let hitAlpha: [UInt8]

    init(
        skin: CatBedSkin,
        isDouble: Bool,
        scaleBucket: Int,
        nightLampOn: Bool,
        canvasW: CGFloat,
        canvasH: CGFloat,
        baseY: CGFloat,
        backImage: CGImage?,
        frontImage: CGImage?,
        hitWidth: Int,
        hitHeight: Int,
        hitAlpha: [UInt8]
    ) {
        self.skin = skin
        self.isDouble = isDouble
        self.scaleBucket = scaleBucket
        self.nightLampOn = nightLampOn
        self.canvasW = canvasW
        self.canvasH = canvasH
        self.baseY = baseY
        self.backImage = backImage
        self.frontImage = frontImage
        self.hitWidth = hitWidth
        self.hitHeight = hitHeight
        self.hitAlpha = hitAlpha
    }

    /// Exact silhouette hit test against the baked 3D bed alpha mask (y-up local coords).
    func containsOpaque(localPoint: CGPoint, padPx: Int = 2) -> Bool {
        guard canvasW > 1, canvasH > 1, hitWidth > 0, hitHeight > 0 else { return false }
        let nx = localPoint.x / canvasW
        let ny = (canvasH - localPoint.y) / canvasH
        guard nx >= 0, nx <= 1, ny >= 0, ny <= 1 else { return false }
        let cx = min(hitWidth - 1, max(0, Int(nx * CGFloat(hitWidth))))
        let cy = min(hitHeight - 1, max(0, Int(ny * CGFloat(hitHeight))))
        let x0 = max(0, cx - padPx)
        let x1 = min(hitWidth - 1, cx + padPx)
        let y0 = max(0, cy - padPx)
        let y1 = min(hitHeight - 1, cy + padPx)
        for y in y0...y1 {
            let row = y * hitWidth
            for x in x0...x1 {
                if hitAlpha[row + x] > 28 {
                    return true
                }
            }
        }
        return false
    }
}

enum CatBedSdfBaker {
    private static let elevRad: Float = 24.0 * .pi / 180.0
    private static let sinElev: Float = sinf(elevRad)
    private static let cosElev: Float = cosf(elevRad)
    private static let colorSpace = CGColorSpaceCreateDeviceRGB()
    private static let outlineWorld: Float = 3.65

    private struct CacheKey: Hashable {
        let skin: CatBedSkin
        let isDouble: Bool
        let scaleBucket: Int
        let nightLampOn: Bool
    }

    private struct PreviewKey: Hashable {
        let skin: CatBedSkin
        let width: Int
        let height: Int
    }

    private static let cacheLock = NSLock()
    private static var bedCache: [CacheKey: BakedCatBed] = [:]
    private static var cacheOrder: [CacheKey] = []
    private static let maxCachedBeds = 20

    private static var previewCache: [PreviewKey: NSImage] = [:]

    // MARK: - Scene Parameters

    fileprivate struct BedScene {
        let skin: CatBedSkin
        let isDouble: Bool
        let nightWarmth: Float
        let boundCenter: Vec3
        let boundRadius: Float
        let zSplit: Float
        let secondFloorY: Float // used strictly for catTree front occlusion clamp
        let shadowRx: Float
        let shadowRz: Float
        let shadowCenterX: Float
        let shadowCenterZ: Float

        // Precomputed cloud lobes (avoid trig inside inner raymarch loop)
        let cloudCenters: [Vec3]
        let cloudRadii: [Float]
        let cloudRx: Float
        let cloudRz: Float

        // Precomputed tent / orange / tree dimensions
        let domeRx: Float
        let domeRy: Float
        let domeRz: Float

        let caveCx: Float
        let caveRx: Float
        let caveRy: Float
        let caveRz: Float
        let postCx: Float
        let postCz: Float
        let postTopY: Float
        let platCx: Float
        let platRx: Float
        let platRz: Float
        let platY: Float
        let pomPos: Vec3
        let baseHalfW: Float
        let baseHalfD: Float
    }

    // MARK: - Public API

    static func metrics(skin: CatBedSkin, isDouble: Bool, scale: CGFloat) -> (canvasW: CGFloat, canvasH: CGFloat, baseY: CGFloat) {
        let s = max(0.50, min(1.50, scale))
        switch skin {
        case .cloudCushion:
            return (isDouble ? 280.0 * s : 208.0 * s, isDouble ? 140.0 * s : 128.0 * s, isDouble ? 28.0 * s : 26.0 * s)
        case .woodTent:
            return (isDouble ? 284.0 * s : 212.0 * s, isDouble ? 180.0 * s : 168.0 * s, isDouble ? 28.0 * s : 26.0 * s)
        case .fruitJelly:
            return (isDouble ? 280.0 * s : 208.0 * s, isDouble ? 168.0 * s : 156.0 * s, isDouble ? 28.0 * s : 26.0 * s)
        case .catTree:
            return (isDouble ? 288.0 * s : 224.0 * s, isDouble ? 208.0 * s : 200.0 * s, isDouble ? 28.0 * s : 26.0 * s)
        }
    }

    /// World-space seat coordinates aligned flush with the 4 sculpted 3D beds (100% parity with Windows).
    static func worldSeat(skin: CatBedSkin, isDouble: Bool, slotIndex: Int) -> Vec3 {
        let slot = (slotIndex == 1) ? 1 : 0
        if skin == .catTree {
            if slot == 0 {
                // 2F creamy round lookout dish (never occluded by frontImage!)
                return Vec3(isDouble ? 28.0 : 0.0, 94.0, 0.0)
            }
            // 1F warm arched plush cave interior
            return Vec3(isDouble ? -28.0 : 0.0, 10.0, 1.0)
        }
        let sideOff: Float = isDouble ? 31.0 : 0.0
        let wx: Float = isDouble ? (slot == 0 ? -sideOff : sideOff) : 0.0
        switch skin {
        case .woodTent:
            return Vec3(wx, 8.0, 0.0)
        case .fruitJelly:
            return Vec3(wx, 11.0, 1.0)
        case .cloudCushion:
            return Vec3(wx, 8.0, 0.0)
        case .catTree:
            return Vec3(0.0, 94.0, 0.0)
        }
    }

    static func getBaked(skin: CatBedSkin, isDouble: Bool, scale: CGFloat, nightLampOn: Bool) -> BakedCatBed {
        let clampedScale = max(0.50, min(1.50, scale))
        let bucket = Int((clampedScale * 20.0).rounded())
        let key = CacheKey(skin: skin, isDouble: isDouble, scaleBucket: bucket, nightLampOn: nightLampOn)

        cacheLock.lock()
        if let hit = bedCache[key] {
            cacheLock.unlock()
            return hit
        }
        cacheLock.unlock()

        let bakedScale = CGFloat(bucket) / 20.0
        let baked = bakeBed(skin: skin, isDouble: isDouble, scale: bakedScale, scaleBucket: bucket, nightLampOn: nightLampOn)

        cacheLock.lock()
        if let existing = bedCache[key] {
            cacheLock.unlock()
            return existing
        }
        bedCache[key] = baked
        cacheOrder.append(key)
        if cacheOrder.count > maxCachedBeds {
            let evict = cacheOrder.removeFirst()
            bedCache.removeValue(forKey: evict)
        }
        cacheLock.unlock()
        return baked
    }

    /// Bakes a crisp centered 3D blind-box figurine thumbnail for SettingsWindow cards.
    static func bakePreview(skin: CatBedSkin, width: Int, height: Int) -> NSImage? {
        let w = max(24, min(256, width))
        let h = max(24, min(256, height))
        let key = PreviewKey(skin: skin, width: w, height: h)

        cacheLock.lock()
        if let cached = previewCache[key] {
            cacheLock.unlock()
            return cached
        }
        cacheLock.unlock()

        let scene = buildScene(skin: skin, isDouble: false, nightWarmth: 0.0)
        // Compute tight world scale that frames the full 3D figurine + 3.65pt outline + shadow nicely
        let fitScale: Float
        let groundRatioY: Float
        switch skin {
        case .cloudCushion:
            fitScale = min(Float(w) / 154.0, Float(h) / 100.0)
            groundRatioY = 0.72
        case .woodTent:
            fitScale = min(Float(w) / 146.0, Float(h) / 142.0)
            groundRatioY = 0.83
        case .fruitJelly:
            fitScale = min(Float(w) / 144.0, Float(h) / 128.0)
            groundRatioY = 0.79
        case .catTree:
            fitScale = min(Float(w) / 148.0, Float(h) / 158.0)
            groundRatioY = 0.86
        }

        let cx = Float(w) * 0.5
        let groundCy = Float(h) * groundRatioY
        guard let out = raymarch(
            scene: scene,
            width: w,
            height: h,
            cx: cx,
            groundCy: groundCy,
            worldScale: fitScale,
            emitFront: false,
            aaSamples: 2
        ) else {
            return nil
        }

        let img = NSImage(cgImage: out.back, size: NSSize(width: CGFloat(w), height: CGFloat(h)))
        cacheLock.lock()
        previewCache[key] = img
        cacheLock.unlock()
        return img
    }

    // MARK: - Core Bake

    private static func bakeBed(
        skin: CatBedSkin,
        isDouble: Bool,
        scale: CGFloat,
        scaleBucket: Int,
        nightLampOn: Bool
    ) -> BakedCatBed {
        let m = metrics(skin: skin, isDouble: isDouble, scale: scale)
        // Bake at 1.5x logical pixels (capped cleanly) so Retina screens look razor-sharp while baking stays instant!
        let renderFactor: CGFloat = 1.5
        let pw = max(64, Int(ceil(m.canvasW * renderFactor)))
        let ph = max(64, Int(ceil(m.canvasH * renderFactor)))
        let actualFactorX = Float(pw) / Float(max(1.0, m.canvasW))
        let worldScale = Float(scale) * 0.95 * actualFactorX
        let cx = Float(pw) * 0.5
        let groundCy = Float(m.canvasH - m.baseY) * (Float(ph) / Float(max(1.0, m.canvasH)))
        let nightWarmth: Float = nightLampOn ? 0.92 : 0.0

        let scene = buildScene(skin: skin, isDouble: isDouble, nightWarmth: nightWarmth)
        let rendered = raymarch(
            scene: scene,
            width: pw,
            height: ph,
            cx: cx,
            groundCy: groundCy,
            worldScale: worldScale,
            emitFront: true,
            aaSamples: 2
        )

        let backImg: CGImage?
        let frontImg: CGImage?
        let hitW: Int
        let hitH: Int
        let hitAlpha: [UInt8]
        if let out = rendered {
            backImg = out.back
            frontImg = out.front
            hitW = pw
            hitH = ph
            hitAlpha = out.backAlpha
        } else {
            let empty = makeBlankImage(width: 2, height: 2)
            backImg = empty
            frontImg = empty
            hitW = 2
            hitH = 2
            hitAlpha = [0, 0, 0, 0]
        }

        // Downsample hit mask by 2x for compact memory + snappy O(1) hit-testing
        let ds = 2
        let hw = max(1, (hitW + ds - 1) / ds)
        let hh = max(1, (hitH + ds - 1) / ds)
        var mask = [UInt8](repeating: 0, count: hw * hh)
        for y in 0..<hh {
            let sy = min(hitH - 1, y * ds)
            let sRow = sy * hitW
            let dRow = y * hw
            for x in 0..<hw {
                let sx = min(hitW - 1, x * ds)
                mask[dRow + x] = hitAlpha[sRow + sx]
            }
        }

        return BakedCatBed(
            skin: skin,
            isDouble: isDouble,
            scaleBucket: scaleBucket,
            nightLampOn: nightLampOn,
            canvasW: m.canvasW,
            canvasH: m.canvasH,
            baseY: m.baseY,
            backImage: backImg,
            frontImage: frontImg,
            hitWidth: hw,
            hitHeight: hh,
            hitAlpha: mask
        )
    }

    private static func makeBlankImage(width: Int, height: Int) -> CGImage? {
        var zero = [UInt8](repeating: 0, count: width * height * 4)
        return zero.withUnsafeMutableBytes { ptr -> CGImage? in
            guard let base = ptr.baseAddress,
                  let ctx = CGContext(
                    data: base,
                    width: width,
                    height: height,
                    bitsPerComponent: 8,
                    bytesPerRow: width * 4,
                    space: colorSpace,
                    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
                  ) else { return nil }
            return ctx.makeImage()
        }
    }

    // MARK: - Scene Builder

    private static func buildScene(skin: CatBedSkin, isDouble: Bool, nightWarmth: Float) -> BedScene {
        switch skin {
        case .cloudCushion:
            let rx: Float = isDouble ? 76.0 : 46.0
            let rz: Float = isDouble ? 30.5 : 27.5
            let lobes = isDouble ? 12 : 10
            var centers: [Vec3] = []
            var radii: [Float] = []
            centers.reserveCapacity(lobes)
            radii.reserveCapacity(lobes)
            for i in 0..<lobes {
                let theta = (Float(i) / Float(lobes)) * (Float.pi * 2.0) + 0.16
                let px = cosf(theta) * rx
                let pz = sinf(theta) * rz
                let isBack = sinf(theta) < 0.0
                let puffBoost: Float = (i % 2 == 0) ? 1.8 : 0.0
                let py: Float = isBack ? (20.0 + (-sinf(theta)) * 4.2 + puffBoost * 0.6) : (16.2 + puffBoost * 0.35)
                let rad: Float = isBack ? (16.8 + puffBoost) : (14.4 + puffBoost * 0.65)
                centers.append(Vec3(px, py, pz))
                radii.append(rad)
            }
            return BedScene(
                skin: skin,
                isDouble: isDouble,
                nightWarmth: nightWarmth,
                boundCenter: Vec3(0, 18, 0),
                boundRadius: isDouble ? 108.0 : 78.0,
                zSplit: isDouble ? 13.5 : 11.5,
                secondFloorY: 999.0,
                shadowRx: isDouble ? 98.0 : 66.0,
                shadowRz: isDouble ? 48.0 : 44.0,
                shadowCenterX: 2.0,
                shadowCenterZ: -2.0,
                cloudCenters: centers,
                cloudRadii: radii,
                cloudRx: rx,
                cloudRz: rz,
                domeRx: 0, domeRy: 0, domeRz: 0,
                caveCx: 0, caveRx: 0, caveRy: 0, caveRz: 0,
                postCx: 0, postCz: 0, postTopY: 0,
                platCx: 0, platRx: 0, platRz: 0, platY: 0,
                pomPos: Vec3(0, 0, 0),
                baseHalfW: 0, baseHalfD: 0
            )

        case .woodTent:
            let rx: Float = isDouble ? 78.0 : 54.0
            let ry: Float = isDouble ? 104.0 : 96.0
            let rz: Float = isDouble ? 44.0 : 40.0
            return BedScene(
                skin: skin,
                isDouble: isDouble,
                nightWarmth: nightWarmth,
                boundCenter: Vec3(0, ry * 0.50, 0),
                boundRadius: isDouble ? 124.0 : 98.0,
                zSplit: isDouble ? 14.0 : 12.0,
                secondFloorY: 999.0,
                shadowRx: rx * 1.12,
                shadowRz: rz * 1.10,
                shadowCenterX: 2.5,
                shadowCenterZ: -2.0,
                cloudCenters: [],
                cloudRadii: [],
                cloudRx: 0, cloudRz: 0,
                domeRx: rx, domeRy: ry, domeRz: rz,
                caveCx: 0, caveRx: 0, caveRy: 0, caveRz: 0,
                postCx: 0, postCz: 0, postTopY: 0,
                platCx: 0, platRx: 0, platRz: 0, platY: 0,
                pomPos: Vec3(0, ry + 5.5, -2.0),
                baseHalfW: 0, baseHalfD: 0
            )

        case .fruitJelly:
            let rx: Float = isDouble ? 78.0 : 52.0
            let ry: Float = isDouble ? 42.0 : 38.0
            let rz: Float = isDouble ? 42.0 : 40.0
            return BedScene(
                skin: skin,
                isDouble: isDouble,
                nightWarmth: nightWarmth,
                boundCenter: Vec3(0, 42, 0),
                boundRadius: isDouble ? 110.0 : 84.0,
                zSplit: isDouble ? 15.0 : 13.5,
                secondFloorY: 999.0,
                shadowRx: rx * 1.10,
                shadowRz: rz * 1.08,
                shadowCenterX: 2.5,
                shadowCenterZ: -2.0,
                cloudCenters: [],
                cloudRadii: [],
                cloudRx: 0, cloudRz: 0,
                domeRx: rx, domeRy: ry, domeRz: rz,
                caveCx: 0, caveRx: 0, caveRy: 0, caveRz: 0,
                postCx: 0, postCz: 0, postTopY: 0,
                platCx: 0, platRx: 0, platRz: 0, platY: 0,
                pomPos: Vec3(0, ry * 2.0 - 4.0, -10.0),
                baseHalfW: 0, baseHalfD: 0
            )

        case .catTree:
            let baseHW: Float = isDouble ? 78.0 : 56.0
            let baseHD: Float = isDouble ? 36.0 : 34.0
            let caveCx: Float = isDouble ? -28.0 : 0.0
            let caveRx: Float = isDouble ? 40.0 : 39.0
            let caveRy: Float = 38.5 // spans y=9..86, flush under 2F tray bottom!
            let caveRz: Float = isDouble ? 28.0 : 27.0
            let postCx: Float = isDouble ? 42.0 : -38.0
            let postCz: Float = -6.0
            let platCx: Float = isDouble ? 28.0 : 0.0
            let platRx: Float = isDouble ? 40.0 : 42.0
            let platRz: Float = isDouble ? 26.0 : 25.0
            let platY: Float = 98.0 // 2F tray center=90 halfH=4 => bottom at 86.0; cushion top ~94.0
            let pomPos = Vec3(platCx + (isDouble ? 24.0 : 28.0), platY - 24.0, 4.0)
            return BedScene(
                skin: skin,
                isDouble: isDouble,
                nightWarmth: nightWarmth,
                boundCenter: Vec3(0, 56, 0),
                boundRadius: isDouble ? 124.0 : 104.0,
                zSplit: 11.0,
                secondFloorY: 86.0,
                shadowRx: baseHW * 1.12,
                shadowRz: baseHD * 1.24,
                shadowCenterX: 3.0,
                shadowCenterZ: -2.0,
                cloudCenters: [],
                cloudRadii: [],
                cloudRx: 0, cloudRz: 0,
                domeRx: 0, domeRy: 0, domeRz: 0,
                caveCx: caveCx, caveRx: caveRx, caveRy: caveRy, caveRz: caveRz,
                postCx: postCx, postCz: postCz, postTopY: platY - 12.0,
                platCx: platCx, platRx: platRx, platRz: platRz, platY: platY,
                pomPos: pomPos,
                baseHalfW: baseHW, baseHalfD: baseHD
            )
        }
    }

    // MARK: - SDF Primitives

    @inline(__always) private static func clamp(_ v: Float, _ lo: Float, _ hi: Float) -> Float {
        v < lo ? lo : (v > hi ? hi : v)
    }

    @inline(__always) private static func smoothStep(_ e0: Float, _ e1: Float, _ x: Float) -> Float {
        let t = clamp((x - e0) / (e1 - e0), 0, 1)
        return t * t * (3 - 2 * t)
    }

    @inline(__always) private static func smin(_ a: Float, _ b: Float, _ k: Float) -> Float {
        let h = clamp(0.5 + 0.5 * (b - a) / k, 0, 1)
        return b + (a - b) * h - k * h * (1 - h)
    }

    @inline(__always) private static func smax(_ a: Float, _ b: Float, _ k: Float) -> Float {
        return -smin(-a, -b, k)
    }

    @inline(__always) private static func sdSphere(_ p: Vec3, _ c: Vec3, _ r: Float) -> Float {
        let dx = p.x - c.x, dy = p.y - c.y, dz = p.z - c.z
        return sqrtf(dx * dx + dy * dy + dz * dz) - r
    }

    @inline(__always) private static func sdEllipsoid(_ lx: Float, _ ly: Float, _ lz: Float, _ rx: Float, _ ry: Float, _ rz: Float) -> Float {
        let k0x = lx / rx, k0y = ly / ry, k0z = lz / rz
        let k0 = sqrtf(k0x * k0x + k0y * k0y + k0z * k0z)
        if k0 < 1e-5 { return -min(rx, min(ry, rz)) }
        let k1x = lx / (rx * rx), k1y = ly / (ry * ry), k1z = lz / (rz * rz)
        let k1 = sqrtf(k1x * k1x + k1y * k1y + k1z * k1z)
        return k0 * (k0 - 1.0) / k1
    }

    @inline(__always) private static func sdRoundBox(_ lx: Float, _ ly: Float, _ lz: Float, _ bx: Float, _ by: Float, _ bz: Float, _ r: Float) -> Float {
        let qx = abs(lx) - bx + r
        let qy = abs(ly) - by + r
        let qz = abs(lz) - bz + r
        let mx = max(qx, 0), my = max(qy, 0), mz = max(qz, 0)
        return sqrtf(mx * mx + my * my + mz * mz) + min(max(qx, max(qy, qz)), 0) - r
    }

    @inline(__always) private static func sdCylinderY(_ lx: Float, _ ly: Float, _ lz: Float, _ hHalf: Float, _ r: Float) -> Float {
        let dx = sqrtf(lx * lx + lz * lz) - r
        let dy = abs(ly) - hHalf
        return min(max(dx, dy), 0) + sqrtf(max(dx, 0) * max(dx, 0) + max(dy, 0) * max(dy, 0))
    }

    @inline(__always) private static func sdRoundCone(_ p: Vec3, _ a: Vec3, _ b: Vec3, _ r1: Float, _ r2: Float) -> Float {
        let bax = b.x - a.x, bay = b.y - a.y, baz = b.z - a.z
        let l2 = bax * bax + bay * bay + baz * baz
        if l2 < 1e-5 { return sdSphere(p, a, max(r1, r2)) }
        let pax = p.x - a.x, pay = p.y - a.y, paz = p.z - a.z
        let h = clamp((pax * bax + pay * bay + paz * baz) / l2, 0, 1)
        let dx = pax - bax * h, dy = pay - bay * h, dz = paz - baz * h
        let r = r1 + (r2 - r1) * h
        return sqrtf(dx * dx + dy * dy + dz * dz) - r
    }

    @inline(__always) private static func sdEllipseTorus(_ px: Float, _ py: Float, _ pz: Float, _ rx: Float, _ rz: Float, _ rTube: Float) -> Float {
        let nx = px / rx
        let nz = pz / rz
        let ang = atan2f(nz, nx)
        let cx = cosf(ang) * rx
        let cz = sinf(ang) * rz
        let dx = px - cx
        let dz = pz - cz
        return sqrtf(dx * dx + dz * dz + py * py) - rTube
    }

    // MARK: - Scene SDF Evaluation
    // Material IDs:
    //   1 = plush cream bolster / shell
    //   2 = warm milk-tea / peach velvet inner cushion
    //   4 = woodTent / catTree cave warm shaded inner wall (glows softly at night)
    //   5 = honey natural oak wood (base / knob / tray)
    //   6 = warm latte trim collar / base welt
    //   7 = sisal rope scratching post (helical ring texture)
    //   8 = woven cord / hanging string
    //   9 = juicy vibrant tangerine orange peel
    //  10 = cute brown citrus stem
    //  11 = fresh green citrus leaf

    private static func mapSdf(_ sc: BedScene, _ p: Vec3) -> (Float, Int) {
        switch sc.skin {
        case .cloudCushion:
            return mapCloudCushion(sc, p)
        case .woodTent:
            return mapWoodTent(sc, p)
        case .fruitJelly:
            return mapFruitJelly(sc, p)
        case .catTree:
            return mapCatTree(sc, p)
        }
    }

    private static func mapCloudCushion(_ sc: BedScene, _ p: Vec3) -> (Float, Int) {
        // 1. Base plush elliptical torus rim
        let yTilt = p.y - (14.8 + max(0, -p.z / max(1.0, sc.cloudRz)) * 4.5)
        var dBolster = sdEllipseTorus(p.x, yTilt, p.z, sc.cloudRx, sc.cloudRz, 13.8)

        // 2. Smoothly blend 10 (or 12) plump cloud bolster spheres around the ellipse
        let count = sc.cloudCenters.count
        for i in 0..<count {
            let dLobe = sdSphere(p, sc.cloudCenters[i], sc.cloudRadii[i])
            dBolster = smin(dBolster, dLobe, 7.6)
        }
        // Grounded softly flat bottom so the cushion sits naturally on the desktop
        let dFlatBottom = -p.y + 1.5
        dBolster = smax(dBolster, dFlatBottom, 3.8)

        // 3. Soft recessed warm milk-tea inner plush cushion
        let dishDip = expf(-(p.x * p.x) / (sc.cloudRx * sc.cloudRx * 0.55) - (p.z * p.z) / (sc.cloudRz * sc.cloudRz * 0.55)) * 4.2
        let dCushion = sdEllipsoid(p.x, p.y - (9.2 - dishDip), p.z + 0.5, sc.cloudRx - 3.5, 9.8, sc.cloudRz - 3.5)
        let dCushionGrounded = smax(dCushion, dFlatBottom, 2.5)

        if dCushionGrounded < dBolster {
            return (dCushionGrounded, 2)
        }
        return (dBolster, 1)
    }

    @inline(__always) private static func sdVaultArch(
        _ px: Float, _ py: Float, _ pz: Float,
        _ cx: Float, _ botY: Float, _ topY: Float, _ cz: Float,
        _ halfW: Float, _ halfD: Float, _ cornerR: Float
    ) -> Float {
        let cy = (botY + topY) * 0.5
        let hh = (topY - botY) * 0.5
        return sdRoundBox(px - cx, py - cy, pz - cz, halfW, hh, halfD, cornerR)
    }

    private static func mapWoodTent(_ sc: BedScene, _ p: Vec3) -> (Float, Int) {
        let rx = sc.domeRx
        let ry = sc.domeRy
        let rz = sc.domeRz

        // Plump rounded cottage dome: fuller upper shoulders keep thick pillars & roof eaves around wide doorway
        let bodyR: Float = sc.isDouble ? 24.0 : 22.0
        let dCottageBody = sdRoundBox(p.x, p.y - ry * 0.44, p.z, rx * 0.94, ry * 0.48, rz * 0.92, bodyR)
        let hNorm = clamp(p.y / ry, 0.0, 1.0)
        let taper = powf(1.0 - hNorm * 0.42, 0.50)
        let dDome = sdEllipsoid(p.x / max(0.50, taper), p.y - ry * 0.42, p.z / max(0.50, taper), rx * 0.98, ry * 0.62, rz * 0.96)
        var dOuter = smin(dCottageBody, dDome, 10.0)

        // Trim flat base bottom gently
        dOuter = smax(dOuter, -p.y + 1.5, 3.6)

        // Generous flat-topped rounded arch doorway + vaulted interior cavity (ear tips ~70.6 => 5.4+ / 8.4+ headroom!)
        let archHalfW: Float = sc.isDouble ? 56.0 : 30.0
        let archTopY: Float = sc.isDouble ? 79.0 : 76.0
        let archR: Float = sc.isDouble ? 16.0 : 20.0
        let dDoorArch = sdVaultArch(p.x, p.y, p.z, 0.0, 8.0, archTopY, rz * 0.62, archHalfW, rz * 0.68, archR)
        let dInnerVault = sdVaultArch(p.x, p.y, p.z, 0.0, 8.0, archTopY, 6.0, archHalfW + 2.0, rz * 0.52, archR + 2.0)
        let dCavity = smin(dInnerVault, dDoorArch, 3.5)

        // Crisp rounded doorway cheek lips & full roof overhang
        let dTentWall = smax(dOuter, -dCavity, 2.8)

        // Subtle warm latte rolled welt ring hugging the outer base
        let dWelt = sdEllipseTorus(p.x, p.y - 6.8, p.z, rx * 0.92, rz * 0.90, 4.6)
        let dWeltTrimmed = smax(dWelt, -dDoorArch, 3.6)

        // Cute plush cream floor mat tucked inside (excluded from frontImage via matId == 2)
        let dMat = sdEllipsoid(p.x, p.y - 6.8, p.z + 1.5, rx * 0.72, 6.4, rz * 0.68)
        let dMatGrounded = smax(dMat, -p.y + 1.5, 2.0)

        // Top cute wooden finial / pom-pom button sitting on peak
        let dKnob = sdSphere(p, Vec3(0, ry + 2.0, -1.5), 8.2)
        let dStem = sdRoundCone(p, Vec3(0, ry - 7.5, -1.5), Vec3(0, ry + 1.0, -1.5), 6.2, 4.2)
        let dTop = smin(dKnob, dStem, 2.8)

        // Check inner wall material (deep recessed surface facing inward toward cavity)
        var dBest = dTentWall
        var mat = 1
        if abs(dInnerVault) < 5.5 && p.z < 12.0 && p.y > 9.0 {
            mat = 4
        }
        if dWeltTrimmed < dBest {
            dBest = dWeltTrimmed; mat = 6
        }
        if dMatGrounded < dBest {
            dBest = dMatGrounded; mat = 2
        }
        if dTop < dBest {
            dBest = dTop; mat = 5
        }
        return (dBest, mat)
    }

    private static func mapFruitJelly(_ sc: BedScene, _ p: Vec3) -> (Float, Int) {
        let rx = sc.domeRx
        let ry = sc.domeRy
        let rz = sc.domeRz

        // Plump oblate 3D tangerine body with subtle organic citrus segment ribs
        let ang = atan2f(p.z, p.x)
        let rib = cosf(ang * 10.0) * 0.55 * smoothStep(ry * 0.25, ry * 1.15, p.y)
        let cy: Float = ry - 2.5
        let dOuter = sdEllipsoid(p.x, p.y - cy, p.z, rx + rib, ry, rz + rib)
        let dGrounded = smax(dOuter, -p.y + 1.5, 4.5)

        // Carve generous tilted-forward plush cavity scoop (wide enough for double wx = ±31!)
        let scoopRx: Float = sc.isDouble ? 58.0 : 36.0
        let sy = p.y - (cy + 14.5)
        let sz = p.z - (rz * 0.44)
        // Tilt ~24° downward toward viewer (+z)
        let cT: Float = 0.9135, sT: Float = 0.4067
        let rsy = sy * cT - sz * sT
        let rsz = sy * sT + sz * cT
        let dScoop = sdEllipsoid(p.x, rsy, rsz, scoopRx, ry * 0.64, rz * 0.76)

        let dShell = smax(dGrounded, -dScoop, 5.0)

        // Plump warm cream cushion bowl nestled inside the orange shell (matId == 2 stays in backImage)
        let dInnerPad = sdEllipsoid(p.x, p.y - (cy - 10.5), p.z + 3.0, scoopRx * 0.96, 15.0, rz * 0.68)
        let dPadGrounded = smax(dInnerPad, -p.y + 2.0, 2.5)

        // Cute curved brown stem & 2 symmetric fresh green 3D leaves on top back crown!
        let crownZ: Float = -rz * 0.34
        let crownY: Float = cy + ry * 0.88
        let dStem = sdRoundCone(p, Vec3(0, crownY - 3.5, crownZ), Vec3(2.5, crownY + 13.5, crownZ - 1.5), 3.6, 2.2)

        // Left plump green leaf tilted outward
        let lx0 = p.x + 12.5
        let ly0 = p.y - (crownY + 9.0)
        let lz0 = p.z - (crownZ - 1.0)
        let cLL: Float = 0.891, sLL: Float = 0.454
        let lLx = lx0 * cLL - ly0 * sLL
        let lLy = lx0 * sLL + ly0 * cLL
        let dLeafL = sdEllipsoid(lLx, lLy, lz0, 14.5, 3.6, 8.0)

        // Right plump green leaf tilted slightly higher outward
        let rx0 = p.x - 13.5
        let ry0 = p.y - (crownY + 10.5)
        let rz0 = p.z - (crownZ + 0.5)
        let cLR: Float = 0.875, sLR: Float = -0.485
        let lRx = rx0 * cLR - ry0 * sLR
        let lRy = rx0 * sLR + ry0 * cLR
        let dLeafR = sdEllipsoid(lRx, lRy, rz0, 16.0, 3.9, 8.6)
        let dLeaves = min(dLeafL, dLeafR)

        var dBest = dShell
        var mat = 9
        if dPadGrounded < dBest {
            dBest = dPadGrounded; mat = 2
        }
        if dStem < dBest {
            dBest = dStem; mat = 10
        }
        if dLeaves < dBest {
            dBest = dLeaves; mat = 11
        }
        return (dBest, mat)
    }

    private static func mapCatTree(_ sc: BedScene, _ p: Vec3) -> (Float, Int) {
        // 1. Thick rounded honey-oak wooden base plinth (y=0..11)
        let dBase = sdRoundBox(p.x, p.y - 5.5, p.z, sc.baseHalfW, 5.5, sc.baseHalfD, 4.5)

        // 2. Sculpted 3D sisal scratching post column(s) grounded solidly under 2F tray
        let postH = sc.postTopY - 9.0
        let ropeWave = sinf(p.y * 1.48) * 0.48
        let dPost: Float
        if sc.isDouble {
            dPost = sdCylinderY(p.x - sc.postCx, p.y - (9.0 + postH * 0.5), p.z - sc.postCz, postH * 0.5, 9.2 + ropeWave)
        } else {
            let pL = sdCylinderY(p.x + 38.0, p.y - (9.0 + postH * 0.5), p.z + 8.0, postH * 0.5, 6.2 + ropeWave)
            let pR = sdCylinderY(p.x - 38.0, p.y - (9.0 + postH * 0.5), p.z + 8.0, postH * 0.5, 6.2 + ropeWave)
            dPost = min(pL, pR)
        }

        // 3. 1F tall plump cream plush cat cave barrel (y=9..86, arch inner top=78 => earTip 72.6 has 5.4+ clearance!)
        let clx = p.x - sc.caveCx
        let cly = p.y - (9.0 + sc.caveRy)
        let clz = p.z + 2.0
        let dCaveOuter = sdRoundBox(clx, cly, clz, sc.caveRx, sc.caveRy, sc.caveRz, 10.5)
        let archW: Float = sc.isDouble ? 29.0 : 28.0
        let archTopY: Float = 78.0
        let dCaveDoor = sdVaultArch(p.x, p.y, p.z, sc.caveCx, 10.0, archTopY, sc.caveRz * 0.55 - 2.0, archW, sc.caveRz * 0.72, 15.0)
        let dCaveInner = sdVaultArch(p.x, p.y, p.z, sc.caveCx, 10.0, archTopY, 2.0, archW + 2.0, sc.caveRz * 0.56, 15.0)
        let dCaveCavity = smin(dCaveInner, dCaveDoor, 2.8)
        let dCave = smax(dCaveOuter, -dCaveCavity, 2.6)
        let dCaveMat = sdEllipsoid(clx, p.y - 11.2, clz - 1.0, sc.caveRx * 0.72, 4.0, sc.caveRz * 0.68)

        // 4. 2F wooden tray (center=90 halfH=4 => bottom exactly at secondFloorY=86.0!) + plush donut lookout dish (seat y=94)
        let ptx = p.x - sc.platCx
        let ptz = p.z + 1.0
        let dTray = sdRoundBox(ptx, p.y - (sc.platY - 8.0), ptz, sc.platRx * 0.94, 4.0, sc.platRz * 0.94, 3.6)
        let dRim = sdEllipseTorus(ptx, p.y - (sc.platY - 0.5), ptz, sc.platRx * 0.82, sc.platRz * 0.78, 8.0)
        let dLookoutPad = sdEllipsoid(ptx, p.y - (sc.platY - 4.0), ptz, sc.platRx * 0.80, 5.2, sc.platRz * 0.76)

        // 5. Cute hanging pom-pom toy ball & short cord under 2F tray
        let dCord = sdRoundCone(p, Vec3(sc.pomPos.x, sc.platY - 12.0, sc.pomPos.z), sc.pomPos, 1.1, 0.9)
        let dPom = sdSphere(p, sc.pomPos, 5.6)

        var dBest = dBase
        var mat = 5

        if dTray < dBest { dBest = dTray; mat = 5 }
        if dPost < dBest { dBest = dPost; mat = 7 }
        if dCave < dBest {
            dBest = dCave
            mat = (abs(dCaveInner) < 5.5 && clz < 10.0 && p.y > 14.0) ? 4 : 1
        }
        if dCaveMat < dBest { dBest = dCaveMat; mat = 2 }
        if dRim < dBest { dBest = dRim; mat = 1 }
        if dLookoutPad < dBest { dBest = dLookoutPad; mat = 2 }
        if dCord < dBest { dBest = dCord; mat = 8 }
        if dPom < dBest { dBest = dPom; mat = 1 }

        return (dBest, mat)
    }

    // MARK: - Normals & Shading (aligned with CatSdfRenderer.swift)

    private static func calcNormal(_ sc: BedScene, _ p: Vec3) -> Vec3 {
        let e: Float = 0.72
        let dx = mapSdf(sc, Vec3(p.x + e, p.y, p.z)).0 - mapSdf(sc, Vec3(p.x - e, p.y, p.z)).0
        let dy = mapSdf(sc, Vec3(p.x, p.y + e, p.z)).0 - mapSdf(sc, Vec3(p.x, p.y - e, p.z)).0
        let dz = mapSdf(sc, Vec3(p.x, p.y, p.z + e)).0 - mapSdf(sc, Vec3(p.x, p.y, p.z - e)).0
        return Vec3(dx, dy, dz).normalized()
    }

    private static func calcInteriorAO(_ sc: BedScene, _ p: Vec3, _ n: Vec3) -> Float {
        // Multi-step SDF concavity occlusion makes cushion bowls & cat caves deeply plush!
        var occ: Float = 0.0
        var weight: Float = 0.50
        let steps: [Float] = [2.4, 5.8, 11.2, 18.0]
        for dist in steps {
            let d = mapSdf(sc, Vec3(p.x + n.x * dist, p.y + n.y * dist, p.z + n.z * dist)).0
            occ += max(0.0, dist - d) * (weight / dist)
            weight *= 0.58
        }
        return clamp(1.0 - occ * 0.92, 0.24, 1.0)
    }

    private static func shadeSurface(
        _ sc: BedScene,
        _ p: Vec3,
        _ n: Vec3,
        _ viewDir: Vec3,
        _ matId: Int
    ) -> (Float, Float, Float) {
        // Soft plush fabric grain micro-texture
        let fabric = sinf(p.x * 1.15 + p.z * 0.92) * cosf(p.y * 1.35 - p.x * 0.45) * 0.012
        var cr: Float = 0.985, cg: Float = 0.955, cb: Float = 0.905
        var rimR: Float = 1.0, rimG: Float = 0.98, rimB: Float = 0.93
        var rimStrength: Float = 0.26
        var diffBoost: Float = 0.26
        var specStr: Float = 0.08
        var specPow: Float = 18.0

        switch matId {
        case 1:
            // Cream velvety plush bolster / dome / cave exterior
            cr = 0.988 + fabric
            cg = 0.956 + fabric * 0.85
            cb = 0.904 + fabric * 0.65
            rimR = 1.0; rimG = 0.985; rimB = 0.945; rimStrength = 0.30; diffBoost = 0.28; specStr = 0.07
        case 2:
            // Warm milk-tea velvet inner recessed cushion
            cr = 0.905 + fabric * 1.1
            cg = 0.785 + fabric * 0.95
            cb = 0.658 + fabric * 0.75
            rimR = 1.0; rimG = 0.93; rimB = 0.84; rimStrength = 0.20; diffBoost = 0.26; specStr = 0.05
        case 4:
            // Shaded warm interior wall inside tent / cat-tree cave
            cr = 0.62 + fabric
            cg = 0.49 + fabric * 0.8
            cb = 0.38 + fabric * 0.6
            rimR = 0.88; rimG = 0.72; rimB = 0.56; rimStrength = 0.14; diffBoost = 0.22; specStr = 0.02
        case 5:
            // Warm honey natural oak wood with subtle wave grain
            let grain = sinf(p.x * 0.28 + sinf(p.z * 0.32) * 1.8) * 0.032
            cr = 0.77 + grain
            cg = 0.58 + grain * 0.8
            cb = 0.38 + grain * 0.55
            rimR = 0.98; rimG = 0.88; rimB = 0.72; rimStrength = 0.20; diffBoost = 0.26; specStr = 0.14
        case 6:
            // Warm latte welt trim collar
            cr = 0.835 + fabric
            cg = 0.715 + fabric
            cb = 0.588 + fabric
            rimR = 0.98; rimG = 0.92; rimB = 0.84; rimStrength = 0.22; diffBoost = 0.24; specStr = 0.05
        case 7:
            // Natural sisal scratching post with crisp helical rope shading
            let rope = sinf(p.y * 1.48)
            let fiber = sinf(atan2f(p.z - sc.postCz, p.x - sc.postCx) * 16.0 + p.y * 0.7) * 0.025
            cr = 0.84 + rope * 0.068 + fiber
            cg = 0.73 + rope * 0.058 + fiber * 0.85
            cb = 0.55 + rope * 0.045 + fiber * 0.65
            rimR = 0.98; rimG = 0.91; rimB = 0.78; rimStrength = 0.20; diffBoost = 0.26; specStr = 0.04
        case 8:
            // Cord string
            cr = 0.66; cg = 0.54; cb = 0.42
            rimStrength = 0.12; diffBoost = 0.22; specStr = 0.02
        case 9:
            // Juicy plump tangerine peel (matches CatSdfRenderer.swift head tangerine!)
            let peel = sinf(p.x * 0.88) * cosf(p.z * 0.88) * sinf(p.y * 0.82) * 0.028
            cr = 0.985 + peel
            cg = 0.515 + peel * 0.85
            cb = 0.095 + peel * 0.2
            rimR = 1.0; rimG = 0.85; rimB = 0.52; rimStrength = 0.36; diffBoost = 0.30; specStr = 0.26; specPow = 24.0
        case 10:
            // Brown citrus stem
            cr = 0.36; cg = 0.225; cb = 0.115
            rimR = 0.64; rimG = 0.48; rimB = 0.33; rimStrength = 0.18; diffBoost = 0.22; specStr = 0.05
        case 11:
            // Fresh green citrus leaves
            let vein = sinf((p.x + p.z) * 0.55) * 0.028
            cr = 0.28 + vein * 0.6
            cg = 0.74 + vein
            cb = 0.24 + vein * 0.4
            rimR = 0.78; rimG = 0.96; rimB = 0.64; rimStrength = 0.32; diffBoost = 0.28; specStr = 0.16
        default:
            break
        }

        // Exact same warm lighting rig as CatSdfRenderer.swift
        let keyDir = Vec3(-0.42, 0.72, 0.55).normalized()
        let fillDir = Vec3(0.65, 0.22, 0.42).normalized()
        let ndlWrap = clamp((Vec3.dot(n, keyDir) + 0.30) / 1.30, 0, 1)
        let ndlFill = clamp(Vec3.dot(n, fillDir), 0, 1) * 0.16
        let hemi = 0.5 + 0.5 * n.y
        let ndv = clamp(Vec3.dot(n, viewDir), 0, 1)
        let fresnel = powf(1.0 - ndv, 2.4)

        let aoRaw = calcInteriorAO(sc, p, n)
        // Slightly stronger concavity darkening inside cushion/cave mats for rich blind-box depth
        let aoMix: Float = (matId == 2 || matId == 4) ? 0.68 : 0.52
        let ao = (1.0 - aoMix) + aoMix * aoRaw

        let shade = (0.64 + ndlWrap * (diffBoost + 0.08) + ndlFill + hemi * 0.15) * ao
        var r = cr * shade + rimR * fresnel * rimStrength
        var g = cg * shade + rimG * fresnel * rimStrength
        var b = cb * shade + rimB * fresnel * rimStrength

        if specStr > 0.01 {
            let halfV = (keyDir + viewDir).normalized()
            let spec = powf(clamp(Vec3.dot(n, halfV), 0, 1), specPow) * specStr * ao
            r += 1.0 * spec
            g += 0.97 * spec
            b += 0.92 * spec
        }

        // Night warmth matching CatSdfRenderer.swift + warm amber interior bounce for woodTent/cave
        let nw = clamp(sc.nightWarmth, 0, 1)
        if nw > 0.005 {
            let lampDir = Vec3(0.75, 0.35, 0.55).normalized()
            let ndlLamp = clamp((Vec3.dot(n, lampDir) + 0.22) / 1.22, 0, 1)
            let lampRim = fresnel * (0.28 + 0.72 * ndlLamp) * 0.42 * nw
            let warmTint = 0.065 * nw
            r = r * (1.0 - warmTint) + (r * 1.06 + 0.05) * warmTint + 1.00 * lampRim
            g = g * (1.0 - warmTint) + (g * 0.96 + 0.025) * warmTint + 0.74 * lampRim
            b = b * (1.0 - warmTint) + (b * 0.84) * warmTint + 0.40 * lampRim

            if sc.skin == .woodTent && (matId == 4 || matId == 2) {
                let caveGlow = smoothStep(sc.domeRy * 0.88, 12.0, p.y) * smoothStep(sc.domeRz * 0.55, -8.0, p.z) * 0.48 * nw
                r += 0.98 * caveGlow
                g += 0.62 * caveGlow
                b += 0.24 * caveGlow
            } else if sc.skin == .catTree && matId == 4 {
                let caveGlow = 0.32 * nw
                r += 0.95 * caveGlow
                g += 0.58 * caveGlow
                b += 0.22 * caveGlow
            }
        }

        return (clamp(r, 0, 1), clamp(g, 0, 1), clamp(b, 0, 1))
    }

    // MARK: - Parallel Raymarcher (2x2 SSAA)

    private struct RaymarchOutput {
        let back: CGImage
        let front: CGImage?
        let backAlpha: [UInt8]
    }

    private static func raymarch(
        scene sc: BedScene,
        width w: Int,
        height h: Int,
        cx: Float,
        groundCy: Float,
        worldScale s: Float,
        emitFront: Bool,
        aaSamples: Int
    ) -> RaymarchOutput? {
        let invS = 1.0 / max(0.01, s)
        let rayDir = Vec3(0, -sinElev, -cosElev)
        let viewDir = Vec3(0, sinElev, cosElev)
        let aaWorld = max(0.55, 1.05 * invS)
        let outlineLimit = outlineWorld + aaWorld + 1.6
        let invShRx = 1.0 / max(1.0, sc.shadowRx)
        let invShRz = 1.0 / max(1.0, sc.shadowRz)
        let rayStartDist: Float = 155.0
        let maxMarchDist: Float = 300.0

        var backBuf = [UInt8](repeating: 0, count: w * h * 4)
        var frontBuf = emitFront ? [UInt8](repeating: 0, count: w * h * 4) : [UInt8]()
        var backAlpha = [UInt8](repeating: 0, count: w * h)

        let subOffsets: [(Float, Float)]
        if aaSamples >= 2 {
            subOffsets = [(-0.25, -0.25), (0.25, -0.25), (-0.25, 0.25), (0.25, 0.25)]
        } else {
            subOffsets = [(0.0, 0.0)]
        }
        let invSamples = 1.0 / Float(subOffsets.count)

        let br = sc.boundRadius + outlineWorld + 4.0
        let br2 = br * br

        backBuf.withUnsafeMutableBufferPointer { backPtr in
            frontBuf.withUnsafeMutableBufferPointer { frontPtr in
                backAlpha.withUnsafeMutableBufferPointer { alphaPtr in
                    guard let bBase = backPtr.baseAddress, let aBase = alphaPtr.baseAddress else { return }
                    let fBase: UnsafeMutablePointer<UInt8>? = emitFront ? frontPtr.baseAddress : nil

                    DispatchQueue.concurrentPerform(iterations: h) { py in
                        let rowOff = py * w * 4
                        let alphaRow = py * w

                        // Quick vertical sphere-bound reject for far top/bottom margins
                        let syRow = (groundCy - Float(py)) * invS
                        let midRoY = syRow * cosElev + viewDir.y * rayStartDist
                        let midRoZ = -syRow * sinElev + viewDir.z * rayStartDist

                        for px in 0..<w {
                            let roXCenter = (Float(px) - cx) * invS

                            // Shadow plane intersection at pixel center
                            let tgC = midRoY / sinElev
                            let gzC = midRoZ + rayDir.z * tgC
                            let dxSC = (roXCenter - sc.shadowCenterX) * invShRx
                            let dzSC = (gzC - sc.shadowCenterZ) * invShRz
                            let d2Sh = dxSC * dxSC + dzSC * dzSC
                            let baseShadowA: Float = (d2Sh < 1.85) ? (expf(-d2Sh * 2.15) * 0.22) : 0.0

                            // Bounding-sphere ray test (cheap skip for empty sky margins)
                            let ocX = sc.boundCenter.x - roXCenter
                            let ocY = sc.boundCenter.y - midRoY
                            let ocZ = sc.boundCenter.z - midRoZ
                            let proj = ocX * rayDir.x + ocY * rayDir.y + ocZ * rayDir.z
                            let perp2 = (ocX * ocX + ocY * ocY + ocZ * ocZ) - proj * proj

                            if perp2 > br2 {
                                if baseShadowA > 0.004 {
                                    let idx = rowOff + px * 4
                                    let aByte = UInt8(clamp(baseShadowA * 255.0 + 0.5, 0, 255))
                                    bBase[idx + 3] = aByte
                                    // Pure soft warm-brown contact shadow (premultiplied)
                                    bBase[idx + 0] = UInt8(clamp(0.18 * baseShadowA * 255.0 + 0.5, 0, Float(aByte)))
                                    bBase[idx + 1] = UInt8(clamp(0.13 * baseShadowA * 255.0 + 0.5, 0, Float(aByte)))
                                    bBase[idx + 2] = UInt8(clamp(0.09 * baseShadowA * 255.0 + 0.5, 0, Float(aByte)))
                                }
                                continue
                            }

                            let halfChord = sqrtf(max(0.0, br2 - perp2))
                            let tStart = max(0.0, proj - halfChord)
                            let tEnd = min(maxMarchDist, proj + halfChord)

                            var accBR: Float = 0, accBG: Float = 0, accBB: Float = 0, accBA: Float = 0
                            var accFR: Float = 0, accFG: Float = 0, accFB: Float = 0, accFA: Float = 0

                            for (oxSub, oySub) in subOffsets {
                                let roX = (Float(px) + oxSub - cx) * invS
                                let syW = (groundCy - (Float(py) + oySub)) * invS
                                let roY = syW * cosElev + viewDir.y * rayStartDist
                                let roZ = -syW * sinElev + viewDir.z * rayStartDist

                                var t = tStart
                                var hit = false
                                var minDist: Float = 1e6
                                var hitPos = Vec3(0, 0, 0)
                                var hitMat = 0

                                for _ in 0..<64 {
                                    let pos = Vec3(roX, roY + rayDir.y * t, roZ + rayDir.z * t)
                                    let (d, m) = mapSdf(sc, pos)
                                    if d < minDist { minDist = d }
                                    if d < 0.14 {
                                        hit = true
                                        hitPos = pos
                                        hitMat = m
                                        break
                                    }
                                    t += d * 0.88
                                    if t > tEnd { break }
                                }

                                if hit {
                                    let n = calcNormal(sc, hitPos)
                                    let (sr, sg, sb) = shadeSurface(sc, hitPos, n, viewDir, hitMat)
                                    accBR += sr
                                    accBG += sg
                                    accBB += sb
                                    accBA += 1.0

                                    if emitFront && hitMat != 2 {
                                        var fMask = smoothStep(sc.zSplit - 1.0, sc.zSplit + 1.0, hitPos.z)
                                        if sc.skin == .catTree {
                                            fMask *= smoothStep(sc.secondFloorY + 0.8, sc.secondFloorY - 1.2, hitPos.y)
                                        }
                                        if fMask > 0.002 {
                                            accFR += sr * fMask
                                            accFG += sg * fMask
                                            accFB += sb * fMask
                                            accFA += fMask
                                        }
                                    }
                                } else if minDist < outlineLimit {
                                    let borderAlpha = smoothStep(outlineWorld + aaWorld, outlineWorld - aaWorld, minDist)
                                    let haloAlpha = smoothStep(outlineLimit, outlineWorld, minDist) * 0.13
                                    let bgShA = max(baseShadowA, haloAlpha)
                                    let totalA = borderAlpha + bgShA * (1.0 - borderAlpha)
                                    if totalA > 1e-4 {
                                        let shR: Float = (baseShadowA >= haloAlpha) ? 0.18 * baseShadowA * (1.0 - borderAlpha) : 0.0
                                        let shG: Float = (baseShadowA >= haloAlpha) ? 0.13 * baseShadowA * (1.0 - borderAlpha) : 0.0
                                        let shB: Float = (baseShadowA >= haloAlpha) ? 0.09 * baseShadowA * (1.0 - borderAlpha) : 0.0
                                        accBR += 0.985 * borderAlpha + shR
                                        accBG += 0.985 * borderAlpha + shG
                                        accBB += 0.980 * borderAlpha + shB
                                        accBA += totalA
                                    }
                                } else if baseShadowA > 0.004 {
                                    accBR += 0.18 * baseShadowA
                                    accBG += 0.13 * baseShadowA
                                    accBB += 0.09 * baseShadowA
                                    accBA += baseShadowA
                                }
                            }

                            let outBA = accBA * invSamples
                            if outBA > 0.004 {
                                let idx = rowOff + px * 4
                                let aByte = UInt8(clamp(outBA * 255.0 + 0.5, 0, 255))
                                bBase[idx + 0] = UInt8(clamp(accBR * invSamples * 255.0 + 0.5, 0, Float(aByte)))
                                bBase[idx + 1] = UInt8(clamp(accBG * invSamples * 255.0 + 0.5, 0, Float(aByte)))
                                bBase[idx + 2] = UInt8(clamp(accBB * invSamples * 255.0 + 0.5, 0, Float(aByte)))
                                bBase[idx + 3] = aByte
                                aBase[alphaRow + px] = aByte
                            }

                            if let fPtr = fBase {
                                let outFA = accFA * invSamples
                                if outFA > 0.004 {
                                    let idx = rowOff + px * 4
                                    let aByte = UInt8(clamp(outFA * 255.0 + 0.5, 0, 255))
                                    fPtr[idx + 0] = UInt8(clamp(accFR * invSamples * 255.0 + 0.5, 0, Float(aByte)))
                                    fPtr[idx + 1] = UInt8(clamp(accFG * invSamples * 255.0 + 0.5, 0, Float(aByte)))
                                    fPtr[idx + 2] = UInt8(clamp(accFB * invSamples * 255.0 + 0.5, 0, Float(aByte)))
                                    fPtr[idx + 3] = aByte
                                }
                            }
                        }
                    }
                }
            }
        }

        let backImgOpt = backBuf.withUnsafeMutableBytes { ptr -> CGImage? in
            guard let base = ptr.baseAddress,
                  let ctx = CGContext(
                    data: base,
                    width: w,
                    height: h,
                    bitsPerComponent: 8,
                    bytesPerRow: w * 4,
                    space: colorSpace,
                    bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
                  ) else { return nil }
            return ctx.makeImage()
        }
        guard let backImg = backImgOpt else { return nil }

        let frontImg: CGImage?
        if emitFront {
            frontImg = frontBuf.withUnsafeMutableBytes({ ptr -> CGImage? in
                guard let base = ptr.baseAddress,
                      let ctx = CGContext(
                        data: base,
                        width: w,
                        height: h,
                        bitsPerComponent: 8,
                        bytesPerRow: w * 4,
                        space: colorSpace,
                        bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
                      ) else { return nil }
                return ctx.makeImage()
            }) ?? makeBlankImage(width: 2, height: 2)
        } else {
            frontImg = nil
        }

        return RaymarchOutput(back: backImg, front: frontImg, backAlpha: backAlpha)
    }
}
