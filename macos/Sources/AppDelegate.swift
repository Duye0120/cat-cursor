import Cocoa
import ApplicationServices
import UniformTypeIdentifiers
import Carbon

// MARK: - Overlay View

final class CatCanvasView: NSView {
    var drawHandler: ((CGContext, CGRect) -> Void)?

    override var isOpaque: Bool { false }

    override func draw(_ dirtyRect: NSRect) {
        guard let ctx = NSGraphicsContext.current?.cgContext else { return }
        ctx.clear(bounds)
        drawHandler?(ctx, bounds)
    }
}

// MARK: - Main App Delegate

final class AppDelegate: NSObject, NSApplicationDelegate {
    private let canvasPx: CGFloat = 220

    private var panel: NSPanel!
    private var canvasView: CatCanvasView!
    private var statusItem: NSStatusItem!
    private var tickTimer: Timer?
    private var globalMonitor: Any?
    private var localMonitor: Any?
    private var hotKeyRef: EventHotKeyRef?
    private var hotKeyHandlerRef: EventHandlerRef?
    private let volumeWatcher = VolumeWatcher()
    private let sdfRenderer = CatSdfRenderer()

    // State & Settings
    private var isChinese: Bool = true
    private var skin: CatSkin = .black
    private var customSkin: CustomSkinPack?
    private var discoveredSkins: [CustomSkinEntry] = []
    private var savedCustomSkinName: String?
    private var followMode: FollowMode = .yarnChase
    private var scale: CGFloat = 0.78
    private var soundEnabled: Bool = true
    private var keyboardEnabled: Bool = true
    private var showBones: Bool = false
    private var paused: Bool = false
    private var availableRelease: ReleaseInfo?
    private var updateCheckRunning: Bool = false

    // Physics & Animation
    private var lastTime: TimeInterval = CACurrentMediaTime()
    private var catX: CGFloat = 0
    private var catY: CGFloat = 0
    private var catVx: CGFloat = 0
    private var catVy: CGFloat = 0
    private var approachDirX: CGFloat = 0.56
    private var approachDirY: CGFloat = -0.83
    private var isChasing: Bool = false
    private var settlingCircle: Bool = false
    private var didSettleCircle: Bool = false
    private var settleTime: CGFloat = 0
    private var settleStartAng: CGFloat = 0
    private var settleSweepAng: CGFloat = 0
    private var settleRadius: CGFloat = 52
    private var lungeAmount: CGFloat = 0
    private var lungeDirX: CGFloat = 0
    private var lungeDirY: CGFloat = 0
    private var lookTargetX: Float = 0
    private var lookTargetY: Float = 0
    private var catSpeedSmooth: CGFloat = 0
    private var targetX: CGFloat = 0
    private var targetY: CGFloat = 0
    private var facingX: CGFloat = 1
    private var facingAccumX: CGFloat = 0
    private var yawDeg: CGFloat = 22
    private var targetYawDeg: CGFloat = 22
    private var anchorOnLeft: Bool = false
    private var anchorAbove: Bool = false
    private var anchorOffsetX: CGFloat = 28
    private var anchorOffsetY: CGFloat = -45
    private var mouseSpeedSmooth: CGFloat = 0
    private var walkPhase: Float = 0
    private var rollAngle: CGFloat = 0
    private var rollVel: CGFloat = 0
    private var state: CatState = .idle
    private var stateTime: CGFloat = 0
    private var globalTime: CGFloat = 0
    private var idleSeconds: CGFloat = 0
    private var overrideDuration: CGFloat = 0
    private var meowBubbleTimer: CGFloat = 0
    private var lastVolumeScalar: Float = 0.5
    private var tickCount: Int = 0
    private var blendedPose: Pose3D = Pose3D.rest()

    // Interaction counters
    private var leftDown: Bool = false
    private var dragAccumDist: CGFloat = 0
    private var typingHand: Int = 0
    private var typingCombo: Int = 0
    private var typingStrokeCount: Int = 0
    private var typingComboDecay: CGFloat = 0
    private var typingLiftTimer: CGFloat = 0

    // Shake detection
    private struct ShakeFlip {
        let time: TimeInterval
        let dist: CGFloat
    }
    private var shakeFlips: [ShakeFlip] = []
    private var lastMouseX: CGFloat = 0
    private var lastMoveDir: Int = 0
    private var lastShakeTime: TimeInterval = 0

    private func T(_ zh: String, _ en: String) -> String {
        isChinese ? zh : en
    }

    // MARK: - Lifecycle

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApplication.shared.setActivationPolicy(.accessory)
        ensureSkinsFolderWithReadme()
        loadSettings()
        discoveredSkins = CustomSkinPack.discover(in: skinsDirURL())

        let mouse = NSEvent.mouseLocation
        anchorOffsetX = 36 * scale
        anchorOffsetY = -58 * scale
        targetX = mouse.x
        targetY = mouse.y
        lastMouseX = mouse.x
        catX = mouse.x + anchorOffsetX
        catY = mouse.y + anchorOffsetY

        setupOverlayPanel()
        setupStatusBar()
        setupInputMonitors()
        registerGlobalMenuHotKey()

        volumeWatcher.onVolumeChanged = { [weak self] vol in
            DispatchQueue.main.async {
                guard let self = self, !self.paused else { return }
                self.lastVolumeScalar = vol
                self.idleSeconds = 0
                self.triggerState(.meow, duration: 1.15)
                self.meowBubbleTimer = 1.25
                if self.soundEnabled {
                    CatSound.shared.playMeow(volumeScalar: vol, customWavURL: self.customSkin?.customMeowWavURL)
                }
            }
        }

        // Restore previously chosen custom skin
        if let savedName = savedCustomSkinName,
           let match = discoveredSkins.first(where: { $0.name.caseInsensitiveCompare(savedName) == .orderedSame }) {
            selectCustomSkin(match, silent: true)
        }

        lastTime = CACurrentMediaTime()
        let timer = Timer(timeInterval: 1.0 / 90.0, repeats: true) { [weak self] _ in
            self?.onTick()
        }
        RunLoop.main.add(timer, forMode: .common)
        tickTimer = timer

