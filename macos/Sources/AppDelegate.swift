import Cocoa
import ApplicationServices
import UniformTypeIdentifiers
import Carbon

// MARK: - Overlay View

final class CatCanvasView: NSView {
    var drawHandler: ((CGContext, CGRect) -> Void)?
    var onMouseDown: ((NSPoint) -> Void)?
    var onMouseUp: (() -> Void)?

    override var isOpaque: Bool { false }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func mouseDown(with event: NSEvent) {
        onMouseDown?(NSEvent.mouseLocation)
    }

    override func mouseDragged(with event: NSEvent) {
        // Keep drag strictly consumed by the cat panel so it never leaks to underlying apps (e.g. Figma)
    }

    override func mouseUp(with event: NSEvent) {
        onMouseUp?()
    }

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
    private var soundEnabled: Bool = false
    private var keyboardEnabled: Bool = true
    private var fatigueEnabled: Bool = true
    private var dualCatEnabled: Bool = false
    private var partnerSkinOverride: String? = nil // nil = Smart Auto-Pair (Siamese <-> DarkTabby)
    private var perchEnabled: Bool = true
    private var shooEnabled: Bool = true
    private var autoHideFullscreen: Bool = true
    private var fullClickThrough: Bool = false
    private var pressOwnedByCat: Bool = false
    private var partnerReactionGen: Int = 0
    private var lastAccessibilityTrusted: Bool = false
    private var lastInputMonitoringTrusted: Bool = false
    private var permPollTick: Int = 0
    private var resettingPermissions: Bool = false
    private var lockedWorkArea: CGRect? = nil
    private var hiddenForFullscreen: Bool = false
    private var lastFullscreenCheck: TimeInterval = 0
    private var showBones: Bool = false
    private var paused: Bool = false
    private var stamina: CGFloat = 1.0
    private var isExhausted: Bool = false
    private var partnerCat: PartnerCatController?
    private var perchPhase: Int = 0 // 0 = None, 1 = WalkingToPerch, 2 = Perched, 3 = Pre-leave telegraph
    private var perchX: CGFloat = 0
    private var perchY: CGFloat = 0
    private var perchYawDeg: CGFloat = 38
    private var perchSitTimer: CGFloat = 0
    private var perchRestBudget: CGFloat = 28
    private var awakePlayBudget: CGFloat = 32
    private var perchIdleBudget: CGFloat = 12
    private var perchNapBudget: CGFloat = 18
    private var floorNapBudget: CGFloat = 11
    private var perchWalkSpeed: CGFloat = 150
    private var perchPrepTimer: CGFloat = 0
    private var lastCursorNearTime: CGFloat = -999
    private var perchTeaseWake: CGFloat = 0
    private var awakeSessionTimer: CGFloat = 0
    private var lastUserActivityTime: CGFloat = 0
    private var perchDropStickyTimer: CGFloat = 0
    private var perchTravelMode: Int = 0 // 0=None, 1=Hop, 2=PortalDiveIn, 3=PortalPopOut
    private var perchTravelToSelfPlay: Bool = false
    private var perchTravelTargetWindow: Bool = false
    private var perchTravelTimer: CGFloat = 0
    private var perchTravelDuration: CGFloat = 0.36
    private var perchStartX: CGFloat = 0
    private var perchStartY: CGFloat = 0
    private var perchPortalOpen: CGFloat = 0
    private var perchPortalCatSink: CGFloat = 0
    private var perchPortalCatVisible: Bool = true
    private var carrySnapActive: Bool = false
    private var carrySnapWindowID: CGWindowID? = nil
    private var carrySnapRect: CGRect = .zero
    private var carrySnapX: CGFloat = 0
    private var carrySnapY: CGFloat = 0
    private var carrySnapWorkArea: NSRect = .zero
    private var carrySnapSettling: Bool = false
    private var carrySnapSettleTimer: CGFloat = 0
    private var carrySnapStartX: CGFloat = 0
    private var carrySnapStartY: CGFloat = 0
    private let windowAnchor = WindowAnchorTracker()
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
    private var fallLandWindowID: CGWindowID? = nil
    private var fallLandWindowRect: CGRect? = nil
    private var fallReturnToPerch: Bool = false
    private var fallExcludeWindowID: CGWindowID? = nil
    private var fallBounceCount: Int = 0
    private var fallPeakY: CGFloat = 0
    private var fallSurfaceY: CGFloat = 0
    private var fallMaxDropHeight: CGFloat = 0
    private var fallSkipHighDropAnger: Bool = false
    private var squeezeTarget: CGFloat = 0
    private var squeezeVisual: CGFloat = 0
    private var squeezeVel: CGFloat = 0
    private var crushPhase: Int = 0 // 0=None, 1=Flat2D, 2=FlutterFall, 3=CreamBoom, 4=PauseAndRevive
    private var crushTimer: CGFloat = 0
    private var crushCooldown: CGFloat = 0
    private var haloTimer: CGFloat = 0
    private var crushWorkArea: NSRect = .zero
    private var crushBoomX: CGFloat = 0
    private var crushBoomY: CGFloat = 0
    private var paperCatImage: CGImage? = nil
    private var paperCatDirty: Bool = true
    private var anchorHopY: CGFloat = 0
    private var anchorHopVy: CGFloat = 0
    private var prevAnchorWinUpSpeed: CGFloat = 0
    private var flingPhase: Int = 0 // 0=None, 1=Airborne, 2=LandCrouch, 3=AngryDash, 4=Bite, 5=Retreat, 6=GiveUpHuff
    private var flingTimer: CGFloat = 0
    private var flingCooldown: CGFloat = 0
    private var flingWorkArea: NSRect = .zero
    private var flingRetreatX: CGFloat = 0
    private var flingRetreatY: CGFloat = 0
    private var flingRetreatRetries: Int = 0
    private var flingPostPassThrough: Bool = false
    private var flingBiteYawDeg: CGFloat = 0
    private var landSquash: CGFloat = 0
    private var brakeAmount: Float = 0
    private var chaseRunDist: CGFloat = 0
    private var chaseRunTime: CGFloat = 0
    private var chasePeakSpeed: CGFloat = 0
    private var skidPhase: Int = 0
    private var skidTimer: CGFloat = 0
    private var skidDirX: CGFloat = 1
    private var skidDirY: CGFloat = 0
    private var skidSpeed: CGFloat = 0
    private var skidFriction: CGFloat = 6.0
    private var skidIntensity: Float = 0
    private var skidAnchorMouseX: CGFloat = 0
    private var skidAnchorMouseY: CGFloat = 0
    private var petHoverTime: CGFloat = 0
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
    private var updateInstalling: Bool = false
    private var updateStatusLabel: String? = nil
    private var periodicUpdateTimer: Timer? = nil
    private var settingsWC: SettingsWindowController?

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
    private var runHeadingHoldTimer: CGFloat = 0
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
    private let caretTracker = AXCaretTracker()
    private var typingGazeTimer: CGFloat = 0
    private var imeAvoidActive: Bool = false
    private var imeAvoidTargetX: CGFloat = 0
    private var imeAvoidTargetY: CGFloat = 0
    private var imeAvoidLineY: CGFloat = 0
    private var imeAvoidHoldTimer: CGFloat = 0
    private var imeAvoidIsFallback: Bool = false
    private let sustainedTypingPerchThreshold: CGFloat = 5.5
    private var sustainedTypingTimer: CGFloat = 0
    private var timeSinceLastKey: CGFloat = 99

    // Shake detection
    private struct ShakeFlip {
        let time: TimeInterval
        let dist: CGFloat
    }
    private var shakeFlips: [ShakeFlip] = []
    private var lastMouseX: CGFloat = 0
    private var lastMouseY: CGFloat = 0
    private var lastMoveDir: Int = 0
    private var lastMoveDirY: Int = 0
    private var circleSpinAccum: CGFloat = 0
    private var lastSpinDirX: CGFloat = 0
    private var lastSpinDirY: CGFloat = 0
    private var lastShakeTime: TimeInterval = 0

    private func T(_ zh: String, _ en: String) -> String {
        isChinese ? zh : en
    }

