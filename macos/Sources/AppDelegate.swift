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
    private var skin: CatSkin = .siamese
    private var accessory: CatAccessory = .none
    private var customSkin: CustomSkinPack?
    private var discoveredSkins: [CustomSkinEntry] = []
    private var savedCustomSkinName: String?
    private var followMode: FollowMode = .yarnChase
    private var personality: CatPersonality = .curious
    private var moodIgnoreTimer: CGFloat = 0
    private var aloofRejectPet: Bool = false
    private var wasCursorOnCat: Bool = false
    private var aloofDodgeCooldown: CGFloat = 0
    private var zoomiesCooldown: CGFloat = 8.0
    private var zoomiesActiveTimer: CGFloat = 0
    private var zoomiesVx: CGFloat = 0
    private var zoomiesVy: CGFloat = 0
    private var scale: CGFloat = 0.78
    private var soundEnabled: Bool = true
    private var keyboardEnabled: Bool = true
    private var fatigueEnabled: Bool = true
    private var dualCatEnabled: Bool = false
    private var partnerSkinOverride: String? = nil // nil = Smart Auto-Pair (Siamese <-> DarkTabby)
    private var perchEnabled: Bool = true
    private var shooEnabled: Bool = true
    private var autoHideFullscreen: Bool = true
    private var hiddenForFullscreen: Bool = false
    private var lastFullscreenCheck: TimeInterval = 0
    private var showBones: Bool = false
    private var paused: Bool = false
    private var stamina: CGFloat = 1.0
    private var isExhausted: Bool = false
    private var partnerCat: PartnerCatController?
    private var perchPhase: Int = 0 // 0 = None, 1 = WalkingToPerch, 2 = Perched
    private var perchX: CGFloat = 0
    private var perchY: CGFloat = 0
    private var perchYawDeg: CGFloat = 38
    private var perchSitTimer: CGFloat = 0
    private var perchRestBudget: CGFloat = 28
    private var perchTeaseWake: CGFloat = 0
    private var awakeSessionTimer: CGFloat = 0
    private var lastUserActivityTime: CGFloat = 0
    private var perchDropStickyTimer: CGFloat = 0
    private var selfPlayMode: Bool = false
    private var selfPlayHomeX: CGFloat = 0
    private var selfPlayHomeY: CGFloat = 0
    private var selfPlayMinX: CGFloat = 0
    private var selfPlayMaxX: CGFloat = 0
    private var selfPlayWalkX: CGFloat = 0
    private var selfPlayAct: Int = 0
    private var selfPlayActTimer: CGFloat = 0
    private var selfPlayActElapsed: CGFloat = 0
    private var selfPlayYawDeg: CGFloat = 38
    private var selfPlayWakeAccum: CGFloat = 0
    private var scruffPending: Bool = false
    private var scruffPressX: CGFloat = 0
    private var scruffPressY: CGFloat = 0
    private var scruffHoldTime: CGFloat = 0
    private var carryPhase: Int = 0 // 0 = None, 1 = Carried by scruff, 2 = Falling
    private var carrySwing: CGFloat = 0
    private var carrySwingVel: CGFloat = 0
    private var fallLandY: CGFloat = 0
    private var fallLandIsWindow: Bool = false
    private var fallBounceCount: Int = 0
    private var landSquash: CGFloat = 0
    private var landPauseTimer: CGFloat = 0
    private var headSquash: CGFloat = 0
    private var scrollPassTimer: CGFloat = 0
    private var shooPhase: Int = 0 // 0 = Normal, 1 = Scampering to corner, 2 = Corner nap
    private var shooX: CGFloat = 0
    private var shooY: CGFloat = 0
    private var shooSitTimer: CGFloat = 0
    private var shooCooldown: CGFloat = 0
    private var pouncePhase: Int = 0 // 0 = None, 1 = Crouch + Butt-Wiggle, 2 = Parabolic Leap
    private var pounceTimer: CGFloat = 0
    private var pounceDuration: CGFloat = 0.85
    private var pounceCooldown: CGFloat = 0
    private var pounceTeaseAccum: CGFloat = 0
    private var pounceStartX: CGFloat = 0
    private var pounceStartY: CGFloat = 0
    private var pounceEndX: CGFloat = 0
    private var pounceEndY: CGFloat = 0
    private var pounceArcHeight: CGFloat = 0
    private var pounceArcLift: CGFloat = 0
    private var pounceForcedDemo: Bool = false
    private var lastTeaseDx: CGFloat = 0
    private var lastTeaseDy: CGFloat = 0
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
    private var chasePendingTime: CGFloat = 0
    private var fastFlickCooldown: CGFloat = 0
    private var mouseCalmTime: CGFloat = 0
    private var settlingCircle: Bool = false
    private var didSettleCircle: Bool = false
    private var settleTime: CGFloat = 0
    private var settleStartAng: CGFloat = 0
    private var settleSweepAng: CGFloat = 0
    private var settleRadius: CGFloat = 52
    private var teaseTimer: CGFloat = 0
    private var petRubAccum: CGFloat = 0
    private var petSoundCooldown: CGFloat = 0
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
        syncPartnerVisibility()
        setupStatusBar()
        setupInputMonitors()
        registerGlobalMenuHotKey()

        volumeWatcher.onVolumeChanged = { [weak self] vol in
            DispatchQueue.main.async {
                guard let self = self, !self.paused, !self.hiddenForFullscreen, self.shooPhase == 0 else { return }
                self.lastVolumeScalar = vol
                self.idleSeconds = 0
                self.triggerState(.meow, duration: 1.15)
                self.meowBubbleTimer = 1.25
                if self.partnerCat?.isVisible == true { self.partnerCat?.triggerReaction(.meow, duration: 1.05) }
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
        var refreshHz: Double = 60.0
        if #available(macOS 12.0, *), let hz = NSScreen.main?.maximumFramesPerSecond, hz >= 30 {
            refreshHz = Double(min(hz, 120))
        }
        let timer = Timer(timeInterval: 1.0 / refreshHz, repeats: true) { [weak self] _ in
            self?.onTick()
        }
        timer.tolerance = 0.001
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

    private func syncPartnerVisibility() {
        let shouldShow = dualCatEnabled && !paused && !hiddenForFullscreen
        if shouldShow {
            if partnerCat == nil { partnerCat = PartnerCatController() }
            partnerCat?.showNear(mainX: catX, mainY: catY, scale: scale)
        } else {
            partnerCat?.hide()
        }
    }

    private func isFrontmostFullscreen() -> Bool {
        guard let front = NSWorkspace.shared.frontmostApplication else { return false }
        if front.processIdentifier == ProcessInfo.processInfo.processIdentifier { return false }
        if front.bundleIdentifier == "com.apple.finder" { return false }
        guard let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] else {
            return false
        }
        let pid = front.processIdentifier
        for info in list {
            guard let owner = info[kCGWindowOwnerPID as String] as? pid_t, owner == pid,
                  let layer = info[kCGWindowLayer as String] as? Int, layer == 0,
                  let boundsDict = info[kCGWindowBounds as String] as? [String: CGFloat],
                  let w = boundsDict["Width"], let h = boundsDict["Height"], w > 300, h > 200 else { continue }
            for scr in NSScreen.screens {
                if abs(w - scr.frame.width) <= 4 && abs(h - scr.frame.height) <= 4 {
                    return true
                }
            }
            break
        }
        return false
    }

    private func rollPerchRestBudget() -> CGFloat {
        let u = CGFloat.random(in: 0...1)
        switch personality {
        case .aloof:   return 95 + u * 55
        case .lazy:    return 120 + u * 60
        case .clingy:  return 15 + u * 10
        case .chaotic: return 35 + u * 25
        case .curious: return 60 + u * 35
        }
    }

    private func awakeSessionLimit() -> CGFloat {
        switch personality {
        case .aloof:   return 16
        case .lazy:    return 14
        case .clingy:  return 58
        case .chaotic: return 32
        case .curious: return 28
        }
    }

    private func findWindowPerchTarget(work: NSRect) -> (CGFloat, CGFloat) {
        let catHalfW: CGFloat = 38 * scale
        let catTop: CGFloat = 42 * scale
        let primaryMaxY = NSScreen.screens.first?.frame.maxY ?? work.maxY

        if let front = NSWorkspace.shared.frontmostApplication,
           front.processIdentifier != ProcessInfo.processInfo.processIdentifier,
           front.bundleIdentifier != "com.apple.finder",
           let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] {
            let pid = front.processIdentifier
            for info in list {
                guard let owner = info[kCGWindowOwnerPID as String] as? pid_t, owner == pid,
                      let layer = info[kCGWindowLayer as String] as? Int, layer == 0,
                      let boundsDict = info[kCGWindowBounds as String] as? [String: CGFloat],
                      let bx = boundsDict["X"], let by = boundsDict["Y"],
                      let bw = boundsDict["Width"], let bh = boundsDict["Height"],
                      bw >= 300, bh >= 160 else { continue }
                let cocoaTop = primaryMaxY - by
                if cocoaTop <= work.maxY - (catTop + 6) && cocoaTop >= work.minY + 85 * scale {
                    let minX = max(work.minX + catHalfW + 10, bx + 110 * scale) // clear of macOS traffic lights
                    let maxX = min(work.maxX - catHalfW - 10, bx + bw - 70 * scale)
                    if maxX > minX + 20 {
                        let px = max(minX, min(maxX, catX))
                        let py = cocoaTop + 16 * scale
                        return (px, py)
                    }
                }
                break
            }
        }
        // Maximized / desktop -> cozy perch flush on top of the bottom Dock shelf!
        let px = max(work.minX + catHalfW + 40 * scale, min(work.maxX - catHalfW - 40 * scale, catX))
        let py = work.minY + 34 * scale
        return (px, py)
    }

    private func findDropLedgeBelow(x: CGFloat, y: CGFloat, work: NSRect) -> (CGFloat, Bool) {
        let floorY = work.minY + 34 * scale
        var bestY = floorY
        var hitWindow = false
        let catTop: CGFloat = 42 * scale
        let primaryMaxY = NSScreen.screens.first?.frame.maxY ?? work.maxY
        let ownPid = ProcessInfo.processInfo.processIdentifier

        if let list = CGWindowListCopyWindowInfo([.optionOnScreenOnly, .excludeDesktopElements], kCGNullWindowID) as? [[String: Any]] {
            for info in list {
                guard let owner = info[kCGWindowOwnerPID as String] as? pid_t, owner != ownPid,
                      let layer = info[kCGWindowLayer as String] as? Int, layer == 0,
                      let boundsDict = info[kCGWindowBounds as String] as? [String: CGFloat],
                      let bx = boundsDict["X"], let by = boundsDict["Y"],
                      let bw = boundsDict["Width"], let bh = boundsDict["Height"],
                      bw >= 220, bh >= 120 else { continue }
                if x >= bx + 26 * scale && x <= bx + bw - 26 * scale {
                    let cocoaTop = primaryMaxY - by
                    let cocoaBottom = primaryMaxY - (by + bh)
                    if cocoaTop <= work.maxY - (catTop + 6) && cocoaTop >= work.minY + 60 * scale {
                        let ledgeY = cocoaTop + 16 * scale
                        if ledgeY <= y + 8 * scale && ledgeY > bestY {
                            bestY = ledgeY
                            hitWindow = true
                        }
                    }
                    if cocoaTop > y + 12 * scale && cocoaBottom < bestY {
                        break
                    }
                }
            }
        }
        return (bestY, hitWindow)
    }

    private func startPerchNow() {
        guard followMode != .instantLock else { return }
        let cur = NSEvent.mouseLocation
        let activeScreen = NSScreen.screens.first(where: { $0.frame.contains(cur) }) ?? NSScreen.main
        let work = activeScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let (px, py) = findWindowPerchTarget(work: work)
        perchX = px; perchY = py
        perchPhase = 1
        perchSitTimer = 0
        settlingCircle = false
        isChasing = false
        overrideDuration = 0
    }

    private func enterSelfPlayMode(landX: CGFloat, landY: CGFloat, work: NSRect) {
        let catHalfW: CGFloat = 38 * scale
        selfPlayMode = true
        selfPlayHomeX = landX
        selfPlayHomeY = landY
        let zoneMin = work.minX + catHalfW + 18 * scale
        let zoneMax = work.maxX - catHalfW - 18 * scale
        let halfSpan: CGFloat = 175 * scale
        selfPlayMinX = max(zoneMin, min(zoneMax, landX - halfSpan))
        selfPlayMaxX = max(selfPlayMinX, min(zoneMax, landX + halfSpan))
        selfPlayWalkX = landX
        selfPlayAct = 0
        selfPlayActTimer = 7.0 + CGFloat.random(in: 0...4.0)
        selfPlayActElapsed = 0
        selfPlayYawDeg = (targetX >= landX) ? 34 : -34
        selfPlayWakeAccum = 0
        perchPhase = 0
        perchDropStickyTimer = 0
        shooPhase = 0
        isChasing = false
        settlingCircle = false
        pouncePhase = 0
        overrideDuration = 0
        state = .windowPeek
        stateTime = 0
        rebuildMenu()
    }

    private func pickNextSelfPlayAct() {
        let prev = selfPlayAct
        let r = Double.random(in: 0...1)
        var next: Int
        if prev == 1 {
            if r < 0.68 { next = 0 }
            else if r < 0.82 { next = 5 }
            else if r < 0.90 { next = 2 }
            else if r < 0.97 { next = 4 }
            else { next = 3 }
        } else {
            if r < 0.78 { next = 1 }
            else if r < 0.90 && prev != 0 { next = 0 }
            else if r < 0.95 && prev != 5 { next = 5 }
            else if r < 0.98 && prev != 2 { next = 2 }
            else { next = 4 }
        }
        if next == 2 && (selfPlayMaxX - selfPlayMinX) < 42 * scale { next = 1 }
        selfPlayAct = next
        selfPlayActElapsed = 0
        switch next {
        case 0:
            selfPlayActTimer = 8.5 + CGFloat.random(in: 0...6.5)
            selfPlayYawDeg = (targetX >= catX) ? 34 : -34
            state = .windowPeek; stateTime = 0
        case 1:
            selfPlayActTimer = 28.0 + CGFloat.random(in: 0...20.0)
            selfPlayYawDeg = (catX >= selfPlayHomeX) ? -34 : 34
            state = .lieDown; stateTime = 0
        case 2:
            var cand = selfPlayMinX + CGFloat.random(in: 0...max(1, selfPlayMaxX - selfPlayMinX))
            if abs(cand - catX) < 36 * scale {
                cand = (abs(catX - selfPlayMinX) > abs(selfPlayMaxX - catX)) ? selfPlayMinX : selfPlayMaxX
            }
            selfPlayWalkX = cand
            selfPlayActTimer = 5.5 + CGFloat.random(in: 0...2.5)
            selfPlayYawDeg = (cand >= catX) ? 34 : -34
        case 3:
            selfPlayActTimer = 2.6 + CGFloat.random(in: 0...0.8)
            state = .purr; stateTime = 0
        case 4:
            selfPlayActTimer = 5.5 + CGFloat.random(in: 0...2.0)
            selfPlayYawDeg = (targetX >= catX) ? 14 : -14
            state = .butterfly; stateTime = 0
        default:
            selfPlayActTimer = 2.5 + CGFloat.random(in: 0...0.8)
            state = .drag; stateTime = 0
        }
    }

    private func exitSelfPlayMode(withMeow: Bool) {
        guard selfPlayMode else { return }
        selfPlayMode = false
        selfPlayWakeAccum = 0
        perchPhase = 0
        perchDropStickyTimer = 0
        awakeSessionTimer = 0
        idleSeconds = 0
        moodIgnoreTimer = 0
        isChasing = true
        didSettleCircle = false
        settlingCircle = false
        triggerState(.wakeUp, duration: 0.52)
        if withMeow && soundEnabled && petSoundCooldown <= 0 {
            CatSound.shared.playMeow(volumeScalar: 0.55, customWavURL: customSkin?.customMeowWavURL)
            petSoundCooldown = 1.2
        }
        rebuildMenu()
    }

    private func shooToCorner() {
        guard followMode != .instantLock else { return }
        selfPlayMode = false
        selfPlayWakeAccum = 0
        let catPt = NSPoint(x: catX, y: catY)
        let activeScreen = NSScreen.screens.first(where: { $0.frame.contains(catPt) }) ?? NSScreen.main
        let work = activeScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        shooX = work.maxX - 48 * scale
        shooY = work.minY + 40 * scale
        shooPhase = 1
        shooSitTimer = 0
        shooCooldown = 0.65
        pouncePhase = 0
        pounceArcLift = 0
        pounceTeaseAccum = 0
        perchPhase = 0
        settlingCircle = false
        didSettleCircle = false
        isChasing = false
        typingLiftTimer = 0
        isExhausted = false
        zoomiesActiveTimer = 0
        moodIgnoreTimer = 0
        petRubAccum = 0
        triggerState(.wakeUp, duration: 0.22)
        rebuildMenu()
    }

    private func beginPounceCrouch(forcedDemo: Bool) {
        guard followMode != .instantLock else { return }
        shooPhase = 0
        perchPhase = 0
        settlingCircle = false
        didSettleCircle = false
        isChasing = false
        chasePendingTime = 0
        isExhausted = false
        overrideDuration = 0
        pouncePhase = 1
        pounceTimer = 0
        pounceDuration = 0.85
        pounceTeaseAccum = 0
        pounceArcLift = 0
        pounceForcedDemo = forcedDemo
        catVx = 0
        catVy = 0
        state = .pounceCrouch
        stateTime = 0
    }

    private func recallFromCorner(withPurr: Bool) {
        guard shooPhase != 0 else { return }
        shooPhase = 0
        shooSitTimer = 0
        shooCooldown = 0.65
        idleSeconds = 0
        moodIgnoreTimer = 0
        petRubAccum = 0
        if withPurr {
            triggerState(.purr, duration: 1.6)
            if soundEnabled && petSoundCooldown <= 0 {
                CatSound.shared.playPurr()
                petSoundCooldown = 1.6
            }
        } else {
            triggerState(.wakeUp, duration: 0.55)
        }
        rebuildMenu()
    }

    private func handleEvent(_ ev: NSEvent) {
        guard !paused, !hiddenForFullscreen else { return }
        switch ev.type {
        case .leftMouseDown:
            leftDown = true
            dragAccumDist = 0
            let cur = NSEvent.mouseLocation
            let clickDist = hypot(cur.x - catX, cur.y - (catY + 6 * scale))
            let clickedOnCat = clickDist <= 48 * scale
            if followMode != .instantLock && clickedOnCat && carryPhase == 0 {
                scruffPending = true
                scruffPressX = cur.x
                scruffPressY = cur.y
                scruffHoldTime = 0
                return
            }
            guard carryPhase == 0, shooPhase == 0, perchPhase == 0, !selfPlayMode,
                  state != .sleep, state != .lieDown, state != .tired else { return }
            if perchDropStickyTimer <= 0 {
                if state != .spinAndFall && pouncePhase == 0 {
                    idleSeconds = 0
                    startPlayfulBatLunge(9.5 * scale)
                    triggerState(.leftPaw, duration: 0.55)
                }
            }
        case .leftMouseUp:
            leftDown = false
            dragAccumDist = 0
            if scruffPending {
                scruffPending = false
                if selfPlayMode {
                    exitSelfPlayMode(withMeow: true)
                } else if perchPhase == 2 {
                    perchPhase = 0
                    perchDropStickyTimer = 0
                    perchTeaseWake = 0
                    awakeSessionTimer = 0
                    moodIgnoreTimer = 0
                    isChasing = true
                    triggerState(.wakeUp, duration: 0.48)
                    if soundEnabled && petSoundCooldown <= 0 {
                        CatSound.shared.playMeow(volumeScalar: 0.55, customWavURL: customSkin?.customMeowWavURL)
                        petSoundCooldown = 1.2
                    }
                } else if shooEnabled && shooCooldown <= 0 {
                    if shooPhase == 0 { shooToCorner() }
                    else if shooPhase == 2 { recallFromCorner(withPurr: false) }
                }
            }
        case .rightMouseDown:
            guard shooPhase == 0, perchPhase == 0, !selfPlayMode, state != .sleep, state != .lieDown, state != .tired else { return }
            if state != .spinAndFall {
                idleSeconds = 0
                startPlayfulBatLunge(9.5 * scale)
                triggerState(.rightPaw, duration: 0.58)
            }
        case .otherMouseDown:
            guard shooPhase == 0, perchPhase == 0, !selfPlayMode, state != .sleep, state != .lieDown, state != .tired else { return }
            if state != .spinAndFall {
                idleSeconds = 0
                startPlayfulBatLunge(12.0 * scale)
                triggerState(.bothPaws, duration: 0.72)
            }
        case .scrollWheel:
            scrollPassTimer = 0.65
            panel.ignoresMouseEvents = true
            guard shooPhase == 0, carryPhase == 0, perchPhase == 0, !selfPlayMode,
                  state != .sleep, state != .lieDown, state != .tired else { return }
            let dy = ev.scrollingDeltaY
            if abs(dy) > 0.1 && state != .spinAndFall {
                idleSeconds = 0
                rollVel = dy > 0 ? 540 : -540
                triggerState(.roll, duration: 0.55)
                if partnerCat?.isVisible == true { partnerCat?.triggerReaction(.roll, duration: 0.55, rollVel: -rollVel * 0.85) }
            }
        case .keyDown:
            guard shooPhase == 0, carryPhase == 0, perchPhase == 0, !selfPlayMode,
                  state != .sleep, state != .lieDown, state != .tired,
                  keyboardEnabled, state != .spinAndFall, state != .meow else { return }
            let mods = ev.modifierFlags.intersection([.command, .control, .option])
            if !mods.isEmpty { return } // Ignore shortcuts like Cmd+C / Cmd+Shift+4
            let kc = ev.keyCode
            if kc == 53 || (kc >= 96 && kc <= 122) { return } // Esc / F-keys

            idleSeconds = 0
            typingStrokeCount += 1
            typingCombo = min(99, typingCombo + 1)
            typingComboDecay = 1.2
            let typeDist = hypot(catX - targetX, catY - targetY)
            if followMode == .instantLock || (typeDist <= 170 * scale && landPauseTimer <= 0 && perchDropStickyTimer <= 0) {
                typingLiftTimer = 2.5
            }

            if kc == 36 || kc == 76 { // Return / Enter
                typingHand = 2
                triggerState(.typing, duration: 0.44)
                if partnerCat?.isVisible == true { partnerCat?.triggerReaction(.typing, duration: 0.40) }
            } else if kc == 51 || kc == 117 { // Backspace / Forward Delete
                typingHand = 3
                triggerState(.typing, duration: 0.40)
                if partnerCat?.isVisible == true { partnerCat?.triggerReaction(.typing, duration: 0.36) }
            } else {
                typingHand = (typingHand == 0) ? 1 : 0
                triggerState(.typing, duration: 0.40)
                if partnerCat?.isVisible == true { partnerCat?.triggerReaction(.typing, duration: 0.36) }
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

        // Fullscreen game / video auto-hide check (~every 0.50s)
        if autoHideFullscreen && (now - lastFullscreenCheck >= 0.50) {
            lastFullscreenCheck = now
            let isFs = isFrontmostFullscreen()
            if isFs != hiddenForFullscreen {
                hiddenForFullscreen = isFs
                if isFs { panel.orderOut(nil) } else if !paused { panel.orderFrontRegardless() }
                syncPartnerVisibility()
                if !isFs { lastTime = now }
            }
        } else if !autoHideFullscreen && hiddenForFullscreen {
            hiddenForFullscreen = false
            if !paused { panel.orderFrontRegardless() }
            syncPartnerVisibility()
        }
        if hiddenForFullscreen { return }

        let rawDt = now - lastTime
        lastTime = now
        let dt = CGFloat(max(0.001, min(0.05, rawDt)))

        globalTime += dt
        stateTime += dt
        tickCount += 1

        if meowBubbleTimer > 0 { meowBubbleTimer -= dt }
        if overrideDuration > 0 { overrideDuration -= dt }
        if petSoundCooldown > 0 { petSoundCooldown -= dt }
        if shooCooldown > 0 { shooCooldown = max(0, shooCooldown - dt) }
        if pounceCooldown > 0 { pounceCooldown = max(0, pounceCooldown - dt) }
        if perchDropStickyTimer > 0 { perchDropStickyTimer = max(0, perchDropStickyTimer - dt) }
        if landSquash > 0 { landSquash = max(0, landSquash - dt * 2.4) }
        if landPauseTimer > 0 { landPauseTimer = max(0, landPauseTimer - dt) }
        if scrollPassTimer > 0 { scrollPassTimer = max(0, scrollPassTimer - dt) }
        if moodIgnoreTimer > 0 { moodIgnoreTimer = max(0, moodIgnoreTimer - dt) }
        if aloofDodgeCooldown > 0 { aloofDodgeCooldown = max(0, aloofDodgeCooldown - dt) }
        if zoomiesActiveTimer > 0 { zoomiesActiveTimer = max(0, zoomiesActiveTimer - dt) }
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

        // Dynamically intercept mouse ONLY directly over the cat's tight body (or while carried) so dragging the cat
        // never selects text underneath, while drags started outside pass straight through!
        let hitDist = hypot(cur.x - catX, cur.y - (catY + 6 * scale))
        let wantInteractive = !paused && !hiddenForFullscreen && followMode != .instantLock
            && scrollPassTimer <= 0
            && (carryPhase == 1 || scruffPending || (!leftDown && shooPhase != 1 && hitDist <= 38 * scale))
        if panel.ignoresMouseEvents == wantInteractive {
            panel.ignoresMouseEvents = !wantInteractive
        }
        let dxMove = cur.x - lastMouseX
        let frameDx = cur.x - targetX
        let frameDy = cur.y - targetY
        let moveDelta = hypot(frameDx, frameDy)
        let instantSpeed = moveDelta / dt
        let speedBlend = 1 - exp(-14 * dt)
        mouseSpeedSmooth += (instantSpeed - mouseSpeedSmooth) * speedBlend

        if moveDelta > 0.8 {
            lastUserActivityTime = globalTime
            if followMode == .instantLock {
                walkPhase += Float(moveDelta) * 0.085
            }
            let dNear = hypot(cur.x - catX, cur.y - catY)
            let nearCatForWake = (dNear <= 180 * scale)
            let eagerMode = (followMode == .instantLock || followMode == .snappy || personality == .clingy)
            if !selfPlayMode && shooPhase == 0 && perchPhase == 0 && (state == .sleep || state == .lieDown) && (nearCatForWake || eagerMode) {
                triggerState(.wakeUp, duration: 0.55)
            }
            if !selfPlayMode && ((perchPhase == 0 && state != .sleep && state != .lieDown) || nearCatForWake || eagerMode) {
                idleSeconds = 0
                settlingCircle = false
                didSettleCircle = false
            }
            if moveDelta > 4.0 && carryPhase == 0 {
                if perchPhase != 0 && perchDropStickyTimer <= 0 {
                    if eagerMode {
                        let wasPerched = (perchPhase == 2)
                        perchPhase = 0
                        awakeSessionTimer = 0
                        if wasPerched && overrideDuration <= 0 { triggerState(.wakeUp, duration: 0.35) }
                    } else if perchPhase == 2 && nearCatForWake && dNear > 56 * scale {
                        perchTeaseWake += min(0.16, moveDelta * 0.0042)
                        if perchTeaseWake >= 0.55 {
                            perchPhase = 0
                            perchTeaseWake = 0
                            awakeSessionTimer = 0
                            isChasing = true
                            moodIgnoreTimer = 0
                            if overrideDuration <= 0 { triggerState(.wakeUp, duration: 0.42) }
                        }
                    }
                }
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
        let preOnCat = hypot(cur.x - catX, cur.y - catY) <= 62 * scale
        let allowShake = (shooPhase == 0) && ((!selfPlayMode && perchPhase == 0 && state != .sleep && state != .lieDown) || preOnCat)
        if allowShake && shakeFlips.count >= 4 && (now - lastShakeTime) > 1.2 {
            let totalDist = shakeFlips.reduce(CGFloat(0)) { $0 + $1.dist }
            let avgDist = totalDist / CGFloat(shakeFlips.count)
            shakeFlips.removeAll()
            lastShakeTime = now
            idleSeconds = 0
            if (!preOnCat && (avgDist > 75 || totalDist > 520)) || totalDist > 820 {
                perchPhase = 0
                triggerState(.spinAndFall, duration: 2.8)
                if partnerCat?.isVisible == true { partnerCat?.triggerReaction(.spinAndFall, duration: 2.6) }
            } else {
                stamina = min(1.0, stamina + 0.35)
                if isExhausted && stamina >= 0.70 { isExhausted = false }
                triggerState(.purr, duration: 2.2)
                if soundEnabled && petSoundCooldown <= 0 {
                    CatSound.shared.playPurr()
                    petSoundCooldown = 1.8
                }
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

        if scruffPending {
            let dragFromPress = hypot(cur.x - scruffPressX, cur.y - scruffPressY)
            if leftDown {
                scruffHoldTime += dt
                if dragFromPress >= 12 || scruffHoldTime >= 0.22 {
                    scruffPending = false
                    carryPhase = 1
                    carrySwing = 0; carrySwingVel = 0
                    selfPlayMode = false; selfPlayWakeAccum = 0
                    shooPhase = 0; perchPhase = 0; perchDropStickyTimer = 0
                    pouncePhase = 0; pounceArcLift = 0
                    settlingCircle = false; isChasing = false; isExhausted = false
                    overrideDuration = 0; typingLiftTimer = 0
                    state = .carried; stateTime = 0
                    if soundEnabled && petSoundCooldown <= 0 {
                        CatSound.shared.playMeow(volumeScalar: 0.42, customWavURL: customSkin?.customMeowWavURL)
                        petSoundCooldown = 1.2
                    }
                }
            } else {
                scruffPending = false
            }
        }

        if carryPhase != 0 {
            headSquash *= exp(-18 * dt)
            if carryPhase == 1 {
                let holdGoalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, targetX))
                let holdGoalY = max(work.minY + catBottom, min(work.maxY - catTop, targetY - 30 * scale))
                let snapC = 1 - exp(-30 * dt)
                catX += (holdGoalX - catX) * snapC
                catY += (holdGoalY - catY) * snapC

                carrySwingVel += max(-15, min(15, -frameDx * 0.14))
                carrySwingVel += (-34 * carrySwing - 5.2 * carrySwingVel) * dt
                carrySwing = max(-1, min(1, carrySwing + carrySwingVel * dt))

                catVx = max(-380, min(380, frameDx / dt * 0.28))
                catVy = max(-220, min(120, frameDy / dt * 0.18))
                targetYawDeg = max(-24, min(24, carrySwing * -18))
                state = .carried

                if !leftDown {
                    carryPhase = 2
                    fallBounceCount = 0
                    state = .falling; stateTime = 0
                    let (ly, isWin) = findDropLedgeBelow(x: catX, y: catY, work: work)
                    fallLandY = ly; fallLandIsWindow = isWin
                }
            } else {
                catVy -= 2150 * scale * dt
                catVx *= exp(-1.6 * dt)
                catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                catY += catVy * dt
                carrySwing *= exp(-8 * dt)
                targetYawDeg = max(-20, min(20, catVx * 0.04))
                state = .falling

                if fallBounceCount == 0 && tickCount % 4 == 0 {
                    let (ly, isWin) = findDropLedgeBelow(x: catX, y: catY, work: work)
                    fallLandY = ly; fallLandIsWindow = isWin
                }

                if catY <= fallLandY && catVy <= 0 {
                    catY = fallLandY
                    let impactSpeed = -catVy
                    if fallBounceCount == 0 && impactSpeed > 220 * scale {
                        fallBounceCount = 1
                        landSquash = 1.0
                        catVy = max(240 * scale, min(520 * scale, impactSpeed * 0.42))
                        catVx *= 0.62
                    } else if fallBounceCount == 1 && impactSpeed > 150 * scale {
                        fallBounceCount = 2
                        landSquash = 0.72
                        catVy = max(130 * scale, min(230 * scale, impactSpeed * 0.34))
                        catVx *= 0.50
                    } else {
                        catVx = 0; catVy = 0
                        carryPhase = 0; fallBounceCount = 0; carrySwing = 0; carrySwingVel = 0
                        landSquash = 0.85
                        landPauseTimer = 2.2
                        idleSeconds = 0; isChasing = false; chasePendingTime = 0; moodIgnoreTimer = 2.4
                        enterSelfPlayMode(landX: catX, landY: fallLandY, work: work)
                    }
                }
            }
        } else if followMode == .instantLock {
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
        } else if shooPhase != 0 {
            if shooPhase == 1 {
                let sdx = shooX - catX
                let sdy = shooY - catY
                let sDist = hypot(sdx, sdy)
                if sDist <= 8 * scale {
                    catX = shooX; catY = shooY
                    catVx = 0; catVy = 0
                    shooPhase = 2
                    shooSitTimer = 0
                    targetYawDeg = -22
                } else {
                    let spd = min(580, 240 + sDist * 2.2)
                    let blendS = 1 - exp(-11 * dt)
                    catVx += ((sdx / sDist) * spd - catVx) * blendS
                    catVy += ((sdy / sDist) * spd - catVy) * blendS
                    catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                    catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * dt))
                    targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                    if abs(catVx) > 20 { facingX = (catVx >= 0) ? 1 : -1 }
                }
            } else {
                shooSitTimer += dt
                let snap = 1 - exp(-14 * dt)
                catX += (shooX - catX) * snap
                catY += (shooY - catY) * snap
                catVx = 0; catVy = 0
                targetYawDeg = -22

                let cornerDist = hypot(targetX - catX, targetY - catY)
                if cornerDist <= 56 * scale && moveDelta > 1.1 && moveDelta < 75 * scale && shooCooldown <= 0 {
                    petRubAccum += moveDelta
                    if petRubAccum >= 46 * scale {
                        recallFromCorner(withPurr: true)
                    }
                } else {
                    petRubAccum = max(0, petRubAccum - dt * 110 * scale)
                }
            }
        } else if selfPlayMode {
            let selfDist = hypot(targetX - catX, targetY - catY)
            let onSelfCat = (selfDist <= 56 * scale)
            if onSelfCat && moveDelta > 0.6 {
                headSquash = min(1.0, headSquash + dt * 3.8)
            } else {
                headSquash = max(0, headSquash - dt * 2.8)
            }

            if landPauseTimer <= 0 && selfDist <= 175 * scale && moveDelta > 2.5 {
                selfPlayWakeAccum += min(0.14, moveDelta * 0.0038)
                if selfPlayWakeAccum >= 0.78 {
                    exitSelfPlayMode(withMeow: true)
                }
            } else {
                selfPlayWakeAccum = max(0, selfPlayWakeAccum - dt * 0.35)
            }

            if selfPlayMode {
                let ySnap = 1 - exp(-10 * dt)
                catY += (selfPlayHomeY - catY) * ySnap
                if !onSelfCat {
                    selfPlayActElapsed += dt
                    selfPlayActTimer -= dt
                }
                if selfPlayAct == 2 {
                    let dxW = selfPlayWalkX - catX
                    if abs(dxW) > 6 * scale {
                        let spd = min(155 * scale, 65 * scale + abs(dxW) * 1.1)
                        let desiredVx: CGFloat = (dxW >= 0 ? 1 : -1) * spd
                        catVx += (desiredVx - catVx) * (1 - exp(-10 * dt))
                        catVy = 0
                        catX = max(selfPlayMinX, min(selfPlayMaxX, catX + catVx * dt))
                        targetYawDeg = (catVx >= 0) ? 88 : -88
                        facingX = (catVx >= 0) ? 1 : -1
                    } else {
                        catVx *= exp(-16 * dt)
                        if abs(catVx) < 4 { catVx = 0 }
                        catVy = 0
                        targetYawDeg = selfPlayYawDeg
                    }
                } else {
                    catVx *= exp(-14 * dt)
                    if abs(catVx) < 4 { catVx = 0 }
                    catVy = 0
                    targetYawDeg = selfPlayYawDeg
                }
                if selfPlayActTimer <= 0 {
                    pickNextSelfPlayAct()
                }
            }
        } else if pouncePhase != 0 {
            pounceTimer += dt
            let pdx = targetX - catX
            let pdy = targetY - catY
            let pDist = hypot(pdx, pdy)
            if pouncePhase == 1 {
                catVx = 0; catVy = 0
                pounceArcLift = 0
                if pDist > 6 {
                    targetYawDeg = atan2(pdx, -pdy) * 180 / .pi
                    if abs(pdx) > 8 { facingX = (pdx >= 0) ? 1 : -1 }
                }
                if !pounceForcedDemo && pDist > 760 * scale {
                    pouncePhase = 0
                    pounceCooldown = 0.8
                } else if pounceTimer >= pounceDuration {
                    let dirX: CGFloat = (pDist > 6) ? (pdx / pDist) : facingX
                    let dirY: CGFloat = (pDist > 6) ? (pdy / pDist) : -0.12
                    let leapDist: CGFloat = (pounceForcedDemo && pDist < 95 * scale)
                        ? (260 * scale)
                        : max(75 * scale, min(560 * scale, pDist - 22 * scale))
                    pounceStartX = catX; pounceStartY = catY
                    pounceEndX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + dirX * leapDist))
                    pounceEndY = max(work.minY + catBottom, min(work.maxY - catTop, catY + dirY * leapDist))
                    let actualDist = hypot(pounceEndX - pounceStartX, pounceEndY - pounceStartY)
                    pounceDuration = max(0.36, min(0.58, 0.34 + actualDist / (920 * scale)))
                    pounceArcHeight = max(20 * scale, min(58 * scale, actualDist * 0.16))
                    pouncePhase = 2
                    pounceTimer = 0
                    state = .pounceLeap
                    stateTime = 0
                    if actualDist > 4 {
                        targetYawDeg = atan2(pounceEndX - pounceStartX, -(pounceEndY - pounceStartY)) * 180 / .pi
                        if abs(pounceEndX - pounceStartX) > 6 { facingX = (pounceEndX >= pounceStartX) ? 1 : -1 }
                    }
                }
            } else {
                let u = max(0, min(1, pounceTimer / max(0.1, pounceDuration)))
                let ease = 1 - (1 - u) * (1 - u) * (1 - 0.30 * u)
                catX = pounceStartX + (pounceEndX - pounceStartX) * ease
                catY = pounceStartY + (pounceEndY - pounceStartY) * ease
                pounceArcLift = sin(u * .pi) * pounceArcHeight
                catVx = 0; catVy = 0
                state = .pounceLeap
                stateTime = u * 0.42
                if u >= 1 {
                    catX = pounceEndX; catY = pounceEndY
                    pouncePhase = 0
                    pounceArcLift = 0
                    pounceCooldown = 3.2
                    isChasing = false
                    chasePendingTime = 0
                    idleSeconds = 0
                    if fatigueEnabled { stamina = max(0.08, stamina - 0.14) }
                    startPlayfulBatLunge(8 * scale)
                    triggerState(.bothPaws, duration: 0.34)
                }
            }
        } else if liftForIme && landPauseTimer <= 0 {
            let imeGoalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, targetX + 34 * scale))
            let imeGoalY = max(work.minY + catBottom, min(work.maxY - catTop, targetY + imeLiftOffsetY))
            let idx = imeGoalX - catX
            let idy = imeGoalY - catY
            let iDist = hypot(idx, idy)
            if iDist > 0.5 {
                let aIme = 1 - exp(-14 * dt)
                let step = min(iDist * aIme, 540 * scale * dt)
                catX += (idx / iDist) * step
                catY += (idy / iDist) * step
            }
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

            var basePlayRadius: CGFloat = 84
            var chaseBuffer: CGFloat = 48
            switch personality {
            case .clingy: basePlayRadius = 64; chaseBuffer = 24
            case .aloof: basePlayRadius = 96; chaseBuffer = 60
            case .lazy: basePlayRadius = 108; chaseBuffer = 86
            case .chaotic: basePlayRadius = 72; chaseBuffer = 28
            case .curious: break
            }

            let playRadius: CGFloat = (leftDown && dragAccumDist > 12) ? (56 * scale) : (basePlayRadius * scale)
            let startChaseDist = (followMode == .snappy) ? (playRadius + 28 * scale) : (playRadius + chaseBuffer * scale)
            let stopChaseDist = playRadius + 10 * scale
            let petZone: CGFloat = 56 * scale
            let pounceMin: CGFloat = 95 * scale
            let pounceMax: CGFloat = 580 * scale

            let inPounceRing = !isExhausted && !isChasing && perchPhase == 0 && pounceCooldown <= 0
                && moodIgnoreTimer <= 0 && !(leftDown && dragAccumDist > 12) && overrideDuration <= 0
                && state != .sleep && state != .lieDown && state != .spinAndFall
                && distToMouse >= pounceMin && distToMouse <= pounceMax
            var activePounceTease = false
            if inPounceRing && moveDelta > 1.2 && mouseSpeedSmooth < 1250 {
                pounceTeaseAccum += dt
                let revDot = frameDx * lastTeaseDx + frameDy * lastTeaseDy
                if revDot < -2.0 { pounceTeaseAccum += 0.16 }
                lastTeaseDx = frameDx; lastTeaseDy = frameDy
                activePounceTease = (pounceTeaseAccum > 0.16)
                let pounceNeed: CGFloat = (personality == .chaotic) ? 0.42
                                        : (personality == .curious) ? 0.62
                                        : (personality == .clingy) ? 0.78
                                        : (personality == .aloof) ? 1.25 : 1.65
                if pounceTeaseAccum >= pounceNeed {
                    beginPounceCrouch(forcedDemo: false)
                }
            } else if inPounceRing && pounceTeaseAccum > 0 {
                pounceTeaseAccum = max(0, pounceTeaseAccum - dt * 0.65)
            } else {
                pounceTeaseAccum = max(0, pounceTeaseAccum - dt * 1.6)
            }

            if mouseSpeedSmooth > 760 {
                fastFlickCooldown = (personality == .clingy || personality == .chaotic) ? 0.08 : 0.42
                mouseCalmTime = 0
            } else {
                if fastFlickCooldown > 0 { fastFlickCooldown = max(0, fastFlickCooldown - dt) }
                if mouseSpeedSmooth < 340 { mouseCalmTime = min(3.0, mouseCalmTime + dt) }
                else { mouseCalmTime = 0 }
            }

            let restingOrSleeping = (perchPhase != 0 || state == .sleep || state == .lieDown)
            if restingOrSleeping {
                isChasing = false
                chasePendingTime = 0
            } else if pouncePhase == 0 && !activePounceTease && distToMouse > startChaseDist {
                if followMode == .snappy || personality == .clingy {
                    chasePendingTime += dt
                    if followMode == .snappy || chasePendingTime >= 0.08 {
                        isChasing = true
                    }
                } else if !isChasing {
                    let isDraggingNow = (leftDown && dragAccumDist > 12)
                    let curiousFarOverride = (personality == .curious && distToMouse > 380 * scale)
                    if moodIgnoreTimer <= 0 || isDraggingNow || curiousFarOverride {
                        chasePendingTime += dt
                        let calmNeeded: CGFloat
                        let gentleLureWait: CGFloat
                        switch personality {
                        case .aloof: calmNeeded = 0.42; gentleLureWait = 0.65
                        case .lazy: calmNeeded = 0.55; gentleLureWait = 0.85
                        case .chaotic: calmNeeded = 0.08; gentleLureWait = 0.12
                        default: calmNeeded = (followMode == .chase) ? 0.42 : 0.28; gentleLureWait = (followMode == .chase) ? 0.55 : 0.34
                        }

                        let readyToDecide = (isDraggingNow && chasePendingTime >= 0.12)
                            || (fastFlickCooldown <= 0 && mouseCalmTime >= calmNeeded && chasePendingTime >= calmNeeded)
                            || (fastFlickCooldown <= 0 && mouseSpeedSmooth < 620 && chasePendingTime >= gentleLureWait)
                            || (chasePendingTime >= 0.95)

                        if readyToDecide {
                            chasePendingTime = 0
                            if personality == .aloof && !isDraggingNow {
                                if Double.random(in: 0..<1) < 0.72 {
                                    moodIgnoreTimer = CGFloat.random(in: 10.0...18.0)
                                } else { isChasing = true }
                            } else if personality == .lazy && !isDraggingNow {
                                if Double.random(in: 0..<1) < 0.75 {
                                    moodIgnoreTimer = CGFloat.random(in: 12.0...22.0)
                                } else { isChasing = true }
                            } else if personality == .curious && !isDraggingNow && !curiousFarOverride {
                                if Double.random(in: 0..<1) < 0.20 {
                                    moodIgnoreTimer = CGFloat.random(in: 2.0...3.6)
                                } else { isChasing = true }
                            } else {
                                isChasing = true
                            }
                        }
                    }
                }
            } else if distToMouse <= stopChaseDist {
                isChasing = false
                chasePendingTime = 0
            } else if !isChasing {
                chasePendingTime = max(0, chasePendingTime - dt * 2.5)
            }

            let cursorOnCat = !isChasing && (distToMouse <= petZone)
            if cursorOnCat && !wasCursorOnCat {
                if personality == .aloof {
                    let rejectProb = (moodIgnoreTimer > 0) ? 0.85 : 0.65
                    aloofRejectPet = Double.random(in: 0..<1) < rejectProb
                } else {
                    aloofRejectPet = false
                }
            }
            wasCursorOnCat = cursorOnCat

            var targetHeadSquash: CGFloat = 0
            if cursorOnCat && state != .spinAndFall && state != .meow {
                if !(personality == .aloof && aloofRejectPet) {
                    targetHeadSquash = (moveDelta > 1.0 && moveDelta < 75 * scale) ? 0.95 : 0.48
                }
                if moveDelta > 1.1 && moveDelta < 75 * scale {
                    petRubAccum += moveDelta
                    if personality == .aloof && aloofRejectPet && aloofDodgeCooldown <= 0 {
                        if petRubAccum >= 22 * scale {
                            petRubAccum = 0
                            aloofDodgeCooldown = 1.1
                            moodIgnoreTimer = max(moodIgnoreTimer, 4.5)
                            var awayX = catX - targetX
                            var awayY = catY - targetY
                            var awayD = hypot(awayX, awayY)
                            if awayD < 1 { awayX = (facingX >= 0 ? 1 : -1); awayY = 0.35; awayD = 1.06 }
                            catVx = (awayX / awayD) * 440 * scale
                            catVy = (awayY / awayD) * 440 * scale
                            triggerState((targetX >= catX) ? .leftPaw : .rightPaw, duration: 0.50)
                        }
                    } else {
                        let rubNeeded: CGFloat = (personality == .clingy) ? 26 : (personality == .lazy) ? 36 : (personality == .aloof) ? 72 : 56
                        if petRubAccum >= rubNeeded * scale {
                            petRubAccum = 0
                            stamina = min(1.0, stamina + 0.30)
                            if isExhausted && stamina >= 0.70 { isExhausted = false }
                            if state == .purr {
                                overrideDuration = max(overrideDuration, 1.45)
                            } else {
                                triggerState(.purr, duration: 1.9)
                            }
                            if soundEnabled && petSoundCooldown <= 0 {
                                CatSound.shared.playPurr()
                                petSoundCooldown = 1.8
                            }
                        }
                    }
                } else {
                    petRubAccum = max(0, petRubAccum - dt * 80 * scale)
                }
            } else {
                petRubAccum = max(0, petRubAccum - dt * 140 * scale)
            }
            let sqBlend = 1 - exp(-(targetHeadSquash > headSquash ? 18 : 12) * dt)
            headSquash += (targetHeadSquash - headSquash) * sqBlend
            if headSquash < 0.005 { headSquash = 0 }

            let teaseThreshold: CGFloat = (personality == .chaotic) ? 0.65 : (personality == .curious) ? 0.95 : (personality == .clingy) ? 1.10 : 99
            let inCloseBatZone = (distToMouse > petZone) && (distToMouse < pounceMin || (pounceCooldown > 0 && distToMouse < startChaseDist))
            if pouncePhase == 0 && !isExhausted && !isChasing && !cursorOnCat && moveDelta > 1.2 && inCloseBatZone && overrideDuration <= 0
                && state != .sleep && state != .lieDown {
                teaseTimer += dt
                if teaseTimer > teaseThreshold {
                    teaseTimer = 0
                    startPlayfulBatLunge(8.5 * scale)
                    triggerState((targetX >= catX) ? .leftPaw : .rightPaw, duration: 0.52)
                }
            } else {
                teaseTimer = max(0, teaseTimer - dt * 1.5)
            }

            if personality == .chaotic && !isExhausted && !isChasing && !cursorOnCat && perchPhase == 0
                && typingLiftTimer <= 0 && overrideDuration <= 0 && idleSeconds >= 4.5 {
                zoomiesCooldown -= dt
                if zoomiesCooldown <= 0 {
                    zoomiesCooldown = CGFloat.random(in: 7.0...13.0)
                    let pick = Int.random(in: 0..<3)
                    if pick == 0 {
                        let ang = CGFloat.random(in: 0..<(2 * .pi))
                        zoomiesVx = cos(ang) * 420 * scale
                        zoomiesVy = sin(ang) * 320 * scale
                        zoomiesActiveTimer = 0.72
                        rollVel = (zoomiesVx >= 0) ? 620 : -620
                        triggerState(.roll, duration: 0.75)
                    } else if pick == 1 {
                        triggerState(.bothPaws, duration: 0.72)
                        if soundEnabled { CatSound.shared.playMeow(volumeScalar: 0.65, customWavURL: customSkin?.customMeowWavURL) }
                    } else {
                        triggerState(.purr, duration: 1.5)
                    }
                }
            }

            if perchPhase == 0 && shooPhase == 0 && followMode != .snappy && followMode != .instantLock {
                awakeSessionTimer += dt
            }
            if perchTeaseWake > 0 && moveDelta <= 2.0 {
                perchTeaseWake = max(0, perchTeaseWake - dt * 0.45)
            }

            let perchDelay: CGFloat = (personality == .aloof) ? 6.5 : (personality == .lazy) ? 7.5 : (personality == .clingy) ? 24.0 : (personality == .chaotic) ? 16.0 : 10.5
            let readyForRest = (idleSeconds >= perchDelay)
                || (awakeSessionTimer >= awakeSessionLimit() && !isChasing && pouncePhase == 0 && distToMouse > 95 * scale)
            if perchEnabled && perchPhase == 0 && !isExhausted && !cursorOnCat && !isChasing
                && readyForRest && typingLiftTimer <= 0 && overrideDuration <= 0
                && state != .spinAndFall {
                let (px, py) = findWindowPerchTarget(work: work)
                perchX = px; perchY = py
                perchPhase = (hypot(px - catX, py - catY) > 18 * scale) ? 1 : 2
                perchSitTimer = 0
                perchRestBudget = rollPerchRestBudget()
                perchTeaseWake = 0
                perchYawDeg = (targetX >= perchX) ? 38 : -38
                settlingCircle = false
            }

            // Natural short step-in around cursor — ONLY if cat is ALREADY right beside cursor (never teleport when ignoring!)
            if perchPhase == 0 && !isExhausted && !cursorOnCat && !settlingCircle && !didSettleCircle && !isChasing
                && moodIgnoreTimer <= 0 && distToMouse <= (stopChaseDist + 24 * scale)
                && idleSeconds >= 1.5 && overrideDuration <= 0
                && state != .sleep && state != .lieDown && state != .spinAndFall {
                settlingCircle = true
                settleTime = 0
                settleRadius = max(78 * scale, min(102 * scale, distToMouse))
                settleStartAng = atan2(catY - targetY, catX - targetX)
                var preferredSide: CGFloat = (catX >= targetX) ? -0.42 : -2.72
                if targetY - settleRadius - catBottom < work.minY { preferredSide = -preferredSide }
                let delta = atan2(sin(preferredSide - settleStartAng), cos(preferredSide - settleStartAng))
                if abs(delta) < 0.45 {
                    settleSweepAng = (catX >= targetX ? 1 : -1) * 0.72
                } else {
                    settleSweepAng = max(-1.75, min(1.75, delta))
                }
                catVx = 0; catVy = 0
            }

            if perchPhase != 0 {
                if perchPhase == 1 {
                    let pdx = perchX - catX
                    let pdy = perchY - catY
                    let pDist = hypot(pdx, pdy)
                    if pDist <= 10 * scale {
                        catX = perchX; catY = perchY
                        catVx = 0; catVy = 0
                        perchPhase = 2
                        perchSitTimer = 0
                        perchRestBudget = rollPerchRestBudget()
                        perchTeaseWake = 0
                        perchYawDeg = (targetX >= perchX) ? 38 : -38
                        targetYawDeg = perchYawDeg
                        stateTime = 0
                    } else {
                        let spd = min(360, 150 + pDist * 1.4)
                        let blendP = 1 - exp(-10 * dt)
                        catVx += ((pdx / pDist) * spd - catVx) * blendP
                        catVy += ((pdy / pDist) * spd - catVy) * blendP
                        let minPerchY = min(work.minY + catBottom, perchY)
                        catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                        catY = max(minPerchY, min(work.maxY - catTop, catY + catVy * dt))
                        targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                        if abs(catVx) > 20 { facingX = (catVx >= 0) ? 1 : -1 }
                    }
                } else {
                    if !cursorOnCat { perchSitTimer += dt }
                    let snap = 1 - exp(-14 * dt)
                    catX += (perchX - catX) * snap
                    catY += (perchY - catY) * snap
                    catVx = 0; catVy = 0
                    targetYawDeg = perchYawDeg

                    if perchDropStickyTimer <= 0 && perchSitTimer >= perchRestBudget && (globalTime - lastUserActivityTime) < 45 {
                        perchPhase = 0
                        perchTeaseWake = 0
                        awakeSessionTimer = 0
                        moodIgnoreTimer = 0
                        isChasing = (distToMouse > stopChaseDist * 1.1)
                        didSettleCircle = false
                        triggerState(.wakeUp, duration: 0.48)
                    }
                }
            } else if settlingCircle {
                let settleDuration = max(0.50, min(0.85, 0.42 + abs(settleSweepAng) * 0.24))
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
                let restYaw = max(-22, min(22, (targetX - catX) * 0.25))
                if u > 0.62 {
                    var k = (u - 0.62) / 0.38
                    k = k * k * (3 - 2 * k)
                    let diffR = (restYaw - tangYaw + 540).truncatingRemainder(dividingBy: 360) - 180
                    targetYawDeg = tangYaw + diffR * k
                } else {
                    targetYawDeg = tangYaw
                }
                if abs(catVx) > 20 { facingX = (catVx >= 0) ? 1 : -1 }

                if u >= 1 {
                    settlingCircle = false
                    didSettleCircle = true
                    catVx = 0; catVy = 0
                    targetYawDeg = restYaw
                }
            } else {
                let canMove = (landPauseTimer <= 0) && !isExhausted && (state != .spinAndFall) && !((state == .sleep || state == .lieDown) && distToMouse < startChaseDist * 1.4)
                if landPauseTimer > 0 { isChasing = false; chasePendingTime = 0 }

                if canMove && isChasing {
                    let goalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, targetX + approachDirX * playRadius))
                    let goalY = max(work.minY + catBottom, min(work.maxY - catTop, targetY + approachDirY * playRadius))
                    let gx = goalX - catX
                    let gy = goalY - catY
                    let gDist = hypot(gx, gy)

                    if gDist > 1.2 {
                        var maxSpeed: CGFloat
                        let accel: CGFloat, dragRate: CGFloat
                        if followMode == .snappy {
                            maxSpeed = min(1450, 300 + gDist * 5.2); accel = 16; dragRate = 14
                        } else if followMode == .chase {
                            maxSpeed = min(360, 125 + gDist * 0.85); accel = 4.8; dragRate = 8
                        } else {
                            switch personality {
                            case .clingy: maxSpeed = min(780, 220 + gDist * 2.4); accel = 11.5; dragRate = 11
                            case .chaotic: maxSpeed = min(940, 260 + gDist * 3.0); accel = 13.5; dragRate = 12
                            case .aloof: maxSpeed = min(390, 130 + gDist * 0.90); accel = 5.0; dragRate = 8.5
                            case .lazy: maxSpeed = min(275, 105 + gDist * 0.65); accel = 3.8; dragRate = 7.5
                            case .curious: maxSpeed = min(490, 155 + gDist * 1.15); accel = 6.2; dragRate = 9
                            }
                        }
                        if fatigueEnabled && stamina < 0.28 {
                            maxSpeed *= (0.74 + (stamina / 0.28) * 0.26)
                        }
                        let vBlend = 1 - exp(-accel * dt)
                        catVx += ((gx / gDist) * maxSpeed - catVx) * vBlend
                        catVy += ((gy / gDist) * maxSpeed - catVy) * vBlend
                        if gDist < 12 {
                            let damp = exp(-dragRate * dt)
                            catVx *= damp; catVy *= damp
                        }
                    }
                } else if zoomiesActiveTimer > 0 {
                    catVx = zoomiesVx; catVy = zoomiesVy
                    zoomiesVx *= exp(-2.2 * dt); zoomiesVy *= exp(-2.2 * dt)
                } else {
                    let brake = exp(-9.5 * dt)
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
                } else if cursorOnCat {
                    targetYawDeg = max(-12, min(12, (toMouseX / max(50 * scale, 1)) * 12))
                } else if didSettleCircle && overrideDuration <= 0 {
                    targetYawDeg = (idleSeconds > 4.5) ? 0 : max(-22, min(22, (toMouseX / max(45 * scale, 1)) * 20))
                } else if distToMouse > 12 && state != .sleep && state != .lieDown {
                    targetYawDeg = max(-28, min(28, (toMouseX / max(55 * scale, 1)) * 26))
                    if abs(toMouseX) > 10 { facingX = (toMouseX >= 0) ? 1 : -1 }
                }
            }
        }

        let catStep = hypot(catX - prevCatX, catY - prevCatY)
        catSpeedSmooth += (catStep / dt - catSpeedSmooth) * (1 - exp(-14 * dt))
        if followMode != .instantLock && catStep > 0.25 {
            walkPhase += Float(catStep) * 0.095
        }

        // Stamina & Fatigue System (running too long -> flops down panting to catch breath!)
        if !fatigueEnabled || followMode == .instantLock {
            stamina = 1.0
            isExhausted = false
        } else if shooPhase != 0 {
            isExhausted = false
            if shooPhase == 2 { stamina = min(1.0, stamina + dt * 0.45) }
        } else if isExhausted {
            isChasing = false
            settlingCircle = false
            stamina = min(1.0, stamina + dt * 0.21)
            if stamina >= 0.96 {
                isExhausted = false
                triggerState(.wakeUp, duration: 0.48)
            }
        } else {
            let drainMult: CGFloat = (personality == .lazy) ? 1.85 : (personality == .clingy) ? 0.55 : (personality == .chaotic) ? 0.65 : 1.0
            if catSpeedSmooth > 295 {
                stamina -= (dt * 0.105 + catStep / 14000.0) * drainMult
            } else if catSpeedSmooth > 65 {
                stamina -= dt * 0.030 * drainMult
            } else if state == .sleep || state == .lieDown {
                stamina += dt * 0.42
            } else {
                stamina += dt * 0.24
            }
            stamina = max(0, min(1, stamina))
            if stamina <= 0 {
                isExhausted = true
                isChasing = false
                settlingCircle = false
                state = .tired
                stateTime = 0
            }
        }

        let yawDiff = (targetYawDeg - yawDeg + 540).truncatingRemainder(dividingBy: 360) - 180
        yawDeg += yawDiff * (1 - exp(-13.5 * dt))
        if yawDeg > 180 { yawDeg -= 360 }
        if yawDeg < -180 { yawDeg += 360 }

        var desiredLookX: Float = 0, desiredLookY: Float = 0
        if idleSeconds < 4.5 || overrideDuration > 0 {
            let headScreenY = catY + 14 * scale // Cocoa y-up
            let lookVecX = Float(targetX - catX)
            let lookVecY = Float(-(targetY - headScreenY)) // screen-down positive
            let range = 68.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(1, lookVecY / range))
        }
        let lookBlend = 1 - expf(-22 * Float(dt))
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
            if carryPhase == 1 {
                state = .carried
            } else if carryPhase == 2 {
                state = .falling
            } else if pouncePhase == 1 {
                state = .pounceCrouch
            } else if pouncePhase == 2 {
                state = .pounceLeap
            } else if shooPhase == 1 {
                state = (motion > 340) ? .run : .walk
            } else if shooPhase == 2 {
                if shooSitTimer > 1.15 { state = .sleep }
                else {
                    if state != .lieDown { state = .lieDown; stateTime = 0 }
                }
            } else if selfPlayMode {
                if selfPlayAct == 2 {
                    state = (motion > 22) ? .walk : .sit
                } else if selfPlayAct == 1 {
                    if selfPlayActElapsed > 1.8 { state = .sleep }
                    else { if state != .lieDown { state = .lieDown; stateTime = 0 } }
                } else if selfPlayAct == 3 {
                    state = .purr
                } else if selfPlayAct == 4 {
                    state = .butterfly
                } else if selfPlayAct == 5 {
                    state = .drag
                } else {
                    if state != .windowPeek { state = .windowPeek; stateTime = 0 }
                }
            } else if perchPhase == 2 {
                if perchSitTimer > 20.0 { state = .sleep }
                else if perchSitTimer > 18.0 {
                    if state != .lieDown { state = .lieDown; stateTime = 0 }
                } else {
                    if state != .windowPeek { state = .windowPeek; stateTime = 0 }
                }
            } else if perchPhase == 1 {
                state = .walk
            } else if leftDown && dragAccumDist > 12 {
                state = .drag
            } else if isExhausted {
                state = .tired
            } else if motion > 295 {
                state = .run
            } else if settlingCircle || motion > 28 {
                state = .walk
            } else if idleSeconds > ((personality == .lazy) ? 6.8 : 12.2) && (!perchEnabled || personality == .lazy) {
                state = .sleep
            } else if idleSeconds > ((personality == .lazy) ? 5.0 : 10.4) && (!perchEnabled || personality == .lazy) {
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
                typingCombo: typingCombo,
                headSquash: Float(headSquash),
                carrySwing: Float(carrySwing),
                landSquash: Float(landSquash)
            )
            let rate: Float = (state == .roll || state == .purr || state == .spinAndFall || state == .pounceCrouch || state == .pounceLeap || state == .carried || state == .falling) ? 28.0 : 17.0
            let poseAlpha = 1.0 - expf(-rate * Float(dt))
            blendedPose = Pose3D.lerp(blendedPose, targetPose, poseAlpha)
        }

        let origin = NSPoint(x: round(catX + lungeDirX * lungeAmount - canvasPx * 0.5), y: round(catY + lungeDirY * lungeAmount + pounceArcLift - canvasPx * 0.42))
        if panel.frame.origin != origin {
            panel.setFrameOrigin(origin)
        }
        canvasView.needsDisplay = true

        // Dual-Cat Companion update
        if dualCatEnabled, let partner = partnerCat, partner.isVisible {
            let pSkin = PartnerCatController.resolvePartnerSkin(mainSkin: skin, overrideRaw: partnerSkinOverride)
            partner.update(
                dt: dt, globalTime: globalTime, work: work,
                mainX: catX, mainY: catY, mainVx: catVx, mainVy: catVy, mainSpeed: catSpeedSmooth,
                mainState: state, mainPerched: perchPhase != 0 || selfPlayMode, mainTypingLift: liftForIme,
                mouseX: targetX, mouseY: targetY, mouseMoveDelta: moveDelta, idleSeconds: idleSeconds,
                scale: scale, partnerSkin: pSkin, fatigueEnabled: fatigueEnabled, soundEnabled: soundEnabled,
                showBones: showBones, typingHand: typingHand, typingCombo: typingCombo, volumeScalar: lastVolumeScalar,
                accessory: accessory
            )
        }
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
                showBones: showBones,
                accessory: accessory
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

        menu.addItem(makeItem(T("暹罗猫 (Siamese)", "Siamese"), checked: customSkin == nil && skin == .siamese) { [weak self] in self?.setBuiltInSkin(.siamese) })
        menu.addItem(makeItem(T("黑烟虎斑狸花 (Dark Tabby)", "Dark Tabby"), checked: customSkin == nil && skin == .darkTabby) { [weak self] in self?.setBuiltInSkin(.darkTabby) })

        // Dress Up (3D Accessories)
        let accRoot = NSMenuItem(title: T("配饰换装 (3D 挂件)", "Dress Up (3D Accessories)"), action: nil, keyEquivalent: "")
        let accSub = NSMenu()
        accSub.addItem(makeItem(T("无配饰 (原生态裸猫)", "None (Natural)"), checked: accessory == .none) { [weak self] in self?.setAccessory(.none) })
        accSub.addItem(makeItem(T("红项圈 + 小金铃铛", "Red Collar & Gold Bell"), checked: accessory == .bellCollar) { [weak self] in self?.setAccessory(.bellCollar) })
        accSub.addItem(makeItem(T("薄荷绿针织围巾", "Mint Knit Scarf"), checked: accessory == .scarf) { [weak self] in self?.setAccessory(.scarf) })
        accSub.addItem(makeItem(T("酷炫飞行员墨镜 (合照同款)", "Aviator Sunglasses"), checked: accessory == .sunglasses) { [weak self] in self?.setAccessory(.sunglasses) })
        accSub.addItem(makeItem(T("樱花粉蝴蝶结", "Sakura Pink Bow"), checked: accessory == .pinkBow) { [weak self] in self?.setAccessory(.pinkBow) })
        accRoot.submenu = accSub
        menu.addItem(accRoot)

        // Custom Skins Submenu
        let customRoot = NSMenuItem(title: T("自定义皮肤 (AI 生成 / 导入)", "Custom Skins (AI Agent / Import)"), action: nil, keyEquivalent: "")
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
        customSub.addItem(makeItem(T("一键复制 AI Agent 生图 Prompt", "Copy AI Agent Skin Prompt")) { [weak self] in self?.copyAiSkinPrompt() })
        customSub.addItem(makeItem(T("如何用 AI Agent 制作专属皮肤...", "How to Create Skins with AI Agent...")) { [weak self] in self?.showAiSkinGuide() })
        customSub.addItem(makeItem(T("打开皮肤目录...", "Open Skins Folder...")) { [weak self] in self?.openSkinsFolder() })
        customSub.addItem(makeItem(T("刷新皮肤列表", "Reload Skins")) { [weak self] in self?.rebuildMenu() })
        customRoot.submenu = customSub
        menu.addItem(customRoot)

        menu.addItem(.separator())

        // Cat Personality
        let persRoot = NSMenuItem(title: T("猫咪性格", "Cat Personality"), action: nil, keyEquivalent: "")
        let persSub = NSMenu()
        persSub.addItem(makeItem(T("高冷主子 (爱跟不跟 · 别碰本喵)", "Aloof Boss (Follows on Whim · No Touch)"), checked: personality == .aloof) { [weak self] in self?.setPersonality(.aloof) })
        persSub.addItem(makeItem(T("好奇宝宝 (看情况慢半拍 · 默认)", "Curious Kitty (Balanced · Default)"), checked: personality == .curious) { [weak self] in self?.setPersonality(.curious) })
        persSub.addItem(makeItem(T("热情粘人 (百分百紧跟 · 秒呼噜)", "Clingy Puppy-Cat (Always Follows)"), checked: personality == .clingy) { [weak self] in self?.setPersonality(.clingy) })
        persSub.addItem(makeItem(T("佛系懒猫 (慢吞吞 · 秒睡易喘气)", "Lazy Loaf (Slow · Naps Fast)"), checked: personality == .lazy) { [weak self] in self?.setPersonality(.lazy) })
        persSub.addItem(makeItem(T("跑酷戏精 (精力过剩 · 随机发疯)", "Chaotic Zoomies (Hyper · Random Spins)"), checked: personality == .chaotic) { [weak self] in self?.setPersonality(.chaotic) })
        persRoot.submenu = persSub
        menu.addItem(persRoot)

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
        poseSub.addItem(makeItem(T("伏低扭屁股扑跳 (Pounce!)", "Butt-Wiggle Pounce!")) { [weak self] in self?.beginPounceCrouch(forcedDemo: true) })
        poseSub.addItem(makeItem(T("伸懒腰 (Stretch)", "Stretch")) { [weak self] in self?.triggerState(.stretch, duration: 1.8) })
        poseSub.addItem(makeItem(T("打字拍爪 (Bongo)", "Typing (Bongo)")) { [weak self] in
            guard let self = self else { return }
            self.typingStrokeCount += 1; self.typingHand = (self.typingHand + 1) % 2; self.typingCombo = 10
            self.triggerState(.typing, duration: 1.2)
        })
        poseSub.addItem(.separator())
        poseSub.addItem(makeItem(T("坐下 (Sit)", "Sit")) { [weak self] in self?.triggerState(.sit, duration: 3.0) })
        poseSub.addItem(makeItem(T("加载中 (Loading)", "Loading")) { [weak self] in self?.triggerState(.loading, duration: 2.8) })
        poseSub.addItem(makeItem(T("累了喘气歇息 (Tired / Panting)", "Tired / Catching Breath")) { [weak self] in self?.triggerState(.tired, duration: 4.0) })
        poseSub.addItem(makeItem(T("揪后颈皮拎起晃荡 (Pick Up Demo)", "Pick Up by Scruff (Demo)")) { [weak self] in self?.carrySwing = 0.65; self?.triggerState(.carried, duration: 2.6) })
        poseSub.addItem(makeItem(T("莫名其妙抓蝴蝶 (Catch Butterfly)", "Catch Butterfly (Solo Play)")) { [weak self] in self?.triggerState(.butterfly, duration: 4.8) })
        poseSub.addItem(makeItem(T("挂窗口边沿晃尾巴偷看 (Window Peek)", "Window Edge Peek (Perch Now)")) { [weak self] in self?.startPerchNow() })
        poseSub.addItem(makeItem(T("趴下睡觉 (Lie Down -> Sleep)", "Lie Down -> Sleep")) { [weak self] in self?.idleSeconds = 9.9; self?.triggerState(.lieDown, duration: 0) })
        poseSub.addItem(makeItem(T("起床伸展 (Wake Up)", "Wake Up")) { [weak self] in self?.triggerState(.wakeUp, duration: 0.9) })
        poseRoot.submenu = poseSub
        menu.addItem(poseRoot)

        menu.addItem(makeItem(T("双猫同屏陪伴 (暹罗 + 狸花)", "Dual-Cat Companion (Two Cats)"), checked: dualCatEnabled) { [weak self] in
            guard let self = self else { return }
            self.dualCatEnabled.toggle(); self.syncPartnerVisibility(); self.saveSettings(); self.rebuildMenu()
        })

        let partnerRoot = NSMenuItem(title: T("第二只猫花色", "Partner Cat Coat"), action: nil, keyEquivalent: "")
        let partnerSub = NSMenu()
        partnerSub.addItem(makeItem(T("自动配对 (暹罗 ↔ 胖狸花)", "Smart Auto-Pair (Siamese ↔ Dark Tabby)"), checked: partnerSkinOverride == nil) { [weak self] in
            self?.partnerSkinOverride = nil; self?.saveSettings(); self?.rebuildMenu()
        })
        partnerSub.addItem(.separator())
        let partnerCoats: [(CatSkin, String, String)] = [
            (.siamese, "暹罗猫 (Siamese)", "Siamese"),
            (.darkTabby, "黑烟虎斑狸花 (Dark Tabby)", "Dark Tabby")
        ]
        for (coat, zh, en) in partnerCoats {
            partnerSub.addItem(makeItem(T(zh, en), checked: partnerSkinOverride == coat.rawValue) { [weak self] in
                self?.partnerSkinOverride = coat.rawValue; self?.saveSettings(); self?.rebuildMenu()
            })
        }
        partnerRoot.submenu = partnerSub
        menu.addItem(partnerRoot)

        menu.addItem(makeItem(T("闲置坐到窗口顶边发呆", "Perch on Window Edge When Idle"), checked: perchEnabled) { [weak self] in
            guard let self = self else { return }
            self.perchEnabled.toggle()
            if !self.perchEnabled { self.perchPhase = 0 }
            self.saveSettings(); self.rebuildMenu()
        })

        menu.addItem(makeItem(T("点击小猫驱赶去右下角睡觉", "Click Cat to Shoo to Corner Nap"), checked: shooEnabled) { [weak self] in
            guard let self = self else { return }
            self.shooEnabled.toggle()
            if !self.shooEnabled && self.shooPhase != 0 { self.recallFromCorner(withPurr: false) }
            self.saveSettings(); self.rebuildMenu()
        })

        let shooTitle = selfPlayMode
            ? T("解除待机 · 叫小猫回来 (正在自己玩)", "Wake from Self-Play Standby")
            : ((shooPhase != 0)
                ? T("把小猫叫回来 (角落睡觉中)", "Call Cat Back (Napping in Corner)")
                : T("让小猫去右下角睡觉", "Send Cat to Bottom-Right Corner"))
        menu.addItem(makeItem(shooTitle) { [weak self] in
            guard let self = self else { return }
            if self.selfPlayMode { self.exitSelfPlayMode(withMeow: true) }
            else if self.shooPhase != 0 { self.recallFromCorner(withPurr: true) }
            else { self.shooToCorner() }
        })

        menu.addItem(makeItem(T("全屏游戏/视频自动隐身", "Auto-Hide in Fullscreen"), checked: autoHideFullscreen) { [weak self] in
            guard let self = self else { return }
            self.autoHideFullscreen.toggle()
            if !self.autoHideFullscreen && self.hiddenForFullscreen {
                self.hiddenForFullscreen = false
                if !self.paused { self.panel.orderFrontRegardless() }
                self.syncPartnerVisibility()
            }
            self.saveSettings(); self.rebuildMenu()
        })

        menu.addItem(makeItem(T("打字联动拍爪", "Keyboard Bongo Paws"), checked: keyboardEnabled) { [weak self] in
            guard let self = self else { return }
            self.keyboardEnabled.toggle(); self.saveSettings(); self.rebuildMenu()
        })
        menu.addItem(makeItem(T("喵叫与呼噜音效", "Meow & Purr Sound"), checked: soundEnabled) { [weak self] in
            guard let self = self else { return }
            self.soundEnabled.toggle(); self.saveSettings(); self.rebuildMenu()
        })
        menu.addItem(makeItem(T("跑步疲劳歇息 (Stamina)", "Stamina & Rest When Tired"), checked: fatigueEnabled) { [weak self] in
            guard let self = self else { return }
            self.fatigueEnabled.toggle()
            if !self.fatigueEnabled { self.stamina = 1.0; self.isExhausted = false }
            self.saveSettings(); self.rebuildMenu()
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
            if self.paused { self.panel.orderOut(nil) } else if !self.hiddenForFullscreen { self.panel.orderFrontRegardless() }
            self.syncPartnerVisibility()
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

    private func setAccessory(_ a: CatAccessory) {
        accessory = a
        saveSettings()
        rebuildMenu()
        canvasView.needsDisplay = true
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

    private func setPersonality(_ p: CatPersonality) {
        personality = p
        shooPhase = 0
        pouncePhase = 0
        pounceArcLift = 0
        pounceTeaseAccum = 0
        moodIgnoreTimer = 0
        chasePendingTime = 0
        wasCursorOnCat = false
        zoomiesCooldown = 5.5
        zoomiesActiveTimer = 0
        isExhausted = false
        stamina = max(stamina, 0.7)
        if followMode == .instantLock { followMode = .yarnChase }
        switch p {
        case .aloof:
            aloofRejectPet = true; isChasing = false
            triggerState(.sit, duration: 1.4)
        case .clingy:
            triggerState(.purr, duration: 1.5)
            if soundEnabled { CatSound.shared.playPurr() }
        case .lazy:
            isChasing = false
            triggerState(.lieDown, duration: 1.8)
        case .chaotic:
            rollVel = 560
            triggerState(.roll, duration: 0.85)
        case .curious:
            triggerState(.wakeUp, duration: 0.55)
        }
        saveSettings()
        rebuildMenu()
    }

    private func setFollowMode(_ m: FollowMode) {
        followMode = m
        if m == .instantLock { shooPhase = 0 }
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

    private static let aiSkinPromptText = """
我要为一个桌面鼠标伴侣程序（CatCursor）制作一套自定义皮肤素材（透明底 GIF 或 PNG），请严格按照以下技术规格和动作清单生成。

## 1. 角色设定（按需替换）
- 角色：【把这里换成你想要的角色，例如：一只圆滚滚的橘白胖猫 / 戴墨镜的柴犬 / 像素风小幽灵】
- 风格：极简 Q 版扁平贴纸风（die-cut sticker），线条干净、对比度高、缩小到 60px 时轮廓依然一眼清晰。

## 2. 必须严格遵守的技术与画风规范（非常重要）
1. **画布与格式**：正方形画布（推荐 256×256 或 512×512），**100% 透明背景**（Alpha 透明底的 GIF 或 PNG，严禁出现纯白底、灰白棋盘格、纯色背景块）。
2. **主体占比与居中**：角色居中，主体占画布宽高约 75%~82%，四周保留约 10% 安全边距（不要贴边被裁切），且**所有动作的脚底基线、角色大小比例必须严格一致**，避免切换动作时忽大忽小或跳位。
3. **统一朝向**：角色默认**面朝右侧（向右看 / 向右走）**。程序向左移动时会自动水平镜像，所以**不要在角色身上画任何不对称的文字或数字**。
4. **白色贴纸描边**：角色最外圈统一带一圈干净、粗细一致的 **纯白色贴纸外描边**（按 256px 画布约 8~10px 宽），确保在深色代码编辑器和浅色网页上都清晰醒目。
5. **严禁画入以下元素**（程序会自动动态叠加，画进去会重影或镜像反掉）：
   - 不要画地面投影 / 阴影
   - 不要画对话气泡或任何文字（如 "MEOW!"）
   - 不要画睡觉的 "Z z z" 字母、晕倒的旋转星星、爱心、敲击火花等外部漂浮特效
6. **GIF 动画规范**（若生成 GIF）：无缝循环（loop forever），每动作 4~8 帧、帧间隔 80~120ms，轮廓清晰无半透明杂边噪点。

## 3. 动作与命名清单
请严格按以下英文文件名输出（先给我「方案 A：5 个核心动作」，若效果满意我再让你补齐「方案 B：全部进阶动作」）：

### 方案 A（极速核心 5 件套，覆盖 80% 日常场景）
1. `idle` — 待机：端坐或站立面朝右，轻微呼吸/眨眼/尾巴轻摆。
2. `walk` — 行走：侧身向右轻快迈步走路循环。
3. `typing` — 打字（Bongo Cat 风格）：面朝前微低头，左右前爪交替快速向下拍打桌面。
4. `click` — 点击：俏皮抬起一只前爪向前拍击/轻跳。
5. `sleep` — 休息睡觉：蜷成圆团趴下闭眼安静打盹（不要画 Zzz）。

### 方案 B（完整补齐动作）
6. `run` — 奔跑：压低身体大步向右飞奔。
7. `left` — 左键点击：单独高举左前爪拍一下。
8. `right` — 右键点击：单独高举右前爪挥爪/拍一下。
9. `middle` — 中键点击：高举双爪呈开心/投降状。
10. `drag` — 拖拽：前身趴低、双前爪向前扒拉用力拉扯状。
11. `stretch` — 伸懒腰：前爪伸直压低、臀部翘起伸大懒腰。
12. `scroll` — 滚轮滚动：整只缩成圆滚滚的一团做向前翻滚循环。
13. `meow` — 调音量叫唤：微微抬头张开小嘴发声（不要画文字气泡）。
14. `purr` — 轻晃鼠标被撸：幸福眯成弯弯眼、身体轻微陶醉晃动（不要画爱心）。
15. `dizzy` — 猛晃鼠标晕倒：四脚朝天仰面翻倒、眼睛变晕眩状（不要画星星）。
16. `load` — 系统加载等待：坐正歪头专注思考/盯视。
17. `tired` — 跑累喘气：原地趴平吐舌歇息（不要画汗滴）。
18. `pounce_crouch` / `pounce_leap` — 逗猫伏低扭屁股蓄力 / 腾空前扑。

请先确认角色三视图与 `idle` 样图，我确认画风后再批量生成其余动作并按上述文件名打包成 `.zip` 给我。
"""

    private func copyAiSkinPrompt() {
        ensureSkinsFolderWithReadme()
        let pb = NSPasteboard.general
        pb.clearContents()
        pb.setString(Self.aiSkinPromptText, forType: .string)
        NSApplication.shared.activate(ignoringOtherApps: true)
        let alert = NSAlert()
        alert.messageText = "CatCursor"
        alert.informativeText = T(
            "已复制 AI Agent 生图 Prompt 到剪贴板！\n\n直接粘贴发给你的 AI Agent / Muse / 生图工具（可顺手附上宠物或角色参考图），把生成的 .zip / .gif / .png 通过「导入皮肤...」导入即可秒换。",
            "AI Agent skin prompt copied to clipboard!\n\nPaste it into your AI Agent / Muse / image tool (attach a photo of your pet or character if you like), then import the generated .zip / .gif / .png via 'Import Skin...'."
        )
        alert.runModal()
    }

    private func showAiSkinGuide() {
        ensureSkinsFolderWithReadme()
        NSApplication.shared.activate(ignoringOtherApps: true)
        let alert = NSAlert()
        alert.messageText = T("用 AI Agent 制作专属皮肤", "Create Skins with AI Agent")
        alert.informativeText = T(
            "本程序内置了两只小猫（暹罗 + 黑烟虎斑狸花），\n如果你想换成自己家的宠物、二次元角色或任意形象，3 步就能搞定：\n\n" +
            "【第 1 步】点「一键复制 AI Agent 生图 Prompt」发给你的 AI Agent / Muse（可附上宠物或角色照片），生成透明底 GIF / PNG 并打包成 .zip。\n（懒人版：只生成 1 张透明底 idle.gif / .png 也能直接用！）\n\n" +
            "【第 2 步】点「导入皮肤 (.zip / GIF / PNG)...」直接选中文件即可秒换，无需解压。\n\n" +
            "【第 3 步】完整动作命名对照表与可选叫声 (meow.wav) 已自动生成在 skins/README.md。",
            "CatCursor ships with 2 built-in cats (Siamese & Dark Tabby).\nWant your own pet or character? Make any skin with an AI Agent in 3 steps:\n\n" +
            "1. Click 'Copy AI Agent Skin Prompt' and send it to your AI Agent / Muse (attach a reference photo if you like). Even a single transparent .gif or .png works!\n\n" +
            "2. Click 'Import Skin (.zip / GIF / PNG)...' to import and switch immediately — no manual unzipping.\n\n" +
            "3. Full action filename list & optional meow.wav guide are saved in skins/README.md."
        )
        alert.addButton(withTitle: T("复制生图 Prompt", "Copy Prompt"))
        alert.addButton(withTitle: T("知道了", "OK"))
        if alert.runModal() == .alertFirstButtonReturn {
            let pb = NSPasteboard.general
            pb.clearContents()
            pb.setString(Self.aiSkinPromptText, forType: .string)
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
        if d.object(forKey: "fatigue") != nil { fatigueEnabled = d.bool(forKey: "fatigue") }
        if d.object(forKey: "dual_cat") != nil { dualCatEnabled = d.bool(forKey: "dual_cat") }
        if let ps = d.string(forKey: "partner_skin"), !ps.isEmpty { partnerSkinOverride = ps } else { partnerSkinOverride = nil }
        if d.object(forKey: "window_perch") != nil { perchEnabled = d.bool(forKey: "window_perch") }
        if d.object(forKey: "shoo_enabled") != nil { shooEnabled = d.bool(forKey: "shoo_enabled") }
        if d.object(forKey: "autohide_fullscreen") != nil { autoHideFullscreen = d.bool(forKey: "autohide_fullscreen") }
        if d.object(forKey: "bones") != nil { showBones = d.bool(forKey: "bones") }
        let sc = d.double(forKey: "scale")
        if sc >= 0.5 && sc <= 1.5 { scale = CGFloat(sc) }
        if let fm = d.string(forKey: "follow"), let parsed = FollowMode(rawValue: fm) { followMode = parsed }
        if let pp = d.string(forKey: "personality"), let parsedP = CatPersonality(rawValue: pp) { personality = parsedP }
        if let ac = d.string(forKey: "accessory"), let parsedA = CatAccessory(rawValue: ac) { accessory = parsedA }
        if let sk = d.string(forKey: "skin") {
            if let parsed = CatSkin(rawValue: sk) { skin = parsed; savedCustomSkinName = nil }
            else if sk == "black" || sk == "smoke" { skin = .darkTabby; savedCustomSkinName = nil }
            else if sk.hasPrefix("custom:") { savedCustomSkinName = String(sk.dropFirst(7)) }
            else { skin = .siamese; savedCustomSkinName = nil }
        }
    }

    private func saveSettings() {
        let d = UserDefaults.standard
        let skinVal = (customSkin != nil) ? ("custom:" + customSkin!.name) : skin.rawValue
        d.set(skinVal, forKey: "skin")
        d.set(Double(scale), forKey: "scale")
        d.set(followMode.rawValue, forKey: "follow")
        d.set(personality.rawValue, forKey: "personality")
        d.set(accessory.rawValue, forKey: "accessory")
        d.set(soundEnabled, forKey: "sound")
        d.set(keyboardEnabled, forKey: "keyboard")
        d.set(fatigueEnabled, forKey: "fatigue")
        d.set(dualCatEnabled, forKey: "dual_cat")
        d.set(partnerSkinOverride ?? "", forKey: "partner_skin")
        d.set(perchEnabled, forKey: "window_perch")
        d.set(shooEnabled, forKey: "shoo_enabled")
        d.set(autoHideFullscreen, forKey: "autohide_fullscreen")
        d.set(showBones, forKey: "bones")
        d.set(isChinese ? "zh" : "en", forKey: "lang")
    }
}

private final class MenuActionBox: NSObject {
    let handler: () -> Void
    init(_ handler: @escaping () -> Void) { self.handler = handler }
    @objc func invoke() { handler() }
}