        // Silent update check 6 seconds after launch
        DispatchQueue.main.asyncAfter(deadline: .now() + 6.0) { [weak self] in
            self?.checkForUpdates(silent: true)
        }
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        // Notch-proof fallback: clicking CatCursor.app again always pops up the menu right at the mouse!
        popupMenuAtMouse()
        return false
    }

    func applicationWillTerminate(_ notification: Notification) {
        tickTimer?.invalidate()
        if let g = globalMonitor { NSEvent.removeMonitor(g) }
        if let l = localMonitor { NSEvent.removeMonitor(l) }
        if let hk = hotKeyRef { UnregisterEventHotKey(hk) }
        if let hh = hotKeyHandlerRef { RemoveEventHandler(hh) }
    }

    private func registerGlobalMenuHotKey() {
        // Option + Shift + C pops up the CatCursor menu anywhere (works even without Accessibility permission and bypasses MacBook notch!)
        var eventSpec = EventTypeSpec(eventClass: OSType(kEventClassKeyboard), eventKind: UInt32(kEventHotKeyPressed))
        let selfPtr = Unmanaged.passUnretained(self).toOpaque()
        let status = InstallEventHandler(
            GetApplicationEventTarget(),
            { _, _, userData in
                guard let userData = userData else { return noErr }
                let delegate = Unmanaged<AppDelegate>.fromOpaque(userData).takeUnretainedValue()
                DispatchQueue.main.async {
                    delegate.popupMenuAtMouse()
                }
                return noErr
            },
            1,
            &eventSpec,
            selfPtr,
            &hotKeyHandlerRef
        )
        if status == noErr {
            let hotKeyID = EventHotKeyID(signature: OSType(0x43415443), id: 1) // 'CATC'
            // kVK_ANSI_C = 8
            RegisterEventHotKey(UInt32(kVK_ANSI_C), UInt32(optionKey | shiftKey), hotKeyID, GetApplicationEventTarget(), 0, &hotKeyRef)
        }
    }

    private func popupMenuAtMouse() {
        rebuildMenu()
        guard let menu = statusItem.menu else { return }
        NSApplication.shared.activate(ignoringOtherApps: true)
        menu.popUp(positioning: nil, at: NSEvent.mouseLocation, in: nil)
    }

    private func setupOverlayPanel() {
        let rect = NSRect(x: catX - canvasPx * 0.5, y: catY - canvasPx * 0.42, width: canvasPx, height: canvasPx)
        let p = NSPanel(
            contentRect: rect,
            styleMask: [.borderless, .nonactivatingPanel],
            backing: .buffered,
            defer: false
        )
        p.isOpaque = false
        p.backgroundColor = .clear
        p.hasShadow = false
        p.ignoresMouseEvents = true
        p.level = .statusBar
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        p.hidesOnDeactivate = false

        let view = CatCanvasView(frame: NSRect(x: 0, y: 0, width: canvasPx, height: canvasPx))
        view.drawHandler = { [weak self] ctx, bounds in
            self?.render(in: ctx, bounds: bounds)
        }
        p.contentView = view
        p.orderFrontRegardless()

        self.panel = p
        self.canvasView = view
    }

    private func setupInputMonitors() {
        let mask: NSEvent.EventTypeMask = [
            .leftMouseDown, .leftMouseUp, .rightMouseDown, .otherMouseDown, .scrollWheel, .keyDown
        ]
        globalMonitor = NSEvent.addGlobalMonitorForEvents(matching: mask) { [weak self] ev in
            self?.handleEvent(ev)
        }
        localMonitor = NSEvent.addLocalMonitorForEvents(matching: mask) { [weak self] ev in
            self?.handleEvent(ev)
            return ev
        }
    }

    private func handleEvent(_ ev: NSEvent) {
        guard !paused else { return }
        switch ev.type {
        case .leftMouseDown:
            leftDown = true
            dragAccumDist = 0
            if state != .spinAndFall {
                idleSeconds = 0
                startPlayfulBatLunge(9.5 * scale)
                triggerState(.leftPaw, duration: 0.55)
            }
        case .leftMouseUp:
            leftDown = false
            dragAccumDist = 0
        case .rightMouseDown:
            if state != .spinAndFall {
                idleSeconds = 0
                startPlayfulBatLunge(9.5 * scale)
                triggerState(.rightPaw, duration: 0.58)
            }
        case .otherMouseDown:
            if state != .spinAndFall {
                idleSeconds = 0
                startPlayfulBatLunge(12.0 * scale)
                triggerState(.bothPaws, duration: 0.72)
            }
        case .scrollWheel:
            let dy = ev.scrollingDeltaY
            if abs(dy) > 0.1 && state != .spinAndFall {
                idleSeconds = 0
                rollVel = dy > 0 ? 540 : -540
                triggerState(.roll, duration: 0.55)
            }
        case .keyDown:
            guard keyboardEnabled, state != .spinAndFall, state != .meow else { return }
            let mods = ev.modifierFlags.intersection([.command, .control, .option])
            if !mods.isEmpty { return } // Ignore shortcuts like Cmd+C / Cmd+Shift+4
            let kc = ev.keyCode
            if kc == 53 || (kc >= 96 && kc <= 122) { return } // Esc / F-keys

            idleSeconds = 0
            typingStrokeCount += 1
            typingCombo = min(99, typingCombo + 1)
            typingComboDecay = 1.2
            typingLiftTimer = 2.5

            if kc == 36 || kc == 76 { // Return / Enter
                typingHand = 2
                triggerState(.typing, duration: 0.32)
            } else if kc == 51 || kc == 117 { // Backspace / Forward Delete
                typingHand = 3
                triggerState(.typing, duration: 0.28)
            } else {
                typingHand = (typingHand == 0) ? 1 : 0
                triggerState(.typing, duration: 0.24)
            }
        default:
            break
        }
    }

    private func startPlayfulBatLunge(_ amount: CGFloat) {
        guard followMode != .instantLock else { return }
        let dx = targetX - catX
        let dy = targetY - catY
        let d = hypot(dx, dy)
        if d > 6 {
            lungeDirX = dx / d
            lungeDirY = dy / d
            lungeAmount = min(amount, max(0, d - 18 * scale))
            targetYawDeg = atan2(dx, -dy) * 180 / .pi
        }
    }

    private func triggerState(_ next: CatState, duration: CGFloat) {
        state = next
        stateTime = 0
        overrideDuration = duration
    }

    // MARK: - Main Loop

    private func onTick() {
        guard !paused else { return }
        let now = CACurrentMediaTime()
        let rawDt = now - lastTime
        lastTime = now
        let dt = CGFloat(max(0.001, min(0.05, rawDt)))

        globalTime += dt
        stateTime += dt
        tickCount += 1

        if meowBubbleTimer > 0 { meowBubbleTimer -= dt }
        if overrideDuration > 0 { overrideDuration -= dt }
        if typingComboDecay > 0 {
            typingComboDecay -= dt
            if typingComboDecay <= 0 { typingCombo = 0 }
        }
        if typingLiftTimer > 0 { typingLiftTimer -= dt }

        if tickCount % 18 == 0 {
            volumeWatcher.poll()
        }

        // 1. Mouse tracking
        let cur = NSEvent.mouseLocation
        let dxMove = cur.x - lastMouseX
        let frameDx = cur.x - targetX
        let frameDy = cur.y - targetY
        let moveDelta = hypot(frameDx, frameDy)
        let instantSpeed = moveDelta / dt
        let speedBlend = 1 - exp(-14 * dt)
        mouseSpeedSmooth += (instantSpeed - mouseSpeedSmooth) * speedBlend

        if moveDelta > 0.8 {
            if followMode == .instantLock {
                walkPhase += Float(moveDelta) * 0.085
            }
            if state == .sleep || state == .lieDown {
                triggerState(.wakeUp, duration: 0.55)
            }
            idleSeconds = 0
            settlingCircle = false
            didSettleCircle = false
            if moveDelta > 4.0 {
                typingLiftTimer = 0
                if state == .typing { overrideDuration = 0 }
            }
        } else {
            idleSeconds += dt
        }

        if leftDown && moveDelta > 0.5 {
            dragAccumDist += moveDelta
        }

        if abs(frameDx) > 0.5 {
            if (frameDx > 0 && facingAccumX < 0) || (frameDx < 0 && facingAccumX > 0) {
                facingAccumX = 0
            }
            facingAccumX += frameDx
            if facingAccumX > 8 { facingX = 1; facingAccumX = 8 }
            else if facingAccumX < -8 { facingX = -1; facingAccumX = -8 }
        }
        if followMode == .instantLock && moveDelta > 2.2 {
            targetYawDeg = atan2(frameDx, -frameDy) * 180 / .pi
        }

        // Shake detection (gentle purr vs hard dizzy tumble)
        if abs(dxMove) >= 12 {
            let dir = dxMove > 0 ? 1 : -1
            if lastMoveDir != 0 && dir != lastMoveDir {
                shakeFlips.append(ShakeFlip(time: now, dist: abs(dxMove)))
            }
            lastMoveDir = dir
            lastMouseX = cur.x
        }
        shakeFlips.removeAll { now - $0.time > 0.65 }
        if shakeFlips.count >= 4 && (now - lastShakeTime) > 1.2 {
            let totalDist = shakeFlips.reduce(CGFloat(0)) { $0 + $1.dist }
            let avgDist = totalDist / CGFloat(shakeFlips.count)
            shakeFlips.removeAll()
            lastShakeTime = now
            idleSeconds = 0
            if avgDist > 75 || totalDist > 520 {
                triggerState(.spinAndFall, duration: 2.8)
            } else {
                triggerState(.purr, duration: 2.2)
                if soundEnabled { CatSound.shared.playPurr() }
            }
        }

        targetX = cur.x
        targetY = cur.y

        // 2. Living Kitten Yarn-Ball Play Physics vs Instant Lock
        let activeScreen = NSScreen.screens.first(where: { $0.frame.contains(cur) }) ?? NSScreen.main
        let work = activeScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let catHalfW: CGFloat = 38 * scale
        let catTop: CGFloat = 42 * scale
        let catBottom: CGFloat = 36 * scale
        let prevCatX = catX, prevCatY = catY

        if lungeAmount > 0.05 {
            lungeAmount *= exp(-14 * dt)
            if lungeAmount < 0.05 { lungeAmount = 0 }
        }

        let imeLiftOffsetY: CGFloat = 88 * scale
        let liftForIme = (typingLiftTimer > 0) && (targetY + imeLiftOffsetY + catTop <= work.maxY)

        if followMode == .instantLock {
            let baseOffsetX: CGFloat = 36 * scale
            let belowOffsetY: CGFloat = -58 * scale
            let aboveOffsetY: CGFloat = 36 * scale
            if !anchorOnLeft && (targetX + baseOffsetX + catHalfW > work.maxX) { anchorOnLeft = true }
            else if anchorOnLeft && (targetX + baseOffsetX + catHalfW + 28 * scale < work.maxX) { anchorOnLeft = false }
            if !anchorAbove && (targetY + belowOffsetY - catBottom < work.minY) { anchorAbove = true }
            else if anchorAbove && (targetY + belowOffsetY - catBottom - 28 * scale > work.minY) { anchorAbove = false }

            let desiredX = anchorOnLeft ? -baseOffsetX : baseOffsetX
            let desiredY = liftForIme ? imeLiftOffsetY : (anchorAbove ? aboveOffsetY : belowOffsetY)
            let flipBlend = 1 - exp(-28 * dt)
            anchorOffsetX += (desiredX - anchorOffsetX) * flipBlend
            anchorOffsetY += (desiredY - anchorOffsetY) * flipBlend
            catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, targetX + anchorOffsetX))
            catY = max(work.minY + catBottom, min(work.maxY - catTop, targetY + anchorOffsetY))
            catVx = 0; catVy = 0
            if idleSeconds >= 2.2 && overrideDuration <= 0 {
                targetYawDeg = 0
            } else if idleSeconds > 1.1 && overrideDuration <= 0 {
                targetYawDeg = (facingX >= 0) ? 16 : -16
            }
        } else if liftForIme {
            let imeGoalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, targetX + 34 * scale))
            let imeGoalY = max(work.minY + catBottom, min(work.maxY - catTop, targetY + imeLiftOffsetY))
            let aIme = 1 - exp(-22 * dt)
            catX += (imeGoalX - catX) * aIme
            catY += (imeGoalY - catY) * aIme
            catVx *= 0.7; catVy *= 0.7
            targetYawDeg = 12
        } else {
            // === YARN-BALL PLAY PHYSICS (Treat mouse pointer as a yarn ball!) ===
            let fromMouseX = catX - targetX
            let fromMouseY = catY - targetY
            let distToMouse = hypot(fromMouseX, fromMouseY)

            if distToMouse > 16 * scale {
                approachDirX = fromMouseX / distToMouse
                approachDirY = fromMouseY / distToMouse
            }

            let playRadius: CGFloat = (leftDown && dragAccumDist > 12) ? (40 * scale) : (52 * scale)
            let startChaseDist = playRadius + 24 * scale
            let stopChaseDist = playRadius + 5 * scale
            let pokeBackDist = playRadius * 0.68

            if distToMouse > startChaseDist { isChasing = true }
            else if distToMouse <= stopChaseDist { isChasing = false }

            // Trigger natural short-arc settle stroll into front-facing Sit after 1.6s of calm
            if !settlingCircle && !didSettleCircle && !isChasing
                && idleSeconds >= 1.6 && overrideDuration <= 0
                && state != .sleep && state != .lieDown && state != .spinAndFall {
                settlingCircle = true
                settleTime = 0
                settleRadius = max(42 * scale, min(64 * scale, distToMouse))
                settleStartAng = atan2(catY - targetY, catX - targetX)
                var endAng: CGFloat = -0.92 // bottom-right in Cocoa y-up
                if targetX + settleRadius + catHalfW > work.maxX { endAng = -2.22 }
                if targetY - settleRadius - catBottom < work.minY { endAng = -endAng }
                let delta = atan2(sin(endAng - settleStartAng), cos(endAng - settleStartAng))
                settleSweepAng = (abs(delta) < 0.75) ? ((delta >= 0 ? 1 : -1) * 1.15) : delta
                catVx = 0; catVy = 0
            }

            if settlingCircle {
                let settleDuration = max(0.55, min(1.05, 0.45 + abs(settleSweepAng) * 0.22))
                settleTime += dt
                let u = max(0, min(1, settleTime / settleDuration))
                let ease = u * u * (3 - 2 * u)
                let ang = settleStartAng + settleSweepAng * ease
                let orbitX = max(work.minX + catHalfW, min(work.maxX - catHalfW, targetX + cos(ang) * settleRadius))
                let orbitY = max(work.minY + catBottom, min(work.maxY - catTop, targetY + sin(ang) * settleRadius))
                catVx = (orbitX - catX) / dt
                catVy = (orbitY - catY) / dt
                catX = orbitX
                catY = orbitY

                let tangYaw = atan2(catVx, -catVy) * 180 / .pi
                if u > 0.72 {
                    var k = (u - 0.72) / 0.28
                    k = k * k * (3 - 2 * k)
                    let diff0 = (0 - tangYaw + 540).truncatingRemainder(dividingBy: 360) - 180
                    targetYawDeg = tangYaw + diff0 * k
                } else {
                    targetYawDeg = tangYaw
                }
                if abs(catVx) > 20 { facingX = (catVx >= 0) ? 1 : -1 }

                if u >= 1 {
                    settlingCircle = false
                    didSettleCircle = true
                    catVx = 0; catVy = 0
                    targetYawDeg = 0
                }
            } else {
                let canMove = (state != .spinAndFall) && !((state == .sleep || state == .lieDown) && distToMouse < startChaseDist * 1.4)

                if canMove && (isChasing || distToMouse < pokeBackDist) {
                    let goalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, targetX + approachDirX * playRadius))
                    let goalY = max(work.minY + catBottom, min(work.maxY - catTop, targetY + approachDirY * playRadius))
                    let gx = goalX - catX
                    let gy = goalY - catY
                    let gDist = hypot(gx, gy)

                    if gDist > 1.2 {
                        let maxSpeed: CGFloat, accel: CGFloat, dragRate: CGFloat
                        if followMode == .snappy {
                            maxSpeed = min(1850, 340 + gDist * 7.2); accel = 20; dragRate = 16
                        } else if followMode == .chase {
                            maxSpeed = min(920, 165 + gDist * 3.0); accel = 9; dragRate = 10
                        } else {
                            maxSpeed = min(1550, 250 + gDist * 5.4); accel = 15; dragRate = 13
                        }
                        let vBlend = 1 - exp(-accel * dt)
                        catVx += ((gx / gDist) * maxSpeed - catVx) * vBlend
                        catVy += ((gy / gDist) * maxSpeed - catVy) * vBlend
                        if gDist < 12 {
                            let damp = exp(-dragRate * dt)
                            catVx *= damp; catVy *= damp
                        }
                    }
                } else {
                    let brake = exp(-14.5 * dt)
                    catVx *= brake; catVy *= brake
                    if catVx * catVx + catVy * catVy < 16 { catVx = 0; catVy = 0 }
                }

                catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * dt))

                let toMouseX = targetX - catX
                let toMouseY = targetY - catY
                let catSpeed = hypot(catVx, catVy)
                if catSpeed > 55 {
                    targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                    if abs(catVx) > 25 { facingX = (catVx >= 0) ? 1 : -1 }
                } else if didSettleCircle && overrideDuration <= 0 {
                    targetYawDeg = 0
                } else if distToMouse > 12 && state != .sleep && state != .lieDown {
                    var cursorYaw = atan2(toMouseX, -toMouseY) * 180 / .pi
                    cursorYaw = max(-125, min(125, cursorYaw))
                    targetYawDeg = cursorYaw
                    if abs(toMouseX) > 10 { facingX = (toMouseX >= 0) ? 1 : -1 }
                }
            }
        }

        let catStep = hypot(catX - prevCatX, catY - prevCatY)
        catSpeedSmooth += (catStep / dt - catSpeedSmooth) * (1 - exp(-14 * dt))
        if followMode != .instantLock && catStep > 0.25 {
            walkPhase += Float(catStep) * 0.095
        }

        let yawDiff = (targetYawDeg - yawDeg + 540).truncatingRemainder(dividingBy: 360) - 180
        yawDeg += yawDiff * (1 - exp(-13.5 * dt))
        if yawDeg > 180 { yawDeg -= 360 }
        if yawDeg < -180 { yawDeg += 360 }

        var desiredLookX: Float = 0, desiredLookY: Float = 0
        if !didSettleCircle || overrideDuration > 0 {
            let lookVecX = Float(targetX - catX)
            let lookVecY = Float(-(targetY - catY))
            let lookD = hypotf(lookVecX, lookVecY) + 1e-4
            let worldAngle = atan2f(lookVecX, lookVecY)
            let yawRad = Float(yawDeg) * .pi / 180
            let relAngle = atan2f(sinf(worldAngle - yawRad), cosf(worldAngle - yawRad))
            desiredLookX = max(-1, min(1, relAngle / 1.05))
            desiredLookY = max(-1, min(1, (lookVecY / max(45, lookD)) * 0.85))
        }
        let lookBlend = 1 - expf(-12 * Float(dt))
        lookTargetX += (desiredLookX - lookTargetX) * lookBlend
        lookTargetY += (desiredLookY - lookTargetY) * lookBlend

        // 3. Roll decay
        if state == .roll {
            rollAngle = (rollAngle + rollVel * dt).truncatingRemainder(dividingBy: 360)
            rollVel *= pow(0.06, dt)
        }

        // 4. Automatic state transitions
        if overrideDuration <= 0 {
            let motion = (followMode == .instantLock) ? mouseSpeedSmooth : catSpeedSmooth
            if leftDown && dragAccumDist > 12 {
                state = .drag
            } else if motion > 430 {
                state = .run
            } else if settlingCircle || motion > 28 {
                state = .walk
            } else if idleSeconds > 12.2 {
                state = .sleep
            } else if idleSeconds > 10.4 {
                if state != .lieDown { state = .lieDown; stateTime = 0 }
            } else if didSettleCircle || idleSeconds > 3.3 {
                state = .sit
            } else {
                state = .idle
            }
        }

        if customSkin == nil {
            let targetPose = CatRig3D.evaluateClip(
                state: state,
                stateTime: Float(stateTime),
                globalTime: Float(globalTime),
                walkPhase: walkPhase,
                rollAngleDeg: Float(rollAngle),
                lookX: lookTargetX,
                lookY: lookTargetY,
                showMeowBubble: meowBubbleTimer > 0,
                volumeScalar: lastVolumeScalar,
                typingHand: typingHand,
                typingCombo: typingCombo
            )
            let rate: Float = (state == .roll || state == .purr || state == .spinAndFall) ? 28.0 : 17.0
            let poseAlpha = 1.0 - expf(-rate * Float(dt))
            blendedPose = Pose3D.lerp(blendedPose, targetPose, poseAlpha)
        }

        let origin = NSPoint(x: round(catX + lungeDirX * lungeAmount - canvasPx * 0.5), y: round(catY + lungeDirY * lungeAmount - canvasPx * 0.42))
        if panel.frame.origin != origin {
            panel.setFrameOrigin(origin)
        }
        canvasView.needsDisplay = true
    }

    private func render(in ctx: CGContext, bounds: CGRect) {
        let cx = bounds.width * 0.5
        let cy = bounds.height * 0.42
        if let custom = customSkin {
            custom.render(
                in: ctx, cx: cx, cy: cy, scale: scale,
                state: state, st: stateTime, gt: globalTime,
                facingX: facingX, rollAngle: rollAngle,
                showSpeechMeow: meowBubbleTimer > 0, volumeScalar: lastVolumeScalar,
                typingHand: typingHand, typingCombo: typingCombo, typingStrokeCount: typingStrokeCount,
                yawDeg: yawDeg
            )
        } else {
            sdfRenderer.render(
                in: ctx, bounds: bounds, scale: scale,
                skin: skin, pose: blendedPose,
                baseYawDeg: Float(yawDeg),
                showBones: showBones
            )
        }
    }

    // MARK: - Menu Bar UI (Bilingual CN/EN)

    private func setupStatusBar() {
        statusItem = NSStatusBar.system.statusItem(withLength: NSStatusItem.variableLength)
        statusItem.autosaveName = "CatCursorStatusItem"
        statusItem.isVisible = true
        updateStatusIcon()
        rebuildMenu()
    }

    private func updateStatusIcon() {
        statusItem.button?.image = CatRenderer.createMenuBarIcon(skin: skin, customFrame: customSkin?.fallback?.frames.first)
        statusItem.button?.toolTip = T("桌面小猫光标（右键或点击打开菜单）", "Cat Cursor (Click for menu)")
    }

    private func rebuildMenu() {
        discoveredSkins = CustomSkinPack.discover(in: skinsDirURL())
        let menu = NSMenu()

        menu.addItem(makeItem(T("黑猫 (Midnight)", "Midnight (Black)"), checked: customSkin == nil && skin == .black) { [weak self] in self?.setBuiltInSkin(.black) })
        menu.addItem(makeItem(T("橘猫 (Marmalade)", "Marmalade (Orange)"), checked: customSkin == nil && skin == .orange) { [weak self] in self?.setBuiltInSkin(.orange) })
        menu.addItem(makeItem(T("奶牛猫 (Tuxedo)", "Tuxedo (Bow Tie)"), checked: customSkin == nil && skin == .tuxedo) { [weak self] in self?.setBuiltInSkin(.tuxedo) })
        menu.addItem(makeItem(T("三花猫 (Calico)", "Calico"), checked: customSkin == nil && skin == .calico) { [weak self] in self?.setBuiltInSkin(.calico) })
        menu.addItem(makeItem(T("暹罗猫 (Siamese)", "Siamese"), checked: customSkin == nil && skin == .siamese) { [weak self] in self?.setBuiltInSkin(.siamese) })
        menu.addItem(makeItem(T("银渐层蓝猫 (Smoke)", "Smoke Tabby"), checked: customSkin == nil && skin == .smoke) { [weak self] in self?.setBuiltInSkin(.smoke) })

        // Custom Skins Submenu
        let customRoot = NSMenuItem(title: T("自定义皮肤 (GIF / PNG / ZIP)", "Custom Skins (GIF / PNG / ZIP)"), action: nil, keyEquivalent: "")
        let customSub = NSMenu()
        if discoveredSkins.isEmpty {
            let empty = NSMenuItem(title: T("(暂无自定义皮肤 — 将 .zip / GIF / PNG 放入 skins 目录)", "(No custom skins yet — drop .zip / GIF / PNG in skins)"), action: nil, keyEquivalent: "")
            empty.isEnabled = false
            customSub.addItem(empty)
        } else {
            for entry in discoveredSkins {
                let tag = entry.isFolder ? T(" [皮肤包]", " [Pack]") : (entry.isZip ? " [ZIP]" : "")
                let active = customSkin != nil && customSkin!.name.caseInsensitiveCompare(entry.name) == .orderedSame
                customSub.addItem(makeItem(entry.name + tag, checked: active) { [weak self] in
                    self?.selectCustomSkin(entry, silent: false)
                })
            }
        }
        customSub.addItem(.separator())
        customSub.addItem(makeItem(T("导入皮肤 (.zip / GIF / PNG)...", "Import Skin (.zip / GIF / PNG)...")) { [weak self] in self?.importSkinDialog() })
        customSub.addItem(makeItem(T("打开皮肤目录...", "Open Skins Folder...")) { [weak self] in self?.openSkinsFolder() })
        customSub.addItem(makeItem(T("刷新皮肤列表", "Reload Skins")) { [weak self] in self?.rebuildMenu() })
        customRoot.submenu = customSub
        menu.addItem(customRoot)

        menu.addItem(.separator())

        // Follow Feel
        let followRoot = NSMenuItem(title: T("跟随手感", "Follow Feel"), action: nil, keyEquivalent: "")
        let followSub = NSMenu()
        followSub.addItem(makeItem(T("逗毛线球追逐 (Yarn Play)", "Yarn-Ball Play (Default)"), checked: followMode == .yarnChase) { [weak self] in self?.setFollowMode(.yarnChase) })
        followSub.addItem(makeItem(T("敏捷扑抓 (Snappy)", "Snappy Pounce"), checked: followMode == .snappy) { [weak self] in self?.setFollowMode(.snappy) })
        followSub.addItem(makeItem(T("慵懒漫步 (Lazy Stroll)", "Lazy Stroll"), checked: followMode == .chase) { [weak self] in self?.setFollowMode(.chase) })
        followSub.addItem(makeItem(T("零延迟紧跟 (Instant Lock)", "Instant Lock (0-Lag)"), checked: followMode == .instantLock) { [weak self] in self?.setFollowMode(.instantLock) })
        followRoot.submenu = followSub
        menu.addItem(followRoot)

        // Size
        let sizeRoot = NSMenuItem(title: T("小猫大小", "Size"), action: nil, keyEquivalent: "")
        let sizeSub = NSMenu()
        sizeSub.addItem(makeItem(T("迷你 (62%)", "Compact (62%)"), checked: abs(scale - 0.62) < 0.01) { [weak self] in self?.setScale(0.62) })
        sizeSub.addItem(makeItem(T("小号 (78%)", "Small (78%)"), checked: abs(scale - 0.78) < 0.01) { [weak self] in self?.setScale(0.78) })
        sizeSub.addItem(makeItem(T("中号 (100%)", "Medium (100%)"), checked: abs(scale - 1.0) < 0.01) { [weak self] in self?.setScale(1.0) })
        sizeSub.addItem(makeItem(T("大号 (125%)", "Large (125%)"), checked: abs(scale - 1.25) < 0.01) { [weak self] in self?.setScale(1.25) })
        sizeRoot.submenu = sizeSub
        menu.addItem(sizeRoot)

        // Trigger Pose
        let poseRoot = NSMenuItem(title: T("预览动作", "Trigger Pose"), action: nil, keyEquivalent: "")
        let poseSub = NSMenu()
        poseSub.addItem(makeItem(T("转圈呼噜 360° (Purr & Turn)", "Purr & Turn (360° Spin)")) { [weak self] in
            self?.triggerState(.purr, duration: 2.2)
            if self?.soundEnabled == true { CatSound.shared.playPurr() }
        })
        poseSub.addItem(makeItem(T("猛晃旋转晕倒 360° (Spin & Fall)", "Spin & Fall (360° Tumble)")) { [weak self] in self?.triggerState(.spinAndFall, duration: 2.8) })
        poseSub.addItem(makeItem(T("滚轮翻滚 (Roll)", "Roll (Scroll)")) { [weak self] in self?.rollVel = 540; self?.triggerState(.roll, duration: 1.4) })
        poseSub.addItem(makeItem(T("喵叫！(Meow)", "Meow!")) { [weak self] in
            guard let self = self else { return }
            self.triggerState(.meow, duration: 1.25); self.meowBubbleTimer = 1.25
            if self.soundEnabled { CatSound.shared.playMeow(volumeScalar: self.lastVolumeScalar, customWavURL: self.customSkin?.customMeowWavURL) }
        })
        poseSub.addItem(.separator())
        poseSub.addItem(makeItem(T("左爪拍 (Left Paw)", "Left Paw")) { [weak self] in self?.triggerState(.leftPaw, duration: 0.55) })
        poseSub.addItem(makeItem(T("右爪拍 (Right Paw)", "Right Paw")) { [weak self] in self?.triggerState(.rightPaw, duration: 0.58) })
        poseSub.addItem(makeItem(T("双爪跳拍 (Both Paws)", "Both Paws")) { [weak self] in self?.triggerState(.bothPaws, duration: 0.72) })
        poseSub.addItem(makeItem(T("伸懒腰 (Stretch)", "Stretch")) { [weak self] in self?.triggerState(.stretch, duration: 1.8) })
        poseSub.addItem(makeItem(T("打字拍爪 (Bongo)", "Typing (Bongo)")) { [weak self] in
            guard let self = self else { return }
            self.typingStrokeCount += 1; self.typingHand = (self.typingHand + 1) % 2; self.typingCombo = 10
            self.triggerState(.typing, duration: 1.2)
        })
        poseSub.addItem(.separator())
        poseSub.addItem(makeItem(T("坐下 (Sit)", "Sit")) { [weak self] in self?.triggerState(.sit, duration: 3.0) })
        poseSub.addItem(makeItem(T("加载中 (Loading)", "Loading")) { [weak self] in self?.triggerState(.loading, duration: 2.8) })
        poseSub.addItem(makeItem(T("趴下睡觉 (Lie Down -> Sleep)", "Lie Down -> Sleep")) { [weak self] in self?.idleSeconds = 9.9; self?.triggerState(.lieDown, duration: 0) })
        poseSub.addItem(makeItem(T("起床伸展 (Wake Up)", "Wake Up")) { [weak self] in self?.triggerState(.wakeUp, duration: 0.9) })
        poseRoot.submenu = poseSub
        menu.addItem(poseRoot)

        menu.addItem(makeItem(T("打字联动拍爪", "Keyboard Bongo Paws"), checked: keyboardEnabled) { [weak self] in
            guard let self = self else { return }
            self.keyboardEnabled.toggle(); self.saveSettings(); self.rebuildMenu()
        })
        menu.addItem(makeItem(T("喵叫与呼噜音效", "Meow & Purr Sound"), checked: soundEnabled) { [weak self] in
            guard let self = self else { return }
            self.soundEnabled.toggle(); self.saveSettings(); self.rebuildMenu()
        })
        menu.addItem(makeItem(T("显示 3D 骨骼 (Mechanism)", "Show 3D Bones"), checked: showBones) { [weak self] in
            guard let self = self else { return }
            self.showBones.toggle(); self.saveSettings(); self.rebuildMenu()
        })

        menu.addItem(.separator())

        let trusted = AXIsProcessTrusted()
        let permTitle = trusted
            ? T("辅助功能权限：已开启 ✓", "Accessibility: Granted ✓")
            : T("开启全局点击/打字监听权限...", "Enable Click & Typing Permission...")
        menu.addItem(makeItem(permTitle) { [weak self] in self?.openAccessibilitySettings() })

        menu.addItem(makeItem(T("暂停 / 隐藏小猫", "Pause / Hide Cat"), checked: paused) { [weak self] in
            guard let self = self else { return }
            self.paused.toggle()
            if self.paused { self.panel.orderOut(nil) } else { self.panel.orderFrontRegardless() }
            self.rebuildMenu()
        })

        // Language
        let langRoot = NSMenuItem(title: T("语言 / Language", "Language / 语言"), action: nil, keyEquivalent: "")
        let langSub = NSMenu()
        langSub.addItem(makeItem("简体中文", checked: isChinese) { [weak self] in self?.setLanguage(chinese: true) })
        langSub.addItem(makeItem("English", checked: !isChinese) { [weak self] in self?.setLanguage(chinese: false) })
        langRoot.submenu = langSub
        menu.addItem(langRoot)

        // Update check
        let updateTitle: String
        if let rel = availableRelease {
            updateTitle = T("发现新版本 \(rel.tagName) — 前往下载", "Update Available (\(rel.tagName))...")
        } else {
            updateTitle = T("检查更新 (v\(AppVersion.current))...", "Check for Updates (v\(AppVersion.current))...")
        }
        menu.addItem(makeItem(updateTitle) { [weak self] in self?.checkForUpdates(silent: false) })

        let hint = NSMenuItem(title: T("提示：快捷键 ⌥⇧C 或再次点开 App 可随时呼出此菜单", "Tip: Press ⌥⇧C or re-click App to open menu anytime"), action: nil, keyEquivalent: "")
        hint.isEnabled = false
        menu.addItem(hint)

        menu.addItem(.separator())
        menu.addItem(makeItem(T("退出", "Exit")) { NSApplication.shared.terminate(nil) })

        statusItem.menu = menu
    }

    private func makeItem(_ title: String, checked: Bool = false, action: @escaping () -> Void) -> NSMenuItem {
        let box = MenuActionBox(action)
        let item = NSMenuItem(title: title, action: #selector(MenuActionBox.invoke), keyEquivalent: "")
        item.target = box
        item.representedObject = box
        item.state = checked ? .on : .off
        return item
    }

    // MARK: - Actions & Settings

    private func setBuiltInSkin(_ s: CatSkin) {
        customSkin = nil
        savedCustomSkinName = nil
        skin = s
        saveSettings()
        updateStatusIcon()
        rebuildMenu()
    }

    private func selectCustomSkin(_ entry: CustomSkinEntry, silent: Bool) {
        guard let loaded = CustomSkinPack.load(entry: entry) else { return }
        customSkin = loaded
        savedCustomSkinName = loaded.name
        updateStatusIcon()
        rebuildMenu()
        if !silent {
            saveSettings()
            triggerState(.meow, duration: 0.9)
            meowBubbleTimer = 0.9
            if soundEnabled { CatSound.shared.playMeow(volumeScalar: lastVolumeScalar, customWavURL: loaded.customMeowWavURL) }
        }
    }

    private func setFollowMode(_ m: FollowMode) {
        followMode = m
        saveSettings()
        rebuildMenu()
    }

    private func setScale(_ sc: CGFloat) {
        scale = sc
        saveSettings()
        rebuildMenu()
    }

    private func setLanguage(chinese: Bool) {
        isChinese = chinese
        saveSettings()
        updateStatusIcon()
        rebuildMenu()
    }

    private func skinsDirURL() -> URL {
        let base = FileManager.default.urls(for: .applicationSupportDirectory, in: .userDomainMask).first!
        return base.appendingPathComponent("CatCursor/skins", isDirectory: true)
    }

    private func ensureSkinsFolderWithReadme() {
        let dir = skinsDirURL()
        try? FileManager.default.createDirectory(at: dir, withIntermediateDirectories: true)
        let readme = dir.appendingPathComponent("README.md")
        if !FileManager.default.fileExists(atPath: readme.path) {
            let bundled = Bundle.main.url(forResource: "README", withExtension: "md")
            if let bundled = bundled, let data = try? Data(contentsOf: bundled) {
                try? data.write(to: readme)
            } else {
                let fallback = "# CatCursor 自定义皮肤目录\n\n直接把透明底 .gif / .png 或 .zip 皮肤包放到此目录，然后在菜单栏点击「自定义皮肤 → 刷新皮肤列表」即可切换。\n"
                try? fallback.write(to: readme, atomically: true, encoding: .utf8)
            }
        }
    }

    private func openSkinsFolder() {
        ensureSkinsFolderWithReadme()
        NSWorkspace.shared.open(skinsDirURL())
    }

    private func importSkinDialog() {
        NSApplication.shared.activate(ignoringOtherApps: true)
        let openPanel = NSOpenPanel()
        openPanel.title = T("选择皮肤压缩包或图片", "Choose Skin Pack (.zip) or Image (GIF / PNG)")
        openPanel.canChooseFiles = true
        openPanel.canChooseDirectories = false
        openPanel.allowsMultipleSelection = false
        if #available(macOS 11.0, *) {
            openPanel.allowedContentTypes = [.zip, .gif, .png]
        } else {
            openPanel.allowedFileTypes = ["zip", "gif", "png"]
        }
        guard openPanel.runModal() == .OK, let src = openPanel.url else { return }

        ensureSkinsFolderWithReadme()
        let dest = skinsDirURL().appendingPathComponent(src.lastPathComponent)
        if src.standardizedFileURL != dest.standardizedFileURL {
            try? FileManager.default.removeItem(at: dest)
            try? FileManager.default.copyItem(at: src, to: dest)
        }
        rebuildMenu()
        let importedName = dest.deletingPathExtension().lastPathComponent
        if let entry = discoveredSkins.first(where: { $0.name.caseInsensitiveCompare(importedName) == .orderedSame }) {
            selectCustomSkin(entry, silent: false)
        }
    }

    private func openAccessibilitySettings() {
        let opts = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
        _ = AXIsProcessTrustedWithOptions(opts)
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }

    private func checkForUpdates(silent: Bool) {
        if updateCheckRunning { return }
        updateCheckRunning = true
        Updater.checkLatest { [weak self] res in
            DispatchQueue.main.async {
                guard let self = self else { return }
                self.updateCheckRunning = false
                if !res.success {
                    if silent { return }
                    let alert = NSAlert()
                    alert.messageText = "CatCursor"
                    alert.informativeText = res.isNotFound
                        ? self.T("暂未找到已发布的版本（404）。", "No published GitHub release found yet (404).")
                        : self.T("检查更新失败：\n\(res.errorMessage ?? "")", "Update check failed:\n\(res.errorMessage ?? "")")
                    alert.runModal()
                    return
                }
                if !res.hasUpdate {
                    self.availableRelease = nil
                    self.rebuildMenu()
                    if !silent {
                        let alert = NSAlert()
                        alert.messageText = "CatCursor"
                        alert.informativeText = self.T("当前已是最新版本（v\(AppVersion.current)）。", "You are already on the latest version (v\(AppVersion.current)).")
                        alert.runModal()
                    }
                    return
                }
                self.availableRelease = res.latest
                self.rebuildMenu()
                if silent { return }
                guard let latest = res.latest else { return }
                let alert = NSAlert()
                alert.messageText = self.T("发现新版本 \(latest.tagName)", "New Version Available: \(latest.tagName)")
                let notes = latest.notes.trimmingCharacters(in: .whitespacesAndNewlines)
                let shortNotes = notes.count > 360 ? String(notes.prefix(360)) + "..." : notes
                alert.informativeText = self.T(
                    "当前版本：v\(AppVersion.current)\n\n\(shortNotes)\n\n是否前往下载最新版 macOS 安装包？",
                    "Current: v\(AppVersion.current)\n\n\(shortNotes)\n\nOpen the macOS download link now?"
                )
                alert.addButton(withTitle: self.T("前往下载", "Download"))
                alert.addButton(withTitle: self.T("稍后再说", "Later"))
                if alert.runModal() == .alertFirstButtonReturn {
                    let target = latest.dmgDownloadURL ?? latest.htmlURL
                    if let url = URL(string: target) {
                        NSWorkspace.shared.open(url)
                    }
                }
            }
        }
    }

    private func loadSettings() {
        let d = UserDefaults.standard
        if let lang = d.string(forKey: "lang") { isChinese = (lang != "en") }
        if d.object(forKey: "sound") != nil { soundEnabled = d.bool(forKey: "sound") }
        if d.object(forKey: "keyboard") != nil { keyboardEnabled = d.bool(forKey: "keyboard") }
        if d.object(forKey: "bones") != nil { showBones = d.bool(forKey: "bones") }
        let sc = d.double(forKey: "scale")
        if sc >= 0.5 && sc <= 1.5 { scale = CGFloat(sc) }
        if let fm = d.string(forKey: "follow"), let parsed = FollowMode(rawValue: fm) { followMode = parsed }
        if let sk = d.string(forKey: "skin") {
            if let parsed = CatSkin(rawValue: sk) { skin = parsed; savedCustomSkinName = nil }
            else if sk.hasPrefix("custom:") { savedCustomSkinName = String(sk.dropFirst(7)) }
        }
    }

    private func saveSettings() {
        let d = UserDefaults.standard
        let skinVal = (customSkin != nil) ? ("custom:" + customSkin!.name) : skin.rawValue
        d.set(skinVal, forKey: "skin")
        d.set(Double(scale), forKey: "scale")
        d.set(followMode.rawValue, forKey: "follow")
        d.set(soundEnabled, forKey: "sound")
        d.set(keyboardEnabled, forKey: "keyboard")
        d.set(showBones, forKey: "bones")
        d.set(isChinese ? "zh" : "en", forKey: "lang")
    }
}

private final class MenuActionBox: NSObject {
    let handler: () -> Void
    init(_ handler: @escaping () -> Void) { self.handler = handler }
    @objc func invoke() { handler() }
}
