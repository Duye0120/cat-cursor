import Cocoa

// =========================================================================
// True 3D Smooth-Union SDF Raymarching Renderer (Pure Swift, 0 dependencies)
// Exact parity with Windows src/CatSdfRenderer.cs + multithreaded DispatchQueue
// =========================================================================

final class CatSdfRenderer {
    private static let elevRad: Float = 24.0 * .pi / 180.0
    private static let sinElev: Float = sinf(elevRad)
    private static let cosElev: Float = cosf(elevRad)
    private static let colorSpace = CGColorSpaceCreateDeviceRGB()

    // Reusable 220x220 premultiplied RGBA buffer (zero per-frame heap allocation)
    private let bufW: Int = 220
    private let bufH: Int = 220
    private var pixels: UnsafeMutablePointer<UInt8>

    init() {
        pixels = UnsafeMutablePointer<UInt8>.allocate(capacity: 220 * 220 * 4)
        pixels.initialize(repeating: 0, count: 220 * 220 * 4)
    }

    deinit {
        pixels.deallocate()
    }

    private struct SdfScene {
        var skin: CatSkin
        var accessory: CatAccessory
        var pose: Pose3D
        var pelvis, mid, chest, neck, head: Vec3
        var shL, elL, ftL: Vec3
        var shR, elR, ftR: Vec3
        var hipL, knL, bkL: Vec3
        var hipR, knR, bkR: Vec3
        var t0, t1, t2, t3, t4, t5, t6: Vec3
        var earL0, earL1, earR0, earR1: Vec3
        var headR, headU, headF: Vec3
        var bodyR, bodyU, bodyF: Vec3
        var boundCenter: Vec3
        var boundRadius: Float
    }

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

