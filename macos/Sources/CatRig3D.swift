import Foundation

// =========================================================================
// True 3D Procedural Skeletal Cat Rig + 17 Pose-Blended Clips (Swift)
// Exact parity with Windows src/CatRig3D.cs
// =========================================================================

struct Vec3 {
    var x: Float
    var y: Float
    var z: Float

    init(_ x: Float, _ y: Float, _ z: Float) {
        self.x = x; self.y = y; self.z = z
    }

    static func + (a: Vec3, b: Vec3) -> Vec3 { Vec3(a.x + b.x, a.y + b.y, a.z + b.z) }
    static func - (a: Vec3, b: Vec3) -> Vec3 { Vec3(a.x - b.x, a.y - b.y, a.z - b.z) }
    static func * (a: Vec3, s: Float) -> Vec3 { Vec3(a.x * s, a.y * s, a.z * s) }

    func length() -> Float { sqrtf(x * x + y * y + z * z) }

    func normalized() -> Vec3 {
        let l = length()
        if l < 1e-5 { return Vec3(0, 0, 1) }
        return Vec3(x / l, y / l, z / l)
    }

    static func dot(_ a: Vec3, _ b: Vec3) -> Float { a.x * b.x + a.y * b.y + a.z * b.z }

    static func cross(_ a: Vec3, _ b: Vec3) -> Vec3 {
        Vec3(a.y * b.z - a.z * b.y, a.z * b.x - a.x * b.z, a.x * b.y - a.y * b.x)
    }

    static func lerp(_ a: Vec3, _ b: Vec3, _ t: Float) -> Vec3 {
        Vec3(a.x + (b.x - a.x) * t, a.y + (b.y - a.y) * t, a.z + (b.z - a.z) * t)
    }
}

struct LegPose {
    var x: Float
    var y: Float
    var z: Float
    var curl: Float

    init(_ x: Float, _ y: Float, _ z: Float, _ curl: Float = 0) {
        self.x = x; self.y = y; self.z = z; self.curl = curl
    }

    static func lerp(_ a: LegPose, _ b: LegPose, _ t: Float) -> LegPose {
        LegPose(
            a.x + (b.x - a.x) * t,
            a.y + (b.y - a.y) * t,
            a.z + (b.z - a.z) * t,
            a.curl + (b.curl - a.curl) * t
        )
    }
}

struct Pose3D {
    var rootX: Float = 0, rootY: Float = 0, rootZ: Float = 0
    var rootYaw: Float = 0, rootPitch: Float = 0, rootRoll: Float = 0
    var pivotY: Float = 22, squash: Float = 1

    var pelvisX: Float = 0, pelvisY: Float = 22, pelvisZ: Float = -13, pelvisRoll: Float = 0
    var chestX: Float = 0, chestY: Float = 24, chestZ: Float = 11, chestRoll: Float = 0
    var headX: Float = 0, headY: Float = 44, headZ: Float = 18
    var headYaw: Float = 0, headPitch: Float = 0, headRoll: Float = 0

    var earLPitch: Float = 0, earLSplay: Float = 0
    var earRPitch: Float = 0, earRSplay: Float = 0

    var legFL = LegPose(8.5, 0, 14, 0)
    var legFR = LegPose(-8.5, 0, 14, 0)
    var legBL = LegPose(8.5, 0, -14, 0)
    var legBR = LegPose(-8.5, 0, -14, 0)

    var tailLift: Float = 0.65, tailSide: Float = 0
    var tailCurlUp: Float = 0.75, tailCurlSide: Float = 0
    var tailWave: Float = 0, tailPhase: Float = 0, tailGround: Float = 1

    var eyeOpen: Float = 1, eyeLookX: Float = 0, eyeLookY: Float = 0
    var eyeHappy: Float = 0, eyeDizzy: Float = 0, eyePhase: Float = 0
    var mouthOpen: Float = 0
    var tongueOut: Float = 0
    var mouthFish: Float = 0
    var headSquash: Float = 0
    var liquidMelt: Float = 0
    var nightWarmth: Float = 0

    var spinnerAlpha: Float = 0, spinnerPhase: Float = 0
    var shadowAlpha: Float = 1, shadowScale: Float = 1

    var fxZzz: Float = 0, fxHearts: Float = 0, fxStars: Float = 0
    var fxImpactL: Float = 0, fxImpactR: Float = 0
    var fxPurr: Float = 0, fxMeow: Float = 0, fxLoud: Float = 1, fxSweat: Float = 0, fxButterfly: Float = 0, fxAngry: Float = 0, fxTurbo: Float = 0, fxPhase: Float = 0

    static func rest() -> Pose3D { Pose3D() }

    private static func l(_ a: Float, _ b: Float, _ t: Float) -> Float { a + (b - a) * t }
    private static func wrapAngle(_ a: Float) -> Float { atan2f(sinf(a), cosf(a)) }
    private static func lAng(_ a: Float, _ b: Float, _ t: Float) -> Float { a + wrapAngle(b - a) * t }

    static func lerp(_ a: Pose3D, _ b: Pose3D, _ t: Float) -> Pose3D {
        var r = Pose3D()
        r.rootX = l(a.rootX, b.rootX, t); r.rootY = l(a.rootY, b.rootY, t); r.rootZ = l(a.rootZ, b.rootZ, t)
        r.rootYaw = lAng(a.rootYaw, b.rootYaw, t); r.rootPitch = lAng(a.rootPitch, b.rootPitch, t); r.rootRoll = lAng(a.rootRoll, b.rootRoll, t)
        r.pivotY = l(a.pivotY, b.pivotY, t); r.squash = l(a.squash, b.squash, t)

        r.pelvisX = l(a.pelvisX, b.pelvisX, t); r.pelvisY = l(a.pelvisY, b.pelvisY, t); r.pelvisZ = l(a.pelvisZ, b.pelvisZ, t); r.pelvisRoll = l(a.pelvisRoll, b.pelvisRoll, t)
        r.chestX = l(a.chestX, b.chestX, t); r.chestY = l(a.chestY, b.chestY, t); r.chestZ = l(a.chestZ, b.chestZ, t); r.chestRoll = l(a.chestRoll, b.chestRoll, t)
        r.headX = l(a.headX, b.headX, t); r.headY = l(a.headY, b.headY, t); r.headZ = l(a.headZ, b.headZ, t)
        r.headYaw = lAng(a.headYaw, b.headYaw, t); r.headPitch = l(a.headPitch, b.headPitch, t); r.headRoll = l(a.headRoll, b.headRoll, t)

        r.earLPitch = l(a.earLPitch, b.earLPitch, t); r.earLSplay = l(a.earLSplay, b.earLSplay, t)
        r.earRPitch = l(a.earRPitch, b.earRPitch, t); r.earRSplay = l(a.earRSplay, b.earRSplay, t)

        r.legFL = LegPose.lerp(a.legFL, b.legFL, t); r.legFR = LegPose.lerp(a.legFR, b.legFR, t)
        r.legBL = LegPose.lerp(a.legBL, b.legBL, t); r.legBR = LegPose.lerp(a.legBR, b.legBR, t)

        r.tailLift = l(a.tailLift, b.tailLift, t); r.tailSide = l(a.tailSide, b.tailSide, t)
        r.tailCurlUp = l(a.tailCurlUp, b.tailCurlUp, t); r.tailCurlSide = l(a.tailCurlSide, b.tailCurlSide, t)
        r.tailWave = l(a.tailWave, b.tailWave, t); r.tailPhase = l(a.tailPhase, b.tailPhase, t); r.tailGround = l(a.tailGround, b.tailGround, t)

        r.eyeOpen = l(a.eyeOpen, b.eyeOpen, t); r.eyeLookX = l(a.eyeLookX, b.eyeLookX, t); r.eyeLookY = l(a.eyeLookY, b.eyeLookY, t)
        r.eyeHappy = l(a.eyeHappy, b.eyeHappy, t); r.eyeDizzy = l(a.eyeDizzy, b.eyeDizzy, t); r.eyePhase = b.eyePhase
        r.mouthOpen = l(a.mouthOpen, b.mouthOpen, t)
        r.tongueOut = l(a.tongueOut, b.tongueOut, t)
        r.mouthFish = l(a.mouthFish, b.mouthFish, t)
        r.headSquash = l(a.headSquash, b.headSquash, t)
        r.liquidMelt = l(a.liquidMelt, b.liquidMelt, t)
        r.nightWarmth = l(a.nightWarmth, b.nightWarmth, t)

        r.spinnerAlpha = l(a.spinnerAlpha, b.spinnerAlpha, t); r.spinnerPhase = b.spinnerPhase
        r.shadowAlpha = l(a.shadowAlpha, b.shadowAlpha, t); r.shadowScale = l(a.shadowScale, b.shadowScale, t)

        r.fxZzz = l(a.fxZzz, b.fxZzz, t); r.fxHearts = l(a.fxHearts, b.fxHearts, t); r.fxStars = l(a.fxStars, b.fxStars, t)
        r.fxImpactL = l(a.fxImpactL, b.fxImpactL, t); r.fxImpactR = l(a.fxImpactR, b.fxImpactR, t)
        r.fxPurr = l(a.fxPurr, b.fxPurr, t); r.fxMeow = l(a.fxMeow, b.fxMeow, t); r.fxLoud = l(a.fxLoud, b.fxLoud, t); r.fxSweat = l(a.fxSweat, b.fxSweat, t); r.fxButterfly = l(a.fxButterfly, b.fxButterfly, t); r.fxAngry = l(a.fxAngry, b.fxAngry, t); r.fxTurbo = l(a.fxTurbo, b.fxTurbo, t); r.fxPhase = b.fxPhase
        return r
    }
}

