import Cocoa

// =========================================================================
// Secondary Partner Cat Panel for Dual-Cat Companion Mode on macOS
// - Playfully chases the main cat's tail while running, and cuddles right
//   beside the main cat when sitting, perching on a window edge, or sleeping!
// - Supports independent direct on-cat petting (rub mouse on partner -> Purr!)
// =========================================================================
final class PartnerCatController {
    private let canvasPx: CGFloat = 220
    private let panel: NSPanel
    private let canvasView: CatCanvasView
    private let sdfRenderer = CatSdfRenderer()

    private var x: CGFloat = 0
    private var y: CGFloat = 0
    private var vx: CGFloat = 0
    private var vy: CGFloat = 0
    private var speedSmooth: CGFloat = 0
    private var walkPhase: Float = 0
    private var yawDeg: CGFloat = -18
    private var targetYawDeg: CGFloat = -18
    private var lookX: Float = 0
    private var lookY: Float = 0
    private var rollAngle: CGFloat = 0
    private var rollVel: CGFloat = 0
    private var state: CatState = .idle
    private var stateTime: CGFloat = 0
    private var overrideDuration: CGFloat = 0
    private var petRubAccum: CGFloat = 0
    private var petSoundCooldown: CGFloat = 0
    private var stamina: CGFloat = 1.0
    private var isExhausted: Bool = false
    private var sideSign: CGFloat = -1
    private var blendedPose: Pose3D = Pose3D.rest()
    private var initializedPos: Bool = false
    private var currentSkin: CatSkin = .darkTabby
    private var currentAccessory: CatAccessory = .none
    private var currentScale: CGFloat = 0.78
    private var currentShowBones: Bool = false

    var isVisible: Bool { panel.isVisible }