    @inline(__always) private static func sdSphere(_ p: Vec3, _ c: Vec3, _ r: Float) -> Float {
        let dx = p.x - c.x, dy = p.y - c.y, dz = p.z - c.z
        return sqrtf(dx * dx + dy * dy + dz * dz) - r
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

    @inline(__always) private static func sdEllipsoidLocal(_ lx: Float, _ ly: Float, _ lz: Float, _ rx: Float, _ ry: Float, _ rz: Float) -> Float {
        let k0x = lx / rx, k0y = ly / ry, k0z = lz / rz
        let k0 = sqrtf(k0x * k0x + k0y * k0y + k0z * k0z)
        if k0 < 1e-5 { return -min(rx, min(ry, rz)) }
        let k1x = lx / (rx * rx), k1y = ly / (ry * ry), k1z = lz / (rz * rz)
        let k1 = sqrtf(k1x * k1x + k1y * k1y + k1z * k1z)
        return k0 * (k0 - 1) / k1
    }

    private static func rotateEuler(_ v: Vec3, _ pitch: Float, _ yaw: Float, _ roll: Float) -> Vec3 {
        let cp = cosf(pitch), sp = sinf(pitch)
        let y1 = v.y * cp - v.z * sp
        let z1 = v.y * sp + v.z * cp
        let x1 = v.x

        let cr = cosf(roll), sr = sinf(roll)
        let x2 = x1 * cr - y1 * sr
        let y2 = x1 * sr + y1 * cr
        let z2 = z1

        let cy = cosf(yaw), sy = sinf(yaw)
        return Vec3(x2 * cy + z2 * sy, y2, -x2 * sy + z2 * cy)
    }

    private static func applyRoot(_ local: Vec3, _ p: Pose3D, _ baseYawRad: Float) -> Vec3 {
        let sq = clamp(p.squash, 0.72, 1.28)
        let invSq = 1.0 / sqrtf(sq)
        var q = Vec3(local.x * invSq, (local.y - p.pivotY) * sq, local.z * invSq)
        q = rotateEuler(q, p.rootPitch, p.rootYaw + baseYawRad, p.rootRoll)
        return Vec3(q.x + p.rootX, q.y + p.pivotY + p.rootY, q.z + p.rootZ)
    }

    private static func solve2BoneIK(_ hip: Vec3, _ foot: Vec3, _ l1: Float, _ l2: Float, _ bendDir: Vec3) -> Vec3 {
        let diff = foot - hip
        let d = diff.length()
        let maxD = (l1 + l2) * 0.985
        let minD = abs(l1 - l2) + 0.5
        if d < 1e-4 { return hip + bendDir.normalized() * l1 }
        let cd = clamp(d, minD, maxD)
        let dir = diff * (1.0 / d)
        let cosA = clamp((l1 * l1 + cd * cd - l2 * l2) / (2 * l1 * cd), -1, 1)
        let sinA = sqrtf(max(0, 1 - cosA * cosA))
        var perp = bendDir - dir * Vec3.dot(bendDir, dir)
        if perp.length() < 1e-4 { perp = Vec3.cross(dir, Vec3(1, 0, 0)) }
        perp = perp.normalized()
        return hip + dir * (l1 * cosA) + perp * (l1 * sinA)
    }

    private static func buildScene(skin: CatSkin, pose: Pose3D, baseYawDeg: Float, accessory: CatAccessory = .none) -> SdfScene {
        let baseYawRad = baseYawDeg * .pi / 180.0
        let totalYaw = pose.rootYaw + baseYawRad

        let isSlender = (skin == .siamese)
        let isChonky = (skin == .darkTabby)
        let pelvisL = Vec3(pose.pelvisX, pose.pelvisY, pose.pelvisZ + (isSlender ? -1.0 : 0))
        let chestL = Vec3(pose.chestX, pose.chestY, pose.chestZ + (isSlender ? 1.0 : 0))
        var midL = Vec3.lerp(pelvisL, chestL, 0.5)
        midL.y -= isChonky ? 1.8 : (isSlender ? 0.9 : 1.2)
        let headL = Vec3(pose.headX, pose.headY + (isSlender ? 0.8 : 0), pose.headZ + (isSlender ? 0.8 : 0))
        let neckL = Vec3.lerp(chestL, headL, 0.48)

        let pelvis = applyRoot(pelvisL, pose, baseYawRad)
        let mid = applyRoot(midL, pose, baseYawRad)
        let chest = applyRoot(chestL, pose, baseYawRad)
        let neck = applyRoot(neckL, pose, baseYawRad)
        let head = applyRoot(headL, pose, baseYawRad)

        let shLL = chestL + Vec3(7.6, -3.5, 2.5)
        let shRL = chestL + Vec3(-7.6, -3.5, 2.5)
        let hipLL = pelvisL + Vec3(8.0, -2.5, -1.5)
        let hipRL = pelvisL + Vec3(-8.0, -2.5, -1.5)

        let ftFLL = Vec3(pose.legFL.x, pose.legFL.y + 4.2, pose.legFL.z)
        let ftFRL = Vec3(pose.legFR.x, pose.legFR.y + 4.2, pose.legFR.z)
        let ftBLL = Vec3(pose.legBL.x, pose.legBL.y + 4.2, pose.legBL.z)
        let ftBRL = Vec3(pose.legBR.x, pose.legBR.y + 4.2, pose.legBR.z)

        let elFLL = solve2BoneIK(shLL, ftFLL, 10.8, 10.8, Vec3(0.15, -0.1, -1))
        let elFRL = solve2BoneIK(shRL, ftFRL, 10.8, 10.8, Vec3(-0.15, -0.1, -1))
        let knBLL = solve2BoneIK(hipLL, ftBLL, 11.8, 11.2, Vec3(0.25, 0.2, 1))
        let knBRL = solve2BoneIK(hipRL, ftBRL, 11.8, 11.2, Vec3(-0.25, 0.2, 1))

        let segLen: Float = (isSlender ? 48.0 : 46.0) / 6.0
        var cur = pelvisL + Vec3(0, 3.0, -9.5)
        var tArr: [Vec3] = [applyRoot(cur, pose, baseYawRad)]
        for i in 1...6 {
            let u = Float(i) / 6.0
            let pitch = pose.tailLift + pose.tailCurlUp * u * u
            let side = pose.tailSide + pose.tailCurlSide * u + pose.tailWave * sinf(pose.tailPhase - u * 4.0) * u
            let cp = cosf(pitch), sp = sinf(pitch)
            let cs = cosf(side), ss = sinf(side)
            cur = cur + Vec3(ss * cp * segLen, sp * segLen, -cs * cp * segLen)
            if pose.tailGround > 0.5 && cur.y < 3.8 { cur.y = 3.8 }
            tArr.append(applyRoot(cur, pose, baseYawRad))
        }

        let bodyF = rotateEuler(Vec3(0, 0, 1), pose.rootPitch, totalYaw, pose.rootRoll).normalized()
        let bodyR = rotateEuler(Vec3(1, 0, 0), pose.rootPitch, totalYaw, pose.rootRoll).normalized()
        let bodyU = rotateEuler(Vec3(0, 1, 0), pose.rootPitch, totalYaw, pose.rootRoll).normalized()

        let hf = rotateEuler(Vec3(0, 0, 1), pose.headPitch, pose.headYaw, pose.headRoll)
        let hr = rotateEuler(Vec3(1, 0, 0), pose.headPitch, pose.headYaw, pose.headRoll)
        let hu = rotateEuler(Vec3(0, 1, 0), pose.headPitch, pose.headYaw, pose.headRoll)
        let headF = rotateEuler(hf, pose.rootPitch, totalYaw, pose.rootRoll).normalized()
        let headR = rotateEuler(hr, pose.rootPitch, totalYaw, pose.rootRoll).normalized()
        let headU = rotateEuler(hu, pose.rootPitch, totalYaw, pose.rootRoll).normalized()

        let earSplayBase: Float = isSlender ? 0.38 : 0.36
        let earLen: Float = isSlender ? 18.4 : (isChonky ? 16.4 : 17.5)
        let earOffX: Float = isSlender ? 9.8 : 10.5
        let earOffY: Float = isSlender ? 9.4 : 9.5
        let earLDir = (headU * 1.0 + headR * (earSplayBase + pose.earLSplay * 0.55) + headF * (0.14 + pose.earLPitch * 0.65)).normalized()
        let earL0 = head + headR * earOffX + headU * earOffY + headF * 1.0
        let earL1 = earL0 + earLDir * earLen

        let earRDir = (headU * 1.0 - headR * (earSplayBase + pose.earRSplay * 0.55) + headF * (0.14 + pose.earRPitch * 0.65)).normalized()
        let earR0 = head - headR * earOffX + headU * earOffY + headF * 1.0
        let earR1 = earR0 + earRDir * earLen

        let boundCenter = Vec3((pelvis.x + head.x) * 0.5, (pelvis.y + head.y) * 0.5 + 4, (pelvis.z + head.z) * 0.5)

        return SdfScene(
            skin: skin, accessory: accessory, pose: pose,
            pelvis: pelvis, mid: mid, chest: chest, neck: neck, head: head,
            shL: applyRoot(shLL, pose, baseYawRad), elL: applyRoot(elFLL, pose, baseYawRad), ftL: applyRoot(ftFLL, pose, baseYawRad),
            shR: applyRoot(shRL, pose, baseYawRad), elR: applyRoot(elFRL, pose, baseYawRad), ftR: applyRoot(ftFRL, pose, baseYawRad),
            hipL: applyRoot(hipLL, pose, baseYawRad), knL: applyRoot(knBLL, pose, baseYawRad), bkL: applyRoot(ftBLL, pose, baseYawRad),
            hipR: applyRoot(hipRL, pose, baseYawRad), knR: applyRoot(knBRL, pose, baseYawRad), bkR: applyRoot(ftBRL, pose, baseYawRad),
            t0: tArr[0], t1: tArr[1], t2: tArr[2], t3: tArr[3], t4: tArr[4], t5: tArr[5], t6: tArr[6],
            earL0: earL0, earL1: earL1, earR0: earR0, earR1: earR1,
            headR: headR, headU: headU, headF: headF,
            bodyR: bodyR, bodyU: bodyU, bodyF: bodyF,
            boundCenter: boundCenter, boundRadius: 76
        )
    }

    @inline(__always) private static func mapSdf(_ sc: SdfScene, _ p: Vec3) -> (Float, Int) {
        let isSlender = (sc.skin == .siamese)
        let isChonky = (sc.skin == .darkTabby)
        let ts: Float = isSlender ? 0.89 : (isChonky ? 1.12 : 1.0)
        let ls: Float = isSlender ? 0.90 : (isChonky ? 1.05 : 1.0)
        let tl: Float = isSlender ? 0.86 : (isChonky ? 1.12 : 1.0)

        let dPelvis = sdRoundCone(p, sc.pelvis, sc.mid, 12.6 * ts, 13.0 * ts)
        let dChest = sdRoundCone(p, sc.mid, sc.chest, 13.0 * ts, 12.8 * ts)
        let dNeck = sdRoundCone(p, sc.chest, sc.neck, 10.8 * ts, 9.2 * ts)
        let dBody = smin(smin(dPelvis, dChest, 5.5), dNeck, 4.5)

        let hp = p - sc.head
        let hlx = Vec3.dot(hp, sc.headR)
        let hly = Vec3.dot(hp, sc.headU)
        let hlz = Vec3.dot(hp, sc.headF)
        let hsq = clamp(sc.pose.headSquash, 0, 1)
        let cheek = smoothStep(4, -10, hly) * (isSlender ? 1.9 : (isChonky ? 2.9 : 2.4))
        let hRx: Float = ((isSlender ? 20.4 : (isChonky ? 22.4 : 21.8)) + cheek) * (1 + hsq * 0.08)
        let hRy: Float = (isSlender ? 17.2 : (isChonky ? 18.1 : 17.8)) * (1 - hsq * 0.14)
        let dHead = sdEllipsoidLocal(hlx, hly + hsq * 2.2, hlz, hRx, hRy, 19.0 * (1 + hsq * 0.04))

        let earR0: Float = isSlender ? 8.0 : (isChonky ? 8.4 : 8.2)
        let earR1: Float = isSlender ? 2.1 : (isChonky ? 2.4 : 2.2)
        let dEarL = sdRoundCone(p, sc.earL0, sc.earL1, earR0, earR1)
        let dEarR = sdRoundCone(p, sc.earR0, sc.earR1, earR0, earR1)
        let dEars = min(dEarL, dEarR)
        let dHeadWithEars = smin(dHead, dEars, 3.2)

        var d = smin(dBody, dHeadWithEars, 5.0)

        let dFL = min(sdRoundCone(p, sc.shL, sc.elL, 5.6 * ls, 4.5 * ls), sdRoundCone(p, sc.elL, sc.ftL, 4.5 * ls, 4.4 * ls))
        let dFR = min(sdRoundCone(p, sc.shR, sc.elR, 5.6 * ls, 4.5 * ls), sdRoundCone(p, sc.elR, sc.ftR, 4.5 * ls, 4.4 * ls))
        let dBL = min(sdRoundCone(p, sc.hipL, sc.knL, 7.2 * ls, 5.2 * ls), sdRoundCone(p, sc.knL, sc.bkL, 5.1 * ls, 4.5 * ls))
        let dBR = min(sdRoundCone(p, sc.hipR, sc.knR, 7.2 * ls, 5.2 * ls), sdRoundCone(p, sc.knR, sc.bkR, 5.1 * ls, 4.5 * ls))
        let dLegs = min(min(dFL, dFR), min(dBL, dBR))
        d = smin(d, dLegs, 3.2)

        var dTail = sdRoundCone(p, sc.t0, sc.t1, 4.6 * tl, 4.2 * tl)
        dTail = min(dTail, sdRoundCone(p, sc.t1, sc.t2, 4.2 * tl, 3.8 * tl))
        dTail = min(dTail, sdRoundCone(p, sc.t2, sc.t3, 3.8 * tl, 3.4 * tl))
        dTail = min(dTail, sdRoundCone(p, sc.t3, sc.t4, 3.4 * tl, 3.0 * tl))
        dTail = min(dTail, sdRoundCone(p, sc.t4, sc.t5, 3.0 * tl, 2.7 * tl))
        dTail = min(dTail, sdRoundCone(p, sc.t5, sc.t6, 2.7 * tl, 2.5 * tl))
        d = smin(d, dTail, 3.0)

        var dAcc: Float = 1e5
        var accMat: Int = 0
        if sc.accessory != .none {
            let collarC = sc.neck * 0.48 + sc.chest * 0.52
            let np = p - collarC
            let nlx = Vec3.dot(np, sc.bodyR)
            let nly = Vec3.dot(np, sc.bodyU)
            let nlz = Vec3.dot(np, sc.bodyF)
            let cy = nly * 0.96 - nlz * 0.28
            let cz = nly * 0.28 + nlz * 0.96

            switch sc.accessory {
            case .bellCollar:
                let ringR = sqrtf(nlx * nlx + cz * cz) - 11.8 * ts
                let dCollar = sqrtf(ringR * ringR + cy * cy) - 2.55
                let bellC = collarC + sc.bodyF * (13.6 * ts) - sc.bodyU * 4.2
                let dBell = sdSphere(p, bellC, 4.1)
                if dBell < dCollar { dAcc = dBell; accMat = 6 } else { dAcc = dCollar; accMat = 5 }
            case .scarf:
                let rib = sinf(atan2f(cz, nlx) * 14.0) * 0.24
                let ringR = sqrtf(nlx * nlx + cz * cz) - 12.6 * ts
                let dWrap = sqrtf(ringR * ringR + cy * cy) - (3.85 + rib)
                let st0 = collarC + sc.bodyF * (12.0 * ts) + sc.bodyR * (4.2 * ts) - sc.bodyU * 1.5
                let st1 = collarC + sc.bodyF * (14.4 * ts) + sc.bodyR * (7.8 * ts) - sc.bodyU * 14.0
                dAcc = smin(dWrap, sdRoundCone(p, st0, st1, 3.6, 2.9), 1.5)
                accMat = 7
            case .sunglasses:
                let sy = hly + hsq * 1.6
                let dLensL = sdEllipsoidLocal(hlx - 7.8, sy - 0.8, hlz - 19.3, 6.9, 5.5, 2.7)
                let dLensR = sdEllipsoidLocal(hlx + 7.8, sy - 0.8, hlz - 19.3, 6.9, 5.5, 2.7)
                let hlV = Vec3(hlx, sy, hlz)
                let dBridge = sdRoundCone(hlV, Vec3(-2.6, 2.3, 20.5), Vec3(2.6, 2.3, 20.5), 1.05, 1.05)
                let dArmL = sdRoundCone(hlV, Vec3(13.8, 2.2, 17.6), Vec3(18.8, 3.2, 4.0), 0.95, 0.85)
                let dArmR = sdRoundCone(hlV, Vec3(-13.8, 2.2, 17.6), Vec3(-18.8, 3.2, 4.0), 0.95, 0.85)
                dAcc = min(min(dLensL, dLensR), min(dBridge, min(dArmL, dArmR)))
                accMat = 8
            case .pinkBow:
                let ringR = sqrtf(nlx * nlx + cz * cz) - 11.8 * ts
                let dRib = sqrtf(ringR * ringR + cy * cy) - 2.10
                let bowC = collarC + sc.bodyF * (13.8 * ts) - sc.bodyU * 2.5
                let dLobeL = sdRoundCone(p, bowC, bowC + sc.bodyR * 8.4 + sc.bodyU * 1.4 - sc.bodyF * 1.0, 2.0, 4.4)
                let dLobeR = sdRoundCone(p, bowC, bowC - sc.bodyR * 8.4 + sc.bodyU * 1.4 - sc.bodyF * 1.0, 2.0, 4.4)
                let dKnot = sdSphere(p, bowC + sc.bodyF * 1.1, 3.0)
                dAcc = min(dRib, min(dKnot, min(dLobeL, dLobeR)))
                accMat = 9
            case .none:
                break
            }
        }
        if dAcc < d { return (dAcc, accMat) }

        let matId: Int
        if dEars < dHead - 0.5 && dEars <= d + 1.2 { matId = 2 }
        else if dHead <= dBody + 1.0 && dHead <= dLegs && dHead <= dTail { matId = 1 }
        else if dTail <= dBody && dTail <= dLegs { matId = 4 }
        else {
            let dPaw: Float
            let pawR: Float = isSlender ? 6.4 : 5.2
            dPaw = min(min(sdSphere(p, sc.ftL, pawR), sdSphere(p, sc.ftR, pawR)),
                       min(sdSphere(p, sc.bkL, pawR), sdSphere(p, sc.bkR, pawR)))
            matId = (dPaw <= d + 1.8) ? 3 : 0
        }
        return (d, matId)
    }

    private static func calcNormal(_ sc: SdfScene, _ p: Vec3) -> Vec3 {
        let e: Float = 0.50
        let d1 = mapSdf(sc, Vec3(p.x + e, p.y - e, p.z - e)).0
        let d2 = mapSdf(sc, Vec3(p.x - e, p.y - e, p.z + e)).0
        let d3 = mapSdf(sc, Vec3(p.x - e, p.y + e, p.z - e)).0
        let d4 = mapSdf(sc, Vec3(p.x + e, p.y + e, p.z + e)).0
        return Vec3(d1 - d2 - d3 + d4, -d1 - d2 + d3 + d4, -d1 + d2 - d3 + d4).normalized()
    }

    private static func shadeSurface(_ sc: SdfScene, _ p: Vec3, _ n: Vec3, _ viewDir: Vec3, _ matId: Int) -> (Float, Float, Float) {
        let bp = p - sc.mid
        let blx = Vec3.dot(bp, sc.bodyR)
        let bly = Vec3.dot(bp, sc.bodyU)
        let blz = Vec3.dot(bp, sc.bodyF)

        let hp = p - sc.head
        let hlx = Vec3.dot(hp, sc.headR)
        let hly = Vec3.dot(hp, sc.headU)
        let hlz = Vec3.dot(hp, sc.headF)

        var cr: Float = 0.045, cg: Float = 0.048, cb: Float = 0.058
        var rimR: Float = 0.36, rimG: Float = 0.37, rimB: Float = 0.42
        var rimStrength: Float = 0.42
        var diffBoost: Float = 0.16

        if matId >= 5 {
            if matId == 5 {
                cr = 0.86; cg = 0.14; cb = 0.18
                rimR = 1.0; rimG = 0.45; rimB = 0.48; rimStrength = 0.25; diffBoost = 0.30
            } else if matId == 6 {
                cr = 0.98; cg = 0.78; cb = 0.22
                rimR = 1.0; rimG = 0.96; rimB = 0.70; rimStrength = 0.45; diffBoost = 0.34
                let tsB: Float = (sc.skin == .siamese) ? 0.89 : 1.12
                let bellC = sc.neck * 0.48 + sc.chest * 0.52 + sc.bodyF * (13.6 * tsB) - sc.bodyU * 4.2
                let by = Vec3.dot(p - bellC, sc.bodyU)
                let bx = abs(Vec3.dot(p - bellC, sc.bodyR))
                if by < -1.1 && by > -2.3 && bx < 2.2 { cr = 0.24; cg = 0.16; cb = 0.05 }
            } else if matId == 7 {
                let stripe = smoothStep(0.55, 0.85, sinf((blz + blx) * 0.65))
                cr = 0.30 + stripe * 0.58; cg = 0.72 + stripe * 0.20; cb = 0.64 + stripe * 0.24
                rimR = 0.85; rimG = 0.98; rimB = 0.95; rimStrength = 0.22; diffBoost = 0.28
            } else if matId == 8 {
                let sy = hly + clamp(sc.pose.headSquash, 0, 1) * 1.6
                let lx = abs(hlx) - 7.8
                let ly = sy - 0.8
                let inLens = (hlz > 19.2) && ((lx * lx) / (6.0 * 6.0) + (ly * ly) / (4.7 * 4.7) < 1.0)
                if inLens {
                    let sheen = smoothStep(1.4, 0.2, abs(lx * 0.75 - ly * 0.65 + 1.2))
                    cr = 0.07 + sheen * 0.45; cg = 0.08 + sheen * 0.58; cb = 0.11 + sheen * 0.72
                    rimR = 0.55; rimG = 0.78; rimB = 0.98; rimStrength = 0.35; diffBoost = 0.18
                } else {
                    cr = 0.88; cg = 0.66; cb = 0.46
                    rimR = 1.0; rimG = 0.88; rimB = 0.70; rimStrength = 0.42; diffBoost = 0.34
                }
            } else {
                cr = 0.96; cg = 0.56; cb = 0.69
                rimR = 1.0; rimG = 0.85; rimB = 0.90; rimStrength = 0.28; diffBoost = 0.28
            }
        } else {
        switch sc.skin {
        case .siamese:
            cr = 0.93; cg = 0.88; cb = 0.79
            rimR = 1.0; rimG = 0.96; rimB = 0.88; rimStrength = 0.18; diffBoost = 0.26
            if matId == 2 || matId == 3 || matId == 4 {
                cr = 0.21; cg = 0.15; cb = 0.12; rimR = 0.54; rimG = 0.43; rimB = 0.35; rimStrength = 0.26
            } else if matId == 1 {
                let mask = smoothStep(6.0, 15.2, hlz) * smoothStep(16.2, 6.8, sqrtf(hlx * hlx + (hly + 0.8) * (hly + 0.8)))
                cr += (0.20 - cr) * mask; cg += (0.145 - cg) * mask; cb += (0.115 - cb) * mask
            } else if matId == 0 {
                let saddle = smoothStep(-2.5, 6.5, bly) * smoothStep(14.5, 4.5, abs(blx)) * smoothStep(15.0, -1.0, blz)
                cr += (0.48 - cr) * saddle * 0.72; cg += (0.40 - cg) * saddle * 0.72; cb += (0.34 - cb) * saddle * 0.72
            }

        case .darkTabby:
            cr = 0.19; cg = 0.195; cb = 0.205
            rimR = 0.60; rimG = 0.62; rimB = 0.65; rimStrength = 0.34; diffBoost = 0.24
            if matId == 3 {
                cr = 0.048; cg = 0.050; cb = 0.056
            } else if matId == 2 {
                cr = 0.082; cg = 0.084; cb = 0.090
            } else if matId == 4 {
                let td = (p - sc.t0).length()
                if td > 34 || sinf(td * 0.78) > 0.08 { cr = 0.048; cg = 0.050; cb = 0.056 }
            } else if matId == 1 {
                let cheekDust = smoothStep(2.0, -8.0, hly) * smoothStep(7.0, 15.0, abs(hlx)) * 0.22
                cr += 0.12 * cheekDust; cg += 0.12 * cheekDust; cb += 0.13 * cheekDust
                let mStripe: Float = (hly > 4.5 && hlz > 3.0 && abs(hlx) < 13.0) ? smoothStep(0.18, 0.58, cosf(hlx * 0.74)) : 0
                let cStripe: Float = (hly < 2.5 && hly > -9.0 && abs(hlx) > 8.0) ? smoothStep(0.15, 0.55, sinf(hly * 0.85)) : 0
                let sAmt = max(mStripe, cStripe)
                cr += (0.048 - cr) * sAmt; cg += (0.050 - cg) * sAmt; cb += (0.056 - cb) * sAmt
            } else if matId == 0 {
                let flankSheen = smoothStep(5.0, -6.0, bly) * 0.42
                cr += 0.10 * flankSheen; cg += 0.105 * flankSheen; cb += 0.11 * flankSheen
                let spine = smoothStep(5.8, 2.2, abs(blx)) * smoothStep(3.0, 8.5, bly)
                let wave = sinf(blz * 0.46 + abs(blx) * 0.22 + sinf(bly * 0.28) * 1.0)
                let ribs = smoothStep(0.18, 0.62, wave) * smoothStep(-9.5, -0.5, bly)
                let stripe = max(spine, ribs * smoothStep(14.0, 6.5, blz))
                cr += (0.046 - cr) * stripe; cg += (0.048 - cg) * stripe; cb += (0.054 - cb) * stripe
                let ruff = smoothStep(4.5, 12.0, blz) * smoothStep(9.5, 2.5, abs(blx)) * smoothStep(-6.5, 1.5, bly) * smoothStep(7.5, 2.5, bly)
                cr += (0.64 - cr) * ruff * 0.68; cg += (0.66 - cg) * ruff * 0.68; cb += (0.68 - cb) * ruff * 0.68
            }
        }
        }

        let keyDir = Vec3(-0.42, 0.72, 0.55).normalized()
        let ndl = clamp(Vec3.dot(n, keyDir), 0, 1)
        let hemi = 0.5 + 0.5 * n.y
        let ndv = clamp(Vec3.dot(n, viewDir), 0, 1)
        let fresnel = powf(1 - ndv, 2.6)

        let ao1 = clamp(mapSdf(sc, p + n * 4.2).0 / 4.2, 0.28, 1)
        let ao = 0.48 + 0.52 * ao1

        let shade = (0.72 + ndl * diffBoost + hemi * 0.14) * ao
        var r = cr * shade + rimR * fresnel * rimStrength
        var g = cg * shade + rimG * fresnel * rimStrength
        var b = cb * shade + rimB * fresnel * rimStrength

        if matId == 1 && hlz > 4.0 {
            let hLen = sqrtf(hlx * hlx + hly * hly + hlz * hlz) + 1e-5
            let az = atan2f(hlx, hlz)
            let el = asinf(clamp(hly / hLen, -1, 1))

            let side: Float = (az >= 0) ? 1 : -1
            let ex = (az - side * 0.43) * 21.0
            let ey = (el - 0.04) * 18.5
            let eyeR: Float = 5.4
            let distToEye = sqrtf(ex * ex + ey * ey)

            if distToEye < eyeR + 2.2 {
                let pose = sc.pose
                let hollow = false
                let erR, erG, erB, puR, puG, puB: Float
                switch sc.skin {
                case .siamese:   erR = 0.52; erG = 0.79; erB = 0.98; puR = 0.04; puG = 0.06; puB = 0.12
                case .darkTabby: erR = 0.84; erG = 0.87; erB = 0.46; puR = 0.05; puG = 0.05; puB = 0.06
                }
                let lidR: Float = (sc.skin == .darkTabby) ? erR : 0.18
                let lidG: Float = (sc.skin == .darkTabby) ? erG : 0.11
                let lidB: Float = (sc.skin == .darkTabby) ? erB : 0.08

                if pose.eyeDizzy > 0.4 {
                    let ang = atan2f(ey, ex) + pose.eyePhase * 7.5 * side
                    let spiral = sinf(distToEye * 1.85 - ang)
                    let m = smoothStep(eyeR + 0.4, eyeR - 0.6, distToEye) * smoothStep(0.15, 0.55, spiral)
                    r += (0.95 - r) * m; g += (0.76 - g) * m; b += (0.24 - b) * m
                } else if pose.eyeHappy > 0.45 {
                    let arcY = cosf(clamp(ex / (eyeR * 0.95), -1, 1) * 1.45) * 2.4 - 0.6
                    let m = smoothStep(1.45, 0.55, abs(ey - arcY)) * smoothStep(eyeR, eyeR - 1.2, abs(ex))
                    r += (lidR - r) * m; g += (lidG - g) * m; b += (lidB - b) * m
                } else if pose.eyeOpen < 0.20 {
                    let arcY = -cosf(clamp(ex / (eyeR * 0.9), -1, 1) * 1.4) * 1.8 + 0.4
                    let m = smoothStep(1.35, 0.5, abs(ey - arcY)) * smoothStep(eyeR * 0.95, eyeR * 0.72, abs(ex))
                    r += (lidR - r) * m; g += (lidG - g) * m; b += (lidB - b) * m
                } else {
                    let openScale = clamp(pose.eyeOpen, 0.22, 1)
                    let eyS = ey / openScale
                    let dEye = sqrtf(ex * ex + eyS * eyS)
                    let inside = smoothStep(eyeR + 0.45, eyeR - 0.45, dEye)
                    if inside > 0.01 {
                        let px = ex - pose.eyeLookX * 2.2
                        let py = eyS + pose.eyeLookY * 1.85
                        let dP = sqrtf(px * px + py * py)
                        if hollow {
                            let ring = smoothStep(eyeR - 2.45, eyeR - 1.50, dEye)
                            let pupilTrack = smoothStep(2.55, 1.85, dP)
                            let irisMask = clamp(ring + (1 - pupilTrack) * 0.38, 0, 1)
                            var hr = puR + (erR - puR) * irisMask
                            var hg = puG + (erG - puG) * irisMask
                            var hb = puB + (erB - puB) * irisMask
                            let gleam = smoothStep(1.30, 0.35, sqrtf((px + 1.0) * (px + 1.0) + (py - 1.15) * (py - 1.15)))
                            hr += (1.0 - hr) * gleam * 0.55; hg += (0.92 - hg) * gleam * 0.55; hb += (0.55 - hb) * gleam * 0.55
                            r += (hr - r) * inside; g += (hg - g) * inside; b += (hb - b) * inside
                        } else {
                            let pm = smoothStep(eyeR * 0.60 + 0.38, eyeR * 0.60 - 0.38, dP)
                            var hr = erR + (puR - erR) * pm
                            var hg = erG + (puG - erG) * pm
                            var hb = erB + (puB - erB) * pm
                            let spec = smoothStep(1.55, 0.55, sqrtf((px + 1.6) * (px + 1.6) + (py - 1.6) * (py - 1.6)))
                            hr += (1.0 - hr) * spec; hg += (1.0 - hg) * spec; hb += (1.0 - hb) * spec
                            r += (hr - r) * inside; g += (hg - g) * inside; b += (hb - b) * inside
                        }
                    }
                }
            }

            let noseX = az * 21.0
            let noseY = (el + 0.24) * 18.5
            if sc.pose.mouthOpen > 0.12 {
                let mw = 2.8 + sc.pose.mouthOpen * 2.0
                let mh = 1.8 + sc.pose.mouthOpen * 4.4
                let md = sqrtf((noseX / mw) * (noseX / mw) + ((noseY + 2.2) / mh) * ((noseY + 2.2) / mh))
                let mm = smoothStep(1.08, 0.84, md)
                if mm > 0.01 {
                    let tongue = smoothStep(0.1, -0.45, (noseY + 2.2) / mh)
                    r += (0.55 + 0.40 * tongue - r) * mm
                    g += (0.12 + 0.38 * tongue - g) * mm
                    b += (0.18 + 0.36 * tongue - b) * mm
                }
            } else {
                let nd = sqrtf((noseX / 2.2) * (noseX / 2.2) + (noseY / 1.5) * (noseY / 1.5))
                let nm = smoothStep(1.1, 0.72, nd)
                if nm > 0.01 {
                    r += (0.11 - r) * nm; g += (0.09 - g) * nm; b += (0.09 - b) * nm
                }
            }

            if sc.pose.spinnerAlpha > 0.05 && el > 0.15 {
                let sx = az * 21.0
                let sy = (el - 0.54) * 19.0
                let sr = sqrtf(sx * sx + sy * sy)
                if sr > 2.0 && sr < 9.5 {
                    let sAng = atan2f(sy, sx) + sc.pose.spinnerPhase
                    let sector = ((sAng / (Float.pi * 2)).truncatingRemainder(dividingBy: 1) + 1).truncatingRemainder(dividingBy: 1)
                    let idx = sector * 8
                    let frac = idx - floorf(idx)
                    let dotD = sqrtf(powf(abs(frac - 0.5) * sr * 0.78, 2) + powf(abs(sr - 5.4), 2))
                    let m = smoothStep(1.55, 0.75, dotD) * sc.pose.spinnerAlpha
                    if m > 0.01 {
                        let bright = 0.28 + 0.72 * (1 - sector)
                        r += (bright - r) * m; g += (bright - g) * m; b += (bright - b) * m
                    }
                }
            }
        }

        return (clamp(r, 0, 1), clamp(g, 0, 1), clamp(b, 0, 1))
    }

    func render(in ctx: CGContext, bounds: CGRect, scale: CGFloat, skin: CatSkin, pose: Pose3D, baseYawDeg: Float, showBones: Bool, accessory: CatAccessory = .none) {
        let w = bufW, h = bufH
        let sc = CatSdfRenderer.buildScene(skin: skin, pose: pose, baseYawDeg: baseYawDeg, accessory: accessory)

        let s = Float(scale) * 0.95
        let invS = 1.0 / s
        let cx = Float(w) * 0.5
        let groundCy = Float(h) * 0.58 + 32.0 * Float(scale)

        let rayDir = Vec3(0, -CatSdfRenderer.sinElev, -CatSdfRenderer.cosElev)
        let viewDir = Vec3(0, CatSdfRenderer.sinElev, CatSdfRenderer.cosElev)

        let bcSx = cx + sc.boundCenter.x * s
        let bcSy = groundCy - (sc.boundCenter.y * CatSdfRenderer.cosElev - sc.boundCenter.z * CatSdfRenderer.sinElev) * s
        let padR = (sc.boundRadius + 10) * s
        let minX = max(0, Int(floorf(bcSx - padR)))
        let maxX = min(w - 1, Int(ceilf(bcSx + padR)))
        let minY = max(0, Int(floorf(bcSy - padR)))
        let maxY = min(h - 1, Int(ceilf(bcSy + padR + 26 * s)))

        let outlineWorld: Float = 5.35
        let aaWorld = max(0.65, 0.92 * invS)
        let outlineLimit = outlineWorld + aaWorld + 1.8
        let shCx = (sc.pelvis.x + sc.chest.x) * 0.5 + 3.5
        let shCz = (sc.pelvis.z + sc.chest.z) * 0.5 - 2.0
        let shScale = max(0.35, pose.shadowScale)
        let shAlpha = CatSdfRenderer.clamp(pose.shadowAlpha, 0, 1)
        let invShRx: Float = 1.0 / (27.0 * shScale)
        let invShRz: Float = 1.0 / (23.0 * shScale)

        memset(pixels, 0, w * h * 4)

        let pixPtr = pixels
        let tile = 4
        let tileHalfDiagWorld = 3.0 * invS
        let tileSkipThreshold = outlineLimit + tileHalfDiagWorld + 1.5
        let tileRows = max(0, (maxY - minY + tile) / tile)

        DispatchQueue.concurrentPerform(iterations: tileRows) { tr in
            let ty0 = minY + tr * tile
            let ty1 = min(maxY, ty0 + tile - 1)
            let midPy = Float(ty0 + ty1) * 0.5
            let midSyW = (groundCy - midPy) * invS
            let midRoY = midSyW * CatSdfRenderer.cosElev + viewDir.y * 95
            let midRoZ = -midSyW * CatSdfRenderer.sinElev + viewDir.z * 95

            var tx0 = minX
            while tx0 <= maxX {
                let tx1 = min(maxX, tx0 + tile - 1)
                let midPx = Float(tx0 + tx1) * 0.5
                let midRoX = (midPx - cx) * invS

                var catPossible = false
                let ocX = sc.boundCenter.x - midRoX
                let ocY = sc.boundCenter.y - midRoY
                let ocZ = sc.boundCenter.z - midRoZ
                let proj = ocX * rayDir.x + ocY * rayDir.y + ocZ * rayDir.z
                let perp2 = (ocX * ocX + ocY * ocY + ocZ * ocZ) - proj * proj
                let br = sc.boundRadius + outlineWorld + tileHalfDiagWorld + 2
                var tileEntryT: Float = 0
                var tileMaxT: Float = 0

                if perp2 <= br * br {
                    let halfChord = sqrtf(max(0, br * br - perp2))
                    tileEntryT = max(0, proj - halfChord)
                    tileMaxT = proj + halfChord
                    var ct = tileEntryT
                    var cMin: Float = 1e6
                    for _ in 0..<14 {
                        let cpos = Vec3(midRoX, midRoY + rayDir.y * ct, midRoZ + rayDir.z * ct)
                        let cd = CatSdfRenderer.mapSdf(sc, cpos).0
                        if cd < cMin { cMin = cd }
                        if cd < tileSkipThreshold { catPossible = true; break }
                        ct += cd
                        if ct > tileMaxT { break }
                    }
                    if cMin < tileSkipThreshold { catPossible = true }
                }

                var shadowPossible = false
                if shAlpha > 0.02 {
                    let tg = midRoY / CatSdfRenderer.sinElev
                    let gz = midRoZ + rayDir.z * tg
                    let dxS = (midRoX - shCx) * invShRx
                    let dzS = (gz - shCz) * invShRz
                    if dxS * dxS + dzS * dzS < 2.35 { shadowPossible = true }
                }

                if catPossible || shadowPossible {
                    for py in ty0...ty1 {
                        let row = pixPtr.advanced(by: py * w * 4)
                        let syW = (groundCy - Float(py)) * invS
                        let roY = syW * CatSdfRenderer.cosElev + viewDir.y * 95
                        let roZ = -syW * CatSdfRenderer.sinElev + viewDir.z * 95
                        let tg = roY / CatSdfRenderer.sinElev
                        let gz = roZ + rayDir.z * tg
                        let dzS = (gz - shCz) * invShRz
                        let dzS2 = dzS * dzS

                        for px in tx0...tx1 {
                            let roX = (Float(px) - cx) * invS
                            var hit = false
                            var minDist: Float = 1e6
                            var hitPos = Vec3(0, 0, 0)
                            var hitMat = 0

                            if catPossible {
                                var t = tileEntryT
                                for _ in 0..<20 {
                                    let pos = Vec3(roX, roY + rayDir.y * t, roZ + rayDir.z * t)
                                    let (d, m) = CatSdfRenderer.mapSdf(sc, pos)
                                    if d < minDist { minDist = d }
                                    if d < 0.28 {
                                        hit = true; hitPos = pos; hitMat = m; break
                                    }
                                    t += d * 0.95
                                    if t > tileMaxT { break }
                                }
                            }

                            var shadowA: Float = 0
                            if shadowPossible && !hit {
                                let dxS = (roX - shCx) * invShRx
                                let d2 = dxS * dxS + dzS2
                                if d2 < 1.85 { shadowA = expf(-d2 * 2.15) * 0.24 * shAlpha }
                            }

                            var outR: Float = 0, outG: Float = 0, outB: Float = 0, outA: Float = shadowA
                            if hit {
                                let n = CatSdfRenderer.calcNormal(sc, hitPos)
                                let (fr, fg, fb) = CatSdfRenderer.shadeSurface(sc, hitPos, n, viewDir, hitMat)
                                outR = fr; outG = fg; outB = fb; outA = 1
                            } else if minDist < outlineLimit {
                                let borderAlpha = CatSdfRenderer.smoothStep(outlineWorld + aaWorld, outlineWorld - aaWorld, minDist)
                                let haloAlpha = CatSdfRenderer.smoothStep(outlineLimit, outlineWorld, minDist) * 0.14
                                let bgShadowA = max(shadowA, haloAlpha)
                                let totalA = borderAlpha + bgShadowA * (1 - borderAlpha)
                                if totalA > 1e-4 {
                                    outR = (0.975 * borderAlpha) / totalA
                                    outG = (0.975 * borderAlpha) / totalA
                                    outB = (0.965 * borderAlpha) / totalA
                                    outA = totalA
                                }
                            }

                            if outA > 0.004 {
                                let idx = px * 4
                                let aByte = UInt8(CatSdfRenderer.clamp(outA * 255 + 0.5, 0, 255))
                                row[idx + 0] = UInt8(CatSdfRenderer.clamp(outR * outA * 255 + 0.5, 0, Float(aByte)))
                                row[idx + 1] = UInt8(CatSdfRenderer.clamp(outG * outA * 255 + 0.5, 0, Float(aByte)))
                                row[idx + 2] = UInt8(CatSdfRenderer.clamp(outB * outA * 255 + 0.5, 0, Float(aByte)))
                                row[idx + 3] = aByte
                            }
                        }
                    }
                }
                tx0 += tile
            }
        }

        // Draw premultiplied RGBA buffer into Cocoa CGContext
        if let bmpCtx = CGContext(
            data: pixels,
            width: w, height: h,
            bitsPerComponent: 8, bytesPerRow: w * 4,
            space: CatSdfRenderer.colorSpace,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ), let img = bmpCtx.makeImage() {
            ctx.draw(img, in: bounds)
        }

        drawFxAndBones(in: ctx, bounds: bounds, sc: sc, cx: cx, groundCy: groundCy, s: s, showBones: showBones)
    }

    private func projCocoa(_ w: Vec3, _ cx: Float, _ groundCy: Float, _ s: Float, _ h: CGFloat) -> CGPoint {
        let sx = CGFloat(cx + w.x * s)
        let topY = CGFloat(groundCy - (w.y * CatSdfRenderer.cosElev - w.z * CatSdfRenderer.sinElev) * s)
        return CGPoint(x: sx, y: h - topY)
    }

    private func drawFxAndBones(in ctx: CGContext, bounds: CGRect, sc: SdfScene, cx: Float, groundCy: Float, s: Float, showBones: Bool) {
        let pose = sc.pose
        let h = bounds.height
        let sf = CGFloat(s)
        let headP = projCocoa(sc.head, cx, groundCy, s, h)

        // 1. Crisp paw-swat comic ticks
        if pose.fxImpactL > 0.05 { drawImpactTicks(ctx, projCocoa(sc.ftL, cx, groundCy, s, h), CGFloat(pose.fxImpactL), sf) }
        if pose.fxImpactR > 0.05 { drawImpactTicks(ctx, projCocoa(sc.ftR, cx, groundCy, s, h), CGFloat(pose.fxImpactR), sf) }

        // 2. Floating golden hearts & purr lines
        if pose.fxHearts > 0.05 {
            for i in 0..<3 {
                let phase = (pose.fxPhase * 1.1 + Float(i) * 0.33).truncatingRemainder(dividingBy: 1)
                let xOff = CGFloat((Float(i - 1) * 24 + sinf(pose.fxPhase * 3.5 + Float(i) * 2) * 6)) * sf
                let yOff = CGFloat(24 + phase * 24) * sf
                let alpha = CGFloat(pose.fxHearts * sinf(phase * .pi))
                if alpha > 0.04 {
                    ctx.setFillColor(NSColor(calibratedRed: 0.92, green: 0.72, blue: 0.24, alpha: alpha).cgColor)
                    let r = CGFloat(4.6 + Float(i) * 0.5) * sf
                    ctx.fillEllipse(in: CGRect(x: headP.x + xOff - r, y: headP.y + yOff - r, width: r * 2, height: r * 2))
                }
            }
        }

        // 3. Orbiting 3D dizzy stars
        if pose.fxStars > 0.05 {
            ctx.setFillColor(NSColor(calibratedRed: 0.92, green: 0.72, blue: 0.24, alpha: CGFloat(pose.fxStars)).cgColor)
            for i in 0..<3 {
                let ang = pose.fxPhase * 4.5 + Float(i) * (Float.pi * 2 / 3)
                let sx = headP.x + CGFloat(cosf(ang) * 26) * sf
                let sy = headP.y + CGFloat(26 - sinf(ang) * 8) * sf
                let sz = CGFloat(5.0 + 1.3 * sinf(ang)) * sf
                drawStar(ctx, x: sx, y: sy, r: sz)
            }
        }

        // 3b. Tired sweat drop & soft panting breath puffs
        if pose.fxSweat > 0.05 {
            let dropPhase = (pose.fxPhase * 0.95).truncatingRemainder(dividingBy: 1)
            let dropAlpha = CGFloat(pose.fxSweat * sinf(dropPhase * .pi))
            if dropAlpha > 0.06 {
                let dx = headP.x + 18.5 * sf
                let dy = headP.y + (12 - CGFloat(dropPhase) * 13) * sf
                let dr = 4.2 * sf
                ctx.saveGState()
                ctx.beginPath()
                ctx.move(to: CGPoint(x: dx, y: dy + dr * 1.35))
                ctx.addCurve(to: CGPoint(x: dx, y: dy - dr * 1.15), control1: CGPoint(x: dx - dr * 1.1, y: dy - dr * 0.25), control2: CGPoint(x: dx - dr * 0.85, y: dy - dr * 1.15))
                ctx.addCurve(to: CGPoint(x: dx, y: dy + dr * 1.35), control1: CGPoint(x: dx + dr * 0.85, y: dy - dr * 1.15), control2: CGPoint(x: dx + dr * 1.1, y: dy - dr * 0.25))
                ctx.closePath()
                ctx.setFillColor(NSColor(calibratedRed: 0.46, green: 0.78, blue: 0.98, alpha: 0.92 * dropAlpha).cgColor)
                ctx.setStrokeColor(NSColor(calibratedRed: 0.21, green: 0.53, blue: 0.81, alpha: 0.92 * dropAlpha).cgColor)
                ctx.setLineWidth(max(1.0, 1.2 * sf))
                ctx.drawPath(using: .fillStroke)
                ctx.restoreGState()
            }
            for i in 0..<2 {
                let puffPhase = (pose.fxPhase * 1.35 + Float(i) * 0.5).truncatingRemainder(dividingBy: 1)
                let puffAlpha = CGFloat(pose.fxSweat * sinf(puffPhase * .pi) * 0.72)
                if puffAlpha > 0.05 {
                    let px = headP.x - CGFloat(14 + puffPhase * 14) * sf
                    let py = headP.y + CGFloat(-4 + puffPhase * 9) * sf
                    let pr = CGFloat(2.4 + puffPhase * 2.8) * sf
                    ctx.setFillColor(NSColor(calibratedRed: 0.97, green: 0.98, blue: 1.0, alpha: puffAlpha).cgColor)
                    ctx.fillEllipse(in: CGRect(x: px - pr, y: py - pr, width: pr * 2, height: pr * 2))
                }
            }
        }

        // 4. Floating Zzz
        if pose.fxZzz > 0.05 {
            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
            for i in 0..<3 {
                let phase = (pose.fxPhase * 0.42 + Float(i) * 0.33).truncatingRemainder(dividingBy: 1)
                let alpha = CGFloat(pose.fxZzz * sinf(phase * .pi))
                if alpha > 0.04 {
                    let attrs: [NSAttributedString.Key: Any] = [
                        .font: NSFont.boldSystemFont(ofSize: max(7, CGFloat(8.5 + phase * 4.5) * sf)),
                        .foregroundColor: NSColor(calibratedRed: 0.37, green: 0.40, blue: 0.46, alpha: alpha)
                    ]
                    ("Z" as NSString).draw(at: CGPoint(x: headP.x + CGFloat(14 + phase * 18) * sf, y: headP.y + CGFloat(10 + phase * 32) * sf), withAttributes: attrs)
                }
            }
            NSGraphicsContext.restoreGraphicsState()
        }

        // 5. Bouncy comic MEOW! bubble
        if pose.fxMeow > 0.05 {
            let pop = CGFloat(0.88 + 0.16 * pose.fxMeow)
            let bw = 78 * sf * pop
            let bh = 25 * sf * pop
            let bx = headP.x - bw * 0.5
            let by = headP.y + 46 * sf - bh * 0.5
            let a = CGFloat(CatSdfRenderer.clamp(pose.fxMeow * 1.4, 0, 1))
            let rect = CGRect(x: bx, y: by, width: bw, height: bh)
            let path = CGPath(roundedRect: rect, cornerWidth: bh * 0.48, cornerHeight: bh * 0.48, transform: nil)
            ctx.setFillColor(NSColor(calibratedWhite: 1, alpha: a).cgColor)
            ctx.setStrokeColor(NSColor(calibratedRed: 0.07, green: 0.07, blue: 0.09, alpha: a).cgColor)
            ctx.setLineWidth(max(1.6, 2.2 * sf))
            ctx.addPath(path); ctx.drawPath(using: .fillStroke)

            NSGraphicsContext.saveGraphicsState()
            NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
            let attrs: [NSAttributedString.Key: Any] = [
                .font: NSFont.boldSystemFont(ofSize: max(7.5, 9.4 * sf * pop)),
                .foregroundColor: NSColor(calibratedRed: 0.07, green: 0.07, blue: 0.09, alpha: a)
            ]
            let txt = "MEOW!" as NSString
            let tsz = txt.size(withAttributes: attrs)
            txt.draw(at: CGPoint(x: headP.x - tsz.width * 0.5, y: by + (bh - tsz.height) * 0.5), withAttributes: attrs)
            NSGraphicsContext.restoreGraphicsState()
        }

        // 6. Optional "Show 3D Bones" skeleton overlay
        if pose.fxButterfly > 0.05 {
            let bt = pose.fxPhase * 2.5
            let bx = headP.x + CGFloat(sinf(bt)) * 32 * sf
            let by = headP.y + CGFloat(34 + sinf(bt * 2.0) * 11) * sf
            let flap = CGFloat(0.28 + 0.72 * abs(cosf(pose.fxPhase * 16.0)))
            let a = CGFloat(min(1, max(0, pose.fxButterfly)))
            let tilt = CGFloat(-cosf(bt) * 0.31)

            for i in 1...2 {
                let pt = bt - Float(i) * 0.24
                let sx = headP.x + CGFloat(sinf(pt)) * 32 * sf
                let sy = headP.y + CGFloat(34 + sinf(pt * 2.0) * 11) * sf
                let sa = a * CGFloat(0.55 - Float(i) * 0.18)
                let sr = CGFloat(2.2 - Float(i) * 0.45) * sf
                ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.89, blue: 0.47, alpha: sa).cgColor)
                ctx.fillEllipse(in: CGRect(x: sx - sr, y: sy - sr, width: sr * 2, height: sr * 2))
            }

            ctx.saveGState()
            ctx.translateBy(x: bx, y: by)
            ctx.rotate(by: tilt)
            let wu = 6.2 * sf * flap, hu = 4.6 * sf
            let wl = 4.5 * sf * flap, hl = 3.5 * sf
            let pad = 1.7 * sf
            ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: a * 0.85).cgColor)
            ctx.fillEllipse(in: CGRect(x: -wu - pad, y: -pad, width: wu + pad * 2, height: hu + pad * 2))
            ctx.fillEllipse(in: CGRect(x: -pad, y: -pad, width: wu + pad * 2, height: hu + pad * 2))
            ctx.fillEllipse(in: CGRect(x: -wl - pad, y: -hl - pad, width: wl + pad * 2, height: hl + pad * 2))
            ctx.fillEllipse(in: CGRect(x: -pad, y: -hl - pad, width: wl + pad * 2, height: hl + pad * 2))

            ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.78, blue: 0.28, alpha: a).cgColor)
            ctx.fillEllipse(in: CGRect(x: -wu, y: 0, width: wu, height: hu))
            ctx.fillEllipse(in: CGRect(x: 0, y: 0, width: wu, height: hu))
            ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.60, blue: 0.34, alpha: a).cgColor)
            ctx.fillEllipse(in: CGRect(x: -wl, y: -hl, width: wl, height: hl))
            ctx.fillEllipse(in: CGRect(x: 0, y: -hl, width: wl, height: hl))
            let bw = max(1.3, 1.8 * sf)
            ctx.setFillColor(NSColor(calibratedRed: 0.24, green: 0.16, blue: 0.13, alpha: a).cgColor)
            ctx.fillEllipse(in: CGRect(x: -bw * 0.5, y: -3.2 * sf, width: bw, height: 6.4 * sf))
            ctx.restoreGState()
        }

        if showBones {
            let pts: [CGPoint] = [
                projCocoa(sc.pelvis, cx, groundCy, s, h), projCocoa(sc.mid, cx, groundCy, s, h),
                projCocoa(sc.chest, cx, groundCy, s, h), projCocoa(sc.neck, cx, groundCy, s, h), headP,
                projCocoa(sc.earL1, cx, groundCy, s, h), projCocoa(sc.earR1, cx, groundCy, s, h),
                projCocoa(sc.shL, cx, groundCy, s, h), projCocoa(sc.elL, cx, groundCy, s, h), projCocoa(sc.ftL, cx, groundCy, s, h),
                projCocoa(sc.shR, cx, groundCy, s, h), projCocoa(sc.elR, cx, groundCy, s, h), projCocoa(sc.ftR, cx, groundCy, s, h),
                projCocoa(sc.hipL, cx, groundCy, s, h), projCocoa(sc.knL, cx, groundCy, s, h), projCocoa(sc.bkL, cx, groundCy, s, h),
                projCocoa(sc.hipR, cx, groundCy, s, h), projCocoa(sc.knR, cx, groundCy, s, h), projCocoa(sc.bkR, cx, groundCy, s, h),
                projCocoa(sc.t0, cx, groundCy, s, h), projCocoa(sc.t1, cx, groundCy, s, h), projCocoa(sc.t2, cx, groundCy, s, h),
                projCocoa(sc.t3, cx, groundCy, s, h), projCocoa(sc.t4, cx, groundCy, s, h), projCocoa(sc.t5, cx, groundCy, s, h), projCocoa(sc.t6, cx, groundCy, s, h)
            ]
            let edges: [(Int, Int)] = [
                (0,1),(1,2),(2,3),(3,4),(4,5),(4,6),
                (2,7),(7,8),(8,9),(2,10),(10,11),(11,12),
                (0,13),(13,14),(14,15),(0,16),(16,17),(17,18),
                (0,19),(19,20),(20,21),(21,22),(22,23),(23,24),(24,25)
            ]
            ctx.setStrokeColor(NSColor(calibratedRed: 0.28, green: 0.88, blue: 1.0, alpha: 0.88).cgColor)
            ctx.setLineWidth(max(1.4, 1.8 * sf))
            for (a, b) in edges {
                ctx.move(to: pts[a]); ctx.addLine(to: pts[b])
            }
            ctx.strokePath()
            ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.82, blue: 0.25, alpha: 0.95).cgColor)
            let jr = max(2.2, 2.7 * sf)
            for pt in pts { ctx.fillEllipse(in: CGRect(x: pt.x - jr, y: pt.y - jr, width: jr * 2, height: jr * 2)) }
        }
    }

    private func drawImpactTicks(_ ctx: CGContext, _ pt: CGPoint, _ intensity: CGFloat, _ sf: CGFloat) {
        ctx.setStrokeColor(NSColor(calibratedRed: 0.11, green: 0.11, blue: 0.13, alpha: 0.85 * intensity).cgColor)
        ctx.setLineWidth(max(1.4, 1.8 * sf))
        ctx.setLineCap(.round)
        for ang: CGFloat in [2.35, 2.85, 3.35] {
            let r0 = (7.5 + (1 - intensity) * 2.5) * sf
            let r1 = (13.5 + intensity * 3.5) * sf
            ctx.move(to: CGPoint(x: pt.x + cos(ang) * r0, y: pt.y - sin(ang) * r0))
            ctx.addLine(to: CGPoint(x: pt.x + cos(ang) * r1, y: pt.y - sin(ang) * r1))
        }
        ctx.strokePath()
    }

    private func drawStar(_ ctx: CGContext, x: CGFloat, y: CGFloat, r: CGFloat) {
        let ri = r * 0.36
        ctx.beginPath()
        for i in 0..<8 {
            let a = CGFloat(i) * (.pi / 4)
            let rad = (i % 2 == 0) ? r : ri
            let pt = CGPoint(x: x + cos(a) * rad, y: y + sin(a) * rad)
            if i == 0 { ctx.move(to: pt) } else { ctx.addLine(to: pt) }
        }
        ctx.closePath()
        ctx.fillPath()
    }
}