enum CatRig3D {
    private static func clamp(_ v: Float, _ lo: Float, _ hi: Float) -> Float {
        v < lo ? lo : (v > hi ? hi : v)
    }

    private static func smoothStep(_ e0: Float, _ e1: Float, _ x: Float) -> Float {
        let t = clamp((x - e0) / max(1e-5, e1 - e0), 0, 1)
        return t * t * (3 - 2 * t)
    }

    private static func stepFoot(_ baseX: Float, _ baseZ: Float, _ phase: Float, _ strideZ: Float, _ liftY: Float) -> LegPose {
        var u = (phase / (Float.pi * 2)).truncatingRemainder(dividingBy: 1)
        if u < 0 { u += 1 }
        let z: Float
        let y: Float
        let curl: Float
        if u < 0.58 {
            let st = u / 0.58
            z = baseZ + (1 - 2 * st) * strideZ
            y = 0
            curl = 0
        } else {
            let sw = (u - 0.58) / 0.42
            let smoothSw = sw * sw * (3 - 2 * sw)
            z = baseZ + (-1 + 2 * smoothSw) * strideZ
            let arc = sinf(sw * Float.pi)
            y = powf(max(0, arc), 0.85) * liftY
            curl = arc * 0.42
        }
        return LegPose(baseX, y, z, curl)
    }

    private static func earTwitch(_ t: Float, _ period: Float, _ offset: Float) -> Float {
        var cyc = (t + offset).truncatingRemainder(dividingBy: period)
        if cyc < 0 { cyc += period }
        if cyc < 0.16 {
            return sinf((cyc / 0.16) * Float.pi) * 0.34
        }
        return 0
    }