    init() {
        let p = NSPanel(
            contentRect: NSRect(x: -1000, y: -1000, width: canvasPx, height: canvasPx),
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

        let view = CatCanvasView(frame: NSRect(x: 0, y: 0, width: canvasPx, height: canvasPx))
        p.contentView = view
        self.panel = p
        self.canvasView = view

        view.drawHandler = { [weak self] ctx, bounds in
            guard let self = self else { return }
            self.sdfRenderer.render(
                in: ctx, bounds: bounds, scale: self.currentScale,
                skin: self.currentSkin, pose: self.blendedPose,
                baseYawDeg: Float(self.yawDeg),
                showBones: self.currentShowBones,
                accessory: self.currentAccessory
            )
        }
    }

    static func resolvePartnerSkin(mainSkin: CatSkin, overrideRaw: String?) -> CatSkin {
        if let raw = overrideRaw, let parsed = CatSkin(rawValue: raw) {
            return parsed
        }
        return (mainSkin == .siamese) ? .darkTabby : .siamese
    }

    func showNear(mainX: CGFloat, mainY: CGFloat, scale: CGFloat) {
        if !initializedPos {
            resetNear(mainX: mainX, mainY: mainY, scale: scale)
        }
        panel.orderFrontRegardless()
    }

    func hide() {
        panel.orderOut(nil)
    }

    func resetNear(mainX: CGFloat, mainY: CGFloat, scale: CGFloat) {
        x = mainX - 58 * scale
        y = mainY - 6 * scale
        vx = 0; vy = 0
        stamina = 1.0
        isExhausted = false
        overrideDuration = 0
        initializedPos = true
    }

    func triggerReaction(_ next: CatState, duration: CGFloat, rollVel rv: CGFloat = 0) {
        if state == .spinAndFall && next != .spinAndFall { return }
        state = next
        stateTime = 0
        overrideDuration = duration
        if next == .roll { rollVel = rv }
    }

    func update(
        dt: CGFloat,
        globalTime: CGFloat,
        work: NSRect,
        mainX: CGFloat, mainY: CGFloat,
        mainVx: CGFloat, mainVy: CGFloat,
        mainSpeed: CGFloat,
        mainState: CatState,
        mainPerched: Bool,
        mainTypingLift: Bool,
        mouseX: CGFloat, mouseY: CGFloat,
        mouseMoveDelta: CGFloat,
        idleSeconds: CGFloat,
        scale: CGFloat,
        partnerSkin: CatSkin,
        fatigueEnabled: Bool,
        soundEnabled: Bool,
        showBones: Bool,
        typingHand: Int,
        typingCombo: Int,
        volumeScalar: Float,
        accessory: CatAccessory = .none
    ) {
        guard panel.isVisible else { return }
        if !initializedPos { resetNear(mainX: mainX, mainY: mainY, scale: scale) }

        currentSkin = partnerSkin
        currentAccessory = accessory
        currentScale = scale
        currentShowBones = showBones

        stateTime += dt
        if overrideDuration > 0 { overrideDuration -= dt }
        if petSoundCooldown > 0 { petSoundCooldown -= dt }

        let catHalfW: CGFloat = 38 * scale
        let catTop: CGFloat = 42 * scale
        let catBottom: CGFloat = 36 * scale
        let prevX = x, prevY = y

        let cuddleGap: CGFloat = (mainState == .sleep || mainState == .lieDown) ? (44 * scale) : (56 * scale)
        if sideSign < 0 && (mainX - cuddleGap - catHalfW < work.minX + 8) { sideSign = 1 }
        else if sideSign > 0 && (mainX + cuddleGap + catHalfW > work.maxX - 8) { sideSign = -1 }

        // Independent direct on-cat petting for Partner Cat (strictly within head/body + 14pt margin)
        let toMouseX = mouseX - x
        let toMouseY = mouseY - (y + 4 * scale)
        let petRx = 24 * scale + 14
        let petRy = 26 * scale + 14
        let pnx = toMouseX / petRx
        let pny = toMouseY / petRy
        let cursorOnPartner = (pnx * pnx + pny * pny) <= 1.0

        if cursorOnPartner && state != .spinAndFall && state != .meow {
            if mouseMoveDelta > 1.1 && mouseMoveDelta < 75 * scale {
                petRubAccum += mouseMoveDelta
                if petRubAccum >= 56 * scale {
                    petRubAccum = 0
                    stamina = min(1.0, stamina + 0.35)
                    if isExhausted && stamina >= 0.70 { isExhausted = false }
                    if state == .purr {
                        overrideDuration = max(overrideDuration, 1.45)
                    } else {
                        triggerReaction(.purr, duration: 1.9)
                    }
                    if soundEnabled && petSoundCooldown <= 0 {
                        CatSound.shared.playPurr()
                        petSoundCooldown = 1.9
                    }
                }
            } else {
                petRubAccum = max(0, petRubAccum - dt * 80 * scale)
            }
        } else {
            petRubAccum = max(0, petRubAccum - dt * 140 * scale)
        }

        let goalX: CGFloat
        let goalY: CGFloat
        if mainPerched || mainTypingLift {
            goalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, mainX + sideSign * cuddleGap))
            goalY = max(work.minY + catBottom, min(work.maxY - catTop, mainY))
        } else if mainSpeed > 55 {
            let dirX = mainVx / mainSpeed
            let dirY = mainVy / mainSpeed
            let trailDist: CGFloat = 66 * scale
            goalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, mainX - dirX * trailDist + (-dirY) * 14 * scale * sideSign))
            goalY = max(work.minY + catBottom, min(work.maxY - catTop, mainY - dirY * trailDist + dirX * 14 * scale * sideSign))
        } else {
            let yStagger: CGFloat = (mainState == .sleep || mainState == .lieDown) ? (-4 * scale) : (-2 * scale)
            goalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, mainX + sideSign * cuddleGap))
            goalY = max(work.minY + catBottom, min(work.maxY - catTop, mainY + yStagger))
        }

        let gx = goalX - x
        let gy = goalY - y
        let gDist = hypot(gx, gy)
        let canMove = !isExhausted && !cursorOnPartner && state != .spinAndFall && state != .purr
        let arriveDeadzone: CGFloat = (mainSpeed > 55) ? (16 * scale) : (7 * scale)

        if canMove && gDist > arriveDeadzone {
            var maxSpeed = min(1380, 195 + gDist * 4.4)
            if fatigueEnabled && stamina < 0.28 {
                maxSpeed *= (0.74 + (stamina / 0.28) * 0.26)
            }
            let vBlend = 1 - exp(-10.5 * dt)
            vx += ((gx / gDist) * maxSpeed - vx) * vBlend
            vy += ((gy / gDist) * maxSpeed - vy) * vBlend
        } else {
            let brake = exp(-13.5 * dt)
            vx *= brake; vy *= brake
            if vx * vx + vy * vy < 16 { vx = 0; vy = 0 }
        }

        let clampMinY = mainPerched ? min(work.minY + catBottom, mainY) : (work.minY + catBottom)
        x = max(work.minX + catHalfW, min(work.maxX - catHalfW, x + vx * dt))
        y = max(clampMinY, min(work.maxY - catTop, y + vy * dt))

        let step = hypot(x - prevX, y - prevY)
        speedSmooth += ((step / dt) - speedSmooth) * (1 - exp(-14 * dt))
        if step > 0.25 { walkPhase += Float(step) * 0.095 }

        if !fatigueEnabled {
            stamina = 1.0
            isExhausted = false
        } else if isExhausted {
            stamina = min(1.0, stamina + dt * 0.22)
            if stamina >= 0.96 {
                isExhausted = false
                triggerReaction(.wakeUp, duration: 0.45)
            }
        } else {
            if speedSmooth > 410 { stamina -= dt * 0.090 + step / 11500.0 }
            else if speedSmooth > 65 { stamina -= dt * 0.026 }
            else { stamina += dt * 0.26 }
            stamina = max(0, min(1, stamina))
            if stamina <= 0 {
                isExhausted = true
                state = .tired
                stateTime = 0
            }
        }

        let spd = hypot(vx, vy)
        if spd > 50 {
            targetYawDeg = atan2(vx, -vy) * 180 / .pi
        } else if cursorOnPartner {
            targetYawDeg = max(-12, min(12, (toMouseX / max(50 * scale, 1)) * 12))
        } else if mainState == .sleep || mainState == .lieDown {
            targetYawDeg = (sideSign < 0) ? 14 : -14
        } else if mainPerched {
            targetYawDeg = 0
        } else {
            targetYawDeg = (idleSeconds > 4.5) ? 0 : max(-24, min(24, (toMouseX / max(65 * scale, 1)) * 22))
        }

        let yawDiff = (targetYawDeg - yawDeg + 540).truncatingRemainder(dividingBy: 360) - 180
        yawDeg += yawDiff * (1 - exp(-12.5 * dt))
        if yawDeg > 180 { yawDeg -= 360 }
        if yawDeg < -180 { yawDeg += 360 }

        var dLookX: Float = 0, dLookY: Float = 0
        if mainTypingLift {
            dLookX = 0; dLookY = 0.50
        } else if idleSeconds < 4.5 || cursorOnPartner {
            let headScreenY = y + 14 * scale
            let range = 76.0 * Float(scale)
            let bodyComp: Float = (abs(yawDeg) < 70) ? (Float(yawDeg) / 65.0) * 0.30 : 0
            dLookX = max(-1, min(1, Float(mouseX - x) / range - bodyComp))
            dLookY = max(-1, min(1, Float(-(mouseY - headScreenY)) / range))
        }
        let lookBlend = 1 - expf(-18 * Float(dt))
        lookX += (dLookX - lookX) * lookBlend
        lookY += (dLookY - lookY) * lookBlend

        if state == .roll {
            rollAngle = (rollAngle + rollVel * dt).truncatingRemainder(dividingBy: 360)
            rollVel *= pow(0.06, dt)
        }

        if overrideDuration <= 0 {
            if isExhausted { state = .tired }
            else if speedSmooth > 410 { state = .run }
            else if speedSmooth > 26 { state = .walk }
            else if mainState == .sleep { state = .sleep }
            else if mainState == .lieDown {
                if state != .lieDown { state = .lieDown; stateTime = 0 }
            } else if mainState == .butterfly {
                state = .butterfly
            } else if mainState == .windowPeek {
                if state != .windowPeek { state = .windowPeek; stateTime = 0 }
            }
            else if mainPerched || mainState == .sit || idleSeconds > 3.5 { state = .sit }
            else { state = .idle }
        }

        let altHand = (typingHand == 0 ? 1 : (typingHand == 1 ? 0 : typingHand))
        let targetPose = CatRig3D.evaluateClip(
            state: state,
            stateTime: Float(stateTime),
            globalTime: Float(globalTime) + 0.73,
            walkPhase: walkPhase,
            rollAngleDeg: Float(rollAngle),
            lookX: lookX,
            lookY: lookY,
            showMeowBubble: false,
            volumeScalar: volumeScalar,
            typingHand: altHand,
            typingCombo: typingCombo
        )
        let rate: Float = (state == .roll || state == .purr || state == .spinAndFall) ? 26.0 : 16.0
        blendedPose = Pose3D.lerp(blendedPose, targetPose, 1.0 - expf(-rate * Float(dt)))

        let origin = NSPoint(x: round(x - canvasPx * 0.5), y: round(y - canvasPx * 0.42))
        if panel.frame.origin != origin {
            panel.setFrameOrigin(origin)
        }
        canvasView.needsDisplay = true
    }
}