    // MARK: - Lifecycle

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApplication.shared.setActivationPolicy(.accessory)
        ensureSkinsFolderWithReadme()
        loadSettings()
        rollAllBehaviorBudgets()
        discoveredSkins = CustomSkinPack.discover(in: skinsDirURL())
        lastAccessibilityTrusted = AXIsProcessTrusted()
        lastInputMonitoringTrusted = CGPreflightListenEventAccess()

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
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(onAppDidBecomeActive(_:)),
            name: NSApplication.didBecomeActiveNotification,
            object: nil
        )

        volumeWatcher.onVolumeChanged = { [weak self] vol in
            DispatchQueue.main.async {
                guard let self = self, !self.paused, !self.hiddenForFullscreen, self.shooPhase == 0, self.flingPhase == 0, self.crushPhase == 0, self.perchTravelMode == 0, !self.carrySnapSettling else { return }
                self.lastVolumeScalar = vol
                self.idleSeconds = 0
                self.triggerState(.meow, duration: 1.15)
                self.meowBubbleTimer = 1.25
                self.schedulePartnerReaction(.meow, duration: 1.05)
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

        // Periodic silent update check every 6 hours
        let updateTimer = Timer(timeInterval: 6 * 3600, repeats: true) { [weak self] _ in
            self?.checkForUpdates(silent: true)
        }
        updateTimer.tolerance = 300
        RunLoop.main.add(updateTimer, forMode: .common)
        periodicUpdateTimer = updateTimer
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        // Notch-proof fallback: clicking CatCursor.app again opens the sleek Settings Panel!
        openSettingsWindow()
        return false
    }

    func applicationWillTerminate(_ notification: Notification) {
        NotificationCenter.default.removeObserver(self)
        tickTimer?.invalidate()
        periodicUpdateTimer?.invalidate()
        periodicUpdateTimer = nil
        if let g = globalMonitor { NSEvent.removeMonitor(g) }
        if let l = localMonitor { NSEvent.removeMonitor(l) }
        if let hk = hotKeyRef { UnregisterEventHotKey(hk) }
        if let hh = hotKeyHandlerRef { RemoveEventHandler(hh) }
    }

    @objc private func onAppDidBecomeActive(_ notification: Notification) {
        refreshPermissions()
    }

    private func refreshPermissions(forceRebuild: Bool = false) {
        let acc = AXIsProcessTrusted()
        let inp = CGPreflightListenEventAccess()
        let gained = (acc && !lastAccessibilityTrusted) || (inp && !lastInputMonitoringTrusted)
        let changed = (acc != lastAccessibilityTrusted) || (inp != lastInputMonitoringTrusted)

        if gained || forceRebuild || globalMonitor == nil || localMonitor == nil {
            if let g = globalMonitor { NSEvent.removeMonitor(g); globalMonitor = nil }
            if let l = localMonitor { NSEvent.removeMonitor(l); localMonitor = nil }
            setupInputMonitors()
        }

        if changed || forceRebuild {
            lastAccessibilityTrusted = acc
            lastInputMonitoringTrusted = inp
            settingsWC?.model.hasAccessibility = acc
            settingsWC?.model.hasInputMonitoring = inp
            rebuildMenu()
        }
    }

    private func clearPendingInteractionState() {
        leftDown = false
        dragAccumDist = 0
        pressOwnedByCat = false
        scruffPending = false
        shakeFlips.removeAll()
        circleSpinAccum = 0
        lastSpinDirX = 0
        lastSpinDirY = 0
        partnerReactionGen &+= 1
        flingPostPassThrough = false
        if perchPhase == 1 || perchTravelMode != 0 {
            perchPhase = 0
            windowAnchor.detach()
        }
        perchTravelMode = 0
        perchTravelToSelfPlay = false
        perchTravelTargetWindow = false
        perchTravelTimer = 0
        perchPortalOpen = 0
        perchPortalCatSink = 0
        perchPortalCatVisible = true
        carrySnapActive = false
        carrySnapWindowID = nil
        carrySnapSettling = false
        carrySnapSettleTimer = 0
        resetLiquidAndCrushState()
        caretTracker.clearCaret()
        typingGazeTimer = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        sustainedTypingTimer = 0
        timeSinceLastKey = 99
        if carryPhase != 0 || flingPhase != 0 {
            carryPhase = 0
            flingPhase = 0
            flingTimer = 0
            flingRetreatRetries = 0
            flingWorkArea = .zero
            fallReturnToPerch = false
            fallExcludeWindowID = nil
            fallLandWindowID = nil
            fallLandWindowRect = nil
            carrySwing = 0
            carrySwingVel = 0
            fallBounceCount = 0
            catVx = 0
            catVy = 0
            lockedWorkArea = nil
            state = .idle
            stateTime = 0
        }
        panel?.ignoresMouseEvents = true
    }

    private func schedulePartnerReaction(_ next: CatState, duration: CGFloat, rollVel rv: CGFloat = 0) {
        guard dualCatEnabled, partnerCat?.isVisible == true else { return }
        if next != .spinAndFall && Double.random(in: 0..<1) < 0.15 { return }
        let gen = partnerReactionGen
        let delay = Double.random(in: 0.12...0.36)
        DispatchQueue.main.asyncAfter(deadline: .now() + delay) { [weak self] in
            guard let self = self,
                  self.partnerReactionGen == gen,
                  !self.paused,
                  !self.hiddenForFullscreen,
                  let partner = self.partnerCat, partner.isVisible else { return }
            partner.triggerReaction(next, duration: duration, rollVel: rv)
        }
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
        view.onMouseDown = { [weak self] pt in
            self?.handleCatPanelMouseDown(at: pt)
        }
        view.onMouseUp = { [weak self] in
            self?.handleLeftMouseUp()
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
            self?.handleEvent(ev, isLocal: false)
        }
        localMonitor = NSEvent.addLocalMonitorForEvents(matching: mask) { [weak self] ev in
            self?.handleEvent(ev, isLocal: true)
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

    private func rollRange(_ minVal: CGFloat, _ maxVal: CGFloat) -> CGFloat {
        return CGFloat.random(in: minVal...maxVal)
    }

    private func rollPerchRestBudget() -> CGFloat {
        switch personality {
        case .aloof:   return rollRange(85, 155)
        case .lazy:    return rollRange(105, 185)
        case .clingy:  return rollRange(14, 28)
        case .chaotic: return rollRange(28, 62)
        case .curious: return rollRange(48, 96)
        }
    }

    private func rollAwakePlayBudget() -> CGFloat {
        switch personality {
        case .aloof:   return rollRange(10, 28)
        case .lazy:    return rollRange(8, 24)
        case .clingy:  return rollRange(45, 110)
        case .chaotic: return rollRange(22, 65)
        case .curious: return rollRange(18, 55)
        }
    }

    private func rollPerchIdleBudget() -> CGFloat {
        switch personality {
        case .aloof:   return rollRange(5, 13)
        case .lazy:    return rollRange(4, 11)
        case .clingy:  return rollRange(18, 38)
        case .chaotic: return rollRange(12, 26)
        case .curious: return rollRange(7, 18)
        }
    }

    private func rollPerchNapBudget() -> CGFloat {
        switch personality {
        case .lazy:    return rollRange(8, 18)
        case .chaotic: return rollRange(18, 36)
        default:       return rollRange(12, 30)
        }
    }

    private func rollFloorNapBudget() -> CGFloat {
        return (personality == .lazy) ? rollRange(4.5, 9.5) : rollRange(9, 20)
    }

    private func rollAllBehaviorBudgets() {
        perchRestBudget = rollPerchRestBudget()
        awakePlayBudget = rollAwakePlayBudget()
        perchIdleBudget = rollPerchIdleBudget()
        perchNapBudget = rollPerchNapBudget()
        floorNapBudget = rollFloorNapBudget()
        perchWalkSpeed = rollRange(125, 185)
    }

    private func pickOrganicPerchX(minX: CGFloat, maxX: CGFloat) -> CGFloat {
        if maxX <= minX + 10 { return max(minX, min(maxX, catX)) }
        let mag = rollRange(80, 220) * scale
        let spaceLeft = catX - minX
        let spaceRight = maxX - catX
        let dir: CGFloat
        if spaceLeft < mag * 0.6 { dir = 1 }
        else if spaceRight < mag * 0.6 { dir = -1 }
        else { dir = Bool.random() ? 1 : -1 }
        return max(minX, min(maxX, catX + dir * mag))
    }

    private func primaryScreenHeight() -> CGFloat {
        return NSScreen.screens.first(where: { $0.frame.origin == .zero })?.frame.height
            ?? NSScreen.screens.first?.frame.height
            ?? 900
    }

    private func screenContainingOrNearest(_ pt: NSPoint) -> NSScreen? {
        let screens = NSScreen.screens
        if let hit = screens.first(where: { $0.frame.contains(pt) }) {
            return hit
        }
        var best: NSScreen? = nil
        var bestDistSq: CGFloat = .greatestFiniteMagnitude
        for scr in screens {
            let f = scr.frame
            let cx = max(f.minX, min(f.maxX, pt.x))
            let cy = max(f.minY, min(f.maxY, pt.y))
            let dx = pt.x - cx
            let dy = pt.y - cy
            let dSq = dx * dx + dy * dy
            if dSq < bestDistSq {
                bestDistSq = dSq
                best = scr
            }
        }
        return best ?? NSScreen.main
    }

    private func unionVisibleScreensFrame(fallback: NSRect) -> NSRect {
        let screens = NSScreen.screens
        guard let first = screens.first else { return fallback }
        var unionRect = first.visibleFrame
        for scr in screens.dropFirst() {
            unionRect = unionRect.union(scr.visibleFrame)
        }
        return unionRect
    }

    private func resetLiquidAndCrushState() {
        squeezeTarget = 0
        squeezeVisual = 0
        squeezeVel = 0
        crushPhase = 0
        crushTimer = 0
        haloTimer = 0
        crushWorkArea = .zero
        fallSkipHighDropAnger = false
        anchorHopY = 0
        anchorHopVy = 0
        prevAnchorWinUpSpeed = 0
    }

    private func resolveWorkArea(fallbackCursor cur: NSPoint) -> NSRect {
        if carryPhase != 2 && shooPhase == 0 && !selfPlayMode && perchPhase == 0 && flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling {
            lockedWorkArea = nil
        }
        var work: NSRect
        var screenLost = false
        if let locked = lockedWorkArea {
            let mid = NSPoint(x: locked.midX, y: locked.midY)
            if let matching = NSScreen.screens.first(where: { $0.frame.contains(mid) }) {
                lockedWorkArea = matching.visibleFrame
                work = matching.visibleFrame
            } else {
                screenLost = true
                let activeScreen = screenContainingOrNearest(cur)
                work = activeScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
                lockedWorkArea = (carryPhase == 2 || shooPhase != 0 || selfPlayMode || flingPhase != 0 || crushPhase != 0 || perchTravelMode != 0 || carrySnapSettling) ? work : nil
            }
        } else {
            let activeScreen = screenContainingOrNearest(cur)
            work = activeScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        }
        reconcileLockedTargets(work: work, screenLost: screenLost)
        return work
    }

    private func reconcileLockedTargets(work: NSRect, screenLost: Bool) {
        let catHalfW: CGFloat = 38 * scale
        let catTop: CGFloat = 42 * scale
        let catBottom: CGFloat = 36 * scale
        let minX = work.minX + catHalfW
        let maxX = max(minX, work.maxX - catHalfW)
        let minY = work.minY + catBottom
        let maxY = max(minY, work.maxY - catTop)

        if shooPhase != 0 {
            let goalX = max(minX, min(maxX, work.maxX - 48 * scale))
            let goalY = max(minY, min(maxY, work.minY + 40 * scale))
            if screenLost || shooX < minX || shooX > maxX || shooY < minY || shooY > maxY {
                shooX = goalX
                shooY = goalY
            }
            if screenLost {
                catX = max(minX, min(maxX, catX))
                catY = max(minY, min(maxY, catY))
                catVx = 0
                catVy = 0
            }
        }

        if selfPlayMode && (!windowAnchor.hasAnchor || screenLost) {
            let zoneMin = work.minX + catHalfW + 18 * scale
            let zoneMax = max(zoneMin, work.maxX - catHalfW - 18 * scale)
            let dockMinY = work.minY + 34 * scale
            let floorY = min(maxY, dockMinY)
            if screenLost || catX < zoneMin || catX > zoneMax {
                catX = max(zoneMin, min(zoneMax, catX))
                catY = max(dockMinY, min(maxY, catY))
                catVx = 0
                catVy = 0
                selfPlayHomeX = catX
            }
            if screenLost {
                windowAnchor.detach()
                selfPlayHomeY = floorY
                catY = selfPlayHomeY
            } else {
                selfPlayHomeX = max(zoneMin, min(zoneMax, selfPlayHomeX))
                if selfPlayHomeY < dockMinY || selfPlayHomeY > maxY {
                    windowAnchor.detach()
                    selfPlayHomeY = floorY
                }
            }
            let halfSpan: CGFloat = 175 * scale
            let fullSpan = min(zoneMax - zoneMin, halfSpan * 2)
            var newMin = max(zoneMin, selfPlayHomeX - halfSpan)
            var newMax = newMin + fullSpan
            if newMax > zoneMax {
                newMax = zoneMax
                newMin = max(zoneMin, newMax - fullSpan)
            }
            selfPlayMinX = newMin
            selfPlayMaxX = newMax
            selfPlayWalkX = max(selfPlayMinX, min(selfPlayMaxX, selfPlayWalkX))
        }

        if perchPhase != 0 && (!windowAnchor.hasAnchor || screenLost) {
            let dockMinY = work.minY + 34 * scale
            if screenLost {
                windowAnchor.detach()
                catX = max(minX, min(maxX, catX))
                catY = max(dockMinY, min(maxY, catY))
                catVx = 0
                catVy = 0
                perchPhase = 0
                perchPrepTimer = 0
                lockedWorkArea = nil
            } else {
                perchX = max(minX, min(maxX, perchX))
                perchY = max(dockMinY, min(maxY, perchY))
            }
        }

        if screenLost && (perchTravelMode != 0 || carrySnapSettling) {
            let dockMinY = work.minY + 34 * scale
            windowAnchor.detach()
            perchPhase = 0
            perchPrepTimer = 0
            perchTravelMode = 0
            perchTravelToSelfPlay = false
            perchTravelTargetWindow = false
            perchTravelTimer = 0
            perchPortalOpen = 0
            perchPortalCatSink = 0
            perchPortalCatVisible = true
            carrySnapActive = false
            carrySnapWindowID = nil
            carrySnapSettling = false
            carrySnapSettleTimer = 0
            lockedWorkArea = nil
            catX = max(minX, min(maxX, catX))
            catY = max(dockMinY, min(maxY, catY))
            catVx = 0
            catVy = 0
            state = .idle
            stateTime = 0
        }

        if screenLost && (crushPhase != 0 || squeezeTarget > 0 || squeezeVisual != 0) {
            let dockMinY = work.minY + 34 * scale
            resetLiquidAndCrushState()
            lockedWorkArea = nil
            catX = max(minX, min(maxX, catX))
            catY = max(dockMinY, min(maxY, catY))
            catVx = 0
            catVy = 0
            state = .idle
            stateTime = 0
        }

        if screenLost && flingPhase != 0 {
            let dockMinY = work.minY + 34 * scale
            flingPhase = 0
            flingTimer = 0
            flingRetreatRetries = 0
            flingWorkArea = .zero
            lockedWorkArea = nil
            catX = max(minX, min(maxX, catX))
            catY = max(dockMinY, min(maxY, catY))
            catVx = 0
            catVy = 0
            state = .idle
            stateTime = 0
        }
    }

    private func findWindowPerchTarget(work: NSRect) -> (px: CGFloat, py: CGFloat, windowID: CGWindowID?, rect: CGRect?) {
        let catHalfW: CGFloat = 38 * scale
        let catTopClearance: CGFloat = 58 * scale
        let ownPid = ProcessInfo.processInfo.processIdentifier
        let primaryMaxY = primaryScreenHeight()

        if let front = NSWorkspace.shared.frontmostApplication,
           front.processIdentifier != ownPid,
           front.bundleIdentifier != "com.apple.finder" {
            let frontPid = front.processIdentifier
            let visibleWindows = WindowAnchorTracker.queryVisibleWindows(ownPid: ownPid, primaryHeight: primaryMaxY)
            for (idx, w) in visibleWindows.enumerated() {
                guard w.ownerPid == frontPid else { continue }
                let r = w.cocoaRect
                guard r.width >= 300, r.height >= 160 else { continue }
                let cocoaTop = r.maxY
                if cocoaTop <= work.maxY - (catTopClearance + 6) && cocoaTop >= work.minY + 85 * scale {
                    let leftPad = min(110 * scale, r.width * 0.30) // clear of macOS traffic lights
                    let rightPad = min(56 * scale, r.width * 0.18)
                    let minX = max(work.minX + catHalfW + 8, r.minX + leftPad)
                    let maxX = min(work.maxX - catHalfW - 8, r.maxX - rightPad)
                    if maxX > minX + 12 {
                        let px = max(minX, min(maxX, catX))
                        let py = cocoaTop + 16 * scale
                        let higherWindows = Array(visibleWindows[..<idx])
                        if !WindowAnchorTracker.isTopEdgeStripOccluded(catX: px, cocoaTop: cocoaTop, footHalfW: 24 * scale, occluders: higherWindows) {
                            return (px, py, w.id, r)
                        }
                    }
                }
                break
            }
        }
        // Maximized / desktop -> cozy perch flush on top of the bottom Dock shelf (organic diagonal stroll)!
        let px = pickOrganicPerchX(minX: work.minX + catHalfW + 40 * scale, maxX: work.maxX - catHalfW - 40 * scale)
        let py = work.minY + 34 * scale
        return (px, py, nil, nil)
    }

    private func triggerAnchorStepOffFall(returnToPerch: Bool, lostWindowID: CGWindowID?, skipHighDropAnger: Bool = false) {
        let inheritVy: CGFloat = (anchorHopY > 0 || anchorHopVy > 0) ? anchorHopVy : -30 * scale
        anchorHopY = 0
        anchorHopVy = 0
        prevAnchorWinUpSpeed = 0
        windowAnchor.detach()
        fallReturnToPerch = returnToPerch
        fallExcludeWindowID = lostWindowID
        fallSkipHighDropAnger = skipHighDropAnger
        fallMaxDropHeight = 0
        squeezeTarget = 0
        perchPhase = 0
        perchPrepTimer = 0
        selfPlayMode = false
        selfPlayWakeAccum = 0
        isChasing = false
        settlingCircle = false
        overrideDuration = 0
        pouncePhase = 0
        pounceArcLift = 0
        skidPhase = 0
        caretTracker.clearCaret()
        typingGazeTimer = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        sustainedTypingTimer = 0

        let dropWork = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame
            ?? lockedWorkArea
            ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        lockedWorkArea = dropWork

        carryPhase = 2
        fallBounceCount = 0
        fallPeakY = catY
        catVx = 0
        catVy = inheritVy
        carrySwing = 0
        carrySwingVel = 0
        state = .falling
        stateTime = 0
        panel?.ignoresMouseEvents = true

        let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
            x: catX,
            y: catY,
            work: dropWork,
            scale: scale,
            ownPid: ProcessInfo.processInfo.processIdentifier,
            primaryHeight: primaryScreenHeight(),
            excludeWindowID: lostWindowID
        )
        fallLandY = ly
        fallSurfaceY = ly
        fallLandWindowID = winID
        fallLandWindowRect = winRect
    }

    private func triggerAnchorPopUp(returnToPerch: Bool, upSpeed: CGFloat, popWork: NSRect) {
        windowAnchor.detach()
        fallReturnToPerch = returnToPerch
        fallExcludeWindowID = nil
        fallSkipHighDropAnger = false
        fallMaxDropHeight = 0
        squeezeTarget = 0
        perchPhase = 0
        perchPrepTimer = 0
        selfPlayMode = false
        selfPlayWakeAccum = 0
        isChasing = false
        settlingCircle = false
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        overrideDuration = 0
        pouncePhase = 0
        pounceArcLift = 0
        skidPhase = 0
        caretTracker.clearCaret()
        typingGazeTimer = 0
        sustainedTypingTimer = 0

        lockedWorkArea = popWork

        // Cap upward launch by remaining headroom: v_max = sqrt(2 * g * h) in AppKit y-up
        var popSpeed = max(190 * scale, min(660 * scale, upSpeed * 0.55))
        let availRise = max(0, (popWork.maxY - 42 * scale) - catY)
        let maxSafePop = sqrt(2 * 2150 * scale * availRise)
        popSpeed = min(popSpeed, maxSafePop)

        carryPhase = 2
        fallBounceCount = 0
        fallPeakY = catY
        catVx = 0
        catVy = popSpeed
        carrySwing = 0
        carrySwingVel = 0
        state = .falling
        stateTime = 0
        panel?.ignoresMouseEvents = true

        let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
            x: catX,
            y: catY,
            work: popWork,
            scale: scale,
            ownPid: ProcessInfo.processInfo.processIdentifier,
            primaryHeight: primaryScreenHeight(),
            excludeWindowID: nil
        )
        fallLandY = ly
        fallSurfaceY = ly
        fallLandWindowID = winID
        fallLandWindowRect = winRect
    }

    private func triggerCrushFlat(lostWindowID: CGWindowID?, crushWork: NSRect) {
        if crushCooldown > 0 {
            // Cooldown active: graceful fallback drop without high-drop anger
            let wasPerch = (perchPhase == 2)
            windowAnchor.detach()
            squeezeTarget = 0
            squeezeVisual = 0
            squeezeVel = 0
            panel?.ignoresMouseEvents = true
            triggerAnchorStepOffFall(returnToPerch: wasPerch, lostWindowID: lostWindowID, skipHighDropAnger: true)
            return
        }

        crushCooldown = 10.0
        windowAnchor.detach()
        perchPhase = 0
        perchPrepTimer = 0
        perchTravelMode = 0
        perchTravelTargetWindow = false
        perchPortalOpen = 0
        perchPortalCatSink = 0
        perchPortalCatVisible = true
        selfPlayMode = false
        selfPlayWakeAccum = 0
        carryPhase = 0
        carrySnapActive = false
        carrySnapWindowID = nil
        carrySnapSettling = false
        flingPhase = 0
        flingTimer = 0
        flingRetreatRetries = 0
        shooPhase = 0
        isChasing = false
        settlingCircle = false
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        overrideDuration = 0
        pouncePhase = 0
        pounceArcLift = 0
        skidPhase = 0
        scruffPending = false
        pressOwnedByCat = false
        squeezeTarget = 0
        squeezeVisual = 0
        squeezeVel = 0
        haloTimer = 0
        catVx = 0
        catVy = 0

        crushWorkArea = crushWork
        lockedWorkArea = crushWork
        // Keep 2D paper cat cleanly inside the screen top edge in AppKit y-up
        catY = min(catY, crushWork.maxY - 26 * scale)
        crushBoomX = catX
        crushBoomY = catY
        crushPhase = 1
        crushTimer = 0
        paperCatDirty = true
        anchorHopY = 0
        anchorHopVy = 0
        prevAnchorWinUpSpeed = 0
        panel?.ignoresMouseEvents = true

        if soundEnabled {
            CatSound.shared.playMeow(volumeScalar: 0.48, customWavURL: customSkin?.customMeowWavURL)
        }
    }

    private func triggerWindowFling(winVx: CGFloat, winVy: CGFloat, flingWork: NSRect) {
        windowAnchor.detach()
        perchPhase = 0
        perchPrepTimer = 0
        selfPlayMode = false
        selfPlayWakeAccum = 0
        isChasing = false
        settlingCircle = false
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        skidPhase = 0
        pouncePhase = 0
        pounceArcLift = 0
        shooPhase = 0
        carryPhase = 0
        overrideDuration = 0
        sustainedTypingTimer = 0
        timeSinceLastKey = 99
        typingGazeTimer = 0
        caretTracker.clearCaret()
        scruffPending = false
        pressOwnedByCat = false
        isExhausted = false
        fallReturnToPerch = false
        fallExcludeWindowID = nil
        fallLandWindowID = nil
        fallLandWindowRect = nil

        flingCooldown = WindowAnchorTracker.flingCooldownSeconds
        flingWorkArea = flingWork
        lockedWorkArea = flingWork

        var vx = max(-1100 * scale, min(1100 * scale, winVx * 0.60))
        if abs(vx) < 140 * scale {
            vx = (facingX >= 0 ? 180 : -180) * scale
        }
        catVx = vx
        // AppKit y-up: positive Y is upward
        catVy = max(-120 * scale, min(320 * scale, winVy * 0.35)) + 520 * scale
        facingX = (catVx >= 0) ? 1 : -1
        targetYawDeg = (catVx >= 0) ? 58 : -58

        flingPhase = 1
        flingTimer = 0
        flingRetreatRetries = 0
        state = .flingAirborne
        stateTime = 0
        panel?.ignoresMouseEvents = true

        if soundEnabled {
            CatSound.shared.playMeow(volumeScalar: 0.62, customWavURL: customSkin?.customMeowWavURL)
        }
    }

    private func computeFlingRetreatPoint(cursorVisX: CGFloat, cursorVisY: CGFloat, minSafeDist: CGFloat, fMinX: CGFloat, fMaxX: CGFloat, floorY: CGFloat, fMaxY: CGFloat) -> (CGFloat, CGFloat) {
        var ax = catX - cursorVisX
        var ay = (catY + 2 * scale) - cursorVisY
        var ad = hypot(ax, ay)
        if ad < 1 {
            ax = (facingX >= 0 ? -1 : 1)
            ay = 0.15
            ad = hypot(ax, ay)
        }
        let ux = ax / ad
        let uy = ay / ad
        let retreatDist = minSafeDist + 56 * scale
        var rx = max(fMinX, min(fMaxX, cursorVisX + ux * retreatDist))
        var ry = max(floorY, min(fMaxY, cursorVisY + uy * retreatDist - 2 * scale))
        if hypot(rx - cursorVisX, (ry + 2 * scale) - cursorVisY) < minSafeDist + 40 * scale {
            // Near a wall: sidestep along tangent to keep clear distance
            let tDist = minSafeDist + 52 * scale
            let c1x = max(fMinX, min(fMaxX, cursorVisX - uy * tDist))
            let c1y = max(floorY, min(fMaxY, cursorVisY + ux * tDist - 2 * scale))
            let c2x = max(fMinX, min(fMaxX, cursorVisX + uy * tDist))
            let c2y = max(floorY, min(fMaxY, cursorVisY - ux * tDist - 2 * scale))
            let d1 = hypot(c1x - cursorVisX, (c1y + 2 * scale) - cursorVisY)
            let d2 = hypot(c2x - cursorVisX, (c2y + 2 * scale) - cursorVisY)
            if d1 >= d2 { rx = c1x; ry = c1y } else { rx = c2x; ry = c2y }
        }
        return (rx, ry)
    }

    private func beginPerchTravel(toSelfPlay: Bool) {
        perchTravelToSelfPlay = toSelfPlay
        perchTravelTargetWindow = windowAnchor.hasAnchor
        perchTravelTimer = 0
        perchStartX = catX
        perchStartY = catY
        perchPortalOpen = 0
        perchPortalCatSink = 0
        perchPortalCatVisible = true
        carrySnapActive = false
        carrySnapWindowID = nil
        carrySnapSettling = false
        isChasing = false
        settlingCircle = false
        overrideDuration = 0
        pouncePhase = 0
        pounceArcLift = 0
        skidPhase = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        perchPhase = 1
        perchSitTimer = 0
        perchTeaseWake = 0
        panel?.ignoresMouseEvents = true

        let travelDist = hypot(perchX - catX, perchY - catY)
        if travelDist <= 260 * scale {
            // Near distance: nimble feline parabolic hop
            perchTravelMode = 1
            perchTravelDuration = max(0.32, min(0.42, 0.32 + travelDist / max(1, 1600 * scale)))
            let dx = perchX - catX
            let dy = perchY - catY
            if hypot(dx, dy) > 4 {
                targetYawDeg = atan2(dx, -dy) * 180 / .pi
                if abs(dx) > 6 { facingX = (dx >= 0) ? 1 : -1 }
            }
            state = .pounceLeap
            stateTime = 0
        } else {
            // Far distance: spatial cat-portal Dive-In -> Pop-Out
            perchTravelMode = 2
            perchTravelDuration = 0.36
            catVx = 0
            catVy = 0
            state = .pounceCrouch
            stateTime = 0
        }
    }

    private func startPerchNow() {
        let cur = NSEvent.mouseLocation
        let activeScreen = screenContainingOrNearest(cur)
        let work = activeScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        lockedWorkArea = work
        let (px, py, winID, winRect) = findWindowPerchTarget(work: work)
        perchX = px; perchY = py
        if let winID = winID, let winRect = winRect {
            windowAnchor.attach(windowID: winID, rect: winRect, initialCatX: px, scale: scale, workArea: work)
        } else {
            windowAnchor.detach()
        }
        perchWalkSpeed = rollRange(125, 185)
        selfPlayMode = false
        shooPhase = 0
        beginPerchTravel(toSelfPlay: false)
    }

    private func enterSelfPlayMode(landX: CGFloat, landY: CGFloat, work: NSRect, windowID: CGWindowID? = nil, windowRect: CGRect? = nil) {
        let catHalfW: CGFloat = 38 * scale
        lockedWorkArea = work
        selfPlayMode = true
        if let winID = windowID, let winRect = windowRect {
            windowAnchor.attach(windowID: winID, rect: winRect, initialCatX: landX, scale: scale, workArea: work)
        } else {
            windowAnchor.detach()
        }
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
        windowAnchor.detach()
        selfPlayWakeAccum = 0
        perchPhase = 0
        lockedWorkArea = nil
        perchDropStickyTimer = 0
        awakeSessionTimer = 0
        idleSeconds = 0
        moodIgnoreTimer = 0
        awakePlayBudget = rollAwakePlayBudget()
        perchIdleBudget = rollPerchIdleBudget()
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

    private func isCursorInPetZone(_ mx: CGFloat, _ my: CGFloat) -> Bool {
        // Tight body+head silhouette ellipse with strictly +14pt margin (within 10-20px around the cat)
        let dx = mx - catX
        let dy = my - (catY + 4 * scale)
        let rx = 24 * scale + 14
        let ry = 26 * scale + 14
        let nx = dx / rx
        let ny = dy / ry
        return (nx * nx + ny * ny) <= 1.0
    }

    private func shooToCorner() {
        selfPlayMode = false
        windowAnchor.detach()
        selfPlayWakeAccum = 0
        let catPt = NSPoint(x: catX, y: catY)
        let activeScreen = screenContainingOrNearest(catPt)
        let work = activeScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        lockedWorkArea = work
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
        caretTracker.clearCaret()
        typingGazeTimer = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        sustainedTypingTimer = 0
        timeSinceLastKey = 99
        isExhausted = false
        zoomiesActiveTimer = 0
        moodIgnoreTimer = 0
        petRubAccum = 0
        triggerState(.wakeUp, duration: 0.22)
        rebuildMenu()
    }

    private func beginPounceCrouch(forcedDemo: Bool) {
        shooPhase = 0
        perchPhase = 0
        windowAnchor.detach()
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
        resetLiquidAndCrushState()
        shooPhase = 0
        lockedWorkArea = nil
        shooSitTimer = 0
        shooCooldown = 0.65
        idleSeconds = 0
        moodIgnoreTimer = 0
        petRubAccum = 0
        awakeSessionTimer = 0
        awakePlayBudget = rollAwakePlayBudget()
        perchIdleBudget = rollPerchIdleBudget()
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

    private func handleCatPanelMouseDown(at cur: NSPoint) {
        let effSq = max(squeezeVisual, squeezeTarget * 0.92)
        guard !paused, !hiddenForFullscreen, !fullClickThrough, !flingPostPassThrough, crushPhase == 0, squeezeTarget <= 0.08, effSq <= 0.08, perchTravelMode == 0, !carrySnapSettling else { return }
        leftDown = true
        dragAccumDist = 0
        pressOwnedByCat = true
        sustainedTypingTimer = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        if carryPhase == 0 {
            scruffPending = true
            scruffPressX = cur.x
            scruffPressY = cur.y
            scruffHoldTime = 0
        }
    }

    private func handleLeftMouseUp() {
        // Idempotent guard so view.mouseUp + local/global monitors never double-trigger short-click shoo/recall
        guard leftDown || pressOwnedByCat || scruffPending else { return }
        leftDown = false
        dragAccumDist = 0
        pressOwnedByCat = false
        if scruffPending {
            scruffPending = false
            if selfPlayMode {
                exitSelfPlayMode(withMeow: true)
            } else if perchPhase == 2 {
                perchPhase = 0
                windowAnchor.detach()
                lockedWorkArea = nil
                perchDropStickyTimer = 0
                perchTeaseWake = 0
                awakeSessionTimer = 0
                moodIgnoreTimer = 0
                awakePlayBudget = rollAwakePlayBudget()
                perchIdleBudget = rollPerchIdleBudget()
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
    }

    private func handleEvent(_ ev: NSEvent, isLocal: Bool) {
        guard !paused, !hiddenForFullscreen else { return }
        switch ev.type {
        case .leftMouseDown:
            sustainedTypingTimer = 0
            if isLocal {
                if ev.window === panel {
                    // Exclusively handled by CatCanvasView.mouseDown
                    return
                }
                // Clicking our own Preferences window or other local UI: never claim press for the cat or trigger paw bat
                leftDown = true
                dragAccumDist = 0
                pressOwnedByCat = false
                return
            }
            // Global monitor: WindowServer already delivered this click to another app (e.g. Figma).
            // Never claim ownership or arm scruff carry from globalMonitor!
            leftDown = true
            dragAccumDist = 0
            pressOwnedByCat = false
            guard flingPhase == 0, crushPhase == 0, perchTravelMode == 0, !carrySnapSettling, carryPhase == 0, shooPhase == 0, perchPhase == 0, !selfPlayMode,
                  !isChasing, catSpeedSmooth <= 45, !settlingCircle, pouncePhase == 0, skidPhase == 0,
                  overrideDuration <= 0,
                  state != .sleep, state != .lieDown, state != .tired, state != .spinAndFall else { return }
            if perchDropStickyTimer <= 0 && hypot(catX - targetX, catY - targetY) <= 165 * scale {
                idleSeconds = 0
                startPlayfulBatLunge(9.5 * scale)
                triggerState(.leftPaw, duration: 0.55)
            }
        case .leftMouseUp:
            handleLeftMouseUp()
        case .rightMouseDown:
            sustainedTypingTimer = 0
            guard flingPhase == 0, crushPhase == 0, perchTravelMode == 0, !carrySnapSettling, shooPhase == 0, carryPhase == 0, perchPhase == 0, !selfPlayMode,
                  !isChasing, catSpeedSmooth <= 45, !settlingCircle, pouncePhase == 0, overrideDuration <= 0,
                  state != .sleep, state != .lieDown, state != .tired, state != .spinAndFall else { return }
            if hypot(catX - targetX, catY - targetY) <= 165 * scale {
                idleSeconds = 0
                isChasing = false
                startPlayfulBatLunge(9.5 * scale)
                triggerState(.rightPaw, duration: 0.58)
            }
        case .otherMouseDown:
            sustainedTypingTimer = 0
            guard flingPhase == 0, crushPhase == 0, perchTravelMode == 0, !carrySnapSettling, shooPhase == 0, carryPhase == 0, perchPhase == 0, !selfPlayMode,
                  !isChasing, catSpeedSmooth <= 45, !settlingCircle, pouncePhase == 0, overrideDuration <= 0,
                  state != .sleep, state != .lieDown, state != .tired, state != .spinAndFall else { return }
            if hypot(catX - targetX, catY - targetY) <= 165 * scale {
                idleSeconds = 0
                isChasing = false
                startPlayfulBatLunge(12.0 * scale)
                triggerState(.bothPaws, duration: 0.72)
            }
        case .scrollWheel:
            scrollPassTimer = 0.65
            panel.ignoresMouseEvents = true
            guard flingPhase == 0, crushPhase == 0, perchTravelMode == 0, !carrySnapSettling, shooPhase == 0, carryPhase == 0, perchPhase == 0, !selfPlayMode,
                  !isChasing, catSpeedSmooth <= 45, !settlingCircle, pouncePhase == 0,
                  (overrideDuration <= 0 || state == .roll),
                  state != .sleep, state != .lieDown, state != .tired, state != .spinAndFall else { return }
            let dy = ev.scrollingDeltaY
            if abs(dy) > 0.1 && hypot(catX - targetX, catY - targetY) <= 155 * scale {
                idleSeconds = 0
                isChasing = false
                rollVel = dy > 0 ? 540 : -540
                triggerState(.roll, duration: 0.55)
                schedulePartnerReaction(.roll, duration: 0.55, rollVel: -rollVel * 0.85)
            }
        case .keyDown:
            let mods = ev.modifierFlags.intersection([.command, .control, .option])
            if !mods.isEmpty { return } // Ignore shortcuts like Cmd+C / Cmd+Shift+4
            let kc = ev.keyCode
            if kc == 53 || (kc >= 96 && kc <= 122) { return } // Esc / F-keys
            guard keyboardEnabled else { return }
            if carryPhase != 0 {
                // Keep real typing timestamp fresh during scruff/pop-up/fall so high-drop huff protects active typists
                timeSinceLastKey = 0
                return
            }

            let catBusyMoving = isChasing || (catSpeedSmooth > 45) || settlingCircle || (perchPhase == 1) || (shooPhase == 1) || (pouncePhase != 0) || (skidPhase != 0)
            let catPerchedStationary = (perchPhase == 2) || (selfPlayMode && selfPlayAct != 2)
            let catSleepOrUnavailable = (flingPhase != 0 || crushPhase != 0 || perchTravelMode != 0 || carrySnapSettling || shooPhase != 0 || perchPhase == 1 || perchPhase == 3 || pouncePhase != 0 || state == .sleep || state == .lieDown || state == .tired || state == .spinAndFall || state == .meow)
            guard !catSleepOrUnavailable && (!catBusyMoving || catPerchedStationary) && (overrideDuration <= 0 || state == .typing) else { return }

            idleSeconds = 0
            typingStrokeCount += 1
            typingCombo = min(99, typingCombo + 1)
            typingComboDecay = 1.2
            caretTracker.notifyKeystroke(primaryScreenHeight: primaryScreenHeight())
            typingGazeTimer = 6.0
            timeSinceLastKey = 0
            if catPerchedStationary {
                // Perched/standby stationary: type in-place without any IME avoidance or lifting
                imeAvoidActive = false
                imeAvoidHoldTimer = 0
                imeAvoidIsFallback = false
                if perchPhase == 2 {
                    perchSitTimer = min(perchSitTimer, max(0, perchNapBudget - 2.0))
                }
            } else if imeAvoidActive && landPauseTimer <= 0 && perchDropStickyTimer <= 0 {
                imeAvoidHoldTimer = 3.0
            }

            if kc == 36 || kc == 76 { // Return / Enter
                typingHand = 2
                triggerState(.typing, duration: 0.44)
                schedulePartnerReaction(.typing, duration: 0.40)
            } else if kc == 51 || kc == 117 { // Backspace / Forward Delete
                typingHand = 3
                triggerState(.typing, duration: 0.40)
                schedulePartnerReaction(.typing, duration: 0.36)
            } else {
                typingHand = (typingHand == 0) ? 1 : 0
                triggerState(.typing, duration: 0.40)
                schedulePartnerReaction(.typing, duration: 0.36)
            }
        default:
            break
        }
    }

    private func updateImeAvoidance(work: NSRect) {
        // Strictly never move or lift the cat while perched on a window ledge / Dock or in solo standby
        guard flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling && perchPhase == 0 && !selfPlayMode && shooPhase == 0 && carryPhase == 0
                && !isChasing && skidPhase == 0 && pouncePhase == 0
                && typingGazeTimer > 0 && landPauseTimer <= 0 && perchDropStickyTimer <= 0
                && state != .sleep && state != .lieDown && state != .spinAndFall else {
            return
        }

        let catBoxHalfW: CGFloat = 36 * scale
        let catBoxTop: CGFloat = 44 * scale
        let catBoxBottom: CGFloat = 34 * scale

        if let caret = caretTracker.tryGetCaret() {
            let caretX = caret.x
            let caretY = caret.y
            let cWork = screenContainingOrNearest(NSPoint(x: caretX, y: caretY))?.visibleFrame ?? work

            // Dynamic IME candidate box in AppKit y-up coordinates
            let nearBottom = (caretY - cWork.minY < 160 * scale)
            let boxMinX = caretX - 45 * scale
            let boxMaxX = caretX + 320 * scale
            let boxMinY = nearBottom ? (caretY - 60 * scale) : (caretY - 115 * scale)
            let boxMaxY = nearBottom ? (caretY + 125 * scale) : (caretY + 36 * scale)

            let catMinX = catX - catBoxHalfW
            let catMaxX = catX + catBoxHalfW
            let catMinY = catY - catBoxBottom
            let catMaxY = catY + catBoxTop
            let overlaps = !(catMaxX <= boxMinX || catMinX >= boxMaxX || catMaxY <= boxMinY || catMinY >= boxMaxY)

            if !overlaps {
                // Keep still if safe; keep locked target if already gliding/avoiding to prevent per-key jitter
                return
            }

            let targetOverlaps = !(imeAvoidTargetX + catBoxHalfW <= boxMinX
                || imeAvoidTargetX - catBoxHalfW >= boxMaxX
                || imeAvoidTargetY + catBoxTop <= boxMinY
                || imeAvoidTargetY - catBoxBottom >= boxMaxY)
            let lineChangedAndHit = (abs(caretY - imeAvoidLineY) > 28 * scale) && overlaps
            let needRecompute = !imeAvoidActive || imeAvoidIsFallback || targetOverlaps || lineChangedAndHit
            guard needRecompute else { return }

            let pad: CGFloat = 42 * scale
            let minSafeX = cWork.minX + catBoxHalfW + 8
            let maxSafeX = max(minSafeX, cWork.maxX - catBoxHalfW - 8)
            let minSafeY = cWork.minY + catBoxBottom + 8
            let maxSafeY = max(minSafeY, cWork.maxY - catBoxTop - 8)

            // 4 escape candidates: 0=above, 1=upper-left, 2=left, 3=fallback below
            let rawCandidates: [(x: CGFloat, y: CGFloat)] = [
                (catX, boxMaxY + catBoxBottom + pad),
                (boxMinX - catBoxHalfW - pad, boxMaxY + catBoxBottom + pad * 0.6),
                (boxMinX - catBoxHalfW - pad, catY),
                (catX, boxMinY - catBoxTop - pad)
            ]

            var bestPt: (x: CGFloat, y: CGFloat)? = nil
            var bestScore: CGFloat = .greatestFiniteMagnitude
            for (idx, rawPt) in rawCandidates.enumerated() {
                let cx = max(minSafeX, min(maxSafeX, rawPt.x))
                let cy = max(minSafeY, min(maxSafeY, rawPt.y))
                let stillHits = !(cx + catBoxHalfW <= boxMinX
                    || cx - catBoxHalfW >= boxMaxX
                    || cy + catBoxTop <= boxMinY
                    || cy - catBoxBottom >= boxMaxY)
                if stillHits { continue }
                let dist = hypot(cx - catX, cy - catY)
                let bias: CGFloat
                if nearBottom {
                    // Near screen bottom: prefer left or higher above, avoid below
                    bias = (idx == 2) ? 0 : (idx == 1 ? 20 : (idx == 0 ? 35 : 400))
                } else {
                    // Normal position: prefer above / upper-left, then left, fallback below
                    bias = (idx == 0) ? 0 : (idx == 1 ? 20 : (idx == 2 ? 90 : 280))
                }
                let score = dist + bias * scale
                if score < bestScore {
                    bestScore = score
                    bestPt = (cx, cy)
                }
            }

            if let chosen = bestPt {
                imeAvoidActive = true
                imeAvoidTargetX = chosen.x
                imeAvoidTargetY = chosen.y
                imeAvoidLineY = caretY
                imeAvoidHoldTimer = 3.0
                imeAvoidIsFallback = false
            }
        } else if !imeAvoidActive {
            // Conservative fallback when caret is unavailable: nudge slightly ONLY if blocking pointer bottom-right
            if catX >= targetX - 30 * scale && catX <= targetX + 120 * scale
                && catY >= targetY - 95 * scale && catY <= targetY + 25 * scale {
                let minSafeX = work.minX + catBoxHalfW + 8
                let maxSafeX = max(minSafeX, work.maxX - catBoxHalfW - 8)
                let minSafeY = work.minY + catBoxBottom + 8
                let maxSafeY = max(minSafeY, work.maxY - catBoxTop - 8)
                let upPt = (x: max(minSafeX, min(maxSafeX, catX)), y: max(minSafeY, min(maxSafeY, targetY + 78 * scale)))
                let leftPt = (x: max(minSafeX, min(maxSafeX, targetX - 78 * scale)), y: max(minSafeY, min(maxSafeY, catY)))
                let upDist = hypot(upPt.x - catX, upPt.y - catY)
                let leftDist = hypot(leftPt.x - catX, leftPt.y - catY)
                let chosen = (leftDist <= upDist && targetX - 78 * scale >= minSafeX) ? leftPt : upPt
                imeAvoidActive = true
                imeAvoidTargetX = chosen.x
                imeAvoidTargetY = chosen.y
                imeAvoidLineY = targetY
                imeAvoidHoldTimer = 2.6
                imeAvoidIsFallback = true
            }
        }
    }

    private func startPlayfulBatLunge(_ amount: CGFloat) {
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

    private func tryStartOvershootSkid(cursorVisX: CGFloat, cursorVisY: CGFloat, catVisY: CGFloat, minSafeDist: CGFloat) -> Bool {
        guard skidPhase == 0, mouseSpeedSmooth < 160 else { return false }
        guard carryPhase == 0, shooPhase == 0, perchPhase == 0, !selfPlayMode,
              state != .spinAndFall, state != .sleep, state != .lieDown else { return false }

        let distFactor = max(0, min(1, (chaseRunDist / scale - 140) / 480))
        let timeFactor = max(0, min(1, (chaseRunTime - 0.16) / 0.50))
        let speedFactor = max(0, min(1, (chasePeakSpeed - 240) / 680))
        let momentum = distFactor * 0.55 + speedFactor * 0.30 + timeFactor * 0.15
        guard chaseRunDist > 135 * scale, chasePeakSpeed > 240, momentum >= 0.14 else { return false }

        let vLen = hypot(catVx, catVy)
        let sx: CGFloat, sy: CGFloat
        if vLen >= 40 {
            sx = catVx / vLen; sy = catVy / vLen
        } else {
            let tx = cursorVisX - catX; let ty = cursorVisY - catVisY
            let tLen = hypot(tx, ty)
            if tLen > 1 { sx = tx / tLen; sy = ty / tLen } else { sx = -approachDirX; sy = -approachDirY }
        }

        // Pure straight-line Newtonian momentum skid: preserve exact incoming direction & speed (no bounce/deflection!)
        let incomingSpeed = max(160 * scale, min(1250 * scale, max(vLen, catSpeedSmooth * 0.88)))
        skidIntensity = Float(max(0.42, min(1.0, 0.42 + momentum * 0.58)))
        let targetSkidDist = (28 + momentum * 48 + momentum * momentum * 120) * scale
        skidDirX = sx; skidDirY = sy
        skidSpeed = incomingSpeed
        skidFriction = max(3.6, min(12.0, skidSpeed / max(targetSkidDist, 22 * scale)))
        skidAnchorMouseX = cursorVisX; skidAnchorMouseY = cursorVisY
        chaseRunDist = 0; chaseRunTime = 0; chasePeakSpeed = 0
        brakeAmount = max(brakeAmount, skidIntensity)
        isChasing = false
        chasePendingTime = 0
        catVx = skidDirX * skidSpeed; catVy = skidDirY * skidSpeed
        skidPhase = 1
        skidTimer = 0
        return true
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
                clearPendingInteractionState()
                if isFs { panel.orderOut(nil) } else if !paused { panel.orderFrontRegardless() }
                syncPartnerVisibility()
                if !isFs { lastTime = now }
            }
        } else if !autoHideFullscreen && hiddenForFullscreen {
            hiddenForFullscreen = false
            clearPendingInteractionState()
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
        if flingCooldown > 0 { flingCooldown = max(0, flingCooldown - dt) }
        if crushCooldown > 0 { crushCooldown = max(0, crushCooldown - dt) }
        if haloTimer > 0 { haloTimer = max(0, haloTimer - dt) }
        if pounceCooldown > 0 { pounceCooldown = max(0, pounceCooldown - dt) }
        if perchDropStickyTimer > 0 { perchDropStickyTimer = max(0, perchDropStickyTimer - dt) }
        if landSquash > 0 { landSquash = max(0, landSquash - dt * 2.4) }
        if brakeAmount > 0 {
            let brakeDecay: Float = isChasing ? 7.5 : 2.6
            brakeAmount = max(0, brakeAmount - Float(dt) * brakeDecay)
        }
        let wasChasing = isChasing
        if landPauseTimer > 0 { landPauseTimer = max(0, landPauseTimer - dt) }
        if scrollPassTimer > 0 { scrollPassTimer = max(0, scrollPassTimer - dt) }
        if moodIgnoreTimer > 0 { moodIgnoreTimer = max(0, moodIgnoreTimer - dt) }
        if aloofDodgeCooldown > 0 { aloofDodgeCooldown = max(0, aloofDodgeCooldown - dt) }
        if zoomiesActiveTimer > 0 { zoomiesActiveTimer = max(0, zoomiesActiveTimer - dt) }
        if typingComboDecay > 0 {
            typingComboDecay -= dt
            if typingComboDecay <= 0 { typingCombo = 0 }
        }
        if typingGazeTimer > 0 { typingGazeTimer = max(0, typingGazeTimer - dt) }
        if imeAvoidHoldTimer > 0 {
            imeAvoidHoldTimer = max(0, imeAvoidHoldTimer - dt)
            if imeAvoidHoldTimer <= 0 {
                imeAvoidActive = false
                imeAvoidIsFallback = false
            }
        }
        timeSinceLastKey = min(99, timeSinceLastKey + dt)
        if keyboardEnabled && timeSinceLastKey < 2.2 && flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling && perchPhase == 0 && !selfPlayMode && shooPhase == 0 && carryPhase == 0 {
            sustainedTypingTimer += dt
        } else if timeSinceLastKey >= 2.2 {
            sustainedTypingTimer = 0
        }
        if runHeadingHoldTimer > 0 { runHeadingHoldTimer = max(0, runHeadingHoldTimer - dt) }

        if tickCount % 18 == 0 {
            volumeWatcher.poll()
        }
        // Silently poll permission status (~1.5s) while ungranted so LSUIElement refreshes immediately in background
        if !lastAccessibilityTrusted || !lastInputMonitoringTrusted {
            permPollTick += 1
            if permPollTick >= 90 {
                permPollTick = 0
                refreshPermissions()
            }
        } else {
            permPollTick = 0
        }

        // 1. Mouse tracking
        let cur = NSEvent.mouseLocation

        // Dynamically intercept mouse ONLY directly over the cat's tight body (or while carried / owning press) so dragging
        // the cat never selects text underneath, while drags started outside pass straight through!
        let hitDist = hypot(cur.x - catX, cur.y - (catY + 6 * scale))
        if flingPostPassThrough && hitDist > 42 * scale + 16 * scale {
            flingPostPassThrough = false
        }
        let effSqueezePre = max(squeezeVisual, squeezeTarget * 0.92)
        let wantInteractive = !fullClickThrough && !paused && !hiddenForFullscreen
            && flingPhase == 0
            && crushPhase == 0
            && squeezeTarget <= 0.08
            && effSqueezePre <= 0.08
            && perchTravelMode == 0
            && !carrySnapSettling
            && carryPhase != 2
            && !flingPostPassThrough
            && scrollPassTimer <= 0
            && (carryPhase == 1 || scruffPending || pressOwnedByCat || (!leftDown && shooPhase != 1 && hitDist <= 42 * scale))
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
            let dNear = hypot(cur.x - catX, cur.y - catY)
            let nearCatForWake = (dNear <= max(220, 240 * scale))
            if nearCatForWake { lastCursorNearTime = globalTime }
            let eagerMode = (personality == .clingy)
            if flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling && !selfPlayMode && shooPhase == 0 && perchPhase == 0 && (state == .sleep || state == .lieDown) && (nearCatForWake || eagerMode) && !leftDown {
                triggerState(.wakeUp, duration: 0.55)
            }
            if flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling && !selfPlayMode && ((perchPhase == 0 && state != .sleep && state != .lieDown) || nearCatForWake || eagerMode) {
                idleSeconds = 0
                settlingCircle = false
                didSettleCircle = false
            }
            if moveDelta > 4.0 && carryPhase == 0 && flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling {
                if perchPhase != 0 && perchDropStickyTimer <= 0 && !leftDown {
                    if eagerMode {
                        let wasPerched = (perchPhase == 2)
                        perchPhase = 0
                        windowAnchor.detach()
                        lockedWorkArea = nil
                        awakeSessionTimer = 0
                        awakePlayBudget = rollAwakePlayBudget()
                        perchIdleBudget = rollPerchIdleBudget()
                        if wasPerched && overrideDuration <= 0 { triggerState(.wakeUp, duration: 0.35) }
                    } else if perchPhase == 2 && nearCatForWake && dNear > 56 * scale {
                        perchTeaseWake += min(0.16, moveDelta * 0.0042)
                        if perchTeaseWake >= 0.55 {
                            perchPhase = 0
                            windowAnchor.detach()
                            lockedWorkArea = nil
                            perchTeaseWake = 0
                            awakeSessionTimer = 0
                            awakePlayBudget = rollAwakePlayBudget()
                            perchIdleBudget = rollPerchIdleBudget()
                            isChasing = true
                            moodIgnoreTimer = 0
                            if overrideDuration <= 0 { triggerState(.wakeUp, duration: 0.42) }
                        }
                    }
                }
                if moveDelta > 14 {
                    sustainedTypingTimer = 0
                }
                if moveDelta > 16 {
                    typingGazeTimer = 0
                    caretTracker.clearCaret()
                    imeAvoidActive = false
                    imeAvoidHoldTimer = 0
                    imeAvoidIsFallback = false
                }
                if state == .typing { overrideDuration = 0 }
            }
        } else {
            idleSeconds += dt
        }

        if leftDown && moveDelta > 0.5 {
            dragAccumDist += moveDelta
        }

        if abs(frameDx) > 0.5 && abs(frameDx) > abs(frameDy) * 0.8 {
            if (frameDx > 0 && facingAccumX < 0) || (frameDx < 0 && facingAccumX > 0) {
                facingAccumX = 0
            }
            facingAccumX += frameDx
            if facingAccumX >= 18 { facingX = 1; facingAccumX = 18 }
            else if facingAccumX <= -18 { facingX = -1; facingAccumX = -18 }
        }

        // Shake & rapid-circle dizzy detection (decoupled from Purr & FollowMode!)
        let dyMove = cur.y - lastMouseY
        if abs(dxMove) > 14 {
            let dir = dxMove > 0 ? 1 : -1
            if lastMoveDir != 0 && dir != lastMoveDir {
                shakeFlips.append(ShakeFlip(time: now, dist: abs(dxMove)))
            }
            lastMoveDir = dir
            lastMouseX = cur.x
        }
        if abs(dyMove) > 14 {
            let dirY = dyMove > 0 ? 1 : -1
            if lastMoveDirY != 0 && dirY != lastMoveDirY {
                shakeFlips.append(ShakeFlip(time: now, dist: abs(dyMove)))
            }
            lastMoveDirY = dirY
            lastMouseY = cur.y
        }
        shakeFlips.removeAll { now - $0.time > 0.70 }

        if moveDelta > 3.5 && mouseSpeedSmooth > 220 {
            let ux = frameDx / moveDelta
            let uy = frameDy / moveDelta
            if lastSpinDirX != 0 || lastSpinDirY != 0 {
                var dAng = atan2(lastSpinDirX * uy - lastSpinDirY * ux, lastSpinDirX * ux + lastSpinDirY * uy)
                dAng = max(-1.2, min(1.2, dAng))
                if abs(dAng) > 0.02 {
                    if circleSpinAccum == 0 || (dAng > 0) == (circleSpinAccum > 0) {
                        circleSpinAccum += dAng
                    } else if abs(dAng) > 0.12 {
                        circleSpinAccum = dAng
                    }
                }
            }
            lastSpinDirX = ux
            lastSpinDirY = uy
        } else {
            if circleSpinAccum > 0 { circleSpinAccum = max(0, circleSpinAccum - dt * 4.5) }
            else if circleSpinAccum < 0 { circleSpinAccum = min(0, circleSpinAccum + dt * 4.5) }
            if mouseSpeedSmooth < 100 { lastSpinDirX = 0; lastSpinDirY = 0 }
        }

        let preDistToMouse = hypot(cur.x - catX, cur.y - (catY + 6 * scale))
        let catBusyMoving = isChasing || (catSpeedSmooth > 45) || settlingCircle || (perchPhase == 1) || (shooPhase == 1) || (pouncePhase != 0) || (skidPhase != 0)
        let allowDizzy = (flingPhase == 0) && (crushPhase == 0) && (perchTravelMode == 0) && !carrySnapSettling && (shooPhase == 0) && (carryPhase == 0) && !selfPlayMode
            && state != .spinAndFall && state != .sleep && state != .lieDown
            && (preDistToMouse <= 480 * scale || isChasing)
        if allowDizzy && (now - lastShakeTime) > 1.5 {
            let totalDist = shakeFlips.reduce(CGFloat(0)) { $0 + $1.dist }
            let vigorousShake = (shakeFlips.count >= 6 && totalDist > 850 * scale)
            let dizzyCircle = (abs(circleSpinAccum) >= CGFloat(2.15 * 2.0 * .pi))
            if vigorousShake || dizzyCircle {
                shakeFlips.removeAll()
                circleSpinAccum = 0
                skidPhase = 0
                pouncePhase = 0
                pounceArcLift = 0
                pounceTeaseAccum = 0
                perchPhase = 0
                windowAnchor.detach()
                isChasing = false
                catVx = 0; catVy = 0
                lastShakeTime = now
                idleSeconds = 0
                triggerState(.spinAndFall, duration: 2.8)
                schedulePartnerReaction(.spinAndFall, duration: 2.6)
            }
        }

        targetX = cur.x
        targetY = cur.y

        // 2. Living Kitten Yarn-Ball Play Physics vs Instant Lock
        var work = resolveWorkArea(fallbackCursor: cur)
        let catHalfW: CGFloat = 38 * scale
        let catTop: CGFloat = 42 * scale
        let catBottom: CGFloat = 36 * scale

        if lungeAmount > 0.05 {
            lungeAmount *= exp(-14 * dt)
            if lungeAmount < 0.05 { lungeAmount = 0 }
        }

        if scruffPending {
            let dragFromPress = hypot(cur.x - scruffPressX, cur.y - scruffPressY)
            if leftDown {
                scruffHoldTime += dt
                if dragFromPress >= 12 || scruffHoldTime >= 0.22 {
                    scruffPending = false
                    carryPhase = 1
                    fallReturnToPerch = false
                    fallExcludeWindowID = nil
                    fallLandWindowID = nil
                    fallLandWindowRect = nil
                    carrySwing = 0; carrySwingVel = 0
                    selfPlayMode = false; selfPlayWakeAccum = 0
                    windowAnchor.detach()
                    shooPhase = 0; perchPhase = 0; lockedWorkArea = nil; perchDropStickyTimer = 0
                    pouncePhase = 0; pounceArcLift = 0
                    settlingCircle = false; isChasing = false; isExhausted = false
                    overrideDuration = 0
                    caretTracker.clearCaret()
                    typingGazeTimer = 0
                    imeAvoidActive = false
                    imeAvoidHoldTimer = 0
                    imeAvoidIsFallback = false
                    sustainedTypingTimer = 0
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

        var handledAnchorFall = false
        if carryPhase == 0 && shooPhase == 0 && (selfPlayMode || perchPhase != 0) && windowAnchor.hasAnchor && perchTravelMode != 2 {
            let fallbackWork = work
            let anchorRes = windowAnchor.update(
                dt: dt,
                currentCatX: catX,
                scale: scale,
                ownPid: ProcessInfo.processInfo.processIdentifier,
                primaryHeight: primaryScreenHeight(),
                screenWorkAreaForPoint: { [weak self] pt in
                    return self?.screenContainingOrNearest(pt)?.visibleFrame ?? fallbackWork
                }
            )
            switch anchorRes.status {
            case .valid:
                if perchTravelMode == 3 && anchorRes.squeezeRatio > 0.15 {
                    let badWinID = windowAnchor.windowID
                    let returnToPerch = !perchTravelToSelfPlay
                    perchTravelMode = 0
                    perchTravelTargetWindow = false
                    perchPortalOpen = 0
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    squeezeTarget = 0
                    windowAnchor.detach()
                    triggerAnchorStepOffFall(returnToPerch: returnToPerch, lostWindowID: badWinID, skipHighDropAnger: true)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else if (perchPhase == 1 || perchPhase == 3) && anchorRes.squeezeRatio > 0.15 {
                    // Never actively squeeze into a narrow top-edge gap during perch travel/telegraph
                    windowAnchor.detach()
                    perchTravelTargetWindow = false
                    squeezeTarget = 0
                    let fallbackDockWork = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? work
                    lockedWorkArea = fallbackDockWork
                    work = fallbackDockWork
                    perchX = pickOrganicPerchX(
                        minX: fallbackDockWork.minX + catHalfW + 40 * scale,
                        maxX: fallbackDockWork.maxX - catHalfW - 40 * scale
                    )
                    perchY = fallbackDockWork.minY + 34 * scale
                } else {
                    lockedWorkArea = anchorRes.workArea
                    work = anchorRes.workArea
                    if perchPhase == 2 {
                        squeezeTarget = anchorRes.squeezeRatio
                        if squeezeTarget > 0.08 {
                            panel?.ignoresMouseEvents = true
                        }
                        perchX = anchorRes.targetX
                        perchY = anchorRes.targetY
                        let baseTargetY = anchorRes.targetY
                        let winUpSpeed = max(0, anchorRes.winVy)
                        if anchorRes.squeezeRatio > 0.05 {
                            anchorHopY = 0
                            anchorHopVy = 0
                            prevAnchorWinUpSpeed = 0
                        } else {
                            if anchorHopY > 0 || anchorHopVy > 0 {
                                // Compensate window vertical motion, integrate gravity first, then test landing (AppKit y-up)
                                anchorHopY -= anchorRes.deltaY
                                anchorHopVy -= 2150 * scale * dt
                                anchorHopY += anchorHopVy * dt
                                let maxHop = max(0, (anchorRes.workArea.maxY - 42 * scale) - baseTargetY)
                                if anchorHopY > maxHop {
                                    anchorHopY = maxHop
                                    if anchorHopVy > 0 { anchorHopVy = 0 }
                                }
                                if anchorHopY <= 0 {
                                    anchorHopY = 0
                                    if anchorHopVy < -120 * scale {
                                        squeezeVisual = max(squeezeVisual, 0.16)
                                    }
                                    anchorHopVy = 0
                                }
                            } else if prevAnchorWinUpSpeed >= 380 * scale && (winUpSpeed < prevAnchorWinUpSpeed * 0.45 || abs(anchorRes.deltaY) < 1) {
                                // Window stopped abruptly after fast upward drag: elastic anchored hop
                                var hopSpd = min(440 * scale, max(160 * scale, prevAnchorWinUpSpeed * 0.45))
                                let availRise = max(0, (anchorRes.workArea.maxY - 44 * scale) - baseTargetY)
                                hopSpd = min(hopSpd, sqrt(2 * 2150 * scale * availRise))
                                if hopSpd > 20 {
                                    anchorHopVy = hopSpd
                                }
                            }
                            prevAnchorWinUpSpeed = max(winUpSpeed, prevAnchorWinUpSpeed * exp(-14 * dt))
                        }
                        if abs(anchorRes.deltaX) > 0.01 || abs(anchorRes.deltaY) > 0.01 || anchorHopY > 0 {
                            catX = perchX
                            catY = baseTargetY + anchorHopY
                        }
                    } else if perchPhase == 1 || perchPhase == 3 {
                        squeezeTarget = 0
                        anchorHopY = 0
                        anchorHopVy = 0
                        prevAnchorWinUpSpeed = 0
                        perchX = anchorRes.targetX
                        perchY = anchorRes.targetY
                    } else if selfPlayMode {
                        squeezeTarget = anchorRes.squeezeRatio
                        if squeezeTarget > 0.08 {
                            panel?.ignoresMouseEvents = true
                        }
                        selfPlayMinX = anchorRes.minX
                        selfPlayMaxX = anchorRes.maxX
                        selfPlayHomeY = anchorRes.targetY
                        let baseTargetY = anchorRes.targetY
                        let winUpSpeed = max(0, anchorRes.winVy)
                        if anchorRes.squeezeRatio > 0.05 {
                            anchorHopY = 0
                            anchorHopVy = 0
                            prevAnchorWinUpSpeed = 0
                        } else {
                            if anchorHopY > 0 || anchorHopVy > 0 {
                                anchorHopY -= anchorRes.deltaY
                                anchorHopVy -= 2150 * scale * dt
                                anchorHopY += anchorHopVy * dt
                                let maxHop = max(0, (anchorRes.workArea.maxY - 42 * scale) - baseTargetY)
                                if anchorHopY > maxHop {
                                    anchorHopY = maxHop
                                    if anchorHopVy > 0 { anchorHopVy = 0 }
                                }
                                if anchorHopY <= 0 {
                                    anchorHopY = 0
                                    if anchorHopVy < -120 * scale {
                                        squeezeVisual = max(squeezeVisual, 0.16)
                                    }
                                    anchorHopVy = 0
                                }
                            } else if prevAnchorWinUpSpeed >= 380 * scale && (winUpSpeed < prevAnchorWinUpSpeed * 0.45 || abs(anchorRes.deltaY) < 1) {
                                var hopSpd = min(440 * scale, max(160 * scale, prevAnchorWinUpSpeed * 0.45))
                                let availRise = max(0, (anchorRes.workArea.maxY - 44 * scale) - baseTargetY)
                                hopSpd = min(hopSpd, sqrt(2 * 2150 * scale * availRise))
                                if hopSpd > 20 {
                                    anchorHopVy = hopSpd
                                }
                            }
                            prevAnchorWinUpSpeed = max(winUpSpeed, prevAnchorWinUpSpeed * exp(-14 * dt))
                        }
                        if abs(anchorRes.deltaX) > 0.01 || abs(anchorRes.deltaY) > 0.01 || anchorHopY > 0 {
                            catX = max(selfPlayMinX, min(selfPlayMaxX, catX + anchorRes.deltaX))
                            catY = baseTargetY + anchorHopY
                            selfPlayHomeX = max(selfPlayMinX, min(selfPlayMaxX, selfPlayHomeX + anchorRes.deltaX))
                            selfPlayWalkX = max(selfPlayMinX, min(selfPlayMaxX, selfPlayWalkX + anchorRes.deltaX))
                        } else {
                            catX = max(selfPlayMinX, min(selfPlayMaxX, catX))
                            selfPlayHomeX = max(selfPlayMinX, min(selfPlayMaxX, selfPlayHomeX))
                            selfPlayWalkX = max(selfPlayMinX, min(selfPlayMaxX, selfPlayWalkX))
                        }
                    }
                }
            case .crushedFlat:
                let lostID = windowAnchor.windowID
                if perchTravelMode == 3 {
                    perchTravelMode = 0
                    perchTravelTargetWindow = false
                    perchPortalOpen = 0
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    triggerAnchorStepOffFall(returnToPerch: !perchTravelToSelfPlay, lostWindowID: lostID, skipHighDropAnger: true)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else if perchPhase == 1 || perchPhase == 3 {
                    windowAnchor.detach()
                    perchTravelTargetWindow = false
                    squeezeTarget = 0
                    let fallbackDockWork = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? work
                    lockedWorkArea = fallbackDockWork
                    work = fallbackDockWork
                    perchX = pickOrganicPerchX(
                        minX: fallbackDockWork.minX + catHalfW + 40 * scale,
                        maxX: fallbackDockWork.maxX - catHalfW - 40 * scale
                    )
                    perchY = fallbackDockWork.minY + 34 * scale
                } else if perchPhase == 2 || selfPlayMode {
                    triggerCrushFlat(lostWindowID: lostID, crushWork: anchorRes.workArea)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else {
                    windowAnchor.detach()
                    squeezeTarget = 0
                }
            case .poppedUp:
                if perchTravelMode == 3 {
                    perchTravelMode = 0
                    perchTravelTargetWindow = false
                    perchPortalOpen = 0
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    triggerAnchorStepOffFall(returnToPerch: !perchTravelToSelfPlay, lostWindowID: nil)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else if perchPhase == 1 || perchPhase == 3 {
                    // During pre-leave telegraph or hop/travel, only accept .valid window anchors
                    windowAnchor.detach()
                    perchTravelTargetWindow = false
                    let fallbackDockWork = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? work
                    lockedWorkArea = fallbackDockWork
                    work = fallbackDockWork
                    perchX = pickOrganicPerchX(
                        minX: fallbackDockWork.minX + catHalfW + 40 * scale,
                        maxX: fallbackDockWork.maxX - catHalfW - 40 * scale
                    )
                    perchY = fallbackDockWork.minY + 34 * scale
                } else if perchPhase == 2 {
                    triggerAnchorPopUp(returnToPerch: true, upSpeed: abs(anchorRes.flingVy), popWork: anchorRes.workArea)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else if selfPlayMode {
                    triggerAnchorPopUp(returnToPerch: false, upSpeed: abs(anchorRes.flingVy), popWork: anchorRes.workArea)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                }
            case .lostFlung:
                if perchTravelMode == 3 {
                    perchTravelMode = 0
                    perchTravelTargetWindow = false
                    perchPortalOpen = 0
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    triggerAnchorStepOffFall(returnToPerch: !perchTravelToSelfPlay, lostWindowID: nil)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else if perchPhase == 1 || perchPhase == 3 {
                    windowAnchor.detach()
                    let fallbackDockWork = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? work
                    lockedWorkArea = fallbackDockWork
                    work = fallbackDockWork
                    perchX = pickOrganicPerchX(
                        minX: fallbackDockWork.minX + catHalfW + 40 * scale,
                        maxX: fallbackDockWork.maxX - catHalfW - 40 * scale
                    )
                    perchY = fallbackDockWork.minY + 34 * scale
                } else if (perchPhase == 2 || selfPlayMode) && flingCooldown <= 0 {
                    triggerWindowFling(winVx: anchorRes.flingVx, winVy: anchorRes.flingVy, flingWork: anchorRes.workArea)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else if perchPhase == 2 {
                    // Cooldown downgrade: never blacklist the original window so it can catch the cat
                    triggerAnchorStepOffFall(returnToPerch: true, lostWindowID: nil)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else if selfPlayMode {
                    triggerAnchorStepOffFall(returnToPerch: false, lostWindowID: nil)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else {
                    windowAnchor.detach()
                }
            case .lostInvalid, .lostOccluded, .lostDetached:
                // Only exclude the original window when occluded/invalid; .lostDetached lets moved window catch the cat
                let excludeWinID: CGWindowID? = (anchorRes.status == .lostDetached) ? nil : windowAnchor.windowID
                if perchTravelMode == 3 {
                    perchTravelMode = 0
                    perchTravelTargetWindow = false
                    perchPortalOpen = 0
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    triggerAnchorStepOffFall(returnToPerch: !perchTravelToSelfPlay, lostWindowID: excludeWinID)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else if perchPhase == 1 || perchPhase == 3 {
                    windowAnchor.detach()
                    let fallbackDockWork = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? work
                    lockedWorkArea = fallbackDockWork
                    work = fallbackDockWork
                    perchX = pickOrganicPerchX(
                        minX: fallbackDockWork.minX + catHalfW + 40 * scale,
                        maxX: fallbackDockWork.maxX - catHalfW - 40 * scale
                    )
                    perchY = fallbackDockWork.minY + 34 * scale
                } else if perchPhase == 2 {
                    triggerAnchorStepOffFall(returnToPerch: true, lostWindowID: excludeWinID)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else if selfPlayMode {
                    triggerAnchorStepOffFall(returnToPerch: false, lostWindowID: excludeWinID)
                    work = lockedWorkArea ?? work
                    handledAnchorFall = true
                } else {
                    windowAnchor.detach()
                }
            case .none:
                break
            }
        }

        // Second-order damped overshoot spring for liquid cat pancake squeeze & "duang!" rebound
        if !windowAnchor.hasAnchor || (perchPhase != 2 && !selfPlayMode) || crushPhase != 0 {
            squeezeTarget = 0
            if !windowAnchor.hasAnchor {
                anchorHopY = 0
                anchorHopVy = 0
                prevAnchorWinUpSpeed = 0
            }
        }
        let sqForce = 210.0 * (squeezeTarget - squeezeVisual) - 16.5 * squeezeVel
        squeezeVel += sqForce * dt
        squeezeVisual = max(-0.22, min(1.05, squeezeVisual + squeezeVel * dt))
        if abs(squeezeTarget) < 0.002 && abs(squeezeVisual) < 0.002 && abs(squeezeVel) < 0.01 {
            squeezeVisual = 0
            squeezeVel = 0
        }
        if squeezeTarget > 0.08 || squeezeVisual > 0.08 {
            panel?.ignoresMouseEvents = true
        }

        // Snapshot post-anchor position so gentle window dragging never consumes stamina or spins walkPhase
        let prevCatX = catX, prevCatY = catY

        if carryPhase == 0 && shooPhase == 0 && flingPhase == 0 && crushPhase == 0 && !handledAnchorFall {
            if sustainedTypingTimer >= sustainedTypingPerchThreshold
                && perchEnabled && perchPhase == 0 && !selfPlayMode
                && !isExhausted && state != .sleep && state != .lieDown && state != .spinAndFall {
                sustainedTypingTimer = 0
                overrideDuration = 0
                imeAvoidActive = false
                imeAvoidHoldTimer = 0
                imeAvoidIsFallback = false
                isChasing = false
                settlingCircle = false
                pouncePhase = 0
                pounceArcLift = 0
                skidPhase = 0
                let (px, py, winID, winRect) = findWindowPerchTarget(work: work)
                perchX = px
                perchY = py
                if let winID = winID, let winRect = winRect {
                    windowAnchor.attach(windowID: winID, rect: winRect, initialCatX: px, scale: scale, workArea: work)
                } else {
                    windowAnchor.detach()
                }
                lockedWorkArea = work
                perchSitTimer = 0
                perchRestBudget = rollPerchRestBudget()
                perchNapBudget = rollPerchNapBudget()
                perchWalkSpeed = rollRange(125, 185)
                perchTeaseWake = 0
                perchYawDeg = (targetX >= perchX) ? 38 : -38
                beginPerchTravel(toSelfPlay: false)
            } else {
                updateImeAvoidance(work: work)
            }
        }

        if handledAnchorFall {
            // Transitioned into step-off gravity fall, window fling, or crush on this frame; skip movement branches until next tick
        } else if crushPhase != 0 {
            catVx = 0
            catVy = 0
            crushTimer += dt
            panel?.ignoresMouseEvents = true
            let cWork = crushWorkArea.isEmpty ? work : crushWorkArea
            switch crushPhase {
            case 1:
                // Beat 1 (0 ~ 0.25s): Tom-&-Jerry spread-eagle 2D paper freeze
                if crushTimer >= 0.25 {
                    crushPhase = 2
                    crushTimer = 0
                    crushBoomX = catX
                    crushBoomY = catY
                }
            case 2:
                // Beat 2 (0 ~ 0.62s): wide sine paper flutter & thin-edge flip fall (AppKit y-up downward)
                let u = min(1.0, crushTimer / 0.62)
                catX = max(cWork.minX + catHalfW, min(cWork.maxX - catHalfW, crushBoomX + sin(u * .pi * 2.5) * 34 * scale))
                catY = max(cWork.minY + 34 * scale, crushBoomY - u * 125 * scale)
                if crushTimer >= 0.62 {
                    crushBoomX = catX
                    crushBoomY = catY
                    crushPhase = 3
                    crushTimer = 0
                }
            case 3:
                // Beat 3 (0 ~ 0.45s): cream cloud puffs + sparkle stars + soft cream GAME OVER pill
                catX = crushBoomX
                catY = crushBoomY
                if crushTimer >= 0.45 {
                    crushPhase = 4
                    crushTimer = 0
                    // Pre-position to bottom-right Dock shelf during dramatic pause
                    catX = max(cWork.minX + catHalfW + 18 * scale, cWork.maxX - 95 * scale)
                    catY = cWork.minY + 34 * scale
                    state = .idle
                    stateTime = 0
                }
            default:
                // Beat 4 (0 ~ 0.45s pause + 0.45 ~ 1.10s angel-halo revive pop)
                catX = max(cWork.minX + catHalfW + 18 * scale, cWork.maxX - 95 * scale)
                catY = cWork.minY + 34 * scale
                if crushTimer >= 0.45 && haloTimer <= 0 && crushTimer < 0.60 {
                    haloTimer = 1.65
                }
                if crushTimer >= 1.10 {
                    crushPhase = 0
                    crushTimer = 0
                    crushWorkArea = .zero
                    lockedWorkArea = nil
                    isChasing = false
                    state = .idle
                    stateTime = 0
                }
            }
        } else if carrySnapSettling {
            carrySnapSettleTimer += dt
            let u = max(0, min(1, carrySnapSettleTimer / 0.12))
            let inv = 1 - u
            let ease = 1 - inv * inv * inv
            catX = carrySnapStartX + (carrySnapX - carrySnapStartX) * ease
            catY = carrySnapStartY + (carrySnapY - carrySnapStartY) * ease
            catVx = 0; catVy = 0
            carrySwing *= exp(-18 * dt)
            state = .falling
            if u >= 1 {
                carrySnapSettling = false
                let targetWinID = carrySnapWindowID
                carrySnapWindowID = nil
                if let winID = targetWinID {
                    let ownPid = ProcessInfo.processInfo.processIdentifier
                    let primaryH = primaryScreenHeight()
                    let visible = WindowAnchorTracker.queryVisibleWindows(ownPid: ownPid, primaryHeight: primaryH)
                    var occluders: [VisibleWindowInfo] = []
                    var foundWin: VisibleWindowInfo? = nil
                    for w in visible {
                        if w.id == winID { foundWin = w; break }
                        occluders.append(w)
                    }
                    if let w = foundWin, w.cocoaRect.width >= 220, w.cocoaRect.height >= 120 {
                        let wWork = screenContainingOrNearest(NSPoint(x: carrySnapX, y: w.cocoaRect.maxY))?.visibleFrame ?? carrySnapWorkArea
                        let (minX, maxX) = WindowAnchorTracker.computeHorizontalBounds(rect: w.cocoaRect, workArea: wWork, scale: scale)
                        let snapX = max(minX, min(maxX, carrySnapX))
                        let ledgeY = w.cocoaRect.maxY + 16 * scale
                        let headroomOk = w.cocoaRect.maxY <= wWork.maxY - (58 * scale + 6) && w.cocoaRect.maxY >= wWork.minY + 54 * scale
                        let notOccluded = !WindowAnchorTracker.isTopEdgeStripOccluded(catX: snapX, cocoaTop: w.cocoaRect.maxY, footHalfW: 24 * scale, occluders: occluders)
                        if maxX > minX + 12 && headroomOk && notOccluded {
                            catX = snapX
                            catY = ledgeY
                            landSquash = 0.38
                            landPauseTimer = 0.25
                            moodIgnoreTimer = 0.25
                            enterSelfPlayMode(landX: snapX, landY: ledgeY, work: wWork, windowID: w.id, windowRect: w.cocoaRect)
                        } else {
                            triggerAnchorStepOffFall(returnToPerch: false, lostWindowID: winID)
                        }
                    } else {
                        triggerAnchorStepOffFall(returnToPerch: false, lostWindowID: winID)
                    }
                } else {
                    triggerAnchorStepOffFall(returnToPerch: false, lostWindowID: nil)
                }
            }
        } else if perchTravelMode != 0 {
            let easeOutBack: (CGFloat) -> CGFloat = { t in
                let x = max(0, min(1, t))
                let c1: CGFloat = 1.70158
                let c3 = c1 + 1
                let d = x - 1
                return 1 + c3 * d * d * d + c1 * d * d
            }
            perchTravelTimer += dt
            let u = max(0, min(1, perchTravelTimer / max(0.1, perchTravelDuration)))
            catVx = 0; catVy = 0

            if perchTravelMode == 1 {
                // Near-distance nimble feline parabolic hop (AppKit y-up positive arc)
                let ease = u * u * (3 - 2 * u)
                let travelDist = hypot(perchX - perchStartX, perchY - perchStartY)
                let hopArcH = max(26 * scale, min(68 * scale, 26 * scale + travelDist * 0.14))
                catX = perchStartX + (perchX - perchStartX) * ease
                let baseY = perchStartY + (perchY - perchStartY) * ease
                let arcY = 4 * u * (1 - u) * hopArcH
                catY = min(work.maxY - catTop, baseY + arcY)
                let dx = perchX - perchStartX
                let dy = perchY - perchStartY
                if hypot(dx, dy) > 4 {
                    targetYawDeg = atan2(dx, -dy) * 180 / .pi
                    if abs(dx) > 6 { facingX = (dx >= 0) ? 1 : -1 }
                }
                state = .pounceLeap
                stateTime = u * 0.42
                if u >= 1 {
                    catX = perchX
                    catY = perchY
                    perchTravelMode = 0
                    perchTravelTargetWindow = false
                    perchPortalOpen = 0
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    landSquash = 0.42
                    if perchTravelToSelfPlay {
                        perchTravelToSelfPlay = false
                        enterSelfPlayMode(landX: catX, landY: catY, work: work, windowID: nil, windowRect: nil)
                    } else {
                        perchPhase = 2
                        perchSitTimer = 0
                        perchRestBudget = rollPerchRestBudget()
                        perchNapBudget = rollPerchNapBudget()
                        perchTeaseWake = 0
                        perchYawDeg = (targetX >= perchX) ? 38 : -38
                        targetYawDeg = perchYawDeg
                        state = .windowPeek
                        stateTime = 0
                    }
                }
            } else if perchTravelMode == 2 {
                // Far-distance spatial cat portal: Dive-In
                catX = perchStartX
                catY = perchStartY
                targetYawDeg = 0
                if u < 0.22 {
                    perchPortalOpen = max(0, easeOutBack(u / 0.22))
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    state = .pounceCrouch
                } else if u < 0.80 {
                    let sinkP = (u - 0.22) / 0.58
                    let sinkEase = sinkP * sinkP * (2.2 - 1.2 * sinkP)
                    perchPortalOpen = 1.0
                    perchPortalCatSink = sinkEase * 76 * scale
                    perchPortalCatVisible = true
                    state = .pounceLeap
                } else {
                    let closeP = (u - 0.80) / 0.20
                    perchPortalOpen = max(0, 1.0 - closeP * closeP)
                    perchPortalCatSink = 76 * scale
                    perchPortalCatVisible = false
                    state = .pounceLeap
                }
                if u >= 1 {
                    // Real-time exit validation before emerging so the cat never spawns in mid-air
                    if perchTravelTargetWindow {
                        var exitValid = false
                        if windowAnchor.hasAnchor {
                            let fallbackWork = work
                            let exitRes = windowAnchor.update(
                                dt: dt,
                                currentCatX: perchX,
                                scale: scale,
                                ownPid: ProcessInfo.processInfo.processIdentifier,
                                primaryHeight: primaryScreenHeight(),
                                screenWorkAreaForPoint: { [weak self] pt in
                                    return self?.screenContainingOrNearest(pt)?.visibleFrame ?? fallbackWork
                                }
                            )
                            if exitRes.status == .valid && exitRes.squeezeRatio <= 0.15 {
                                perchX = exitRes.targetX
                                perchY = exitRes.targetY
                                lockedWorkArea = exitRes.workArea
                                work = exitRes.workArea
                                exitValid = true
                            }
                        }
                        if !exitValid {
                            windowAnchor.detach()
                            perchTravelTargetWindow = false
                            let dockWork = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? work
                            lockedWorkArea = dockWork
                            work = dockWork
                            perchX = pickOrganicPerchX(
                                minX: dockWork.minX + catHalfW + 40 * scale,
                                maxX: dockWork.maxX - catHalfW - 40 * scale
                            )
                            perchY = dockWork.minY + 34 * scale
                        }
                    }
                    catX = perchX
                    catY = perchY
                    perchTravelMode = 3
                    perchTravelTimer = 0
                    perchTravelDuration = 0.42
                    perchPortalOpen = 0
                    perchPortalCatSink = 76 * scale
                    perchPortalCatVisible = false
                    perchYawDeg = (targetX >= perchX) ? 38 : -38
                    targetYawDeg = perchYawDeg
                    state = .wakeUp
                    stateTime = 0
                }
            } else {
                // Far-distance spatial cat portal: Pop-Out
                catX = perchX
                catY = perchY
                targetYawDeg = perchYawDeg
                if u < 0.20 {
                    perchPortalOpen = max(0, easeOutBack(u / 0.20))
                    perchPortalCatSink = 76 * scale
                    perchPortalCatVisible = false
                    state = .wakeUp
                } else if u < 0.78 {
                    let riseP = (u - 0.20) / 0.58
                    let riseEase = easeOutBack(riseP)
                    perchPortalOpen = 1.0
                    perchPortalCatSink = max(-10 * scale, (1.0 - riseEase) * 76 * scale)
                    perchPortalCatVisible = true
                    state = (riseP < 0.65) ? .pounceLeap : .wakeUp
                } else {
                    let closeP = (u - 0.78) / 0.22
                    if perchPortalCatSink > 0.1 {
                        landSquash = 0.45
                    }
                    perchPortalOpen = max(0, 1.0 - closeP * closeP)
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    state = .windowPeek
                }
                if u >= 1 {
                    perchTravelMode = 0
                    perchTravelTargetWindow = false
                    perchPortalOpen = 0
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    landSquash = max(landSquash, 0.35)
                    if perchTravelToSelfPlay {
                        perchTravelToSelfPlay = false
                        enterSelfPlayMode(landX: catX, landY: catY, work: work, windowID: nil, windowRect: nil)
                    } else {
                        perchPhase = 2
                        perchSitTimer = 0
                        perchRestBudget = rollPerchRestBudget()
                        perchNapBudget = rollPerchNapBudget()
                        perchTeaseWake = 0
                        perchYawDeg = (targetX >= perchX) ? 38 : -38
                        targetYawDeg = perchYawDeg
                        state = .windowPeek
                        stateTime = 0
                    }
                }
            }
        } else if flingPhase != 0 {
            let fWork = flingWorkArea.isEmpty ? work : flingWorkArea
            let fMinX = fWork.minX + catHalfW
            let fMaxX = max(fMinX, fWork.maxX - catHalfW)
            let floorY = fWork.minY + 34 * scale
            let fMaxY = max(floorY, fWork.maxY - catTop)
            let cursorVisX = targetX + 10
            let cursorVisY = targetY - 12
            let minSafeDist: CGFloat = 35 * scale + 19 + 10

            switch flingPhase {
            case 1:
                // Airborne parabola in AppKit y-up (gravity is negative Y)
                catVy -= 2100 * scale * dt
                catVx *= exp(-0.55 * dt)
                catX += catVx * dt
                catY += catVy * dt
                if catX < fMinX {
                    catX = fMinX
                    catVx = abs(catVx) * 0.45
                } else if catX > fMaxX {
                    catX = fMaxX
                    catVx = -abs(catVx) * 0.45
                }
                if catY > fMaxY {
                    catY = fMaxY
                    catVy = -abs(catVy) * 0.35
                }
                if abs(catVx) > 25 { facingX = (catVx >= 0) ? 1 : -1 }
                targetYawDeg = max(-85, min(85, catVx * 0.14))
                state = .flingAirborne

                if catY <= floorY && catVy <= 0 {
                    catY = floorY
                    catVx = 0
                    catVy = 0
                    landSquash = 0.95
                    flingPhase = 2
                    flingTimer = 0.22
                    state = .flingLandCrouch
                    stateTime = 0
                }

            case 2:
                // Landing crouch & puffed angry stare
                catVx = 0; catVy = 0
                let toX = cursorVisX - catX
                let toY = cursorVisY - (catY + 2 * scale)
                if hypot(toX, toY) > 4 {
                    targetYawDeg = atan2(toX, -toY) * 180 / .pi
                    if abs(toX) > 12 { facingX = (toX >= 0) ? 1 : -1 }
                }
                state = .flingLandCrouch
                flingTimer -= dt
                if flingTimer <= 0 {
                    if !fWork.contains(NSPoint(x: targetX, y: targetY)) {
                        flingPhase = 6
                        flingTimer = 0.26
                        state = .flingLandCrouch
                        stateTime = 0
                    } else {
                        flingPhase = 3
                        flingTimer = 2.0
                        state = .flingAngryDash
                        stateTime = 0
                    }
                }

            case 3:
                // Explosive airplane-ear angry dash toward cursor visual center
                flingTimer -= dt
                if !fWork.contains(NSPoint(x: targetX, y: targetY)) || flingTimer <= 0 {
                    catVx = 0; catVy = 0
                    flingPhase = 6
                    flingTimer = 0.26
                    state = .flingLandCrouch
                    stateTime = 0
                } else {
                    let dx = cursorVisX - catX
                    let dy = cursorVisY - (catY + 2 * scale)
                    let dist = hypot(dx, dy)
                    if dist <= minSafeDist + 6 * scale {
                        catVx = 0; catVy = 0
                        flingBiteYawDeg = (dist > 1) ? (atan2(dx, -dy) * 180 / .pi) : targetYawDeg
                        targetYawDeg = flingBiteYawDeg
                        if abs(dx) > 6 { facingX = (dx >= 0) ? 1 : -1 }
                        flingPhase = 4
                        flingTimer = 0.42
                        state = .flingBite
                        stateTime = 0
                        if soundEnabled {
                            CatSound.shared.playMeow(volumeScalar: 0.78, customWavURL: customSkin?.customMeowWavURL)
                        }
                    } else {
                        let dashSpeed = max(680, min(1180, 680 + dist * 2.4)) * scale
                        catVx = (dx / dist) * dashSpeed
                        catVy = (dy / dist) * dashSpeed
                        catX = max(fMinX, min(fMaxX, catX + catVx * dt))
                        catY = max(floorY, min(fMaxY, catY + catVy * dt))
                        targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                        if abs(catVx) > 20 { facingX = (catVx >= 0) ? 1 : -1 }
                        state = .flingAngryDash
                    }
                }

            case 4:
                // Bite chomp with angry head shake at cursor outer margin (never hijacks cursor)
                catVx = 0; catVy = 0
                targetYawDeg = flingBiteYawDeg
                state = .flingBite
                flingTimer -= dt
                if flingTimer <= 0 {
                    let (rx, ry) = computeFlingRetreatPoint(
                        cursorVisX: cursorVisX,
                        cursorVisY: cursorVisY,
                        minSafeDist: minSafeDist,
                        fMinX: fMinX,
                        fMaxX: fMaxX,
                        floorY: floorY,
                        fMaxY: fMaxY
                    )
                    flingRetreatX = rx
                    flingRetreatY = ry
                    flingRetreatRetries = 0
                    flingPhase = 5
                    flingTimer = 0.44
                    state = .walk
                    stateTime = 0
                }

            case 5:
                // Sassy brisk retreat while side-eyeing the cursor
                flingTimer -= dt
                let rx = flingRetreatX - catX
                let ry = flingRetreatY - catY
                let rDist = hypot(rx, ry)
                let lookX = cursorVisX - catX
                let lookY = cursorVisY - (catY + 2 * scale)
                if hypot(lookX, lookY) > 4 {
                    targetYawDeg = atan2(lookX, -lookY) * 180 / .pi
                    if abs(lookX) > 10 { facingX = (lookX >= 0) ? 1 : -1 }
                }
                if rDist <= 8 * scale || flingTimer <= 0 {
                    let liveDist = hypot(catX - cursorVisX, (catY + 2 * scale) - cursorVisY)
                    if liveDist < minSafeDist + 16 * scale && flingRetreatRetries < 2 {
                        flingRetreatRetries += 1
                        let (nrx, nry) = computeFlingRetreatPoint(
                            cursorVisX: cursorVisX,
                            cursorVisY: cursorVisY,
                            minSafeDist: minSafeDist,
                            fMinX: fMinX,
                            fMaxX: fMaxX,
                            floorY: floorY,
                            fMaxY: fMaxY
                        )
                        flingRetreatX = nrx
                        flingRetreatY = nry
                        flingTimer = 0.28
                        state = .walk
                    } else {
                        if liveDist < minSafeDist + 16 * scale {
                            flingPostPassThrough = true
                            panel?.ignoresMouseEvents = true
                        }
                        flingPhase = 0
                        flingTimer = 0
                        flingRetreatRetries = 0
                        lockedWorkArea = nil
                        catVx = 0; catVy = 0
                        isChasing = false
                        state = .idle
                        stateTime = 0
                    }
                } else {
                    let spd = min(340 * scale, max(160 * scale, rDist * 3.8))
                    catVx = (rx / rDist) * spd
                    catVy = (ry / rDist) * spd
                    catX = max(fMinX, min(fMaxX, catX + catVx * dt))
                    catY = max(floorY, min(fMaxY, catY + catVy * dt))
                    state = .walk
                }

            default:
                // Stage 6: short huff pause before returning control
                catVx = 0; catVy = 0
                state = .flingLandCrouch
                flingTimer -= dt
                if flingTimer <= 0 {
                    flingPhase = 0
                    flingTimer = 0
                    lockedWorkArea = nil
                    isChasing = false
                    state = .idle
                    stateTime = 0
                }
            }
        } else if carryPhase != 0 {
            headSquash *= exp(-18 * dt)
            if carryPhase == 1 {
                let unionVisible = unionVisibleScreensFrame(fallback: work)
                let carryWork = screenContainingOrNearest(NSPoint(x: targetX, y: targetY))?.visibleFrame ?? work
                let holdGoalX = max(unionVisible.minX + catHalfW, min(unionVisible.maxX - catHalfW, targetX))
                let holdGoalY = max(carryWork.minY + catBottom, min(carryWork.maxY - catTop, targetY - 30 * scale))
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

                // Live magnetic window-ledge hover check (zero extra windows)
                let snapFallbackWork = work
                if let hit = WindowAnchorTracker.findMagneticCarryLedge(
                    catX: catX,
                    catY: catY,
                    scale: scale,
                    ownPid: ProcessInfo.processInfo.processIdentifier,
                    primaryHeight: primaryScreenHeight(),
                    screenWorkAreaForPoint: { [weak self] pt in
                        return self?.screenContainingOrNearest(pt)?.visibleFrame ?? snapFallbackWork
                    }
                ) {
                    carrySnapActive = true
                    carrySnapWindowID = hit.windowID
                    carrySnapRect = hit.rect
                    carrySnapX = hit.snapX
                    carrySnapY = hit.ledgeY
                    carrySnapWorkArea = hit.workArea
                } else {
                    carrySnapActive = false
                    carrySnapWindowID = nil
                }

                if !leftDown {
                    if carrySnapActive, carrySnapWindowID != nil {
                        carrySnapActive = false
                        carrySnapSettling = true
                        carrySnapSettleTimer = 0
                        carrySnapStartX = catX
                        carrySnapStartY = catY
                        carryPhase = 0
                        carrySwing = 0
                        carrySwingVel = 0
                        catVx = 0
                        catVy = 0
                        lockedWorkArea = carrySnapWorkArea
                        panel?.ignoresMouseEvents = true
                        state = .falling
                        stateTime = 0
                    } else {
                        carrySnapActive = false
                        carrySnapWindowID = nil
                        let dropWork = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? work
                        lockedWorkArea = dropWork
                        fallReturnToPerch = false
                        fallExcludeWindowID = nil
                        carryPhase = 2
                        fallBounceCount = 0
                        fallPeakY = catY
                        fallMaxDropHeight = 0
                        fallSkipHighDropAnger = false
                        panel?.ignoresMouseEvents = true
                        state = .falling; stateTime = 0
                        let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
                            x: catX,
                            y: catY,
                            work: dropWork,
                            scale: scale,
                            ownPid: ProcessInfo.processInfo.processIdentifier,
                            primaryHeight: primaryScreenHeight(),
                            excludeWindowID: nil
                        )
                        fallLandY = ly; fallSurfaceY = ly; fallLandWindowID = winID; fallLandWindowRect = winRect
                    }
                }
            } else {
                // Preserve pre-step Y for swept ledge detection so fast drops never tunnel through window tops
                let fallPrevY = catY
                catVy -= 2150 * scale * dt
                catVx *= exp(-1.6 * dt)
                catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                catY += catVy * dt
                if catY > work.maxY - catTop {
                    catY = work.maxY - catTop
                    if catVy > 0 { catVy = 0 }
                }
                fallPeakY = max(fallPeakY, catY)
                carrySwing *= exp(-8 * dt)
                targetYawDeg = max(-20, min(20, catVx * 0.04))
                state = .falling

                // Re-probe every frame during free fall and bounces using fallPrevY (anti-tunneling)
                let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
                    x: catX,
                    y: fallPrevY,
                    work: work,
                    scale: scale,
                    ownPid: ProcessInfo.processInfo.processIdentifier,
                    primaryHeight: primaryScreenHeight(),
                    excludeWindowID: fallExcludeWindowID
                )
                fallLandY = ly
                fallLandWindowID = winID
                fallLandWindowRect = winRect
                if fallBounceCount >= 1 {
                    if fallLandY < fallSurfaceY - 18 * scale {
                        fallBounceCount = 0
                        fallPeakY = catY
                        fallMaxDropHeight = 0
                    } else {
                        fallSurfaceY = fallLandY
                    }
                }

                if catY <= fallLandY && catVy <= 0 {
                    catY = fallLandY
                    let dropHeight = max(0, fallPeakY - fallLandY)
                    if fallBounceCount == 0 {
                        fallMaxDropHeight = dropHeight
                    }
                    if fallBounceCount == 0 && !fallSkipHighDropAnger && dropHeight > work.height * 0.5 && flingCooldown <= 0 {
                        // High drop (> half screen): land flat and trigger angry huff or retaliation, reusing flingPhase
                        catVx = 0
                        catVy = 0
                        landSquash = 1.0
                        carryPhase = 0
                        fallBounceCount = 0
                        fallPeakY = 0
                        carrySwing = 0
                        carrySwingVel = 0
                        fallLandWindowID = nil
                        fallLandWindowRect = nil
                        fallReturnToPerch = false
                        fallExcludeWindowID = nil
                        windowAnchor.detach()
                        perchPhase = 0
                        selfPlayMode = false
                        isChasing = false
                        settlingCircle = false
                        imeAvoidActive = false
                        imeAvoidHoldTimer = 0
                        imeAvoidIsFallback = false
                        overrideDuration = 0
                        scruffPending = false
                        pressOwnedByCat = false
                        flingCooldown = WindowAnchorTracker.flingCooldownSeconds
                        flingWorkArea = work
                        lockedWorkArea = work
                        flingRetreatRetries = 0
                        panel?.ignoresMouseEvents = true
                        if timeSinceLastKey < 1.2 && mouseSpeedSmooth < 60 {
                            // Actively typing: huff in place without interrupting the cursor
                            flingPhase = 6
                            flingTimer = 0.60
                        } else {
                            flingPhase = 2
                            flingTimer = 0.24
                        }
                        state = .flingLandCrouch
                        stateTime = 0
                    } else {
                        let impactSpeed = -catVy
                        var didLand = false
                        var finalSquash: CGFloat = 0.68

                        if fallMaxDropHeight < 50 * scale || (fallBounceCount == 0 && impactSpeed < 240 * scale) {
                            // Tiny drop: soft settle with no bounce
                            finalSquash = max(0.22, min(0.45, 0.22 + (fallMaxDropHeight / max(1, 50 * scale)) * 0.23))
                            didLand = true
                        } else if fallMaxDropHeight <= 200 * scale {
                            // Medium drop: 1 springy hop
                            let tMed = max(0, min(1, (fallMaxDropHeight - 50 * scale) / max(1, 150 * scale)))
                            if fallBounceCount == 0 {
                                catVy = (135 + tMed * 165) * scale
                                catVx *= 0.62
                                landSquash = 0.45 + tMed * 0.33
                                fallBounceCount = 2
                                fallPeakY = catY
                                fallSurfaceY = fallLandY
                            } else {
                                finalSquash = 0.36 + tMed * 0.20
                                didLand = true
                            }
                        } else {
                            // Big drop: juicy squash + 2 decaying bounces using full fallMaxDropHeight
                            let tBig = max(0, min(1, (fallMaxDropHeight - 200 * scale) / max(1, 260 * scale)))
                            if fallBounceCount == 0 {
                                landSquash = 0.78 + tBig * 0.22
                                catVy = max(240 * scale, min(500 * scale, impactSpeed * 0.40))
                                catVx *= 0.62
                                fallBounceCount = 1
                                fallPeakY = catY
                                fallSurfaceY = fallLandY
                            } else if fallBounceCount == 1 && impactSpeed > 150 * scale {
                                catVy = max(120 * scale, min(220 * scale, impactSpeed * 0.32))
                                catVx *= 0.50
                                landSquash = 0.56
                                fallBounceCount = 2
                                fallPeakY = catY
                                fallSurfaceY = fallLandY
                            } else {
                                finalSquash = 0.68
                                didLand = true
                            }
                        }

                        if didLand {
                            catVx = 0; catVy = 0
                            carryPhase = 0; fallBounceCount = 0; fallPeakY = 0; fallMaxDropHeight = 0; fallSkipHighDropAnger = false; carrySwing = 0; carrySwingVel = 0
                            landSquash = finalSquash
                            let landWinID = fallLandWindowID
                            let landWinRect = fallLandWindowRect
                            fallLandWindowID = nil
                            fallLandWindowRect = nil
                            if landWinID != nil {
                                // Short pause on window ledges so users can repeatedly bounce the cat
                                landPauseTimer = 0.32
                                moodIgnoreTimer = 0.35
                            } else {
                                landPauseTimer = 2.2
                                moodIgnoreTimer = 2.4
                            }
                            idleSeconds = 0; isChasing = false; chasePendingTime = 0
                            if fallReturnToPerch {
                                fallReturnToPerch = false
                                fallExcludeWindowID = nil
                                perchPhase = 2
                                perchX = catX
                                perchY = fallLandY
                                perchSitTimer = 0
                                perchRestBudget = rollPerchRestBudget()
                                perchNapBudget = rollPerchNapBudget()
                                perchTeaseWake = 0
                                perchYawDeg = (targetX >= perchX) ? 38 : -38
                                targetYawDeg = perchYawDeg
                                state = .windowPeek
                                stateTime = 0
                                if let winID = landWinID, let winRect = landWinRect {
                                    windowAnchor.attach(windowID: winID, rect: winRect, initialCatX: catX, scale: scale, workArea: work)
                                } else {
                                    windowAnchor.detach()
                                }
                            } else {
                                fallExcludeWindowID = nil
                                enterSelfPlayMode(landX: catX, landY: fallLandY, work: work, windowID: landWinID, windowRect: landWinRect)
                            }
                        }
                    }
                }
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

                if isCursorInPetZone(targetX, targetY) && moveDelta > 1.1 && moveDelta < 75 * scale && shooCooldown <= 0 {
                    petRubAccum += moveDelta
                    if petRubAccum >= 46 * scale {
                        recallFromCorner(withPurr: true)
                    }
                } else {
                    petRubAccum = max(0, petRubAccum - dt * 110 * scale)
                }
            }
        } else if selfPlayMode {
            let onSelfCat = isCursorInPetZone(targetX, targetY)
            if onSelfCat && moveDelta > 0.6 {
                headSquash = min(1.0, headSquash + dt * 3.8)
            } else {
                headSquash = max(0, headSquash - dt * 2.8)
            }

            // Explicit recall only: passing cursor nearby never breaks solo standby.
            // User can click the cat, rub gently directly on the cat to coax it back, or use menu/settings.
            if landPauseTimer <= 0 && onSelfCat && moveDelta > 1.1 && moveDelta < 75 * scale && !leftDown {
                selfPlayWakeAccum += moveDelta
                if selfPlayWakeAccum >= 46 * scale {
                    exitSelfPlayMode(withMeow: true)
                }
            } else {
                selfPlayWakeAccum = max(0, selfPlayWakeAccum - dt * 110 * scale)
            }

            if selfPlayMode {
                let ySnap = 1 - exp(-10 * dt)
                if anchorHopY > 0 {
                    catY = selfPlayHomeY + anchorHopY
                } else {
                    catY += (selfPlayHomeY - catY) * ySnap
                }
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
                        if windowAnchor.hasAnchor { windowAnchor.syncOffsetFromCatX(catX) }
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
        } else if imeAvoidActive && perchPhase == 0 && !selfPlayMode && landPauseTimer <= 0 {
            let idx = imeAvoidTargetX - catX
            let idy = imeAvoidTargetY - catY
            let iDist = hypot(idx, idy)
            if iDist > 2.0 {
                let aIme = 1 - exp(-11 * dt)
                let step = min(iDist * aIme, 420 * scale * dt)
                catX += (idx / iDist) * step
                catY += (idy / iDist) * step
            }
            catVx *= exp(-14 * dt)
            catVy *= exp(-14 * dt)
            if abs(catVx) < 4 { catVx = 0 }
            if abs(catVy) < 4 { catVy = 0 }
            if let caret = caretTracker.tryGetCaret() {
                targetYawDeg = max(-24, min(24, (caret.x - catX) * 0.25))
            } else {
                targetYawDeg = 12
            }
        } else {
            // === YARN-BALL PLAY PHYSICS (Treat mouse pointer as a yarn ball!) ===
            // Cursor visual center (macOS y-up: tip is top-left, arrow extends right and down -> +10, -12)
            let cursorVisX = targetX + 10
            let cursorVisY = targetY - 12
            let catVisY = catY + 2 * scale
            let fromMouseX = catX - cursorVisX
            let fromMouseY = catVisY - cursorVisY
            let distToMouse = hypot(fromMouseX, fromMouseY)
            let minSafeDist: CGFloat = 35 * scale + 19 + 10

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

            let playRadius: CGFloat = (followMode == .instantLock)
                ? (minSafeDist + 4)
                : max(minSafeDist, (leftDown && dragAccumDist > 12) ? (56 * scale) : (basePlayRadius * scale))
            let startChaseDist: CGFloat = (followMode == .instantLock)
                ? (minSafeDist + 14)
                : ((followMode == .snappy) ? (playRadius + 28 * scale) : (playRadius + chaseBuffer * scale))
            let stopChaseDist: CGFloat = (followMode == .instantLock) ? (minSafeDist + 6) : (playRadius + 10 * scale)
            let petZone: CGFloat = 24 * scale + 14
            let pounceMin: CGFloat = 95 * scale
            let pounceMax: CGFloat = 580 * scale

            let inPounceRing = !isExhausted && (!isChasing || (followMode == .instantLock && chaseRunTime < 0.55)) && skidPhase == 0 && perchPhase == 0 && pounceCooldown <= 0
                && moodIgnoreTimer <= 0 && !(leftDown && dragAccumDist > 12) && overrideDuration <= 0
                && state != .sleep && state != .lieDown && state != .spinAndFall
                && distToMouse >= pounceMin && distToMouse <= pounceMax
            var activePounceTease = false
            if inPounceRing && moveDelta > 1.2 && mouseSpeedSmooth < 1250 {
                pounceTeaseAccum += dt
                let revDot = frameDx * lastTeaseDx + frameDy * lastTeaseDy
                if revDot < -2.0 { pounceTeaseAccum += 0.24 }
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
            if restingOrSleeping || skidPhase != 0 {
                isChasing = false
                chasePendingTime = 0
            } else if followMode == .instantLock && !activePounceTease && mouseSpeedSmooth > 18 && distToMouse > minSafeDist + 2 {
                // Keep smoothly tracking while cursor is still moving (no sawtooth stop/start)
                isChasing = true
                chasePendingTime = 0
                moodIgnoreTimer = 0
            } else if pouncePhase == 0 && !activePounceTease && distToMouse > startChaseDist {
                if followMode == .instantLock {
                    isChasing = true
                    chasePendingTime = 0
                    moodIgnoreTimer = 0
                } else if followMode == .snappy || personality == .clingy {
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
                if followMode != .instantLock || mouseSpeedSmooth <= 35 {
                    isChasing = false
                    chasePendingTime = 0
                }
            } else if !isChasing {
                chasePendingTime = max(0, chasePendingTime - dt * 2.5)
            }

            let cursorOnCat = !isChasing && isCursorInPetZone(targetX, targetY)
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
            if cursorOnCat && !catBusyMoving && state != .spinAndFall && state != .meow {
                petHoverTime += dt
                if !(personality == .aloof && aloofRejectPet) {
                    targetHeadSquash = (moveDelta > 1.0 && moveDelta < 45 * scale) ? 0.95 : 0.48
                }
                if moveDelta > 1.1 && moveDelta < 45 * scale {
                    sustainedTypingTimer = 0
                    petRubAccum += moveDelta
                    if personality == .aloof && aloofRejectPet && aloofDodgeCooldown <= 0 {
                        if petRubAccum >= 22 * scale {
                            petRubAccum = 0
                            petHoverTime = 0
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
                        let petTimeNeeded: CGFloat = (personality == .clingy) ? 0.90 : (personality == .lazy) ? 1.15 : (personality == .aloof) ? 1.65 : 1.30
                        let rubNeeded: CGFloat = (personality == .clingy) ? 140 : (personality == .lazy) ? 175 : (personality == .aloof) ? 270 : 220
                        let mult: CGFloat = (state == .purr) ? 0.5 : 1.0
                        if petHoverTime >= petTimeNeeded * mult && petRubAccum >= rubNeeded * mult * scale {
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
                petHoverTime = max(0, petHoverTime - dt * 2.5)
                petRubAccum = max(0, petRubAccum - dt * 140 * scale)
            }
            let sqBlend = 1 - exp(-(targetHeadSquash > headSquash ? 18 : 12) * dt)
            headSquash += (targetHeadSquash - headSquash) * sqBlend
            if headSquash < 0.005 { headSquash = 0 }

            let teaseThreshold: CGFloat = (personality == .chaotic) ? 0.35 : (personality == .curious) ? 0.48 : (personality == .clingy) ? 0.55 : 99
            let inCloseBatZone = (distToMouse > petZone) && (distToMouse <= max(pounceMin, startChaseDist + 16 * scale))
            if pouncePhase == 0 && skidPhase == 0 && !isExhausted && !isChasing && !cursorOnCat && moveDelta > 1.2 && inCloseBatZone && overrideDuration <= 0
                && state != .sleep && state != .lieDown {
                teaseTimer += dt
                if frameDx * lastTeaseDx + frameDy * lastTeaseDy < -2.0 { teaseTimer += 0.22 }
                if !inPounceRing { lastTeaseDx = frameDx; lastTeaseDy = frameDy }
                if teaseTimer > teaseThreshold {
                    teaseTimer = 0
                    startPlayfulBatLunge(8.5 * scale)
                    triggerState((targetX >= catX) ? .leftPaw : .rightPaw, duration: 0.52)
                }
            } else {
                teaseTimer = max(0, teaseTimer - dt * 1.5)
            }

            if personality == .chaotic && !isExhausted && !isChasing && !cursorOnCat && perchPhase == 0
                && typingGazeTimer <= 0 && !imeAvoidActive && overrideDuration <= 0 && idleSeconds >= 4.5 {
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

            if perchPhase == 0 && shooPhase == 0 {
                awakeSessionTimer += dt
            }
            if perchTeaseWake > 0 && moveDelta <= 2.0 {
                perchTeaseWake = max(0, perchTeaseWake - dt * 0.45)
            }

            let idleReadyForRest = (idleSeconds >= perchIdleBudget)
            var playBudgetDone = (awakeSessionTimer >= awakePlayBudget && !isChasing && pouncePhase == 0 && distToMouse > 95 * scale)
            if playBudgetDone && (globalTime - lastCursorNearTime) < 3.5 && personality != .aloof {
                awakePlayBudget += rollRange(8, 16)
                playBudgetDone = false
            }
            let readyForRest = idleReadyForRest || playBudgetDone
            if perchEnabled && perchPhase == 0 && skidPhase == 0 && !isExhausted && !cursorOnCat && !isChasing
                && readyForRest && timeSinceLastKey >= 2.2 && !imeAvoidActive && overrideDuration <= 0
                && state != .spinAndFall {
                let (px, py, winID, winRect) = findWindowPerchTarget(work: work)
                let dPerch = hypot(px - catX, py - catY)
                perchX = px; perchY = py
                if let winID = winID, let winRect = winRect {
                    windowAnchor.attach(windowID: winID, rect: winRect, initialCatX: px, scale: scale, workArea: work)
                } else {
                    windowAnchor.detach()
                }
                lockedWorkArea = work
                perchSitTimer = 0
                perchRestBudget = rollPerchRestBudget()
                perchNapBudget = rollPerchNapBudget()
                perchWalkSpeed = rollRange(125, 185)
                perchTeaseWake = 0
                perchYawDeg = (targetX >= perchX) ? 38 : -38
                settlingCircle = false
                if dPerch > 18 * scale {
                    // Phase 3: Expressive pre-leave telegraph before strolling off
                    perchPhase = 3
                    catVx = 0; catVy = 0
                    if personality == .aloof && !idleReadyForRest {
                        perchPrepTimer = rollRange(0.72, 0.92)
                        triggerState((targetX >= catX) ? .leftPaw : .rightPaw, duration: perchPrepTimer)
                    } else {
                        perchPrepTimer = rollRange(1.35, 1.65)
                        triggerState(.stretch, duration: perchPrepTimer)
                    }
                } else {
                    perchPhase = 2
                }
            }

            // Natural short step-in around cursor — ONLY if cat is ALREADY right beside cursor (never teleport when ignoring!)
            if perchPhase == 0 && skidPhase == 0 && !isExhausted && !cursorOnCat && !settlingCircle && !didSettleCircle && !isChasing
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
                if perchPhase == 3 {
                    // Pre-leave telegraph: petting directly on the cat coaxes it to stay!
                    catVx *= exp(-14 * dt)
                    catVy *= exp(-14 * dt)
                    if cursorOnCat && moveDelta > 0.8 {
                        perchPhase = 0
                        windowAnchor.detach()
                        lockedWorkArea = nil
                        perchPrepTimer = 0
                        awakeSessionTimer = 0
                        awakePlayBudget = rollAwakePlayBudget()
                        perchIdleBudget = rollPerchIdleBudget()
                        triggerState(.purr, duration: 1.4)
                        if soundEnabled && petSoundCooldown <= 0 {
                            CatSound.shared.playPurr()
                            petSoundCooldown = 1.6
                        }
                    } else {
                        perchPrepTimer -= dt
                        if perchPrepTimer <= 0 {
                            beginPerchTravel(toSelfPlay: false)
                        }
                    }
                } else if perchPhase == 1 {
                    let pdx = perchX - catX
                    let pdy = perchY - catY
                    let pDist = hypot(pdx, pdy)
                    if pDist <= 10 * scale {
                        catX = perchX; catY = perchY
                        catVx = 0; catVy = 0
                        perchPhase = 2
                        perchSitTimer = 0
                        perchRestBudget = rollPerchRestBudget()
                        perchNapBudget = rollPerchNapBudget()
                        perchTeaseWake = 0
                        perchYawDeg = (targetX >= perchX) ? 38 : -38
                        targetYawDeg = perchYawDeg
                        stateTime = 0
                    } else {
                        let spd = min(perchWalkSpeed, 95 + pDist * 0.9)
                        let blendP = 1 - exp(-8 * dt)
                        catVx += ((pdx / pDist) * spd - catVx) * blendP
                        catVy += ((pdy / pDist) * spd - catVy) * blendP
                        let minPerchY = min(work.minY + catBottom, perchY)
                        let maxPerchY = max(work.maxY - catTop, perchY)
                        catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                        catY = max(minPerchY, min(maxPerchY, catY + catVy * dt))
                        targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                        if abs(catVx) > 20 { facingX = (catVx >= 0) ? 1 : -1 }
                    }
                } else {
                    if !cursorOnCat { perchSitTimer += dt }
                    let snap = 1 - exp(-14 * dt)
                    catX += (perchX - catX) * snap
                    if anchorHopY > 0 {
                        catY = perchY + anchorHopY
                    } else {
                        catY += (perchY - catY) * snap
                    }
                    catVx = 0; catVy = 0
                    targetYawDeg = perchYawDeg

                    if perchDropStickyTimer <= 0 && !leftDown && timeSinceLastKey >= 2.2 && perchSitTimer >= perchRestBudget && (globalTime - lastUserActivityTime) < 45 {
                        perchPhase = 0
                        windowAnchor.detach()
                        lockedWorkArea = nil
                        perchTeaseWake = 0
                        awakeSessionTimer = 0
                        moodIgnoreTimer = 0
                        awakePlayBudget = rollAwakePlayBudget()
                        perchIdleBudget = rollPerchIdleBudget()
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
                let busyStationary = (overrideDuration > 0) && (
                    state == .roll || state == .purr || state == .spinAndFall
                    || state == .butterfly || state == .stretch || state == .meow
                    || state == .typing || state == .leftPaw || state == .rightPaw
                    || state == .bothPaws || state == .wakeUp
                    || state == .sleep || state == .lieDown || state == .tired)
                let canMove = (landPauseTimer <= 0) && !isExhausted && !busyStationary && !((state == .sleep || state == .lieDown) && distToMouse < startChaseDist * 1.4)
                if landPauseTimer > 0 || busyStationary { isChasing = false; chasePendingTime = 0 }

                if skidPhase != 0 {
                    let anchorDx = cursorVisX - skidAnchorMouseX
                    let anchorDy = cursorVisY - skidAnchorMouseY
                    if anchorDx * anchorDx + anchorDy * anchorDy > (48 * scale) * (48 * scale)
                        || carryPhase != 0 || shooPhase != 0 || perchPhase != 0 || selfPlayMode
                        || state == .spinAndFall || state == .sleep || state == .lieDown {
                        skidPhase = 0
                    }
                }

                if skidPhase == 1 {
                    skidSpeed *= exp(-skidFriction * dt)
                    catVx = skidDirX * skidSpeed
                    catVy = skidDirY * skidSpeed
                    let sNextX = catX + catVx * dt
                    let sNextY = catY + catVy * dt
                    let clampedX = max(work.minX + catHalfW, min(work.maxX - catHalfW, sNextX))
                    let clampedY = max(work.minY + catBottom, min(work.maxY - catTop, sNextY))
                    let hitWall = (abs(clampedX - sNextX) > 0.5 || abs(clampedY - sNextY) > 0.5)

                    catX = clampedX
                    catY = clampedY
                    targetYawDeg = atan2(skidDirX, -skidDirY) * 180 / .pi
                    if abs(skidDirX) > 0.15 { facingX = (skidDirX >= 0) ? 1 : -1 }
                    let speedRatio = max(0, min(1, Float(skidSpeed / (260 * scale))))
                    let brakeTarget = max(Float(0.35), min(Float(1.0), skidIntensity * (0.45 + 0.55 * speedRatio)))
                    brakeAmount = max(brakeAmount, brakeTarget)
                    isChasing = false
                    chasePendingTime = 0

                    if hitWall || skidSpeed <= 28 * scale {
                        skidPhase = 2
                        skidTimer = 0.09 + CGFloat(skidIntensity) * 0.08
                        catVx = 0; catVy = 0
                    }
                } else if skidPhase == 2 {
                    catVx = 0; catVy = 0
                    isChasing = false
                    skidTimer -= dt
                    let toMX = cursorVisX - catX
                    targetYawDeg = max(-28, min(28, (toMX / max(55 * scale, 1)) * 26))
                    if abs(toMX) > 22 * scale { facingX = (toMX >= 0) ? 1 : -1 }
                    if skidTimer <= 0 {
                        skidPhase = (distToMouse <= stopChaseDist + 8 * scale) ? 0 : 3
                    }
                } else if skidPhase == 3 {
                    let ux = (distToMouse > 1) ? (fromMouseX / distToMouse) : approachDirX
                    let uy = (distToMouse > 1) ? (fromMouseY / distToMouse) : approachDirY
                    let retGoalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, cursorVisX + ux * (minSafeDist + 6)))
                    let retGoalY = max(work.minY + catBottom, min(work.maxY - catTop, cursorVisY + uy * (minSafeDist + 6) - 2 * scale))
                    let rx = retGoalX - catX
                    let ry = retGoalY - catY
                    let rDist = hypot(rx, ry)
                    brakeAmount = max(0, brakeAmount - Float(dt) * 7.5)
                    isChasing = false

                    if rDist <= 8 * scale || distToMouse <= stopChaseDist {
                        catVx = 0; catVy = 0
                        skidPhase = 0
                    } else {
                        let retSpeed = max(165, min(340, 165 + rDist * 1.9)) * scale
                        let vBlend = 1 - exp(-12 * dt)
                        catVx += ((rx / rDist) * retSpeed - catVx) * vBlend
                        catVy += ((ry / rDist) * retSpeed - catVy) * vBlend
                        catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                        catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * dt))
                        targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                        if abs(catVx) > 25 { facingX = (catVx >= 0) ? 1 : -1 }
                    }
                } else {
                if canMove && isChasing {
                    let goalX = max(work.minX + catHalfW, min(work.maxX - catHalfW, cursorVisX + approachDirX * playRadius))
                    let goalY = max(work.minY + catBottom, min(work.maxY - catTop, cursorVisY + approachDirY * playRadius - 2 * scale))
                    let gx = goalX - catX
                    let gy = goalY - catY
                    let gDist = hypot(gx, gy)

                    if gDist > 1.2 {
                        let nearBoost: CGFloat = (gDist < 220 * scale) ? 1.22 : 1.0
                        var maxSpeed: CGFloat
                        var accel: CGFloat
                        let dragRate: CGFloat
                        if followMode == .instantLock {
                            // Continuous gDist->0 curve: steady drag tracks smoothly at cursor speed with zero sawtooth braking
                            maxSpeed = min(2800, gDist * 16.0 + min(360, gDist * 10.0)); accel = 28.0; dragRate = 22.0
                        } else if followMode == .snappy {
                            maxSpeed = min(980, 320 + gDist * 3.8); accel = 16.5; dragRate = 14
                        } else if followMode == .chase {
                            maxSpeed = min(390, 155 + gDist * 1.25); accel = 6.5; dragRate = 8.5
                        } else {
                            switch personality {
                            case .clingy: maxSpeed = min(720, 255 + gDist * 2.55); accel = 13.0; dragRate = 11.5
                            case .chaotic: maxSpeed = min(820, 285 + gDist * 2.85); accel = 14.5; dragRate = 12.5
                            case .aloof: maxSpeed = min(420, 170 + gDist * 1.35); accel = 7.0; dragRate = 9.0
                            case .lazy: maxSpeed = min(295, 125 + gDist * 0.90); accel = 4.6; dragRate = 7.8
                            case .curious: maxSpeed = min(560, 215 + gDist * 1.85); accel = 10.5; dragRate = 10.5
                            }
                        }
                        accel *= nearBoost
                        if fatigueEnabled && stamina < 0.28 {
                            maxSpeed *= (0.74 + (stamina / 0.28) * 0.26)
                        }
                        let vBlend = 1 - exp(-accel * dt)
                        catVx += ((gx / gDist) * maxSpeed - catVx) * vBlend
                        catVy += ((gy / gDist) * maxSpeed - catVy) * vBlend
                        if gDist < 12 && !(followMode == .instantLock && mouseSpeedSmooth > 35) {
                            let damp = exp(-dragRate * dt)
                            catVx *= damp; catVy *= damp
                        }
                    }
                } else if zoomiesActiveTimer > 0 {
                    catVx = zoomiesVx; catVy = zoomiesVy
                    zoomiesVx *= exp(-2.2 * dt); zoomiesVy *= exp(-2.2 * dt)
                } else {
                    let brakeRate: CGFloat = (followMode == .instantLock) ? 16.5 : 9.5
                    let brake = exp(-brakeRate * dt)
                    catVx *= brake; catVy *= brake
                    if catVx * catVx + catVy * catVy < 16 { catVx = 0; catVy = 0 }
                }

                var nextX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                var nextY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * dt))
                let ndx = nextX - cursorVisX
                let ndy = (nextY + 2 * scale) - cursorVisY
                let nd = hypot(ndx, ndy)

                if isChasing && distToMouse >= minSafeDist && nd < minSafeDist {
                    if !tryStartOvershootSkid(cursorVisX: cursorVisX, cursorVisY: cursorVisY, catVisY: catVisY, minSafeDist: minSafeDist) {
                        let ux = (distToMouse > 1) ? (fromMouseX / distToMouse) : approachDirX
                        let uy = (distToMouse > 1) ? (fromMouseY / distToMouse) : approachDirY
                        nextX = max(work.minX + catHalfW, min(work.maxX - catHalfW, cursorVisX + ux * minSafeDist))
                        nextY = max(work.minY + catBottom, min(work.maxY - catTop, cursorVisY + uy * minSafeDist - 2 * scale))
                        let spd = Float(catSpeedSmooth)
                        brakeAmount = max(brakeAmount, max(0, min(0.30, (spd - 140) / 520)))
                        catVx = 0; catVy = 0
                        isChasing = false
                    } else {
                        nextX = catX
                        nextY = catY
                    }
                }

                catX = nextX
                catY = nextY

                let toMouseX = cursorVisX - catX
                let catSpeed = hypot(catVx, catVy)
                let holdRunHeading = (runHeadingHoldTimer > 0) || (followMode == .instantLock && mouseSpeedSmooth > 45)
                if catSpeed > 55 {
                    runHeadingHoldTimer = 0.30
                    targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                    if abs(catVx) > 45 { facingX = (catVx >= 0) ? 1 : -1 }
                } else if cursorOnCat {
                    targetYawDeg = max(-12, min(12, (toMouseX / max(50 * scale, 1)) * 12))
                } else if didSettleCircle && overrideDuration <= 0 {
                    if !holdRunHeading {
                        targetYawDeg = (idleSeconds > 4.5) ? 0 : max(-22, min(22, (toMouseX / max(45 * scale, 1)) * 20))
                    }
                } else if distToMouse > 12 && state != .sleep && state != .lieDown {
                    if !holdRunHeading {
                        targetYawDeg = max(-28, min(28, (toMouseX / max(55 * scale, 1)) * 26))
                        if abs(toMouseX) > 22 * scale { facingX = (toMouseX >= 0) ? 1 : -1 }
                    }
                }
                }
            }
        }

        if wasChasing && !isChasing && skidPhase == 0 {
            let curVisX = targetX + 10
            let curVisY = targetY - 12
            let cVisY = catY + 2 * scale
            let mSafe: CGFloat = 35 * scale + 19 + 10
            if !tryStartOvershootSkid(cursorVisX: curVisX, cursorVisY: curVisY, catVisY: cVisY, minSafeDist: mSafe) {
                let spd = Float(catSpeedSmooth)
                brakeAmount = max(brakeAmount, max(0, min(0.30, (spd - 140) / 520)))
            }
        }

        let catStep = hypot(catX - prevCatX, catY - prevCatY)
        catSpeedSmooth += (catStep / dt - catSpeedSmooth) * (1 - exp(-14 * dt))
        if isChasing && skidPhase == 0 {
            chaseRunDist += catStep
            chaseRunTime += dt
            if catSpeedSmooth > chasePeakSpeed { chasePeakSpeed = catSpeedSmooth }
        } else if !isChasing && skidPhase == 0 && catSpeedSmooth < 35 {
            chaseRunDist = 0
            chaseRunTime = 0
            chasePeakSpeed = 0
        }
        if catStep > 0.001 && catSpeedSmooth > 12 && skidPhase != 1 {
            walkPhase += Float(catStep) * 0.095
        }

        // Stamina & Fatigue System (running too long -> flops down panting to catch breath!)
        if !fatigueEnabled {
            stamina = 1.0
            isExhausted = false
        } else if flingPhase != 0 || crushPhase != 0 || perchTravelMode != 0 || carrySnapSettling {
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
                stamina -= (dt * 0.105 + catStep / 28000.0) * drainMult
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
        if typingGazeTimer > 0, let caret = caretTracker.tryGetCaret() {
            let headScreenY = catY + 14 * scale // Cocoa y-up
            let lookVecX = Float(caret.x - catX)
            let lookVecY = Float(-(caret.y - headScreenY)) // screen-down positive
            let range = 68.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(1, lookVecY / range))
        } else if idleSeconds < 4.5 || overrideDuration > 0 {
            let headScreenY = catY + 14 * scale // Cocoa y-up
            let lookVecX = Float(targetX - catX)
            let lookVecY = Float(-(targetY - headScreenY)) // screen-down positive
            let range = 68.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(1, lookVecY / range))
        }
        if carryPhase == 1 && carrySnapActive {
            // Gaze softly downward toward the magnetized window ledge (screen-down positive)
            desiredLookY = max(desiredLookY, 0.72)
        }
        let lookBlend = 1 - expf(-22 * Float(dt))
        lookTargetX += (desiredLookX - lookTargetX) * lookBlend
        lookTargetY += (desiredLookY - lookTargetY) * lookBlend

        // 3. Roll decay
        if state == .roll {
            rollAngle = (rollAngle + rollVel * dt).truncatingRemainder(dividingBy: 360)
            rollVel *= pow(0.06, dt)
        }

        // 4. Automatic state transitions (skip while perch travel or magnetic settle owns its pose)
        if overrideDuration <= 0 && perchTravelMode == 0 && !carrySnapSettling {
            let motion = catSpeedSmooth
            if flingPhase == 1 {
                state = .flingAirborne
            } else if flingPhase == 2 || flingPhase == 6 {
                state = .flingLandCrouch
            } else if flingPhase == 3 {
                state = .flingAngryDash
            } else if flingPhase == 4 {
                state = .flingBite
            } else if flingPhase == 5 {
                state = .walk
            } else if carryPhase == 1 {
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
            } else if (perchPhase == 2 || selfPlayMode) && anchorHopY > 5 * scale {
                state = .pounceLeap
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
                if perchSitTimer > (perchNapBudget + 2.0) { state = .sleep }
                else if perchSitTimer > perchNapBudget {
                    if state != .lieDown { state = .lieDown; stateTime = 0 }
                } else {
                    if state != .windowPeek { state = .windowPeek; stateTime = 0 }
                }
            } else if perchPhase == 1 {
                state = .walk
            } else if perchPhase == 3 {
                state = .sit
            } else if leftDown && dragAccumDist > 12 {
                state = .drag
            } else if isExhausted {
                state = .tired
            } else if skidPhase == 1 || skidPhase == 2 {
                state = .idle
            } else if motion > 295 {
                state = .run
            } else if settlingCircle || motion > 28 {
                state = .walk
            } else if idleSeconds > (floorNapBudget + 1.8) && (!perchEnabled || personality == .lazy) {
                state = .sleep
            } else if idleSeconds > floorNapBudget && (!perchEnabled || personality == .lazy) {
                if state != .lieDown { state = .lieDown; stateTime = 0 }
            } else if didSettleCircle || idleSeconds > 3.3 {
                state = .sit
            } else {
                state = .idle
            }
        }

        if customSkin == nil {
            // Preserve signed overshoot [-0.22, 1.0] for true 3D SDF melt & "duang!" rebound
            let effSqSigned: CGFloat = (squeezeTarget > 0.001) ? max(squeezeVisual, squeezeTarget * 0.92) : squeezeVisual
            let effSqPose = Float(max(-0.22, min(1.0, effSqSigned)))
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
                landSquash: Float(landSquash),
                brakeAmount: brakeAmount,
                squeezeAmount: effSqPose
            )
            let rate: Float = (state == .roll || state == .purr || state == .spinAndFall || state == .pounceCrouch || state == .pounceLeap || state == .carried || state == .falling || state == .flingAirborne || state == .flingLandCrouch || state == .flingAngryDash || state == .flingBite) ? 28.0 : (brakeAmount > 0.05 ? 26.0 : 17.0)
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
                mainState: state, mainPerched: perchPhase != 0 || selfPlayMode, mainTypingLift: false,
                mouseX: targetX, mouseY: targetY, mouseMoveDelta: moveDelta, idleSeconds: idleSeconds,
                scale: scale, partnerSkin: pSkin, fatigueEnabled: fatigueEnabled, soundEnabled: soundEnabled,
                showBones: showBones, typingHand: typingHand, typingCombo: typingCombo, volumeScalar: lastVolumeScalar,
                accessory: accessory
            )
        }
    }

    private func renderCatBody(in ctx: CGContext, bounds: CGRect) {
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

    private func capturePaperCatSnapshot() -> CGImage? {
        let px = max(64, Int(round(canvasPx * 2.0)))
        let cs = CGColorSpaceCreateDeviceRGB()
        guard let offCtx = CGContext(
            data: nil,
            width: px,
            height: px,
            bitsPerComponent: 8,
            bytesPerRow: 0,
            space: cs,
            bitmapInfo: CGImageAlphaInfo.premultipliedLast.rawValue
        ) else {
            return nil
        }
        offCtx.clear(CGRect(x: 0, y: 0, width: px, height: px))
        offCtx.scaleBy(x: 2.0, y: 2.0)
        let logicalBounds = CGRect(x: 0, y: 0, width: canvasPx, height: canvasPx)
        if let custom = customSkin {
            custom.render(
                in: offCtx,
                cx: canvasPx * 0.5,
                cy: canvasPx * 0.42,
                scale: scale,
                state: .spinAndFall,
                st: 0.30,
                gt: 0,
                facingX: 1,
                rollAngle: 0,
                showSpeechMeow: false,
                volumeScalar: 0,
                typingHand: 0,
                typingCombo: 0,
                typingStrokeCount: 0,
                yawDeg: 0
            )
        } else {
            let flatPose = CatRig3D.evaluateClip(
                state: .idle,
                stateTime: 0,
                globalTime: 0,
                walkPhase: 0,
                rollAngleDeg: 0,
                lookX: 0,
                lookY: 0,
                showMeowBubble: false,
                volumeScalar: 0,
                typingHand: 0,
                typingCombo: 0,
                headSquash: 0,
                carrySwing: 0,
                landSquash: 0,
                brakeAmount: 0,
                squeezeAmount: 0,
                flatPaperPose: true
            )
            sdfRenderer.render(
                in: offCtx,
                bounds: logicalBounds,
                scale: scale,
                skin: skin,
                pose: flatPose,
                baseYawDeg: 0,
                showBones: false,
                accessory: accessory
            )
        }
        // Subtle 2D paper cel-flattening: lift dark shading ~22% while keeping white sticker outline crisp
        if let rawPtr = offCtx.data {
            let bytes = rawPtr.assumingMemoryBound(to: UInt8.self)
            let bpr = offCtx.bytesPerRow
            for row in 0..<px {
                let rowOff = row * bpr
                for col in 0..<px {
                    let i = rowOff + col * 4
                    let a = Int(bytes[i + 3])
                    if a < 10 { continue }
                    let r = Int(bytes[i])
                    let g = Int(bytes[i + 1])
                    let b = Int(bytes[i + 2])
                    // Preserve pure white sticker outline untouched
                    let whiteThresh = (a * 90) / 100
                    if r >= whiteThresh && g >= whiteThresh && b >= whiteThresh { continue }
                    let target = (a * 90) / 100
                    if r < target { bytes[i] = UInt8(min(a, r + ((target - r) * 22) / 100)) }
                    if g < target { bytes[i + 1] = UInt8(min(a, g + ((target - g) * 22) / 100)) }
                    if b < target { bytes[i + 2] = UInt8(min(a, b + ((target - b) * 22) / 100)) }
                }
            }
        }
        return offCtx.makeImage()
    }

    private func drawPaperCatSnapshot(in ctx: CGContext, bounds: CGRect, cx: CGFloat, cy: CGFloat, rotRad: CGFloat, scaleX: CGFloat, scaleY: CGFloat, sheenAlpha: CGFloat, tremorX: CGFloat, tremorY: CGFloat) {
        if paperCatDirty || paperCatImage == nil {
            paperCatImage = capturePaperCatSnapshot()
            paperCatDirty = false
        }
        guard let img = paperCatImage else { return }
        ctx.saveGState()
        ctx.interpolationQuality = .high
        ctx.translateBy(x: cx + tremorX, y: cy + tremorY)
        ctx.rotate(by: rotRad)
        ctx.scaleBy(x: max(0.18, scaleX), y: max(0.18, scaleY))
        let drawRect = CGRect(x: -bounds.width * 0.5, y: -bounds.height * 0.42 + 10 * scale, width: bounds.width, height: bounds.height)
        ctx.draw(img, in: drawRect)
        // Soft warm-white paper sheen sweeping across when flipping edge-on
        if sheenAlpha > 0.01 {
            ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.985, blue: 0.94, alpha: sheenAlpha).cgColor)
            ctx.beginPath()
            ctx.move(to: CGPoint(x: -44 * scale, y: -36 * scale))
            ctx.addLine(to: CGPoint(x: -18 * scale, y: 52 * scale))
            ctx.addLine(to: CGPoint(x: -2 * scale, y: 52 * scale))
            ctx.addLine(to: CGPoint(x: -28 * scale, y: -36 * scale))
            ctx.closePath()
            ctx.fillPath()
        }
        ctx.restoreGState()
    }

    private func drawCreamBoomAndGameOver(in ctx: CGContext, cx: CGFloat, cy: CGFloat, t: CGFloat, scale: CGFloat) {
        let easeOut = 1 - pow(1 - t, 3)
        let fade = (t < 0.62) ? 1.0 : max(0.0, 1.0 - (t - 0.62) / 0.38)

        ctx.saveGState()

        // 6 soft warm-cream comic cloud puffs
        let cloudFill = NSColor(calibratedRed: 1.0, green: 0xFD / 255.0, blue: 0xF9 / 255.0, alpha: 0.94 * fade).cgColor
        let cloudStroke = NSColor(calibratedRed: 0.76, green: 0.72, blue: 0.67, alpha: 0.45 * fade).cgColor
        ctx.setLineWidth(max(1.0, 1.2 * scale))
        for i in 0..<6 {
            let ang = CGFloat(i) * (.pi * 2 / 6) + 0.25
            let dist = (10 + easeOut * 28) * scale
            let px = cx + cos(ang) * dist
            let py = cy + sin(ang) * dist * 0.72
            let pr = (12 + easeOut * 8) * scale * (1.0 - t * 0.28)
            let rect = CGRect(x: px - pr, y: py - pr, width: pr * 2, height: pr * 2)
            ctx.setFillColor(cloudFill)
            ctx.setStrokeColor(cloudStroke)
            ctx.fillEllipse(in: rect)
            ctx.strokeEllipse(in: rect)
        }

        // 5 warm gold / cream 4-point sparkle stars
        for i in 0..<5 {
            let ang = CGFloat(i) * (.pi * 2 / 5) - 0.4
            let dist = (18 + easeOut * 44) * scale
            let sx = cx + cos(ang) * dist
            let sy = cy + sin(ang) * dist * 0.85
            let sr = (5.2 - t * 2.0) * scale
            let col = (i % 2 == 0)
                ? NSColor(calibratedRed: 0.98, green: 0.84, blue: 0.44, alpha: 0.95 * fade)
                : NSColor(calibratedRed: 1.0, green: 0.98, blue: 0.92, alpha: 0.95 * fade)
            ctx.setFillColor(col.cgColor)
            ctx.beginPath()
            for j in 0..<8 {
                let a = CGFloat(j) * (.pi / 4)
                let rad = (j % 2 == 0) ? sr : sr * 0.34
                let pt = CGPoint(x: sx + cos(a) * rad, y: sy + sin(a) * rad)
                if j == 0 { ctx.move(to: pt) } else { ctx.addLine(to: pt) }
            }
            ctx.closePath()
            ctx.fillPath()
        }

        // Soft cream pill badge with warm charcoal rounded GAME OVER text (floats up in AppKit y-up)
        let label = "GAME OVER" as NSString
        let font = NSFont.systemFont(ofSize: max(8.5, 10.5 * scale), weight: .semibold)
        let attrs: [NSAttributedString.Key: Any] = [
            .font: font,
            .foregroundColor: NSColor(calibratedRed: 0x52 / 255.0, green: 0x4B / 255.0, blue: 0x44 / 255.0, alpha: fade)
        ]
        let tsz = label.size(withAttributes: attrs)
        let pw = tsz.width + 16 * scale
        let ph = tsz.height + 7 * scale
        let py = cy + (10 + easeOut * 22) * scale
        let pillRect = CGRect(x: cx - pw * 0.5, y: py - ph * 0.5, width: pw, height: ph)
        let pillPath = CGPath(roundedRect: pillRect, cornerWidth: ph * 0.5, cornerHeight: ph * 0.5, transform: nil)
        ctx.addPath(pillPath)
        ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.985, blue: 0.955, alpha: 0.90 * fade).cgColor)
        ctx.fillPath()
        ctx.addPath(pillPath)
        ctx.setStrokeColor(NSColor(calibratedRed: 0.78, green: 0.72, blue: 0.65, alpha: 0.48 * fade).cgColor)
        ctx.setLineWidth(max(1.0, 1.1 * scale))
        ctx.strokePath()

        NSGraphicsContext.saveGraphicsState()
        NSGraphicsContext.current = NSGraphicsContext(cgContext: ctx, flipped: false)
        label.draw(at: CGPoint(x: cx - tsz.width * 0.5, y: py - tsz.height * 0.5), withAttributes: attrs)
        NSGraphicsContext.restoreGraphicsState()

        ctx.restoreGState()
    }

    private func drawAngelHalo(in ctx: CGContext, cx: CGFloat, cy: CGFloat, scale: CGFloat, alpha: CGFloat) {
        let bob = sin(globalTime * 4.5) * 2.5 * scale
        let hy = cy + 66 * scale + bob
        let rx = 18 * scale
        let ry = 5.5 * scale
        ctx.saveGState()
        // Outer warm golden glow
        ctx.setStrokeColor(NSColor(calibratedRed: 0xF5 / 255.0, green: 0xB9 / 255.0, blue: 0x42 / 255.0, alpha: 0.45 * alpha).cgColor)
        ctx.setLineWidth(max(4.0, 5.2 * scale))
        ctx.strokeEllipse(in: CGRect(x: cx - rx, y: hy - ry, width: rx * 2, height: ry * 2))
        // Crisp bright gold inner ring
        ctx.setStrokeColor(NSColor(calibratedRed: 0xFF / 255.0, green: 0xE6 / 255.0, blue: 0x80 / 255.0, alpha: 0.96 * alpha).cgColor)
        ctx.setLineWidth(max(1.8, 2.2 * scale))
        ctx.strokeEllipse(in: CGRect(x: cx - rx, y: hy - ry, width: rx * 2, height: ry * 2))
        ctx.restoreGState()
    }

    private func render(in ctx: CGContext, bounds: CGRect) {
        // Exact foot baseline matching CatSdfRenderer.groundCy (top-down h*0.58 + 32*s -> Cocoa y-up h*0.42 - 32*s)
        let portalCx = bounds.width * 0.5
        let portalCy = bounds.height * 0.42 - 32.0 * scale

        if crushPhase != 0 {
            if crushPhase == 1 {
                let impactT = min(1.0, crushTimer / 0.05)
                let sx: CGFloat = (crushTimer < 0.05) ? (1.16 - impactT * 0.08) : 1.08
                let tremor: CGFloat = (crushTimer < 0.05) ? sin(crushTimer * 260) * 2.5 * scale : 0
                drawPaperCatSnapshot(in: ctx, bounds: bounds, cx: portalCx, cy: portalCy + 22 * scale, rotRad: 0, scaleX: sx, scaleY: 1.02, sheenAlpha: 0.08, tremorX: tremor, tremorY: tremor * 0.35)
            } else if crushPhase == 2 {
                let u = min(1.0, crushTimer / 0.62)
                let rotRad = cos(u * .pi * 2.5) * (26.0 * .pi / 180.0)
                let absCos = abs(cos(u * .pi * 2.2))
                let paperWidth = 0.28 + 0.72 * absCos
                let paperHeight = 0.94 + 0.08 * absCos
                let sheen = (1.0 - paperWidth) * 0.14
                drawPaperCatSnapshot(in: ctx, bounds: bounds, cx: portalCx, cy: portalCy + 22 * scale, rotRad: rotRad, scaleX: paperWidth, scaleY: paperHeight, sheenAlpha: sheen, tremorX: 0, tremorY: 0)
            } else if crushPhase == 3 {
                let t = min(1.0, crushTimer / 0.45)
                drawCreamBoomAndGameOver(in: ctx, cx: portalCx, cy: portalCy + 14 * scale, t: t, scale: scale)
            } else if crushTimer >= 0.45 {
                let p = max(0.0, min(1.0, (crushTimer - 0.45) / 0.65))
                let c1: CGFloat = 1.70158
                let c3 = c1 + 1
                let d = p - 1
                let popScale = max(0.05, 1 + c3 * d * d * d + c1 * d * d)
                let arcY = 4 * p * (1 - p) * 28 * scale

                // Soft cream/gold revive ring
                let ringAlpha = sin(p * .pi) * 0.85
                let rw = (22 + p * 34) * scale
                let rh = (6 + p * 10) * scale
                ctx.saveGState()
                ctx.setStrokeColor(NSColor(calibratedRed: 0xF5 / 255.0, green: 0xD2 / 255.0, blue: 0x76 / 255.0, alpha: ringAlpha).cgColor)
                ctx.setLineWidth(max(1.6, 2.2 * scale))
                ctx.strokeEllipse(in: CGRect(x: portalCx - rw, y: portalCy - rh, width: rw * 2, height: rh * 2))
                ctx.restoreGState()

                ctx.saveGState()
                ctx.translateBy(x: portalCx, y: portalCy + arcY)
                ctx.scaleBy(x: popScale, y: popScale)
                ctx.translateBy(x: -portalCx, y: -portalCy)
                renderCatBody(in: ctx, bounds: bounds)
                ctx.restoreGState()

                if haloTimer > 0 {
                    let hAlpha = (haloTimer < 0.35) ? max(0, haloTimer / 0.35) : 1.0
                    drawAngelHalo(in: ctx, cx: portalCx, cy: portalCy + arcY, scale: scale, alpha: hAlpha)
                }
            }
            return
        }

        if carryPhase == 1 && carrySnapActive {
            // Subtle warm breathing glow cue centered 34*scale below canvas center with live ledge Y offset (AppKit y-up)
            let relX = max(30 * scale, min(bounds.width - 30 * scale, portalCx + (carrySnapX - catX)))
            let relY = max(14 * scale, min(bounds.height - 14 * scale, bounds.height * 0.5 + (carrySnapY - catY) - 34.0 * scale))
            let breath = 0.35 + 0.13 * (0.5 + 0.5 * sin(globalTime * 5.0))
            let gw = 44 * scale
            let gh = 11 * scale
            ctx.saveGState()
            ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.94, blue: 0.78, alpha: breath * 0.45).cgColor)
            ctx.fillEllipse(in: CGRect(x: relX - gw * 0.5, y: relY - gh * 0.5, width: gw, height: gh))
            ctx.setStrokeColor(NSColor(calibratedRed: 1.0, green: 0.92, blue: 0.70, alpha: breath).cgColor)
            ctx.setLineWidth(max(1.5, 2.0 * scale))
            ctx.setLineCap(.round)
            ctx.beginPath()
            ctx.move(to: CGPoint(x: relX - gw * 0.46, y: relY))
            ctx.addQuadCurve(to: CGPoint(x: relX + gw * 0.46, y: relY), control: CGPoint(x: relX, y: relY - gh * 0.65))
            ctx.strokePath()
            ctx.restoreGState()
        }

        if perchTravelMode == 2 || perchTravelMode == 3 {
            let open = max(0, perchPortalOpen)
            let rx = 34 * scale * open
            let ry = 12 * scale * open

            if open > 0.02 {
                // 1. Soft outer ambient halo + deep indigo-night elliptical portal interior
                ctx.saveGState()
                ctx.setFillColor(NSColor(calibratedRed: 0.96, green: 0.86, blue: 0.62, alpha: 0.18 * min(1, open)).cgColor)
                ctx.fillEllipse(in: CGRect(x: portalCx - rx * 1.18, y: portalCy - ry * 1.24, width: rx * 2.36, height: ry * 2.48))
                ctx.setFillColor(NSColor(calibratedRed: 0x18 / 255.0, green: 0x17 / 255.0, blue: 0x26 / 255.0, alpha: 0.94 * min(1, open)).cgColor)
                ctx.fillEllipse(in: CGRect(x: portalCx - rx, y: portalCy - ry, width: rx * 2, height: ry * 2))
                ctx.restoreGState()
            }

            // 2. Clip cat strictly ABOVE the portal plane in AppKit y-up coordinates
            if perchPortalCatVisible {
                ctx.saveGState()
                let clipBottom = portalCy - ry * 0.25
                ctx.clip(to: CGRect(x: 0, y: clipBottom, width: bounds.width, height: max(0, bounds.height - clipBottom)))
                // AppKit y-up: sinking into the portal is a negative Y translation
                ctx.translateBy(x: 0, y: -perchPortalCatSink)
                renderCatBody(in: ctx, bounds: bounds)
                ctx.restoreGState()
            }

            if open > 0.02 {
                // 3. Crisp warm-gold foreground lower lip arc
                ctx.saveGState()
                ctx.clip(to: CGRect(x: 0, y: 0, width: bounds.width, height: portalCy + ry * 0.12))
                ctx.setStrokeColor(NSColor(calibratedRed: 0.99, green: 0.92, blue: 0.74, alpha: 0.88 * min(1, open)).cgColor)
                ctx.setLineWidth(max(1.6, 2.2 * scale))
                ctx.setLineCap(.round)
                ctx.strokeEllipse(in: CGRect(x: portalCx - rx, y: portalCy - ry, width: rx * 2, height: ry * 2))
                ctx.restoreGState()
            }
            return
        }

        // 3D SDF cat uses native liquidMelt fusion (eyes & outline stay crisp); keep 2D squash only for custom skins
        let effSqueeze = (squeezeTarget > 0.001) ? max(squeezeVisual, squeezeTarget * 0.92) : squeezeVisual
        if customSkin != nil && abs(effSqueeze) > 0.004 && crushPhase == 0 {
            let s = min(1.0, max(-0.22, effSqueeze))
            let scaleY = 1.0 - 0.62 * s
            let scaleX = 1.0 + 0.42 * s
            ctx.saveGState()
            // Anchor scaling at the exact foot baseline (AppKit y-up) so feet stay flush and head never clips
            ctx.translateBy(x: portalCx, y: portalCy)
            ctx.scaleBy(x: scaleX, y: scaleY)
            ctx.translateBy(x: -portalCx, y: -portalCy)
            renderCatBody(in: ctx, bounds: bounds)
            ctx.restoreGState()
        } else {
            renderCatBody(in: ctx, bounds: bounds)
        }

        if haloTimer > 0 {
            let hAlpha = (haloTimer < 0.35) ? max(0, haloTimer / 0.35) : 1.0
            drawAngelHalo(in: ctx, cx: portalCx, cy: portalCy, scale: scale, alpha: hAlpha)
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

    private func syncSettingsWindowModel() {
        guard let wc = settingsWC else { return }
        let m = wc.model
        m.isChinese = isChinese
        m.skin = skin
        m.isUsingCustomSkin = (customSkin != nil)
        m.activeCustomSkinName = customSkin?.name
        m.activeCustomSkinFrame = customSkin?.fallback?.frames.first
        m.discoveredSkins = CustomSkinPack.discover(in: skinsDirURL())
        m.accessory = accessory
        m.scale = Double(scale)
        m.personality = personality
        m.followMode = followMode
        m.perchEnabled = perchEnabled
        m.shooEnabled = shooEnabled
        m.fatigueEnabled = fatigueEnabled
        m.keyboardEnabled = keyboardEnabled
        m.soundEnabled = soundEnabled
        m.autoHideFullscreen = autoHideFullscreen
        m.fullClickThrough = fullClickThrough
        m.showBones = showBones
        m.dualCatEnabled = dualCatEnabled
        m.partnerSkinOverride = partnerSkinOverride
        m.paused = paused
        m.isInSelfPlay = selfPlayMode
        m.isInCornerShoo = (shooPhase != 0)
        m.hasAccessibility = AXIsProcessTrusted()
        m.hasInputMonitoring = CGPreflightListenEventAccess()
        m.updateTag = availableRelease?.tagName
        wc.window?.title = T("CatCursor 桌面小猫设置", "CatCursor Preferences")
    }

    private func openSettingsWindow() {
        if settingsWC == nil {
            let actions = SettingsActions(
                selectBuiltInSkin: { [weak self] s in self?.setBuiltInSkin(s) },
                selectCustomSkin: { [weak self] e in self?.selectCustomSkin(e, silent: false) },
                setAccessory: { [weak self] a in self?.setAccessory(a) },
                setScale: { [weak self] sc, save in
                    guard let self = self else { return }
                    self.scale = CGFloat(max(0.50, min(1.50, sc)))
                    self.paperCatDirty = true
                    let work = self.resolveWorkArea(fallbackCursor: NSEvent.mouseLocation)
                    self.reconcileLockedTargets(work: work, screenLost: false)
                    self.canvasView.needsDisplay = true
                    if save { self.saveSettings(); self.rebuildMenu() }
                },
                setPersonality: { [weak self] p in self?.setPersonality(p) },
                setFollowMode: { [weak self] m in self?.setFollowMode(m) },
                setPerchEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.perchEnabled = v
                    if !v {
                        if self.perchTravelMode != 0 && self.perchTravelTargetWindow {
                            self.windowAnchor.detach()
                            self.perchTravelTargetWindow = false
                            if self.perchTravelMode == 3 {
                                // Already emerging from destination window portal: drop cleanly under gravity
                                self.perchTravelMode = 0
                                self.perchPortalOpen = 0
                                self.perchPortalCatSink = 0
                                self.perchPortalCatVisible = true
                                self.panel?.ignoresMouseEvents = true
                                self.triggerAnchorStepOffFall(returnToPerch: false, lostWindowID: nil)
                            } else {
                                // Hop or Dive-In: redirect landing smoothly to current screen Dock shelf
                                let catHalfW: CGFloat = 38 * self.scale
                                let fallbackWork = self.screenContainingOrNearest(NSPoint(x: self.catX, y: self.catY))?.visibleFrame
                                    ?? self.lockedWorkArea
                                    ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
                                self.lockedWorkArea = fallbackWork
                                self.perchX = self.pickOrganicPerchX(
                                    minX: fallbackWork.minX + catHalfW + 40 * self.scale,
                                    maxX: fallbackWork.maxX - catHalfW - 40 * self.scale
                                )
                                self.perchY = fallbackWork.minY + 34 * self.scale
                            }
                        } else if !self.selfPlayMode {
                            self.perchPhase = 0
                            self.windowAnchor.detach()
                            self.lockedWorkArea = nil
                        }
                    }
                    self.saveSettings(); self.rebuildMenu()
                },
                setShooEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.shooEnabled = v
                    if !v && self.shooPhase != 0 { self.recallFromCorner(withPurr: false) }
                    self.saveSettings(); self.rebuildMenu()
                },
                setFatigueEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.fatigueEnabled = v
                    if !v { self.stamina = 1.0; self.isExhausted = false }
                    self.saveSettings(); self.rebuildMenu()
                },
                setKeyboardEnabled: { [weak self] v in self?.keyboardEnabled = v; self?.saveSettings(); self?.rebuildMenu() },
                setSoundEnabled: { [weak self] v in self?.soundEnabled = v; self?.saveSettings(); self?.rebuildMenu() },
                setAutoHideFullscreen: { [weak self] v in
                    guard let self = self else { return }
                    self.autoHideFullscreen = v
                    if !v && self.hiddenForFullscreen {
                        self.hiddenForFullscreen = false
                        self.clearPendingInteractionState()
                        if !self.paused { self.panel.orderFrontRegardless() }
                        self.syncPartnerVisibility()
                    }
                    self.saveSettings(); self.rebuildMenu()
                },
                setFullClickThrough: { [weak self] v in
                    guard let self = self else { return }
                    self.fullClickThrough = v
                    if v {
                        self.pressOwnedByCat = false
                        self.scruffPending = false
                        self.panel.ignoresMouseEvents = true
                    }
                    self.saveSettings(); self.rebuildMenu()
                },
                setShowBones: { [weak self] v in self?.showBones = v; self?.saveSettings(); self?.rebuildMenu() },
                setDualCatEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.dualCatEnabled = v; self.syncPartnerVisibility(); self.saveSettings(); self.rebuildMenu()
                },
                setPartnerSkin: { [weak self] raw in self?.partnerSkinOverride = raw; self?.saveSettings(); self?.rebuildMenu() },
                setPaused: { [weak self] v in
                    guard let self = self else { return }
                    self.paused = v
                    self.clearPendingInteractionState()
                    if v { self.panel.orderOut(nil) } else if !self.hiddenForFullscreen { self.panel.orderFrontRegardless() }
                    self.syncPartnerVisibility(); self.rebuildMenu()
                },
                setLanguage: { [weak self] zh in self?.setLanguage(chinese: zh) },
                toggleStandbyOrShoo: { [weak self] in
                    guard let self = self else { return }
                    if self.selfPlayMode { self.exitSelfPlayMode(withMeow: true) }
                    else if self.shooPhase != 0 { self.recallFromCorner(withPurr: true) }
                    else { self.shooToCorner() }
                    self.rebuildMenu()
                },
                importSkin: { [weak self] in self?.importSkinDialog() },
                copyAiPrompt: { [weak self] in self?.copyAiSkinPrompt() },
                openSkinsFolder: { [weak self] in self?.openSkinsFolder() },
                showAiGuide: { [weak self] in self?.showAiSkinGuide() },
                openAccessibility: { [weak self] in self?.openAccessibilitySettings() },
                openInputMonitoringSettings: { [weak self] in self?.openInputMonitoringSettings() },
                resetPermissions: { [weak self] in self?.resetAndRequestPermissions() },
                triggerDemoAction: { [weak self] idx in
                    guard let self = self else { return }
                    if self.paused {
                        self.paused = false
                        self.clearPendingInteractionState()
                        if !self.hiddenForFullscreen { self.panel.orderFrontRegardless() }
                        self.syncPartnerVisibility()
                        self.rebuildMenu()
                    }
                    if self.selfPlayMode { self.exitSelfPlayMode(withMeow: false) }
                    if self.shooPhase != 0 { self.recallFromCorner(withPurr: false) }
                    switch idx {
                    case 0: self.beginPounceCrouch(forcedDemo: true)
                    case 1: self.triggerState(.butterfly, duration: 4.8)
                    case 2: self.triggerState(.purr, duration: 2.2); if self.soundEnabled { CatSound.shared.playPurr() }
                    case 3: self.triggerState(.spinAndFall, duration: 2.8)
                    case 4: self.rollVel = 540; self.triggerState(.roll, duration: 1.4)
                    case 5:
                        self.triggerState(.meow, duration: 1.25); self.meowBubbleTimer = 1.25
                        if self.soundEnabled { CatSound.shared.playMeow(volumeScalar: self.lastVolumeScalar, customWavURL: self.customSkin?.customMeowWavURL) }
                    case 6: self.triggerState(.stretch, duration: 1.8)
                    case 7: self.triggerState(.tired, duration: 4.0)
                    case 8: self.carrySwing = 0.65; self.triggerState(.carried, duration: 2.6)
                    case 9: self.startPerchNow()
                    case 10: self.isChasing = false; self.settlingCircle = false; self.perchPhase = 0; self.windowAnchor.detach(); self.triggerState(.sleep, duration: 6.5)
                    default: self.triggerState(.wakeUp, duration: 0.9)
                    }
                },
                checkUpdates: { [weak self] in self?.checkForUpdates(silent: false) }
            )
            settingsWC = SettingsWindowController(actions: actions)
        }
        syncSettingsWindowModel()
        settingsWC?.showAndFocus()
    }

    private func rebuildMenu() {
        discoveredSkins = CustomSkinPack.discover(in: skinsDirURL())
        syncSettingsWindowModel()
        let menu = NSMenu()

        menu.addItem(makeItem(T("打开设置面板...", "Open Preferences...")) { [weak self] in self?.openSettingsWindow() })
        menu.addItem(.separator())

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
        persSub.addItem(makeItem(T("热情粘人 (主动黏人 · 爱呼噜)", "Clingy Puppy-Cat (Eager & Affectionate)"), checked: personality == .clingy) { [weak self] in self?.setPersonality(.clingy) })
        persSub.addItem(makeItem(T("佛系懒猫 (慢吞吞 · 秒睡易喘气)", "Lazy Loaf (Slow · Naps Fast)"), checked: personality == .lazy) { [weak self] in self?.setPersonality(.lazy) })
        persSub.addItem(makeItem(T("跑酷戏精 (精力过剩 · 随机发疯)", "Chaotic Zoomies (Hyper · Random Spins)"), checked: personality == .chaotic) { [weak self] in self?.setPersonality(.chaotic) })
        persRoot.submenu = persSub
        menu.addItem(persRoot)

        menu.addItem(.separator())

        let standbyTitle = selfPlayMode
            ? T("解除待机 · 叫小猫回来 (专注待机中)", "Recall from Solo Standby")
            : T("去屏幕底边专注待机", "Enter Solo Standby on Bottom Edge")
        menu.addItem(makeItem(standbyTitle) { [weak self] in
            guard let self = self else { return }
            if self.selfPlayMode {
                self.exitSelfPlayMode(withMeow: true)
            } else {
                if self.shooPhase != 0 { self.shooPhase = 0 }
                let cur = NSEvent.mouseLocation
                let work = self.resolveWorkArea(fallbackCursor: cur)
                let catHalfW: CGFloat = 38 * self.scale
                let landX = max(work.minX + catHalfW + 18 * self.scale, min(work.maxX - catHalfW - 18 * self.scale, self.catX))
                let landY = work.minY + 34 * self.scale
                self.perchX = landX
                self.perchY = landY
                self.windowAnchor.detach()
                self.lockedWorkArea = work
                self.selfPlayMode = false
                self.beginPerchTravel(toSelfPlay: true)
            }
        })

        let shooTitle = (shooPhase != 0)
            ? T("把小猫叫回来 (角落睡觉中)", "Call Cat Back (Napping in Corner)")
            : T("去右下角睡觉", "Send Cat to Bottom-Right Corner")
        menu.addItem(makeItem(shooTitle) { [weak self] in
            guard let self = self else { return }
            if self.shooPhase != 0 { self.recallFromCorner(withPurr: true) }
            else { self.shooToCorner() }
        })

        menu.addItem(makeItem(T("完全鼠标穿透（绝不挡鼠标）", "Full Click-Through"), checked: fullClickThrough) { [weak self] in
            guard let self = self else { return }
            self.fullClickThrough.toggle()
            if self.fullClickThrough {
                self.pressOwnedByCat = false
                self.scruffPending = false
                self.panel.ignoresMouseEvents = true
            }
            self.saveSettings()
            self.rebuildMenu()
        })

        let hasAcc = AXIsProcessTrusted()
        let hasInp = CGPreflightListenEventAccess()
        if !hasAcc || !hasInp {
            if !hasAcc {
                menu.addItem(makeItem(T("开启辅助功能权限（点击 / 光标避让）...", "Enable Accessibility Permission...")) { [weak self] in self?.openAccessibilitySettings() })
            }
            if !hasInp {
                menu.addItem(makeItem(T("开启输入监控权限（打字拍爪）...", "Enable Input Monitoring Permission...")) { [weak self] in self?.openInputMonitoringSettings() })
            }
            menu.addItem(makeItem(T("重置失效权限（开了仍无效时点此）...", "Reset Stale Permissions...")) { [weak self] in self?.resetAndRequestPermissions() })
        }

        menu.addItem(makeItem(T("静音模式", "Mute Sound"), checked: !soundEnabled) { [weak self] in
            guard let self = self else { return }
            self.soundEnabled.toggle()
            self.saveSettings()
            self.rebuildMenu()
        })

        menu.addItem(makeItem(T("暂停 / 隐藏小猫", "Pause / Hide Cat"), checked: paused) { [weak self] in
            guard let self = self else { return }
            self.paused.toggle()
            self.clearPendingInteractionState()
            if self.paused { self.panel.orderOut(nil) } else if !self.hiddenForFullscreen { self.panel.orderFrontRegardless() }
            self.syncPartnerVisibility()
            self.rebuildMenu()
        })

        // Update check
        if updateInstalling {
            let statusItemTitle = updateStatusLabel ?? T("正在下载更新...", "Downloading update...")
            let progressItem = NSMenuItem(title: statusItemTitle, action: nil, keyEquivalent: "")
            progressItem.isEnabled = false
            menu.addItem(progressItem)
        } else {
            let updateTitle: String
            if let rel = availableRelease {
                updateTitle = T("发现新版本 \(rel.tagName) — 前往下载", "Update Available (\(rel.tagName))...")
            } else {
                updateTitle = T("检查更新 (v\(AppVersion.current))...", "Check for Updates (v\(AppVersion.current))...")
            }
            menu.addItem(makeItem(updateTitle) { [weak self] in self?.checkForUpdates(silent: false) })
        }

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
        resetLiquidAndCrushState()
        paperCatDirty = true
        customSkin = nil
        savedCustomSkinName = nil
        skin = s
        saveSettings()
        updateStatusIcon()
        rebuildMenu()
    }

    private func setAccessory(_ a: CatAccessory) {
        accessory = a
        paperCatDirty = true
        saveSettings()
        rebuildMenu()
        canvasView.needsDisplay = true
    }

    private func selectCustomSkin(_ entry: CustomSkinEntry, silent: Bool) {
        guard let loaded = CustomSkinPack.load(entry: entry) else { return }
        resetLiquidAndCrushState()
        paperCatDirty = true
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
        resetLiquidAndCrushState()
        personality = p
        shooPhase = 0
        perchPhase = 0
        windowAnchor.detach()
        lockedWorkArea = nil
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
        rollAllBehaviorBudgets()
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
        saveSettings()
        rebuildMenu()
    }

    private func setScale(_ sc: CGFloat) {
        scale = sc
        paperCatDirty = true
        let work = resolveWorkArea(fallbackCursor: NSEvent.mouseLocation)
        reconcileLockedTargets(work: work, screenLost: false)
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

        // 1. Validate source skin BEFORE touching the skins folder (never delete or overwrite existing skins on failure)
        let ext = src.pathExtension.lowercased()
        let baseName = src.deletingPathExtension().lastPathComponent
        let probeEntry = CustomSkinEntry(name: baseName, url: src, isFolder: false, isZip: ext == "zip")
        guard let probePack = CustomSkinPack.load(entry: probeEntry), probePack.fallback != nil else {
            let alert = NSAlert()
            alert.alertStyle = .warning
            alert.messageText = T("皮肤导入失败", "Failed to Import Skin")
            alert.informativeText = T(
                "无法从「\(src.lastPathComponent)」中读取到有效的透明底图片素材（请确认文件未损坏，且格式为有效的 .zip / .gif / .png）。原文件未被修改，已有皮肤未受影响。",
                "Could not load any valid image assets from '\(src.lastPathComponent)'. Please make sure it is an intact .zip / .gif / .png file. Existing skins were not affected."
            )
            alert.runModal()
            return
        }

        // 2. Copy to skins dir without overwriting existing files OR colliding with existing stem/folder names (append " (2)", " (3)")
        ensureSkinsFolderWithReadme()
        let dir = skinsDirURL()
        let fm = FileManager.default
        let existingItems = (try? fm.contentsOfDirectory(at: dir, includingPropertiesForKeys: nil, options: [.skipsHiddenFiles])) ?? []
        var existingStems = Set<String>(existingItems.map { item in
            let isDir = (try? item.resourceValues(forKeys: [.isDirectoryKey]).isDirectory) ?? false
            return (isDir ? item.lastPathComponent : item.deletingPathExtension().lastPathComponent).lowercased()
        })
        var dest = dir.appendingPathComponent(src.lastPathComponent)
        if src.standardizedFileURL != dest.standardizedFileURL {
            var suffix = 2
            var candidateStem = baseName
            while fm.fileExists(atPath: dest.path) || existingStems.contains(candidateStem.lowercased()) {
                candidateStem = "\(baseName) (\(suffix))"
                let candidateName = ext.isEmpty ? candidateStem : "\(candidateStem).\(ext)"
                dest = dir.appendingPathComponent(candidateName)
                suffix += 1
            }
            existingStems.insert(candidateStem.lowercased())
            do {
                try fm.copyItem(at: src, to: dest)
            } catch {
                let alert = NSAlert()
                alert.alertStyle = .warning
                alert.messageText = T("皮肤保存失败", "Failed to Save Skin")
                alert.informativeText = T(
                    "无法将皮肤复制到皮肤目录：\(error.localizedDescription)",
                    "Could not copy the skin file into the skins folder: \(error.localizedDescription)"
                )
                alert.runModal()
                return
            }
        }

        // 3. Reload list and select by exact file path; show success alert ONLY if actually selected
        rebuildMenu()
        if let entry = discoveredSkins.first(where: { $0.url.standardizedFileURL == dest.standardizedFileURL }) {
            selectCustomSkin(entry, silent: false)
            let spriteCount = probePack.sprites.count
            let okAlert = NSAlert()
            okAlert.messageText = T("皮肤导入成功", "Skin Imported")
            okAlert.informativeText = T(
                "已导入「\(dest.lastPathComponent)」，识别到 \(spriteCount) 个动作贴图，其余未提供的动作会自动使用默认图兜底。",
                "Imported '\(dest.lastPathComponent)'. Recognized \(spriteCount) action sprite(s); missing actions automatically fall back to the default image."
            )
            okAlert.runModal()
        } else {
            let warnAlert = NSAlert()
            warnAlert.alertStyle = .warning
            warnAlert.messageText = T("皮肤已保存但未能自动选中", "Skin Saved But Not Selected")
            warnAlert.informativeText = T(
                "文件已保存到「\(dest.lastPathComponent)」，但未能从皮肤列表中匹配到对应条目，请打开皮肤目录确认。",
                "Saved '\(dest.lastPathComponent)', but could not match it in the reloaded skin list. Please check the skins folder."
            )
            warnAlert.runModal()
        }
    }

    private func openAccessibilitySettings() {
        let opts = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
        _ = AXIsProcessTrustedWithOptions(opts)
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
            NSWorkspace.shared.open(url)
        }
    }

    private func openInputMonitoringSettings() {
        _ = CGRequestListenEventAccess()
        if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_ListenEvent") {
            NSWorkspace.shared.open(url)
        }
    }

    private func resetAndRequestPermissions() {
        guard !resettingPermissions else { return }
        resettingPermissions = true
        let bundleID = Bundle.main.bundleIdentifier ?? "com.duye0120.catcursor"
        DispatchQueue.global(qos: .userInitiated).async { [weak self] in
            for service in ["Accessibility", "ListenEvent"] {
                let proc = Process()
                proc.executableURL = URL(fileURLWithPath: "/usr/bin/tccutil")
                proc.arguments = ["reset", service, bundleID]
                try? proc.run()
                proc.waitUntilExit()
            }
            DispatchQueue.main.async {
                guard let self = self else { return }
                self.resettingPermissions = false
                let opts = [kAXTrustedCheckOptionPrompt.takeUnretainedValue() as String: true] as CFDictionary
                _ = AXIsProcessTrustedWithOptions(opts)
                _ = CGRequestListenEventAccess()
                if let url = URL(string: "x-apple.systempreferences:com.apple.preference.security?Privacy_Accessibility") {
                    NSWorkspace.shared.open(url)
                }
                self.refreshPermissions(forceRebuild: true)
                NSApplication.shared.activate(ignoringOtherApps: true)
                let alert = NSAlert()
                alert.messageText = self.T("已重置权限记录", "Permissions Reset")
                alert.informativeText = self.T(
                    "已清理旧版失效授权记录，请在系统设置中重新勾选「辅助功能」和「输入监控」里的 CatCursor，勾完 2 秒内自动生效。",
                    "Cleared stale permission entries. Please re-enable CatCursor under Accessibility and Input Monitoring in System Settings; it will take effect automatically within 2 seconds."
                )
                alert.runModal()
            }
        }
    }

    private func checkForUpdates(silent: Bool) {
        if updateCheckRunning || updateInstalling { return }
        updateCheckRunning = true
        Updater.checkLatest { [weak self] res in
            DispatchQueue.main.async {
                guard let self = self else { return }
                self.updateCheckRunning = false
                if !res.success {
                    if silent { return }
                    NSApplication.shared.activate(ignoringOtherApps: true)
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
                        NSApplication.shared.activate(ignoringOtherApps: true)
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

                let bundleURL = Updater.currentAppBundleURL()
                let feasibility = bundleURL.map { Updater.canSelfUpdateInPlace(targetApp: $0) }
                let hasZip = (latest.zipDownloadURL != nil)
                let canInPlace = (bundleURL != nil) && (feasibility?.ok == true) && hasZip

                NSApplication.shared.activate(ignoringOtherApps: true)
                let alert = NSAlert()
                alert.messageText = self.T("发现新版本 \(latest.tagName)", "New Version Available: \(latest.tagName)")
                let notes = latest.notes.trimmingCharacters(in: .whitespacesAndNewlines)
                let shortNotes = notes.count > 360 ? String(notes.prefix(360)) + "..." : notes

                if canInPlace {
                    alert.informativeText = self.T(
                        "当前版本：v\(AppVersion.current)\n\n\(shortNotes)\n\n是否立即下载并原地自动更新（校验签名后自动重启）？",
                        "Current: v\(AppVersion.current)\n\n\(shortNotes)\n\nDownload and install in place now (verifies signature & restarts automatically)?"
                    )
                    alert.addButton(withTitle: self.T("立即自动更新", "Update Automatically"))
                    alert.addButton(withTitle: self.T("前往下载页", "Open Release Page"))
                    alert.addButton(withTitle: self.T("稍后再说", "Later"))
                    let resp = alert.runModal()
                    if resp == .alertFirstButtonReturn {
                        self.performInPlaceUpdate(latest)
                    } else if resp == .alertSecondButtonReturn {
                        if let url = URL(string: latest.htmlURL) {
                            NSWorkspace.shared.open(url)
                        }
                    }
                } else {
                    let reasonHint: String
                    if let f = feasibility, !f.ok {
                        reasonHint = self.T("\n\n\(f.reasonCN)", "\n\n\(f.reasonEN)")
                    } else if !hasZip {
                        reasonHint = self.T(
                            "\n\n提示：该版本未提供 macOS 自动更新压缩包（.zip），请前往下载页手动更新。",
                            "\n\nNote: No macOS auto-update archive (.zip) was found for this release. Please download manually from the release page."
                        )
                    } else {
                        reasonHint = self.T(
                            "\n\n提示：当前运行环境不支持原地自动更新，请前往下载页手动更新。",
                            "\n\nNote: In-place automatic update is unavailable in the current environment. Please download manually from the release page."
                        )
                    }
                    alert.informativeText = self.T(
                        "当前版本：v\(AppVersion.current)\n\n\(shortNotes)\(reasonHint)",
                        "Current: v\(AppVersion.current)\n\n\(shortNotes)\(reasonHint)"
                    )
                    alert.addButton(withTitle: self.T("前往下载页", "Open Release Page"))
                    alert.addButton(withTitle: self.T("稍后再说", "Later"))
                    if alert.runModal() == .alertFirstButtonReturn {
                        if let url = URL(string: latest.htmlURL) {
                            NSWorkspace.shared.open(url)
                        }
                    }
                }
            }
        }
    }

    private func performInPlaceUpdate(_ release: ReleaseInfo) {
        guard !updateInstalling else { return }
        guard let targetAppURL = Updater.currentAppBundleURL() else {
            showUpdateInstallFailure(
                release: release,
                message: T(
                    "未能定位当前 CatCursor.app 应用包路径。",
                    "Could not determine the current CatCursor.app bundle path."
                )
            )
            return
        }
        let feasibility = Updater.canSelfUpdateInPlace(targetApp: targetAppURL)
        guard feasibility.ok else {
            showUpdateInstallFailure(
                release: release,
                message: T(feasibility.reasonCN, feasibility.reasonEN)
            )
            return
        }

        updateInstalling = true
        updateStatusLabel = T("正在下载更新...", "Downloading update...")
        rebuildMenu()

        Updater.downloadAndStageApp(
            release: release,
            statusUpdate: { [weak self] status in
                DispatchQueue.main.async {
                    guard let self = self, self.updateInstalling else { return }
                    self.updateStatusLabel = status
                    self.rebuildMenu()
                }
            },
            completion: { [weak self] result in
                DispatchQueue.main.async {
                    guard let self = self else { return }
                    switch result {
                    case .success(let staged):
                        self.updateStatusLabel = self.T("正在重启更新...", "Restarting to apply update...")
                        self.rebuildMenu()
                        do {
                            try Updater.launchSwapAndRestart(
                                stagedAppURL: staged.stagedApp,
                                targetAppURL: targetAppURL,
                                tempRootURL: staged.tempRoot
                            )
                            NSApp.terminate(nil)
                        } catch {
                            try? FileManager.default.removeItem(at: staged.tempRoot)
                            self.updateInstalling = false
                            self.updateStatusLabel = nil
                            self.rebuildMenu()
                            self.showUpdateInstallFailure(release: release, message: error.localizedDescription)
                        }
                    case .failure(let error):
                        self.updateInstalling = false
                        self.updateStatusLabel = nil
                        self.rebuildMenu()
                        self.showUpdateInstallFailure(release: release, message: error.localizedDescription)
                    }
                }
            }
        )
    }

    private func showUpdateInstallFailure(release: ReleaseInfo, message: String) {
        NSApplication.shared.activate(ignoringOtherApps: true)
        let alert = NSAlert()
        alert.alertStyle = .warning
        alert.messageText = T("自动更新失败", "Automatic Update Failed")
        alert.informativeText = T(
            "无法完成自动更新：\n\(message)\n\n是否改用浏览器打开发布页手动下载？",
            "Could not complete automatic update:\n\(message)\n\nOpen the release page in your browser to download manually?"
        )
        alert.addButton(withTitle: T("改用浏览器打开 Release", "Open Release in Browser"))
        alert.addButton(withTitle: T("稍后再说", "Later"))
        if alert.runModal() == .alertFirstButtonReturn {
            if let url = URL(string: release.htmlURL) {
                NSWorkspace.shared.open(url)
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
        if d.object(forKey: "fullClickThrough") != nil { fullClickThrough = d.bool(forKey: "fullClickThrough") }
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
        d.set(fullClickThrough, forKey: "fullClickThrough")
        d.set(showBones, forKey: "bones")
        d.set(isChinese ? "zh" : "en", forKey: "lang")
    }
}

private final class MenuActionBox: NSObject {
    let handler: () -> Void
    init(_ handler: @escaping () -> Void) { self.handler = handler }
    @objc func invoke() { handler() }
}