    static func evaluateClip(
        state: CatState,
        stateTime: Float,
        globalTime: Float,
        walkPhase: Float,
        rollAngleDeg: Float,
        lookX: Float,
        lookY: Float,
        showMeowBubble: Bool,
        volumeScalar: Float,
        typingHand: Int,
        typingCombo: Int,
        headSquash: Float = 0,
        carrySwing: Float = 0,
        landSquash: Float = 0,
        brakeAmount: Float = 0,
        squeezeAmount: Float = 0,
        flatPaperPose: Bool = false
    ) -> Pose3D {
        var p = Pose3D.rest()
        p.eyeLookX = clamp(lookX, -1, 1)
        p.eyeLookY = clamp(lookY, -1, 1)
        p.eyePhase = globalTime
        p.fxPhase = globalTime
        p.fxLoud = 0.7 + 0.5 * clamp(volumeScalar, 0, 1)

        let blinkCycle = globalTime.truncatingRemainder(dividingBy: 3.6)
        var blink: Float = 1
        if blinkCycle > 3.44 {
            let u = (blinkCycle - 3.44) / 0.16
            blink = abs(1 - 2 * u)
        }
        p.eyeOpen = blink

        let pi = Float.pi

        switch state {
        case .idle:
            let br = sinf(globalTime * 2.5)
            let attn = min(1, sqrtf(lookX * lookX + lookY * lookY))
            let earTwL = earTwitch(globalTime, 5.4, 1.1)
            let earTwR = earTwitch(globalTime, 7.9, 3.8)
            p.chestY += br * 1.1
            p.headY += br * 1.3
            p.headYaw = clamp(lookX * 0.68, -0.72, 0.72)
            p.headPitch = clamp(lookY * 0.34, -0.34, 0.28) + 0.04 * sinf(globalTime * 1.4)
            p.headRoll = clamp(-lookX * 0.15, -0.18, 0.18)
            p.earLPitch = 0.16 * attn - earTwL; p.earRPitch = 0.16 * attn - earTwR
            p.earLSplay = earTwL * 0.55; p.earRSplay = earTwR * 0.55
            p.tailLift = 0.76 + 0.12 * sinf(globalTime * 1.9)
            p.tailSide = 0.22 * sinf(globalTime * 1.8)
            p.tailCurlUp = 0.85
            p.tailWave = 0.38 + 0.18 * attn
            p.tailPhase = globalTime * (2.6 + attn * 1.8)

        case .walk:
            let ph = walkPhase
            let bob = abs(sinf(ph)) * 3.2
            let sway = sinf(ph) * 0.08
            p.rootY = bob * 0.55
            p.pelvisY = 22 + bob * 0.45
            p.chestY = 24 + bob * 0.65
            p.pelvisRoll = -sway
            p.chestRoll = sway
            p.headY = 43.5 + bob * 0.5
            p.headZ = 20
            p.headPitch = 0.08 + sinf(ph * 2) * 0.05
            p.headYaw = clamp(lookX * 0.22, -0.3, 0.3)

            p.legFL = stepFoot(8.5, 14, ph, 10.5, 7.2)
            p.legBR = stepFoot(8.5, -14, ph + 0.35, 10.0, 6.8)
            p.legFR = stepFoot(-8.5, 14, ph + pi, 10.5, 7.2)
            p.legBL = stepFoot(-8.5, -14, ph + pi + 0.35, 10.0, 6.8)

            p.tailLift = 0.88
            p.tailSide = sinf(ph) * 0.25
            p.tailCurlUp = 0.95
            p.tailWave = 0.45
            p.tailPhase = ph * 1.2
            p.shadowScale = 1.0 - bob * 0.02

        case .run:
            let ph = walkPhase * 1.15
            let bound = sinf(ph)
            let air = max(0, sinf(ph + 0.4))
            p.rootY = air * 8.5
            p.rootPitch = -bound * 0.22
            p.squash = 1 + bound * 0.09
            p.pelvisZ = -15
            p.chestZ = 14
            p.chestY = 23 + air * 2
            p.headY = 39 + air * 2
            p.headZ = 24
            p.headPitch = 0.14
            p.earLPitch = -0.52; p.earRPitch = -0.52
            p.earLSplay = 0.25; p.earRSplay = 0.25

            p.legFL = stepFoot(8.2, 15, ph, 15.5, 10.5)
            p.legFR = stepFoot(-8.2, 15, ph + 0.45, 15.5, 10.5)
            p.legBL = stepFoot(8.5, -15, ph + pi, 16.0, 10.5)
            p.legBR = stepFoot(-8.5, -15, ph + pi + 0.45, 16.0, 10.5)

            p.tailLift = 0.28; p.tailCurlUp = 0.22
            p.tailWave = 0.65; p.tailPhase = ph * 1.5
            p.shadowScale = 1.0 - air * 0.16

        case .sit:
            let br = sinf(globalTime * 2.1)
            let attn = min(1, sqrtf(lookX * lookX + lookY * lookY))
            let earTwL = earTwitch(globalTime, 6.1, 2.2)
            let earTwR = earTwitch(globalTime, 8.7, 5.1)
            p.pelvisY = 13.5; p.pelvisZ = -10
            p.chestY = 29.5 + br * 0.9; p.chestZ = 5.5
            p.headY = 50.5 + br * 1.1; p.headZ = 10.5
            p.headYaw = clamp(lookX * 0.72, -0.75, 0.75)
            p.headPitch = clamp(lookY * 0.34, -0.34, 0.28)
            p.headRoll = clamp(-lookX * 0.16, -0.18, 0.18)
            p.earLPitch = 0.14 * attn - earTwL; p.earRPitch = 0.14 * attn - earTwR
            p.earLSplay = earTwL * 0.55; p.earRSplay = earTwR * 0.55
            p.legFL = LegPose(6.2, 0, 13.5, 0)
            p.legFR = LegPose(-6.2, 0, 13.5, 0)
            p.legBL = LegPose(10.5, 0, -6.5, 0.85)
            p.legBR = LegPose(-10.5, 0, -6.5, 0.85)
            p.tailLift = -0.34; p.tailSide = 1.05
            p.tailCurlUp = 0.08; p.tailCurlSide = 2.85
            p.tailWave = 0.14; p.tailPhase = globalTime * 1.6
            p.shadowScale = 0.94

        case .loading:
            let br = sinf(globalTime * 2.4)
            p.pelvisY = 13.5; p.pelvisZ = -10
            p.chestY = 30.0 + br * 0.8; p.chestZ = 5.5
            p.headY = 51.0 + br * 0.9; p.headZ = 10.5
            p.headRoll = 0.16 * sinf(globalTime * 1.7)
            p.headPitch = -0.08
            p.earLPitch = 0.25; p.earRPitch = 0.25
            p.legFL = LegPose(6.2, 0, 13.5, 0)
            p.legFR = LegPose(-6.2, 0, 13.5, 0)
            p.legBL = LegPose(10.5, 0, -6.5, 0.85)
            p.legBR = LegPose(-10.5, 0, -6.5, 0.85)
            p.tailLift = -0.32; p.tailSide = 1.05; p.tailCurlUp = 0.08; p.tailCurlSide = 2.85
            p.tailWave = 0.20; p.tailPhase = globalTime * 2.2
            p.spinnerAlpha = 1; p.spinnerPhase = globalTime * 6.5

        case .lieDown:
            let u = smoothStep(0, 1.6, stateTime)
            let sitPose = evaluateClip(state: .sit, stateTime: stateTime, globalTime: globalTime, walkPhase: 0, rollAngleDeg: 0, lookX: 0, lookY: 0, showMeowBubble: false, volumeScalar: volumeScalar, typingHand: 0, typingCombo: 0)
            var sleepPose = evaluateClip(state: .sleep, stateTime: stateTime, globalTime: globalTime, walkPhase: 0, rollAngleDeg: 0, lookX: 0, lookY: 0, showMeowBubble: false, volumeScalar: volumeScalar, typingHand: 0, typingCombo: 0)
            sleepPose.fxZzz = 0
            p = Pose3D.lerp(sitPose, sleepPose, u)
            p.eyeOpen = clamp(1 - u * 1.25, 0, 1)

        case .sleep:
            let br = sinf(globalTime * 1.55)
            p.pelvisY = 10.5 + br * 0.6; p.pelvisZ = -11
            p.chestY = 12.2 + br * 0.9; p.chestZ = 6
            p.headY = 17.5 + br * 0.5; p.headZ = 18.5; p.headX = 3.5
            p.headYaw = -0.38; p.headPitch = 0.28; p.headRoll = 0.22
            p.earLPitch = -0.22; p.earRPitch = -0.22
            p.legFL = LegPose(7.5, 0, 14, 0.9)
            p.legFR = LegPose(-6.5, 0, 13, 0.9)
            p.legBL = LegPose(10.5, 0, -9, 0.95)
            p.legBR = LegPose(-10.5, 0, -9, 0.95)
            p.tailLift = -0.38; p.tailSide = 1.15; p.tailCurlUp = 0.04; p.tailCurlSide = 3.15; p.tailWave = 0.03
            p.eyeOpen = 0; p.eyeHappy = 0.35; p.fxZzz = 1; p.shadowScale = 1.12

        case .wakeUp:
            let u = clamp(stateTime / 0.85, 0, 1)
            if u < 0.55 {
                let k = smoothStep(0, 0.55, u)
                p.pelvisY = 13 + k * 17; p.chestY = 13 + k * 4
                p.headY = 20 + k * 14; p.headZ = 22; p.headPitch = -0.22 * k
                p.legFL = LegPose(7.5, 0, 14 + k * 14, 0)
                p.legFR = LegPose(-7.5, 0, 14 + k * 14, 0)
                p.tailLift = 0.2 + k * 1.15; p.tailCurlUp = 0.8
                p.mouthOpen = sinf(k * pi) * 0.75
                p.eyeHappy = 0.7 * sinf(k * pi)
            } else {
                let k = smoothStep(0.55, 1, u)
                let stretchEnd = evaluateClip(state: .stretch, stateTime: 0.6, globalTime: globalTime, walkPhase: 0, rollAngleDeg: 0, lookX: 0, lookY: 0, showMeowBubble: false, volumeScalar: volumeScalar, typingHand: 0, typingCombo: 0)
                p = Pose3D.lerp(stretchEnd, Pose3D.rest(), k)
                p.rootY = sinf(k * pi) * 5.5
            }

        case .leftPaw, .rightPaw:
            let isLeft = (state == .leftPaw)
            let u = clamp(stateTime / 0.42, 0, 1)
            let strike = sinf(min(1, u * 1.45) * pi)
            let side: Float = isLeft ? 1 : -1

            p.pelvisY = 16.5; p.pelvisZ = -11
            p.chestY = 29 + strike * 3.5; p.chestZ = 8 + strike * 3
            p.chestRoll = -side * strike * 0.22
            p.headY = 48.5 + strike * 2.5; p.headZ = 15 + strike * 2
            p.headYaw = side * strike * 0.25; p.headPitch = -strike * 0.14
            p.earLPitch = 0.22 * strike; p.earRPitch = 0.22 * strike

            let raised = LegPose(side * (10 + strike * 9), strike * 34, 14 + strike * 20, 0)
            let imp = (u > 0.16 && u < 0.62) ? sinf((u - 0.16) / 0.46 * pi) : 0
            if isLeft {
                p.legFL = raised; p.legFR = LegPose(-7.5, 0, 13, 0); p.fxImpactL = imp
            } else {
                p.legFR = raised; p.legFL = LegPose(7.5, 0, 13, 0); p.fxImpactR = imp
            }
            p.legBL = LegPose(9.5, 0, -10, 0.55); p.legBR = LegPose(-9.5, 0, -10, 0.55)
            p.tailLift = 0.85 + strike * 0.35; p.tailSide = -side * 0.35; p.tailCurlUp = 0.85

        case .bothPaws:
            let u = clamp(stateTime / 0.55, 0, 1)
            let hop = sinf(u * pi)
            p.rootY = hop * 11; p.squash = 1 + hop * 0.12
            p.pelvisY = 17; p.pelvisZ = -10
            p.chestY = 31 + hop * 4; p.chestZ = 6 + hop * 4
            p.headY = 51 + hop * 4; p.headZ = 12 + hop * 3; p.headPitch = -hop * 0.18
            p.earLPitch = 0.3 * hop; p.earRPitch = 0.3 * hop
            p.legFL = LegPose(12 + hop * 9, hop * 36, 16 + hop * 16, 0)
            p.legFR = LegPose(-12 - hop * 9, hop * 36, 16 + hop * 16, 0)
            p.legBL = LegPose(9.5, hop * 4, -10, 0.5); p.legBR = LegPose(-9.5, hop * 4, -10, 0.5)
            p.tailLift = 1.05; p.tailCurlUp = 0.95; p.shadowScale = 1 - hop * 0.22
            let imp = (u > 0.18 && u < 0.68) ? sinf((u - 0.18) / 0.50 * pi) : 0
            p.fxImpactL = imp; p.fxImpactR = imp

        case .purr:
            let u = clamp(stateTime / 2.2, 0, 1)
            let spin = smoothStep(0.04, 0.94, u)
            let wiggle = sinf(stateTime * 18)
            let step = sinf(stateTime * 14)
            p.rootYaw = spin * pi * 2
            p.rootY = abs(step) * 3.0 * sinf(u * pi)
            p.pelvisY = 17.5; p.chestY = 27.5 + wiggle * 0.8; p.chestRoll = wiggle * 0.10
            p.headY = 47.5; p.headZ = 14; p.headRoll = sinf(stateTime * 6.5) * 0.18; p.headPitch = -0.10
            p.legFL = stepFoot(7.5, 13, stateTime * 11, 5.5, 4.5)
            p.legFR = stepFoot(-7.5, 13, stateTime * 11 + pi, 5.5, 4.5)
            p.legBL = stepFoot(8.5, -11, stateTime * 11 + pi, 5.0, 4.0)
            p.legBR = stepFoot(-8.5, -11, stateTime * 11, 5.0, 4.0)
            p.tailLift = 1.25; p.tailCurlUp = 0.72; p.tailWave = 0.62; p.tailPhase = stateTime * 10
            p.eyeHappy = 1; p.fxHearts = sinf(u * pi); p.fxPurr = sinf(u * pi)

        case .spinAndFall:
            let u = clamp(stateTime / 2.8, 0, 1)
            p.eyeDizzy = 1
            p.fxStars = smoothStep(0.15, 0.35, u) * (1 - smoothStep(0.84, 1, u))
            p.earLPitch = -0.35; p.earRPitch = -0.35; p.earLSplay = 0.38; p.earRSplay = 0.38

            if u < 0.34 {
                let k = u / 0.34
                p.rootYaw = k * pi * 3
                p.rootY = sinf(k * pi) * 7
                p.headRoll = sinf(k * 18) * 0.32
                p.tailLift = 0.6; p.tailSide = 0.8; p.tailWave = 0.9; p.tailPhase = stateTime * 22
            } else if u < 0.50 {
                let k = smoothStep(0.34, 0.50, u)
                p.rootYaw = pi * 3 + k * 0.6
                p.rootRoll = k * pi
                p.rootY = sinf(k * pi) * 14 - k * 8
                p.pivotY = 20
                p.legFL = LegPose(11, 6 + k * 10, 16, 0); p.legFR = LegPose(-11, 6 + k * 10, 16, 0)
                p.legBL = LegPose(11, 6 + k * 8, -15, 0); p.legBR = LegPose(-11, 6 + k * 8, -15, 0)
                p.tailLift = 0.4
            } else if u < 0.82 {
                let kick = stateTime * 11
                let settle: Float = (u < 0.57) ? sinf((u - 0.50) / 0.07 * pi) * 0.16 : 0
                p.rootYaw = pi * 2 - 1.05
                p.rootRoll = pi + sinf(stateTime * 5) * 0.10
                p.rootY = -2.5; p.pivotY = 19; p.squash = 1 - settle
                p.headYaw = 0.65; p.headPitch = 0.12
                p.legFL = LegPose(10, 3 + sinf(kick) * 5.0, 15, 0.25)
                p.legFR = LegPose(-10, 3 + cosf(kick) * 5.0, 15, 0.25)
                p.legBL = LegPose(10, 2 + cosf(kick * 0.9) * 4.5, -14, 0.3)
                p.legBR = LegPose(-10, 2 + sinf(kick * 0.9) * 4.5, -14, 0.3)
                p.tailLift = -0.15; p.tailCurlUp = -0.10; p.tailWave = 0.35; p.tailPhase = kick
                p.shadowScale = 1.25
            } else {
                let k = smoothStep(0.82, 1.0, u)
                p.rootYaw = pi * 3 + 0.6 * (1 - k)
                p.rootRoll = pi + k * pi
                p.rootY = -7.5 * (1 - k) + sinf(k * pi) * 9
                p.pivotY = 20; p.eyeDizzy = 1 - k
            }

        case .drag:
            let pulse = 0.85 + 0.15 * sinf(globalTime * 4.5)
            let k = max(0.25, pulse)
            p.pelvisY = 22 + k * 8.5; p.pelvisZ = -15 - k * 3
            p.chestY = 24 - k * 10.5; p.chestZ = 12 + k * 6
            p.headY = 44 - k * 14; p.headZ = 20 + k * 8; p.headPitch = -0.22 * k
            p.legFL = LegPose(8, 0, 15 + k * 16, 0); p.legFR = LegPose(-8, 0, 15 + k * 16, 0)
            p.legBL = LegPose(9, 0, -16 - k * 3, 0); p.legBR = LegPose(-9, 0, -16 - k * 3, 0)
            p.tailLift = 1.25; p.tailCurlUp = 0.65; p.tailWave = 0.35; p.tailPhase = globalTime * 3.5
            p.shadowScale = 1.15

        case .stretch:
            let u = clamp(stateTime / 1.50, 0, 1)
            let s = powf(max(0, sinf(u * pi)), 0.82)
            let yawn: Float = (u > 0.16 && u < 0.78) ? sinf(((u - 0.16) / 0.62) * pi) : 0
            p.pelvisY = 22 + s * 9.5; p.pelvisZ = -14.5 - s * 3.2
            p.chestY = 24 - s * 11.0; p.chestZ = 11.5 + s * 6.5
            p.headY = 44 - s * 13.5 + yawn * 2.2; p.headZ = 19.5 + s * 8.0
            p.headPitch = -0.26 * s - yawn * 0.16
            p.headRoll = 0.08 * sinf(u * pi)
            p.earLPitch = -0.18 * s; p.earRPitch = -0.18 * s
            p.earLSplay = 0.24 * s; p.earRSplay = 0.24 * s
            p.legFL = LegPose(8, 0, 15 + s * 16.5, 0); p.legFR = LegPose(-8, 0, 15 + s * 16.5, 0)
            p.legBL = LegPose(9, 0, -15.5 - s * 3.5, 0); p.legBR = LegPose(-9, 0, -15.5 - s * 3.5, 0)
            p.tailLift = 1.15 + s * 0.25; p.tailCurlUp = 0.85; p.tailWave = 0.28; p.tailPhase = globalTime * 3.0
            p.eyeOpen = clamp(1 - s * 0.90, 0.05, 1)
            p.eyeHappy = s * 0.88
            p.mouthOpen = clamp(yawn * 0.95, 0, 1)
            p.shadowScale = 1.16

        case .meow:
            let u = clamp(stateTime / 1.1, 0, 1)
            let call = sinf(min(1, u * 1.25) * pi)
            p.pelvisY = 14.5; p.pelvisZ = -10
            p.chestY = 30.5 + call * 3.5; p.chestZ = 6
            p.headY = 51.5 + call * 4.5; p.headZ = 11; p.headPitch = -0.34 * call
            p.earLPitch = 0.25 * call; p.earRPitch = 0.25 * call
            p.legFL = LegPose(6.5, 0, 13.5, 0); p.legFR = LegPose(-6.5, 0, 13.5, 0)
            p.legBL = LegPose(10, 0, -7, 0.8); p.legBR = LegPose(-10, 0, -7, 0.8)
            p.tailLift = 0.95; p.tailSide = 0.42; p.tailCurlUp = 0.75; p.tailCurlSide = 1.05; p.tailWave = 0.48; p.tailPhase = globalTime * 7
            p.mouthOpen = clamp(call * 1.15, 0, 1)
            p.fxMeow = showMeowBubble ? clamp(call * 1.3, 0, 1) : 0

        case .roll:
            let rad = rollAngleDeg * pi / 180
            p.pivotY = 22; p.rootPitch = rad; p.rootY = 3.0 + abs(sinf(rad)) * 2.5
            p.pelvisY = 19; p.pelvisZ = -6; p.chestY = 21; p.chestZ = 4
            p.headY = 28; p.headZ = 10; p.headPitch = 0.25
            p.earLPitch = -0.58; p.earRPitch = -0.58
            p.legFL = LegPose(6.5, 12, 8, 0.95); p.legFR = LegPose(-6.5, 12, 8, 0.95)
            p.legBL = LegPose(7.0, 12, -6, 0.95); p.legBR = LegPose(-7.0, 12, -6, 0.95)
            p.tailLift = 0.95; p.tailSide = 1.25; p.tailCurlUp = 2.4; p.tailCurlSide = 1.6; p.tailGround = 0
            p.shadowScale = 0.84

        case .typing:
            let isTurbo = (typingCombo >= 20)
            let beatDur: Float = (typingHand == 2) ? 0.34 : (isTurbo ? 0.16 : 0.22)
            let u = clamp(stateTime / beatDur, 0, 1)
            let strike = sinf(min(1, u * 1.6) * pi)
            p.pelvisY = 14.5; p.pelvisZ = -10
            p.chestY = 29; p.chestZ = 7.5
            p.headY = 48.5; p.headZ = 14; p.headPitch = 0.22
            p.legBL = LegPose(10, 0, -7, 0.8); p.legBR = LegPose(-10, 0, -7, 0.8)
            if typingHand == 2 {
                // Return / Enter Double-Paw Stamp: clear wind-up -> decisive dual slam -> Q-bouncy micro-squash rebound
                p.eyeHappy = 1
                if u < 0.28 {
                    let k = smoothStep(0.0, 0.28, u)
                    p.rootY = k * 8.5
                    p.squash = 1.0 + k * 0.08
                    p.headPitch = 0.10 - k * 0.24
                    p.legFL = LegPose(10.5, 12 + k * 24, 22 + k * 6, 0)
                    p.legFR = LegPose(-10.5, 12 + k * 24, 22 + k * 6, 0)
                    p.earLPitch = 0.26 * k; p.earRPitch = 0.26 * k
                } else if u < 0.52 {
                    let k = smoothStep(0.28, 0.52, u)
                    let slam = sinf(k * pi * 0.5)
                    p.rootY = 8.5 * (1.0 - slam) - 2.4 * slam
                    p.squash = 1.08 - slam * 0.22
                    p.headSquash = max(p.headSquash, slam * 0.28)
                    p.headPitch = -0.14 + slam * 0.42
                    p.legFL = LegPose(10.8, 36 * (1.0 - slam) + 2.0, 28 + slam * 2, 0)
                    p.legFR = LegPose(-10.8, 36 * (1.0 - slam) + 2.0, 28 + slam * 2, 0)
                    p.fxImpactL = 1.0; p.fxImpactR = 1.0
                    p.fxStars = 0.82 * slam
                } else {
                    let k = clamp((u - 0.52) / 0.48, 0, 1)
                    let rebound = sinf(k * pi) * (1.0 - k * 0.5)
                    p.rootY = -2.4 * (1.0 - k) + rebound * 2.2
                    p.squash = 0.86 + smoothStep(0, 0.55, k) * 0.19 - smoothStep(0.55, 1.0, k) * 0.05
                    p.headSquash = max(p.headSquash, (1.0 - k) * 0.24)
                    p.headPitch = 0.28 - k * 0.08
                    p.legFL = LegPose(10.2, 2 + rebound * 6, 29 - k * 8, 0)
                    p.legFR = LegPose(-10.2, 2 + rebound * 6, 29 - k * 8, 0)
                    let imp = max(0, 1.0 - k * 1.45)
                    p.fxImpactL = imp; p.fxImpactR = imp
                    p.fxStars = imp * 0.65
                }
            } else if typingHand == 3 {
                let scr = sinf(globalTime * 42)
                p.headRoll = scr * 0.14
                p.legFL = LegPose(9.5, 14 + scr * 10, 24, 0)
                p.legFR = LegPose(-9.5, 14 - scr * 10, 24, 0)
            } else {
                let leftTap = (typingHand == 0)
                let liftBoost: Float = isTurbo ? 4.5 : 0.0
                p.headRoll = (leftTap ? -0.10 : 0.10) * strike
                p.legFL = leftTap ? LegPose(8.5, 6 + strike * (20 + liftBoost), 20 + strike * 9, 0) : LegPose(8.5, 3, 17, 0)
                p.legFR = !leftTap ? LegPose(-8.5, 6 + strike * (20 + liftBoost), 20 + strike * 9, 0) : LegPose(-8.5, 3, 17, 0)
                let impScale: Float = isTurbo ? 1.0 : 0.85
                if leftTap { p.fxImpactL = strike * impScale } else { p.fxImpactR = strike * impScale }
            }
            if isTurbo {
                p.earLPitch = max(p.earLPitch, 0.28)
                p.earRPitch = max(p.earRPitch, 0.28)
                p.headPitch += sinf(globalTime * 22.0) * 0.07
                p.fxTurbo = min(1.0, 0.55 + Float(typingCombo - 20) * 0.04)
            }
            if typingCombo >= 8 { p.fxHearts = min(0.85, Float(typingCombo - 7) * 0.15) }
            p.tailLift = 0.65; p.tailSide = 0.75; p.tailCurlUp = 0.45; p.tailCurlSide = 1.65; p.tailWave = isTurbo ? 0.68 : 0.42; p.tailPhase = globalTime * (isTurbo ? 13.5 : 8.5)

        case .tired:
            let pant = sinf(globalTime * 8.5)
            p.pelvisY = 12.0 + pant * 0.65; p.pelvisZ = -12.0
            p.chestY = 15.0 + pant * 1.65; p.chestZ = 9.0
            p.headY = 26.5 + pant * 1.15; p.headZ = 21.5
            p.headYaw = clamp(lookX * 0.48, -0.52, 0.52)
            p.headPitch = clamp(0.18 + lookY * 0.22 - pant * 0.05, -0.10, 0.42)
            p.headRoll = 0.08 * sinf(globalTime * 2.1)
            p.earLPitch = -0.26; p.earRPitch = -0.26
            p.earLSplay = 0.26; p.earRSplay = 0.26
            p.legFL = LegPose(8.5, 0, 22.0, 0.15)
            p.legFR = LegPose(-8.5, 0, 22.0, 0.15)
            p.legBL = LegPose(10.5, 0, -10.5, 0.90)
            p.legBR = LegPose(-10.5, 0, -10.5, 0.90)
            p.tailLift = -0.32; p.tailSide = 1.02; p.tailCurlUp = 0.05; p.tailCurlSide = 2.60
            p.tailWave = 0.12; p.tailPhase = globalTime * 2.0
            p.eyeOpen = 0.44
            p.mouthOpen = 0.34 + max(0, pant) * 0.42
            p.fxSweat = 1
            p.shadowScale = 1.15

        case .pounceCrouch:
            let u = clamp(stateTime / 0.85, 0, 1)
            let wigPhase = stateTime * 23 + stateTime * stateTime * 11
            let wigAmp = smoothStep(0.06, 0.24, u) * (1 - 0.30 * smoothStep(0.88, 1.0, u))
            let wig = sinf(wigPhase) * wigAmp
            let coil = smoothStep(0.82, 1.0, u)

            p.rootY = -coil * 2.2
            p.squash = 1 - coil * 0.13
            p.pelvisX = wig * 5.8
            p.pelvisY = 27.5 + u * 3.0 - coil * 2.5
            p.pelvisZ = -15.5 - coil * 1.8
            p.pelvisRoll = wig * 0.28

            p.chestX = -wig * 0.9
            p.chestY = 13.8 - coil * 1.5
            p.chestZ = 15.2 + coil * 1.2
            p.chestRoll = -wig * 0.08

            p.headX = 0
            p.headY = 26.8 - coil * 1.6
            p.headZ = 25.0 + coil * 1.4
            p.headYaw = clamp(lookX * 0.30, -0.32, 0.32)
            p.headPitch = clamp(-0.20 + lookY * 0.20, -0.34, 0.12)
            p.headRoll = -wig * 0.05

            p.earLPitch = -0.22 - coil * 0.12; p.earRPitch = -0.22 - coil * 0.12
            p.earLSplay = 0.24; p.earRSplay = 0.24

            p.legFL = LegPose(9.4, 0, 22.0, 0.10)
            p.legFR = LegPose(-9.4, 0, 22.0, 0.10)
            p.legBL = LegPose(9.0 + wig * 1.6, max(0, wig) * 2.4, -15.0, 0.25)
            p.legBR = LegPose(-9.0 + wig * 1.6, max(0, -wig) * 2.4, -15.0, 0.25)

            p.tailLift = 0.22 + u * 0.14
            p.tailSide = wig * 1.25
            p.tailCurlUp = 0.26
            p.tailCurlSide = wig * 0.85
            p.tailWave = 0.95
            p.tailPhase = stateTime * 16
            p.eyeOpen = 1
            p.shadowScale = 1.18

        case .pounceLeap:
            let u = clamp(stateTime / 0.42, 0, 1)
            let arc = sinf(u * pi)
            let launch = 1 - smoothStep(0.0, 0.42, u)
            let land = smoothStep(0.62, 1.0, u)
            let impact = smoothStep(0.84, 0.98, u)

            p.rootY = arc * 25.0
            p.rootPitch = -launch * 0.34 + land * 0.28
            p.squash = 1 + arc * 0.15 - impact * 0.16

            p.pelvisY = 23.0 + arc * 2.5
            p.pelvisZ = -16.5 - arc * 2.5
            p.chestY = 25.0 + arc * 3.0 - land * 4.0
            p.chestZ = 14.5 + arc * 3.0

            p.headY = 41.5 + arc * 2.5 - land * 5.0
            p.headZ = 25.5 + arc * 3.0
            p.headYaw = clamp(lookX * 0.22, -0.24, 0.24)
            p.headPitch = 0.10 + land * 0.14

            p.earLPitch = -0.46; p.earRPitch = -0.46
            p.earLSplay = 0.24; p.earRSplay = 0.24

            p.legFL = LegPose(10.2, 3.0 + arc * 10.5, 23.0 + arc * 11.5, 0)
            p.legFR = LegPose(-10.2, 3.0 + arc * 10.5, 23.0 + arc * 11.5, 0)
            p.legBL = LegPose(8.8, arc * 8.5, -17.0 - arc * 10.5 + land * 6.0, 0.15)
            p.legBR = LegPose(-8.8, arc * 8.5, -17.0 - arc * 10.5 + land * 6.0, 0.15)

            p.tailLift = 0.38 + arc * 0.26
            p.tailCurlUp = 0.12
            p.tailWave = 0.55
            p.tailPhase = stateTime * 13
            p.tailGround = 0

            p.eyeOpen = 1
            p.fxImpactL = impact
            p.fxImpactR = impact
            p.shadowScale = 1.0 - arc * 0.36
            p.shadowAlpha = 1.0 - arc * 0.40

        case .carried:
            let sw = clamp(carrySwing, -1, 1)
            let kick = globalTime * 9.5
            let swayRoll = sw * 0.48 + sinf(globalTime * 3.8) * 0.05
            p.pivotY = 48
            p.rootY = 2.0
            p.rootRoll = swayRoll
            p.rootPitch = -0.10
            p.squash = 1.14
            p.pelvisX = -sw * 4.5; p.pelvisY = 12.0; p.pelvisZ = -4.5
            p.chestX = -sw * 1.2; p.chestY = 33.5; p.chestZ = 2.0
            p.headX = 0; p.headY = 49.5; p.headZ = 9.0
            p.headYaw = clamp(lookX * 0.35, -0.35, 0.35)
            let lookDownT = clamp((lookY - 0.12) / 0.6, 0.0, 1.0)
            p.headPitch = -0.18 + 0.44 * lookDownT
            p.headRoll = -sw * 0.20
            p.earLPitch = -0.30; p.earRPitch = -0.30
            p.earLSplay = 0.28; p.earRSplay = 0.28
            p.legFL = LegPose(9.2 - sw * 1.5, 16.5 + sinf(kick) * 2.2, 13.5, 0.35)
            p.legFR = LegPose(-9.2 - sw * 1.5, 16.5 - sinf(kick) * 2.2, 13.5, 0.35)
            p.legBL = LegPose(7.8 - sw * 6.5, -4.5 + sinf(kick * 1.1) * 3.0, -2.5, 0.10)
            p.legBR = LegPose(-7.8 - sw * 6.5, -4.5 - sinf(kick * 1.1) * 3.0, -2.5, 0.10)
            p.tailLift = -1.15; p.tailSide = -sw * 0.85
            p.tailCurlUp = 0.20; p.tailCurlSide = -sw * 0.55
            p.tailWave = 0.25; p.tailPhase = globalTime * 6.5; p.tailGround = 0
            p.eyeOpen = 1
            p.shadowAlpha = 0.08; p.shadowScale = 0.55

        case .falling:
            let flail = globalTime * 15
            p.rootPitch = 0.16
            p.squash = 1.09
            p.pelvisY = 23.0; p.pelvisZ = -13.0
            p.chestY = 25.0; p.chestZ = 11.5
            p.headY = 44.0; p.headZ = 18.5
            p.headPitch = 0.24
            p.earLPitch = -0.35; p.earRPitch = -0.35
            p.earLSplay = 0.30; p.earRSplay = 0.30
            p.legFL = LegPose(11.5, -3.0 + sinf(flail) * 2.0, 16.5, 0)
            p.legFR = LegPose(-11.5, -3.0 - sinf(flail) * 2.0, 16.5, 0)
            p.legBL = LegPose(11.0, -3.5 - cosf(flail) * 2.0, -15.5, 0)
            p.legBR = LegPose(-11.0, -3.5 + cosf(flail) * 2.0, -15.5, 0)
            p.tailLift = 1.15; p.tailCurlUp = 0.15
            p.tailWave = 0.65; p.tailPhase = flail; p.tailGround = 0
            p.eyeOpen = 1
            p.shadowAlpha = 0.18; p.shadowScale = 0.65

        case .flingAirborne:
            let kick = sinf(globalTime * 36.0)
            p.rootPitch = -0.18
            p.squash = 1.06
            p.pelvisY = 23.0; p.pelvisZ = -13.0
            p.chestY = 25.0; p.chestZ = 11.5
            p.headY = 44.5; p.headZ = 18.0
            p.headPitch = 0.22
            p.earLPitch = -0.58; p.earRPitch = -0.58
            p.earLSplay = 0.66; p.earRSplay = 0.66
            p.legFL = LegPose(10.5, max(0, kick) * 9.0 + 2.0, 15.0 + kick * 6.5, 0.25)
            p.legFR = LegPose(-10.5, max(0, -kick) * 9.0 + 2.0, 15.0 - kick * 6.5, 0.25)
            p.legBL = LegPose(10.5, max(0, -kick) * 8.5 + 1.5, -14.0 - kick * 6.5, 0.25)
            p.legBR = LegPose(-10.5, max(0, kick) * 8.5 + 1.5, -14.0 + kick * 6.5, 0.25)
            p.tailLift = 1.25; p.tailCurlUp = 0.22
            p.tailWave = 0.68; p.tailPhase = globalTime * 34.0; p.tailGround = 0
            p.eyeOpen = 1.22; p.mouthOpen = 0.65
            p.shadowAlpha = 0.14; p.shadowScale = 0.60

        case .flingLandCrouch:
            p.pelvisY = 17.5; p.pelvisZ = -12.0
            p.chestY = 18.5; p.chestZ = 11.0
            p.headY = 36.5; p.headZ = 19.0
            p.squash = 0.84
            p.headYaw = clamp(lookX * 0.55, -0.55, 0.55)
            p.headPitch = clamp(-0.18 + lookY * 0.24, -0.35, 0.15)
            p.earLPitch = -0.62; p.earRPitch = -0.62
            p.earLSplay = 0.68; p.earRSplay = 0.68
            p.legFL = LegPose(9.5, 0, 16.5, 0.30)
            p.legFR = LegPose(-9.5, 0, 16.5, 0.30)
            p.legBL = LegPose(9.5, 0, -14.5, 0.45)
            p.legBR = LegPose(-9.5, 0, -14.5, 0.45)
            p.tailLift = 1.18; p.tailCurlUp = 0.30
            p.tailWave = 0.42; p.tailPhase = globalTime * 22.0; p.tailGround = 0
            p.eyeOpen = 1.15; p.mouthOpen = 0.20
            p.fxAngry = 0.78
            p.shadowScale = 1.08

        case .flingAngryDash:
            let ph = walkPhase * 1.45
            let bob = fabsf(sinf(ph)) * 3.8
            p.pelvisY = 19.5 + bob * 0.7; p.pelvisZ = -14.0
            p.chestY = 20.5 + bob * 0.6; p.chestZ = 12.5
            p.headY = 37.5 + bob * 0.5; p.headZ = 21.0
            p.squash = 0.94
            p.headPitch = -0.10
            p.headYaw = clamp(lookX * 0.35, -0.35, 0.35)
            p.earLPitch = -0.60; p.earRPitch = -0.60
            p.earLSplay = 0.65; p.earRSplay = 0.65
            p.legFL = stepFoot(8.2, 14.5, ph, 11.5, 9.5)
            p.legFR = stepFoot(-8.2, 14.5, ph + pi, 11.5, 9.5)
            p.legBL = stepFoot(8.5, -14.5, ph + pi * 0.9, 12.0, 9.5)
            p.legBR = stepFoot(-8.5, -14.5, ph + pi * 1.9, 12.0, 9.5)
            p.tailLift = 0.58; p.tailCurlUp = 0.18
            p.tailWave = 0.55; p.tailPhase = globalTime * 24.0; p.tailGround = 0
            p.eyeOpen = 1.12; p.mouthOpen = 0.30
            p.fxAngry = 0.88

        case .flingBite:
            let chomp = sinf(stateTime * 28.0)
            let bitePeak = max(0, sinf(stateTime * 20.0))
            p.pelvisY = 18.0; p.pelvisZ = -11.0
            p.chestY = 28.0; p.chestZ = 9.5
            p.headY = 44.0; p.headZ = 19.5
            p.headYaw = chomp * 0.26
            p.headRoll = chomp * 0.18
            p.headPitch = -0.14
            p.earLPitch = -0.62; p.earRPitch = -0.62
            p.earLSplay = 0.68; p.earRSplay = 0.68
            p.legFL = LegPose(4.5, 10, 17, 0.35)
            p.legFR = LegPose(-4.5, 10, 17, 0.35)
            p.legBL = LegPose(9.5, 0, -10.5, 0.65)
            p.legBR = LegPose(-9.5, 0, -10.5, 0.65)
            p.tailLift = 1.15; p.tailCurlUp = 0.24
            p.tailWave = 0.52; p.tailPhase = globalTime * 26.0; p.tailGround = 0
            p.eyeOpen = 1.15; p.mouthOpen = 0.25 + bitePeak * 0.72
            p.fxAngry = 1.0
            if bitePeak > 0.62 {
                p.fxImpactL = 0.85
                p.fxImpactR = 0.85
            }

        case .windowPeek:
            let br = sinf(globalTime * 2.1)
            let loaf = smoothStep(3.2, 4.6, stateTime)
            p.pelvisY = 14.5 - loaf * 3.8; p.pelvisZ = -10.5 - loaf * 2.0
            p.chestY = 27.5 - loaf * 9.8 + br * 0.85; p.chestZ = 6.5 + loaf * 2.2
            p.headY = 45.5 - loaf * 11.2 + br * 1.0; p.headZ = 14.0 + loaf * 3.0
            p.squash = 1.0 - loaf * 0.05
            p.headYaw = clamp(lookX * 0.65, -0.68, 0.68)
            p.headPitch = clamp(-0.14 - loaf * 0.08 + lookY * 0.30, -0.40, 0.28)
            p.headRoll = clamp(-lookX * 0.16 + sinf(globalTime * 1.05) * 0.06, -0.22, 0.22)
            p.earLPitch = -0.06 * loaf; p.earRPitch = -0.06 * loaf
            p.earLSplay = 0.08 * loaf; p.earRSplay = 0.08 * loaf
            p.legFL = LegPose(6.0 + loaf * 0.8, 0, 15.0 + loaf * 1.2, 0.12 + loaf * 0.68)
            p.legFR = LegPose(-6.0 - loaf * 0.8, 0, 15.0 + loaf * 1.2, 0.12 + loaf * 0.68)
            p.legBL = LegPose(10.0 + loaf * 1.2, 0, -8.0 - loaf * 1.5, 0.85 + loaf * 0.15)
            p.legBR = LegPose(-10.0 - loaf * 1.2, 0, -8.0 - loaf * 1.5, 0.85 + loaf * 0.15)

            let sway = sinf(globalTime * 1.55)
            let sitTailLift: Float = -0.32
            let sitTailSide: Float = -1.05 + 0.08 * sway
            let sitTailCurlSide: Float = -2.80
            let loafTailLift: Float = -1.12
            let loafTailSide: Float = -0.68 + 0.36 * sway
            let loafTailCurlSide: Float = -0.58 + 0.25 * cosf(globalTime * 1.55)
            p.tailLift = sitTailLift + (loafTailLift - sitTailLift) * loaf
            p.tailSide = sitTailSide + (loafTailSide - sitTailSide) * loaf
            p.tailCurlUp = 0.06 + 0.34 * loaf
            p.tailCurlSide = sitTailCurlSide + (loafTailCurlSide - sitTailCurlSide) * loaf
            p.tailWave = 0.14 + 0.24 * loaf; p.tailPhase = globalTime * 2.1
            p.tailGround = 1.0 - loaf
            let blink = sinf(globalTime * 0.72)
            p.eyeOpen = (loaf > 0.5 && blink > 0.94) ? 0.15 : (1.0 - loaf * 0.10)
            p.shadowScale = 0.92 + loaf * 0.16

        case .butterfly:
            let bt = globalTime * 2.5
            let trackX = sinf(bt)
            let trackY = sinf(bt * 2.0)
            let cycle = globalTime.truncatingRemainder(dividingBy: 1.65) / 1.65
            let swat = sinf(clamp((cycle - 0.35) / 0.45, 0, 1) * .pi)
            let rightHand = (Int(globalTime / 1.65) % 2) == 1
            let swatL: Float = rightHand ? 0 : swat
            let swatR: Float = rightHand ? swat : 0

            p.rootY = swat * 6.5
            p.rootPitch = -0.10 - swat * 0.14
            p.pelvisY = 15.5; p.pelvisZ = -11.0
            p.chestY = 29.0 + swat * 4.0; p.chestZ = 6.5 + swat * 2.0
            p.headY = 47.0 + swat * 4.5; p.headZ = 14.0 + swat * 1.5
            p.headYaw = clamp(trackX * 0.62, -0.68, 0.68)
            p.headPitch = clamp(-0.34 - trackY * 0.10 - swat * 0.08, -0.52, -0.10)
            p.headRoll = -trackX * 0.18
            p.earLPitch = 0.25; p.earRPitch = 0.25
            p.legFL = LegPose(7.2 + swatL * 4.5, swatL * 32.0, 15.0 + swatL * 11.5, swatL * 0.20)
            p.legFR = LegPose(-7.2 - swatR * 4.5, swatR * 32.0, 15.0 + swatR * 11.5, swatR * 0.20)
            p.legBL = LegPose(9.5, 0, -8.5, 0.72)
            p.legBR = LegPose(-9.5, 0, -8.5, 0.72)
            p.tailLift = 0.85; p.tailSide = trackX * 0.55; p.tailCurlUp = 0.65
            p.tailWave = 0.68; p.tailPhase = globalTime * 8.0; p.tailGround = 1
            p.eyeOpen = 1.0; p.eyeLookX = clamp(trackX * 0.9, -1, 1); p.eyeLookY = -0.65
            p.fxButterfly = 1.0
            p.shadowScale = 0.95 - swat * 0.14

        case .lickTreat:
            let nod = sinf(stateTime * 15.0)
            let br = sinf(stateTime * 4.5)
            p.pelvisY = 15.0; p.pelvisZ = -10.5
            p.chestY = 29.0 + br * 0.9; p.chestZ = 8.5
            p.chestRoll = 0.05 * sinf(stateTime * 7.5)
            p.headY = 47.0 + nod * 2.2; p.headZ = 16.5 + nod * 1.1
            p.headPitch = 0.16 + nod * 0.14
            p.headRoll = 0.09 * sinf(stateTime * 7.5)
            p.earLPitch = 0.26; p.earRPitch = 0.26
            p.earLSplay = -0.06; p.earRSplay = -0.06
            p.legFL = LegPose(5.8, 7.5 + max(0, nod) * 2.2, 16.5, 0.35)
            p.legFR = LegPose(-5.8, 7.5 + max(0, -nod) * 2.2, 16.5, 0.35)
            p.legBL = LegPose(10.0, 0, -7.5, 0.82)
            p.legBR = LegPose(-10.0, 0, -7.5, 0.82)
            p.tailLift = 0.95; p.tailSide = 0.32 * sinf(stateTime * 6.0)
            p.tailCurlUp = 0.78; p.tailWave = 0.52; p.tailPhase = stateTime * 7.5
            let happyBeat = sinf(stateTime * 3.0)
            p.eyeHappy = (happyBeat > -0.15) ? 0.92 : 0.0
            p.eyeOpen = 1.0
            p.eyeLookY = -0.20
            p.mouthOpen = 0.55 + 0.25 * nod
            p.tongueOut = 0.72 + 0.28 * nod
            p.fxHearts = 0.85
            p.shadowScale = 0.98
        }

        let hs = clamp(headSquash, 0, 1)
        if hs > 0.01
            && state != .carried && state != .falling && state != .spinAndFall
            && state != .flingAirborne && state != .flingLandCrouch && state != .flingAngryDash && state != .flingBite {
            p.headSquash = hs
            p.headY -= hs * 3.4
            p.chestY -= hs * 1.2
            p.earLPitch -= hs * 0.28; p.earRPitch -= hs * 0.28
            p.earLSplay += hs * 0.34; p.earRSplay += hs * 0.34
            p.headRoll += clamp(lookX * 0.20, -0.22, 0.22) * hs
            if hs > 0.35 { p.eyeHappy = max(p.eyeHappy, smoothStep(0.35, 0.85, hs)) }
            if hs > 0.45 { p.fxHearts = max(p.fxHearts, (hs - 0.45) * 1.4) }
        }

        let ls = clamp(landSquash, 0, 1)
        if ls > 0.01 {
            let flat = smoothStep(0.35, 1.0, ls)
            let stretch = smoothStep(0.05, 0.45, ls) * (1 - flat)
            p.squash = clamp(p.squash - flat * 0.28 + stretch * 0.14, 0.72, 1.26)
            p.rootY -= flat * 6.0
            p.earLSplay += flat * 0.22; p.earRSplay += flat * 0.22
        }

        if brakeAmount > 0.001
            && state != .carried
            && state != .falling
            && state != .spinAndFall
            && state != .flingAirborne
            && state != .flingLandCrouch
            && state != .flingAngryDash
            && state != .flingBite
            && state != .sleep
            && state != .lieDown {
            let b = smoothStep(0, 1, clamp(brakeAmount, 0, 1))
            p.pelvisY -= b * 4.8
            p.pelvisZ -= b * 4.2
            p.chestY += b * 2.6
            p.chestZ -= b * 1.4
            p.squash = clamp(p.squash - b * 0.16, 0.74, 1.26)
            p.legFL = LegPose(p.legFL.x + b * 3.8, max(0, p.legFL.y * (1 - b)), p.legFL.z + b * 11.8, p.legFL.curl * (1 - b))
            p.legFR = LegPose(p.legFR.x - b * 3.8, max(0, p.legFR.y * (1 - b)), p.legFR.z + b * 11.8, p.legFR.curl * (1 - b))
            p.legBL = LegPose(p.legBL.x + b * 1.8, max(0, p.legBL.y * (1 - b)), p.legBL.z + b * 4.2, clamp(p.legBL.curl + b * 0.72, 0, 1))
            p.legBR = LegPose(p.legBR.x - b * 1.8, max(0, p.legBR.y * (1 - b)), p.legBR.z + b * 4.2, clamp(p.legBR.curl + b * 0.72, 0, 1))
            p.headPitch += b * 0.22
            p.earLPitch -= b * 0.42
            p.earRPitch -= b * 0.42
            p.earLSplay += b * 0.42
            p.earRSplay += b * 0.42
            p.tailLift += b * 0.55
            p.tailCurlUp += b * 0.36
            p.tailSide += sinf(globalTime * 28.0) * b * 0.18
        }

        if squeezeAmount > 0.01 && state != .carried && state != .falling && state != .spinAndFall {
            let sq = clamp(squeezeAmount, 0, 1)
            p.liquidMelt = sq
            p.pelvisY = p.pelvisY + (7.8 - p.pelvisY) * sq
            p.chestY = p.chestY + (7.8 - p.chestY) * sq
            p.headY = p.headY + (15.5 - p.headY) * sq
            p.headZ += 3.2 * sq
            p.headSquash = max(p.headSquash, sq * 0.42)
            p.earLSplay += sq * 1.35
            p.earRSplay += sq * 1.35
            p.earLPitch -= sq * 0.32
            p.earRPitch -= sq * 0.32
            p.eyeOpen = min(p.eyeOpen, 1.0 - sq * 0.20)
            // Splay paws outward and flatten tail onto the window ledge
            p.legFL = LegPose(p.legFL.x + 8.5 * sq, max(0, p.legFL.y * (1 - sq)), p.legFL.z + 3.5 * sq, p.legFL.curl * (1 - sq))
            p.legFR = LegPose(p.legFR.x - 8.5 * sq, max(0, p.legFR.y * (1 - sq)), p.legFR.z + 3.5 * sq, p.legFR.curl * (1 - sq))
            p.legBL = LegPose(p.legBL.x + 8.5 * sq, max(0, p.legBL.y * (1 - sq)), p.legBL.z - 2.0 * sq, p.legBL.curl * (1 - sq))
            p.legBR = LegPose(p.legBR.x - 8.5 * sq, max(0, p.legBR.y * (1 - sq)), p.legBR.z - 2.0 * sq, p.legBR.curl * (1 - sq))
            p.tailGround = max(p.tailGround, sq)
            p.tailLift = p.tailLift + (-0.85 - p.tailLift) * sq
            p.tailCurlUp *= (1 - sq * 0.85)
        } else if squeezeAmount < -0.005 && state != .carried && state != .falling && state != .spinAndFall {
            p.liquidMelt = 0
            let bounce = clamp(-squeezeAmount, 0, 0.22)
            p.squash = clamp(p.squash + bounce * 0.72, 0.72, 1.24)
            p.headY += bounce * 8.0
            p.chestY += bounce * 5.0
        }

        if flatPaperPose {
            // Classic Tom-&-Jerry door-slammed front-facing spread-eagle flat paper pose (zero Z-thickness, full height)
            p.liquidMelt = 0
            p.nightWarmth = 0
            p.rootX = 0; p.rootY = 0; p.rootZ = 0
            p.rootYaw = 0; p.rootPitch = -0.95; p.rootRoll = 0
            p.pivotY = 22
            p.squash = 1.0
            p.pelvisX = 0; p.pelvisY = 12; p.pelvisZ = -7; p.pelvisRoll = 0
            p.chestX = 0; p.chestY = 23; p.chestZ = 2; p.chestRoll = 0
            p.headX = 0; p.headY = 34; p.headZ = 8
            p.headYaw = 0; p.headPitch = 0.72; p.headRoll = 0
            p.headSquash = 0.08
            p.earLPitch = -0.18; p.earRPitch = -0.18
            p.earLSplay = 0.45; p.earRSplay = 0.45
            p.legFL = LegPose(22, 26, 8, 0)
            p.legFR = LegPose(-22, 26, 8, 0)
            p.legBL = LegPose(19, 4, -8, 0)
            p.legBR = LegPose(-19, 4, -8, 0)
            p.tailLift = 0.15; p.tailSide = 1.05
            p.tailCurlUp = 0.08; p.tailCurlSide = 0.12
            p.tailWave = 0; p.tailGround = 0
            p.eyeOpen = 1.0; p.eyeHappy = 0; p.eyeDizzy = 1.0
            p.mouthOpen = 0.48
            p.mouthFish = 0
            p.fxZzz = 0; p.fxHearts = 0; p.fxStars = 0
            p.fxImpactL = 0; p.fxImpactR = 0
            p.fxPurr = 0; p.fxMeow = 0; p.fxSweat = 0; p.fxButterfly = 0; p.fxAngry = 0; p.fxTurbo = 0
            p.shadowAlpha = 0
            return p
        }

        if showMeowBubble && p.fxMeow < 0.1 { p.fxMeow = 1 }
        return p
    }
}
