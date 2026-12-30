import Cocoa
import ApplicationServices
import UniformTypeIdentifiers
import Carbon

// MARK: - Main App Delegate (Shared Global Host for Dual Independent CatActors)

final class AppDelegate: NSObject, NSApplicationDelegate {
    private var statusItem: NSStatusItem!
    private var tickTimer: Timer?
    private var globalMonitor: Any?
    private var localMonitor: Any?
    private var hotKeyRef: EventHotKeyRef?
    private var hotKeyHandlerRef: EventHandlerRef?
    private let volumeWatcher = VolumeWatcher()
    private let musicWatcher = MusicOutputWatcher()
    private let caretTracker = AXCaretTracker()
    private let windowSnapshotCache = SharedWindowSnapshotCache()
    private let treatStick = TreatStickController()
    private let laserDot = LaserDotController()
    private let yarnBall = YarnBallController()
    private let clipParcel = ClipParcelController()
    private let screenGlass = ScreenGlassController()
    private let fishTug = FishTugController()
    private let weatherOverlay = WeatherOverlayController()
    private let catBox = CatBoxController()

    // Two completely equal, independent living CatActor instances
    private var primaryCat: CatActor!
    private var partnerCat: CatActor!
    // Centralized Z-order arbitration: only orderFrontRegardless() when topCat changes or restoring from hidden!
    private weak var topCat: CatActor?

    // Shared Settings
    private var isChinese: Bool = true
    private var skin: CatSkin = .siamese
    private var accessory: CatAccessory = .none
    private var customSkin: CustomSkinPack?
    private var discoveredSkins: [CustomSkinEntry] = []
    private var savedCustomSkinName: String?
    private var followMode: FollowMode = .yarnChase
    private var personality: CatPersonality = .curious
    private var scale: CGFloat = 0.78
    private var soundEnabled: Bool = false
    private var keyboardEnabled: Bool = true
    private var musicVibeEnabled: Bool = true
    private var fatigueEnabled: Bool = true
    private var dualCatEnabled: Bool = false
    private var partnerSkinOverride: String? = nil // nil = Smart Auto-Pair (Siamese <-> DarkTabby)
    private var partnerPersonalityOverride: String? = nil // nil / "auto" = contrast pair
    private var partnerAccessory: CatAccessory = .none
    private var perchEnabled: Bool = true
    private var catBoxEnabled: Bool = true
    private var catBoxXRatio: CGFloat = 0.80
    private var catBedSkin: CatBedSkin = .cloudCushion
    private var catBedLayout: CatBedLayout = .auto
    private var unlockedBedSkins: Set<String> = [CatBedSkin.cloudCushion.rawValue]
    private var bedMagnetPrimary: Bool = false
    private var bedMagnetPartner: Bool = false
    private var nightGlowMode: String = "auto" // "auto" | "on" | "off"
    private var weatherMode: String = "off" // "off" | "rain" | "snow" | "firefly" | "auto"
    private var nightWarmth: Float = 0
    private var nightEggAccumSec: CGFloat = 0
    private var shooEnabled: Bool = true
    private var autoHideFullscreen: Bool = true
    private var fullClickThrough: Bool = false
    private var autoBigEggsEnabled: Bool = false
    private var showBones: Bool = false
    private var paused: Bool = false
    private var hiddenForFullscreen: Bool = false
    private var lastFullscreenCheck: TimeInterval = 0
    private var lastAccessibilityTrusted: Bool = false
    private var lastInputMonitoringTrusted: Bool = false
    private var permPollTick: Int = 0
    private var resettingPermissions: Bool = false

    // Shared Input & Frame Sampling State
    private var lastTime: TimeInterval = CACurrentMediaTime()
    private var lastVolumeScalar: Float = 0.5
    private var tickCount: Int = 0
    private var leftDown: Bool = false
    private var dragAccumDist: CGFloat = 0
    private var lastTargetX: CGFloat = 0
    private var lastTargetY: CGFloat = 0
    private var mouseSpeedSmooth: CGFloat = 0
    private var mouseCalmTime: CGFloat = 0
    private var socialSkitCooldown: CGFloat = CGFloat.random(in: 28.0...48.0)
    private var socialSkitActive: Int = 0
    private var socialSkitTimer: CGFloat = 0
    private var peekabooCooldown: CGFloat = CGFloat.random(in: 45.0...85.0)
    private var screenGlassCooldown: CGFloat = CGFloat.random(in: 190.0...260.0)
    private var fishTugCooldown: CGFloat = CGFloat.random(in: 195.0...285.0)
    private var spiderCooldown: CGFloat = CGFloat.random(in: 245.0...360.0)
    private var fishTugPhase: Int = 0 // 0=idle, 1=dash, 2=dualTug, 3=dualRecoil, 4=dualChew, 5=singleShow, 6=singleChew
    private var fishTugPhaseTimer: CGFloat = 0
    private var fishTugIsDual: Bool = false
    private var fishTugLeftSlot: Int = 0
    private var fishTugEggFired: Bool = false
    private var musicPlayAccum: CGFloat = 0
    private var musicStopAccum: CGFloat = 0
    private var musicVibeActive: Bool = false
    private var musicBeatPhase: Float = 0
    private var musicEnergy: Float = 0
    private var globalIdleSeconds: TimeInterval = 0
    private var awayPendingWelcome: Bool = false
    private var lastWelcomeTime: TimeInterval = -999
    private var typingHand: Int = 0
    private var fishTreats: Int = 12
    private var unlockedAccessories: Set<String> = []
    private var discoveredEggs: Set<String> = []
    private static let allEggIds: [String] = [
        "WindowMagnet",
        "WindowPopUp",
        "LiquidPancake",
        "PaperGameOver",
        "FlingBite",
        "PortalHop",
        "TreatLick",
        "LaserHunt",
        "CatBoxPlay",
        "EdgePeekaboo",
        "YarnBallSoccer",
        "MidnightCompanion",
        "ClipboardCourier",
        "GlassBoop",
        "FishTugOfWar",
        "SpiderRighting"
    ]
    private var lastDailyFishDate: String = ""
    private var keystrokeFishAccum: Int = 0
    private var lastPetFishTime: TimeInterval = -999
    private var lastEggFishTime: TimeInterval = -999
    private var treatPurrSoundTimer: CGFloat = 0
    private var treatHintWorkItem: DispatchWorkItem? = nil

    // Shared Shake & Rapid-Circle Dizzy Detection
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

    // Shared Updater & Preferences
    private var availableRelease: ReleaseInfo?
    private var updateCheckRunning: Bool = false
    private var updateInstalling: Bool = false
    private var updateStatusLabel: String? = nil
    private var periodicUpdateTimer: Timer? = nil
    private var settingsWC: SettingsWindowController?

    private func T(_ zh: String, _ en: String) -> String {
        isChinese ? zh : en
    }

    // MARK: - Lifecycle

    func applicationDidFinishLaunching(_ notification: Notification) {
        NSApplication.shared.setActivationPolicy(.accessory)
        ensureSkinsFolderWithReadme()
        loadSettings()
        discoveredSkins = CustomSkinPack.discover(in: skinsDirURL())
        lastAccessibilityTrusted = AXIsProcessTrusted()
        lastInputMonitoringTrusted = CGPreflightListenEventAccess()

        primaryCat = CatActor(slotIndex: 0, windowSnapshotCache: windowSnapshotCache)
        partnerCat = CatActor(slotIndex: 1, windowSnapshotCache: windowSnapshotCache)
        wireActorCallbacks(primaryCat)
        wireActorCallbacks(partnerCat)
        wireCatBoxCallbacks()
        screenGlass.onCatRestored = { [weak self] slot in
            guard let self = self else { return }
            if slot == 0, let p = self.primaryCat {
                p.setScreenGlassHidden(false)
                if !self.paused && !self.hiddenForFullscreen {
                    self.bringCatToFront(p, force: true)
                }
            } else if slot == 1, let s = self.partnerCat {
                s.setScreenGlassHidden(false)
                if !self.paused && !self.hiddenForFullscreen && self.dualCatEnabled {
                    self.bringCatToFront(s, force: true)
                }
            }
        }
        screenGlass.onPawSlapped = { [weak self] in
            self?.discoverEgg("GlassBoop")
        }
        screenGlass.onEnded = { [weak self] in
            self?.rebuildMenu()
        }

        let mouse = NSEvent.mouseLocation
        lastTargetX = mouse.x
        lastTargetY = mouse.y
        lastMouseX = mouse.x
        lastMouseY = mouse.y

        primaryCat.resetPosition(
            x: mouse.x + 36 * scale,
            y: mouse.y - 58 * scale,
            mouseX: mouse.x,
            mouseY: mouse.y
        )
        syncAllCatSettings()

        setupStatusBar()

        // Restore previously chosen custom skin (after statusItem exists!)
        if let savedName = savedCustomSkinName,
           let match = discoveredSkins.first(where: { $0.name.caseInsensitiveCompare(savedName) == .orderedSame }) {
            selectCustomSkin(match, silent: true)
        }

        applyHostVisibility()
        setupInputMonitors()
        registerGlobalMenuHotKey()
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(onAppDidBecomeActive(_:)),
            name: NSApplication.didBecomeActiveNotification,
            object: nil
        )
        NotificationCenter.default.addObserver(
            self,
            selector: #selector(onScreenParametersChanged(_:)),
            name: NSApplication.didChangeScreenParametersNotification,
            object: nil
        )

        volumeWatcher.onVolumeChanged = { [weak self] vol in
            DispatchQueue.main.async {
                guard let self = self, !self.paused, !self.hiddenForFullscreen else { return }
                self.lastVolumeScalar = vol
                self.syncAllCatSettings()
                self.primaryCat.notifyVolumeMeow(volumeScalar: vol, delay: 0, playSound: true)
                if self.dualCatEnabled && self.partnerCat.isVisible {
                    self.partnerCat.notifyVolumeMeow(volumeScalar: vol, delay: 0.10, playSound: false)
                }
            }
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

        DispatchQueue.main.asyncAfter(deadline: .now() + 6.0) { [weak self] in
            self?.checkForUpdates(silent: true)
        }

        let updateTimer = Timer(timeInterval: 6 * 3600, repeats: true) { [weak self] _ in
            self?.checkForUpdates(silent: true)
        }
        updateTimer.tolerance = 300
        RunLoop.main.add(updateTimer, forMode: .common)
        periodicUpdateTimer = updateTimer
    }

    func applicationShouldHandleReopen(_ sender: NSApplication, hasVisibleWindows flag: Bool) -> Bool {
        openSettingsWindow()
        return false
    }

    func applicationWillTerminate(_ notification: Notification) {
        treatHintWorkItem?.cancel()
        if treatStick.isActive {
            putAwayCatTreat(popOut: false, skipMenuRebuild: true)
        }
        if laserDot.isActive {
            stopLaserMode(confused: false, skipMenuRebuild: true)
        }
        if yarnBall.isActive {
            stopYarnBall(immediate: true, skipMenuRebuild: true)
        }
        clipParcel.hideImmediate()
        screenGlass.onCatRestored = nil
        screenGlass.onPawSlapped = nil
        screenGlass.onEnded = nil
        screenGlass.cancelImmediate()
        stopFishTug(skipMenuRebuild: true)
        weatherOverlay.hideImmediate()
        catBox.hideImmediate()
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

    @objc private func onScreenParametersChanged(_ notification: Notification) {
        if yarnBall.isActive {
            stopYarnBall(immediate: true)
        }
        clipParcel.hideImmediate()
        screenGlass.cancelImmediate()
        stopFishTug(skipMenuRebuild: true)
        weatherOverlay.refreshScreenGeometry()
        if let p = primaryCat { p.cancelPeekaboo(snapInside: true); p.cancelSpiderRighting(snapInside: true) }
        if let s = partnerCat { s.cancelPeekaboo(snapInside: true); s.cancelSpiderRighting(snapInside: true) }
        catBox.refreshPlacement()
        syncInBedCatPositions()
        syncCatBoxZOrder()
    }

    private func syncInBedCatPositions() {
        if let p = primaryCat, p.isInBox {
            let seat = catBox.slotSeat(slotIndex: p.boxSlotIndex)
            p.syncBoxPosition(seatX: seat.x, seatY: seat.y, centerX: catBox.centerWorldX, rimY: catBox.rimWorldY)
        }
        if let s = partnerCat, dualCatEnabled && s.isInBox {
            let seat = catBox.slotSeat(slotIndex: s.boxSlotIndex)
            s.syncBoxPosition(seatX: seat.x, seatY: seat.y, centerX: catBox.centerWorldX, rimY: catBox.rimWorldY)
        }
    }

    private func occupiedBedSlots(excluding excludedCat: CatActor? = nil) -> Set<Int> {
        var occupied = Set<Int>()
        if let p = primaryCat, p !== excludedCat, p.isVisible, (p.boxPhase == 1 || p.boxPhase == 2 || p.boxPhase == 3) {
            occupied.insert(p.boxSlotIndex)
        }
        if dualCatEnabled, let s = partnerCat, s !== excludedCat, s.isVisible, (s.boxPhase == 1 || s.boxPhase == 2 || s.boxPhase == 3) {
            occupied.insert(s.boxSlotIndex)
        }
        return occupied
    }

    private func wakeAllCatsFromBed() {
        if let p = primaryCat, p.isInBox || p.boxPhase == 1 {
            p.exitBox(hop: true)
        }
        if dualCatEnabled, let s = partnerCat, s.isInBox || s.boxPhase == 1 {
            s.exitBox(hop: true)
        }
    }

    private func isBedSkinUnlocked(_ s: CatBedSkin) -> Bool {
        return s.isFreeByDefault || unlockedBedSkins.contains(s.rawValue)
    }

    @discardableResult
    private func selectOrUnlockBedSkin(_ s: CatBedSkin) -> Bool {
        if !isBedSkinUnlocked(s) {
            let price = s.fishPrice
            guard fishTreats >= price else {
                showTransientTreatHint(T("小鱼干不足（需要 \(price) 🐟），摸摸头或打字就能攒啦", "Need \(price) 🐟 — pet or type to earn more"))
                return false
            }
            fishTreats -= price
            unlockedBedSkins.insert(s.rawValue)
        }
        catBedSkin = s
        syncCatBoxConfiguration()
        syncInBedCatPositions()
        saveSettings()
        rebuildMenu()
        return true
    }

    private func enforceBedCapacity() {
        let limit = catBox.maxSlots
        var occupants: [CatActor] = []
        if let p = primaryCat, p.isVisible && (p.boxPhase == 1 || p.boxPhase == 2 || p.boxPhase == 3) {
            occupants.append(p)
        }
        if dualCatEnabled, let s = partnerCat, s.isVisible && (s.boxPhase == 1 || s.boxPhase == 2 || s.boxPhase == 3) {
            occupants.append(s)
        }
        if limit <= 1 {
            if occupants.count == 1 {
                let only = occupants[0]
                if only.boxSlotIndex != 0 {
                    let seat0 = catBox.slotSeat(slotIndex: 0)
                    only.moveToBedSlot(0, seat: seat0, centerX: catBox.centerWorldX, rimY: catBox.rimWorldY)
                }
            } else if occupants.count >= 2 {
                let keeper: CatActor
                if let pinned = occupants.first(where: { $0.bedPinnedQuiet }) {
                    keeper = pinned
                } else if let slotZero = occupants.first(where: { $0.boxSlotIndex == 0 }) {
                    keeper = slotZero
                } else {
                    keeper = occupants[0]
                }
                if keeper.boxSlotIndex != 0 {
                    let seat0 = catBox.slotSeat(slotIndex: 0)
                    keeper.moveToBedSlot(0, seat: seat0, centerX: catBox.centerWorldX, rimY: catBox.rimWorldY)
                }
                for other in occupants where other !== keeper {
                    other.exitBox(hop: true)
                }
            }
        } else {
            for c in occupants where c.boxSlotIndex >= limit {
                c.exitBox(hop: true)
            }
        }
        syncInBedCatPositions()
    }

    private func setCatBedLayout(_ next: CatBedLayout) {
        catBedLayout = next
        syncCatBoxConfiguration()
        enforceBedCapacity()
        saveSettings()
        rebuildMenu()
    }

    private func buildCatBedMenu() -> NSMenu {
        let menu = NSMenu()
        let treatActiveNow = treatStick.isActive && !treatStick.isPopping
        let treatTitle = treatActiveNow
            ? T("收起猫条", "Put Away Cat Treat")
            : T("🍖 喂一根猫条 (2 🐟)", "🍖 Feed Cat Treat (2 🐟)")
        let treatItem = makeItem(treatTitle) { [weak self] in self?.toggleCatTreat() }
        if !treatActiveNow && fishTreats < TreatStickController.treatCost {
            treatItem.isEnabled = false
        }
        menu.addItem(treatItem)

        let yarnActiveNow = yarnBall.isActive && !yarnBall.isFadingOut
        let yarnTitle = yarnActiveNow
            ? T("⏹ 收起毛线球", "⏹ Put Away Yarn Ball")
            : T("🧶 扔个毛线球", "🧶 Toss Yarn Ball")
        menu.addItem(makeItem(yarnTitle) { [weak self] in self?.toggleYarnBall() })

        let laserTitle = laserDot.isActive
            ? T("⏹ 关闭激光笔", "⏹ Stop Laser Pointer")
            : T("🔴 激光笔逗猫", "🔴 Laser Pointer")
        menu.addItem(makeItem(laserTitle) { [weak self] in self?.toggleLaserMode() })

        let glassTitle = screenGlass.isActive
            ? T("🐾 关闭贴贴屏幕", "🐾 Close Screen Press")
            : T("🐾 贴贴屏幕", "🐾 Press on Screen")
        menu.addItem(makeItem(glassTitle, checked: screenGlass.isActive) { [weak self] in self?.toggleScreenGlassShow() })
        let fishTitle = fishTug.isActive
            ? T("⏹ 收起大鱼干", "⏹ Put Away Golden Fish")
            : T("🐟 扔条大鱼干", "🐟 Toss Golden Fish")
        menu.addItem(makeItem(fishTitle) { [weak self] in self?.toggleFishTug() })
        menu.addItem(makeItem(T("🕷️ 爬墙翻正", "🕷️ Spider Cat Climb")) { [weak self] in self?.triggerSpiderCat() })

        let weatherRoot = NSMenuItem(title: T("☔ 桌面微气候", "☔ Desktop Micro-Weather"), action: nil, keyEquivalent: "")
        let weatherSub = NSMenu()
        for (val, label) in weatherMenuOptions() {
            weatherSub.addItem(makeItem(label, checked: weatherMode == val) { [weak self] in
                self?.setWeatherMode(val)
            })
        }
        weatherRoot.submenu = weatherSub
        menu.addItem(weatherRoot)

        menu.addItem(.separator())

        let skinRoot = NSMenuItem(title: T("🎨 切换猫窝皮肤", "🎨 Cat Bed Skin"), action: nil, keyEquivalent: "")
        let skinSub = NSMenu()
        for opt in CatBedSkin.allCases {
            let unlocked = isBedSkinUnlocked(opt)
            let base = "\(opt.iconEmoji) \(opt.localizedDisplayName(isChinese: isChinese))"
            let title = unlocked ? base : "\(base) (🔒 \(opt.fishPrice)🐟)"
            let item = makeItem(title, checked: catBedSkin == opt) { [weak self] in
                _ = self?.selectOrUnlockBedSkin(opt)
            }
            if !unlocked && fishTreats < opt.fishPrice {
                item.isEnabled = false
            }
            skinSub.addItem(item)
        }
        skinRoot.submenu = skinSub
        menu.addItem(skinRoot)

        let layoutRoot = NSMenuItem(title: T("🏠 猫窝房型", "🏠 Bed Layout"), action: nil, keyEquivalent: "")
        let layoutSub = NSMenu()
        let layoutOpts: [(CatBedLayout, String)] = [
            (.auto, T("自动（跟随单双猫）", "Auto (Follow Single/Dual)")),
            (.single, T("单人间", "Single Bed")),
            (.double, T("双人间", "Double Bed"))
        ]
        for (val, label) in layoutOpts {
            layoutSub.addItem(makeItem(label, checked: catBedLayout == val) { [weak self] in
                self?.setCatBedLayout(val)
            })
        }
        layoutRoot.submenu = layoutSub
        menu.addItem(layoutRoot)

        menu.addItem(.separator())

        var hasAnyCatInBed = false
        if let p = primaryCat, p.isVisible && (p.isInBox || p.boxPhase == 1) {
            hasAnyCatInBed = true
        }
        if dualCatEnabled, let s = partnerCat, s.isVisible && (s.isInBox || s.boxPhase == 1) {
            hasAnyCatInBed = true
        }
        if hasAnyCatInBed {
            menu.addItem(makeItem(T("🐾 叫猫出窝", "🐾 Wake Cat Out of Bed")) { [weak self] in
                self?.wakeAllCatsFromBed()
            })
        }

        menu.addItem(makeItem(T("🙈 隐藏猫窝", "🙈 Hide Cat Bed")) { [weak self] in
            guard let self = self else { return }
            self.catBoxEnabled = false
            self.syncAllCatSettings()
            self.saveSettings()
            self.rebuildMenu()
        })

        return menu
    }

    private func popupCatBedMenu(at screenPt: NSPoint) {
        let menu = buildCatBedMenu()
        menu.popUp(positioning: nil, at: screenPt, in: nil)
    }

    private func wireCatBoxCallbacks() {
        catBox.onBoxMoved = { [weak self] in
            self?.syncInBedCatPositions()
        }
        catBox.onBoxDragEnded = { [weak self] ratio in
            guard let self = self else { return }
            self.catBoxXRatio = max(0.04, min(0.96, ratio))
            self.saveSettings()
        }
        catBox.onBoxClicked = { [weak self] clickPt in
            self?.handleCatBoxClicked(at: clickPt)
        }
        catBox.onDoubleClickWakeAll = { [weak self] in
            self?.wakeAllCatsFromBed()
        }
        catBox.onRightClickMenu = { [weak self] screenPt in
            self?.popupCatBedMenu(at: screenPt)
        }
        catBox.onBuildContextMenu = { [weak self] in
            return self?.buildCatBedMenu()
        }
    }

    private func handleCatBoxClicked(at clickPt: NSPoint) {
        guard !paused, !hiddenForFullscreen, catBoxEnabled else { return }
        guard let pCat = primaryCat, let sCat = partnerCat else { return }
        let pIn = pCat.isVisible && pCat.isInBox
        let sIn = dualCatEnabled && sCat.isVisible && sCat.isInBox
        if pIn || sIn {
            let activeActor: CatActor
            let upperPerch: Bool
            if pIn && sIn {
                if catBox.skin == .catTree {
                    let slot0Y = catBox.slotSeat(slotIndex: 0).y
                    let slot1Y = catBox.slotSeat(slotIndex: 1).y
                    let clickUpper = clickPt.y >= (slot0Y + slot1Y) * 0.5
                    let targetSlot = clickUpper ? 0 : 1
                    activeActor = (pCat.boxSlotIndex == targetSlot) ? pCat : sCat
                    upperPerch = (activeActor.boxSlotIndex == 0)
                } else {
                    activeActor = (abs(clickPt.x - pCat.catX) <= abs(clickPt.x - sCat.catX)) ? pCat : sCat
                    upperPerch = false
                }
            } else {
                activeActor = pIn ? pCat : sCat
                upperPerch = (catBox.skin == .catTree) && (!catBox.isDouble || activeActor.boxSlotIndex == 0)
            }
            catBox.triggerPokePaw(toward: clickPt, skin: activeActor.skin, upperPerch: upperPerch)
            if pIn { pCat.reactToBoxPoke(from: clickPt) }
            if sIn { sCat.reactToBoxPoke(from: clickPt) }
            discoverEgg("CatBoxPlay")
        } else {
            catBox.triggerEmptyWobble()
            let occupied = occupiedBedSlots()
            guard let freeSlot = catBox.pickDropSlot(dropPoint: clickPt, occupiedSlots: occupied) else { return }
            let dP = pCat.isVisible ? hypot(catBox.centerWorldX - pCat.catX, catBox.rimWorldY - pCat.catY) : .greatestFiniteMagnitude
            let dS = (dualCatEnabled && sCat.isVisible) ? hypot(catBox.centerWorldX - sCat.catX, catBox.rimWorldY - sCat.catY) : .greatestFiniteMagnitude
            let targetCat: CatActor?
            if dP <= dS && dP < 460 * scale && pCat.isGroundFree {
                targetCat = pCat
            } else if dS < 460 * scale && dualCatEnabled && sCat.isGroundFree {
                targetCat = sCat
            } else if dP < 460 * scale && pCat.isGroundFree {
                targetCat = pCat
            } else {
                targetCat = nil
            }
            let seat = catBox.slotSeat(slotIndex: freeSlot)
            targetCat?.attractToEmptyBox(slotIndex: freeSlot, seatX: seat.x, seatY: seat.y, centerX: catBox.centerWorldX, rimY: catBox.rimWorldY)
        }
    }

    private func syncCatBoxZOrder() {
        guard let pCat = primaryCat, let sCat = partnerCat else { return }
        if catBox.isVisible {
            var cats: [CatActor] = [pCat]
            if dualCatEnabled { cats.append(sCat) }
            let overlayActive = treatStick.isActive || laserDot.isActive || yarnBall.isActive
            catBox.ensureZOrder(cats: cats, topCat: topCat, treatOrLaserActive: overlayActive)
        }
        if yarnBall.isActive {
            yarnBall.orderFront()
        }
        if clipParcel.isActive {
            clipParcel.orderFront()
        }
        if screenGlass.isActive {
            screenGlass.orderFront()
        }
        if fishTug.isActive {
            fishTug.orderFront()
        }
    }

    private func syncCatBoxConfiguration() {
        let hostHidden = paused || hiddenForFullscreen
        let blocked = treatStick.isActive || laserDot.isActive || yarnBall.isActive || fishTug.isActive || fullClickThrough
        let pawSkin: CatSkin = primaryCat?.skin ?? skin
        catBox.configure(
            enabled: catBoxEnabled,
            xRatio: catBoxXRatio,
            scale: scale,
            skin: catBedSkin,
            layout: catBedLayout,
            dualCatEnabled: dualCatEnabled,
            pawSkin: pawSkin,
            hostHidden: hostHidden,
            interactiveBlocked: blocked
        )
        syncInBedCatPositions()
        syncCatBoxZOrder()
    }

    private func wireActorCallbacks(_ cat: CatActor) {
        cat.onRequestFront = { [weak self] target in
            self?.bringCatToFront(target)
        }
        cat.onMouseDownOwned = { [weak self] owner, _ in
            guard let self = self else { return }
            self.cancelSocialSkit()
            self.leftDown = true
            self.dragAccumDist = 0
            self.bringCatToFront(owner)
            let sib: CatActor? = (owner === self.primaryCat) ? self.partnerCat : self.primaryCat
            sib?.applyIgnoresMouseEvents(true)
        }
        cat.onMouseUpReleased = { [weak self] _ in
            guard let self = self else { return }
            self.leftDown = false
            self.dragAccumDist = 0
        }
        cat.onStateSummaryChanged = { [weak self] in
            self?.rebuildMenu()
        }
        cat.onPetPurrReward = { [weak self] in
            self?.handlePetPurrReward()
        }
        cat.onEasterEggReward = { [weak self] in
            self?.handleEasterEggReward()
        }
        cat.onEggDiscovered = { [weak self] eggId in
            self?.discoverEgg(eggId)
        }
        cat.onYarnBallBatted = { [weak self] cx, cy, slot in
            self?.yarnBall.batByCat(fromCatX: cx, fromCatY: cy, catSlot: slot)
        }
        cat.onSnowPawPrint = { [weak self] pt, sc in
            self?.weatherOverlay.addPawPrint(at: pt, scale: sc)
        }
        cat.onBoxPhaseChanged = { [weak self] changed in
            guard let self = self else { return }
            if changed.boxPhase != 2 && changed.boxPhase != 3 {
                if let pCat = self.primaryCat, let sCat = self.partnerCat {
                    let sib: CatActor = (changed === pCat) ? sCat : pCat
                    if !self.catBox.isDouble && sib.isVisible && sib.boxPhase == 2 && sib.hasBoxMate {
                        sib.setBoxMateOffsetX(0)
                    }
                }
            }
            self.syncCatBoxZOrder()
        }
        cat.onBoxSqueezeTriggered = { [weak self] in
            guard let self = self else { return }
            self.catBox.triggerSqueezeBulge()
            self.discoverEgg("CatBoxPlay")
        }
        cat.onBedDropRequested = { [weak self] actor, dropPt in
            guard let self = self else { return nil }
            let occupied = self.occupiedBedSlots(excluding: actor)
            guard let slot = self.catBox.pickDropSlot(dropPoint: dropPt, occupiedSlots: occupied) else { return nil }
            self.catBox.triggerSqueezeBulge()
            self.discoverEgg("CatBoxPlay")
            return slot
        }
        cat.onBedMagnetStateChanged = { [weak self] actor, active in
            guard let self = self else { return }
            if actor === self.primaryCat {
                self.bedMagnetPrimary = active
            } else {
                self.bedMagnetPartner = active
            }
            self.catBox.setMagnetHighlight(self.bedMagnetPrimary || self.bedMagnetPartner)
        }
        cat.onBedHeadClicked = { [weak self] actor, clickPt in
            guard let self = self else { return }
            let upperPerch = (self.catBox.skin == .catTree) && (!self.catBox.isDouble || actor.boxSlotIndex == 0)
            self.catBox.triggerPokePaw(toward: clickPt, skin: actor.skin, upperPerch: upperPerch)
            actor.reactToBoxPoke(from: clickPt)
            self.discoverEgg("CatBoxPlay")
        }
        cat.onBedDoubleClicked = { [weak self] in
            self?.wakeAllCatsFromBed()
        }
        cat.onBedRightClicked = { [weak self] screenPt in
            self?.popupCatBedMenu(at: screenPt)
        }
    }

    // MARK: - Centralized Z-Order Arbitration (0 Flicker)

    func bringCatToFront(_ cat: CatActor, force: Bool = false) {
        guard !paused && !hiddenForFullscreen else { return }
        if force || !cat.isVisible {
            cat.panel.orderFrontRegardless()
            cat.markForceRedraw()
            topCat = cat
            syncCatBoxZOrder()
            return
        }
        if topCat !== cat {
            cat.panel.orderFrontRegardless()
            topCat = cat
            syncCatBoxZOrder()
        }
    }

    private func applyHostVisibility() {
        primaryCat.setHostVisibility(paused: paused, hiddenForFullscreen: hiddenForFullscreen)
        partnerCat.setHostVisibility(paused: paused, hiddenForFullscreen: hiddenForFullscreen)
        let showMain = !paused && !hiddenForFullscreen
        let showPartner = showMain && dualCatEnabled

        if !showMain {
            if treatStick.isActive {
                treatStick.hideImmediate()
            }
            if laserDot.isActive {
                stopLaserMode(confused: false, skipMenuRebuild: true)
            }
            if yarnBall.isActive {
                stopYarnBall(immediate: true, skipMenuRebuild: true)
            }
            clipParcel.hideImmediate()
            screenGlass.cancelImmediate()
            stopFishTug(skipMenuRebuild: true)
            weatherOverlay.hideImmediate()
            primaryCat.cancelSpiderRighting(snapInside: true)
            partnerCat.cancelSpiderRighting(snapInside: true)
            musicPlayAccum = 0
            musicStopAccum = 0
            musicVibeActive = false
            musicEnergy = 0
            primaryCat.clearClipCarry()
            partnerCat.clearClipCarry()
            primaryCat.hide()
            if topCat === primaryCat { topCat = nil }
        }
        if !showPartner {
            if screenGlass.isActive && screenGlass.activeCatSlot == 1 {
                screenGlass.cancelImmediate()
            }
            if partnerCat.isVisible {
                if partnerCat.boxPhase != 0 { partnerCat.exitBox(hop: false) }
                partnerCat.clearPendingInteractionState()
                partnerCat.hide()
            }
            if topCat === partnerCat { topCat = nil }
            if primaryCat.boxPhase == 2 && primaryCat.hasBoxMate {
                primaryCat.setBoxMateOffsetX(0)
            }
            bedMagnetPartner = false
            catBox.setMagnetHighlight(bedMagnetPrimary)
        }

        if showPartner {
            let cur = NSEvent.mouseLocation
            let work = primaryCat.screenContainingOrNearest(cur)?.visibleFrame
                ?? NSScreen.main?.visibleFrame
                ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
            partnerCat.ensureInitializedNear(mainX: primaryCat.catX, mainY: primaryCat.catY, mouseX: cur.x, mouseY: cur.y, work: work)
        }

        // Preserve existing topCat ordering when restoring from hidden without needless reordering
        // Skip any cat currently hidden for the screen-glass close-up show to prevent frozen double-cats.
        if showMain && showPartner {
            if topCat === partnerCat {
                if !primaryCat.isVisible && !primaryCat.screenGlassHidden { bringCatToFront(primaryCat, force: true) }
                if !partnerCat.isVisible && !partnerCat.screenGlassHidden { bringCatToFront(partnerCat, force: true) }
            } else {
                if !partnerCat.isVisible && !partnerCat.screenGlassHidden { bringCatToFront(partnerCat, force: true) }
                if !primaryCat.isVisible && !primaryCat.screenGlassHidden { bringCatToFront(primaryCat, force: true) }
            }
        } else if showMain {
            if !primaryCat.isVisible && !primaryCat.screenGlassHidden { bringCatToFront(primaryCat, force: true) }
        }
        syncCatBoxConfiguration()
        enforceBedCapacity()
    }

    private func syncPartnerVisibility() {
        applyHostVisibility()
    }

    private func syncAllCatSettings() {
        let primarySnap = CatSettingsSnapshot(
            skin: skin,
            customSkin: customSkin,
            accessory: accessory,
            scale: scale,
            personality: personality,
            followMode: followMode,
            soundEnabled: soundEnabled,
            keyboardEnabled: keyboardEnabled,
            musicVibeEnabled: musicVibeEnabled,
            fatigueEnabled: fatigueEnabled,
            perchEnabled: perchEnabled,
            catBoxEnabled: catBoxEnabled,
            shooEnabled: shooEnabled,
            fullClickThrough: fullClickThrough,
            showBones: showBones,
            lastVolumeScalar: lastVolumeScalar
        )
        primaryCat.applySettings(primarySnap)

        // Partner keeps independent 3D cat fur, independent personality & independent accessory!
        let partnerSkin = CatActor.resolvePartnerSkin(mainSkin: skin, overrideRaw: partnerSkinOverride)
        let partnerPersonality = CatActor.resolvePartnerPersonality(mainPersonality: personality, overrideRaw: partnerPersonalityOverride)
        var partnerSnap = primarySnap
        partnerSnap.skin = partnerSkin
        partnerSnap.customSkin = nil
        partnerSnap.personality = partnerPersonality
        partnerSnap.accessory = partnerAccessory
        partnerCat.applySettings(partnerSnap)
        syncCatBoxConfiguration()
    }

    private func cancelSocialSkit() {
        guard let pCat = primaryCat, let sCat = partnerCat else { return }
        guard socialSkitActive != 0 || pCat.socialSkitKind != 0 || sCat.socialSkitKind != 0 else { return }
        socialSkitActive = 0
        socialSkitTimer = 0
        pCat.clearSocialSkit()
        sCat.clearSocialSkit()
        socialSkitCooldown = CGFloat.random(in: 28.0...48.0)
    }

    private func tryUpdateSocialSkits(dt: CGFloat, cur: NSPoint, moveDelta: CGFloat) {
        guard let pCat = primaryCat, let sCat = partnerCat else { return }
        if treatStick.isActive || laserDot.isActive || yarnBall.isActive || fishTug.isActive || pCat.isSpiderActive || sCat.isSpiderActive || pCat.laserConfusedTimer > 0 || sCat.laserConfusedTimer > 0 || !dualCatEnabled || paused || hiddenForFullscreen || !sCat.isVisible {
            cancelSocialSkit()
            return
        }
        if moveDelta > 1.5 || mouseSpeedSmooth > 22 {
            cancelSocialSkit()
            return
        }
        if socialSkitActive != 0 {
            socialSkitTimer -= dt
            let pStill = (pCat.socialSkitKind != 0)
            let sStill = (sCat.socialSkitKind != 0)
            if socialSkitActive == 3 {
                // Cuddle nap ends cleanly once the walking cat settles or the sleeper wakes/moves
                let validNap = (pStill && sCat.state == .sleep && sCat.isGroundFree)
                    || (sStill && pCat.state == .sleep && pCat.isGroundFree)
                if !validNap || socialSkitTimer <= 0 {
                    socialSkitActive = 0
                    socialSkitTimer = 0
                    if pStill && sCat.state != .sleep { pCat.clearSocialSkit() }
                    if sStill && pCat.state != .sleep { sCat.clearSocialSkit() }
                    socialSkitCooldown = CGFloat.random(in: 28.0...48.0)
                }
            } else if (!pStill && !sStill) || socialSkitTimer <= 0 {
                cancelSocialSkit()
            }
            return
        }

        guard mouseCalmTime > 3.5 else { return }
        let work = pCat.screenContainingOrNearest(NSPoint(x: (pCat.catX + sCat.catX) * 0.5, y: (pCat.catY + sCat.catY) * 0.5))?.visibleFrame
            ?? NSScreen.main?.visibleFrame
            ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let catHalfW: CGFloat = 38 * scale
        let catBottom: CGFloat = 36 * scale
        let catTop: CGFloat = 42 * scale
        let minX = work.minX + catHalfW
        let maxX = max(minX, work.maxX - catHalfW)
        let minY = work.minY + catBottom
        let maxY = max(minY, work.maxY - catTop)

        // 3. Cuddle Nap: if one cat is already sleeping on ground and the other gets sleepy, walk over and curl up beside it!
        func tryCuddleNap(sleeper: CatActor, walker: CatActor) -> Bool {
            guard sleeper.isVisible, sleeper.isGroundFree, sleeper.state == .sleep, !sleeper.imeAvoidActive else { return false }
            guard walker.isVisible, walker.isGroundFree, !walker.isExhausted,
                  walker.pouncePhase == 0, walker.skidPhase == 0, walker.overrideDuration <= 0,
                  walker.state != .sleep, walker.state != .lieDown, walker.state != .spinAndFall, walker.state != .roll,
                  !walker.isWatchingCarriedSibling, walker.socialSkitKind == 0,
                  (!walker.perchEnabled || walker.personality == .lazy),
                  walker.idleSeconds >= max(0, walker.floorNapBudget - 0.8) else { return false }
            let d = hypot(walker.catX - sleeper.catX, walker.catY - sleeper.catY)
            guard d > 58 * scale && d < 520 * scale else { return false }
            let preferRight = (walker.catX >= sleeper.catX)
            let rightX = sleeper.catX + 46 * scale
            let leftX = sleeper.catX - 46 * scale
            let sideX: CGFloat
            if preferRight && rightX <= maxX { sideX = rightX }
            else if !preferRight && leftX >= minX { sideX = leftX }
            else if rightX <= maxX { sideX = rightX }
            else { sideX = max(minX, leftX) }
            let gy = max(minY, min(maxY, sleeper.catY))
            walker.startSocialSkit(kind: 3, goalX: sideX, goalY: gy, lookX: sleeper.catX, lookY: sleeper.catY, duration: 5.5, delay: 0, isInitiator: true)
            socialSkitActive = 3
            socialSkitTimer = 5.5
            return true
        }

        if tryCuddleNap(sleeper: pCat, walker: sCat) || tryCuddleNap(sleeper: sCat, walker: pCat) {
            return
        }

        socialSkitCooldown -= dt
        guard socialSkitCooldown <= 0 else { return }
        guard pCat.canJoinSocialSkit && sCat.canJoinSocialSkit else { return }

        let dx = sCat.catX - pCat.catX
        let dy = sCat.catY - pCat.catY
        let dist = hypot(dx, dy)
        let pLively = (pCat.personality == .curious || pCat.personality == .clingy || pCat.personality == .chaotic)
        let sLively = (sCat.personality == .curious || sCat.personality == .clingy || sCat.personality == .chaotic)

        // Build candidate list based on distance & personality
        var candidates: [Int] = []
        if dist < 125 * scale { candidates.append(1) } // Cuddle Nuzzle
        if dist < 150 * scale && (pLively || sLively) { candidates.append(2) } // Playful Tap
        guard let pick = candidates.randomElement() else {
            socialSkitCooldown = CGFloat.random(in: 8.0...16.0)
            return
        }

        if pick == 1 {
            // 1. Cuddle Nuzzle (~2.0s)
            let midX = max(minX + 24 * scale, min(maxX - 24 * scale, (pCat.catX + sCat.catX) * 0.5))
            let midY = max(minY, min(maxY, (pCat.catY + sCat.catY) * 0.5))
            let pOnLeft = (pCat.catX <= sCat.catX)
            let pGoalX = max(minX, min(maxX, midX + (pOnLeft ? -23 * scale : 23 * scale)))
            let sGoalX = max(minX, min(maxX, midX + (pOnLeft ? 23 * scale : -23 * scale)))
            pCat.startSocialSkit(kind: 1, goalX: pGoalX, goalY: midY, lookX: sCat.catX, lookY: sCat.catY, duration: 2.0, delay: 0, isInitiator: true)
            sCat.startSocialSkit(kind: 1, goalX: sGoalX, goalY: midY, lookX: pCat.catX, lookY: pCat.catY, duration: 2.0, delay: 0, isInitiator: false)
            socialSkitActive = 1
            socialSkitTimer = 2.05
        } else {
            // 2. Playful Tap (~1.3s)
            let initIsPrimary: Bool
            if pLively && sLively { initIsPrimary = Bool.random() }
            else { initIsPrimary = pLively }
            let initiator: CatActor = initIsPrimary ? pCat : sCat
            let responder: CatActor = initIsPrimary ? sCat : pCat
            let side: CGFloat = (initiator.catX <= responder.catX) ? -1 : 1
            let gx = max(minX, min(maxX, responder.catX + side * 54 * scale))
            let gy = max(minY, min(maxY, responder.catY))
            initiator.startSocialSkit(kind: 2, goalX: gx, goalY: gy, lookX: responder.catX, lookY: responder.catY, duration: 1.3, delay: 0, isInitiator: true)
            responder.startSocialSkit(kind: 2, goalX: responder.catX, goalY: responder.catY, lookX: initiator.catX, lookY: initiator.catY, duration: 1.3, delay: 0.22, isInitiator: false)
            socialSkitActive = 2
            socialSkitTimer = 1.35
        }
    }

    private func clearPendingInteractionState() {
        cancelSocialSkit()
        if treatStick.isActive {
            putAwayCatTreat(popOut: false)
        }
        if laserDot.isActive {
            stopLaserMode(confused: false)
        }
        if yarnBall.isActive {
            stopYarnBall(immediate: true)
        }
        clipParcel.hideImmediate()
        screenGlass.cancelImmediate()
        stopFishTug(skipMenuRebuild: true)
        primaryCat.cancelSpiderRighting(snapInside: true)
        partnerCat.cancelSpiderRighting(snapInside: true)
        leftDown = false
        dragAccumDist = 0
        shakeFlips.removeAll()
        circleSpinAccum = 0
        lastSpinDirX = 0
        lastSpinDirY = 0
        caretTracker.clearCaret()
        primaryCat.clearPendingInteractionState()
        partnerCat.clearPendingInteractionState()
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

    private func registerGlobalMenuHotKey() {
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
            RegisterEventHotKey(UInt32(kVK_ANSI_C), UInt32(optionKey | shiftKey), hotKeyID, GetApplicationEventTarget(), 0, &hotKeyRef)
        }
    }

    private func popupMenuAtMouse() {
        rebuildMenu()
        guard let menu = statusItem.menu else { return }
        NSApplication.shared.activate(ignoringOtherApps: true)
        menu.popUp(positioning: nil, at: NSEvent.mouseLocation, in: nil)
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

    private func primaryScreenHeight() -> CGFloat {
        return NSScreen.screens.first(where: { $0.frame.origin == .zero })?.frame.height
            ?? NSScreen.screens.first?.frame.height
            ?? 900
    }

    private func isFrontmostFullscreen(now: CFTimeInterval = CACurrentMediaTime()) -> Bool {
        guard let front = NSWorkspace.shared.frontmostApplication else { return false }
        let ownPid = ProcessInfo.processInfo.processIdentifier
        if front.processIdentifier == ownPid { return false }
        if front.bundleIdentifier == "com.apple.finder" { return false }
        let visibleWindows = windowSnapshotCache.getWindows(now: now, ownPid: ownPid, primaryHeight: primaryScreenHeight())
        let pid = front.processIdentifier
        for w in visibleWindows {
            guard w.ownerPid == pid, w.cocoaRect.width > 300, w.cocoaRect.height > 200 else { continue }
            for scr in NSScreen.screens {
                if abs(w.cocoaRect.width - scr.frame.width) <= 4 && abs(w.cocoaRect.height - scr.frame.height) <= 4 {
                    return true
                }
            }
            break
        }
        return false
    }

    // MARK: - Shared Input Dispatch (Equal Hit + Overlap -> topCat)

    private func pickTargetCatNearCursor(maxDist: CGFloat) -> CatActor? {
        let pOk = primaryCat.canAcceptClickOrRoll
        let sOk = dualCatEnabled && partnerCat.canAcceptClickOrRoll
        if !pOk && !sOk { return nil }
        let cur = NSEvent.mouseLocation
        let dp = pOk ? hypot(primaryCat.catX - cur.x, primaryCat.catY - cur.y) : .greatestFiniteMagnitude
        let ds = sOk ? hypot(partnerCat.catX - cur.x, partnerCat.catY - cur.y) : .greatestFiniteMagnitude
        let pIn = dp <= maxDist
        let sIn = ds <= maxDist
        if pIn && sIn {
            let hitR = 42 * scale
            let pOverlap = hypot(primaryCat.catX - cur.x, (primaryCat.catY + 6 * scale) - cur.y) <= hitR
            let sOverlap = hypot(partnerCat.catX - cur.x, (partnerCat.catY + 6 * scale) - cur.y) <= hitR
            if pOverlap && sOverlap {
                return (topCat === partnerCat) ? partnerCat : primaryCat
            }
            return (dp <= ds) ? primaryCat : partnerCat
        }
        if pIn { return primaryCat }
        if sIn { return partnerCat }
        return nil
    }

    private func pickScrollRollCat(maxDist: CGFloat) -> CatActor? {
        let cur = NSEvent.mouseLocation
        func eligible(_ c: CatActor) -> Bool {
            guard c.isVisible, !paused, !hiddenForFullscreen else { return false }
            return c.flingPhase == 0 && c.crushPhase == 0 && c.perchTravelMode == 0 && !c.carrySnapSettling
                && c.shooPhase == 0 && c.carryPhase == 0 && c.perchPhase == 0 && !c.selfPlayMode
                && c.boxPhase == 0 && c.peekPhase == 0 && c.welcomePhase == 0 && !c.isSpiderActive
                && !c.isChasing && c.catSpeedSmooth <= 45 && !c.settlingCircle && c.pouncePhase == 0
                && (c.overrideDuration <= 0 || c.state == .roll)
                && c.state != .sleep && c.state != .lieDown && c.state != .tired && c.state != .spinAndFall
        }
        let pOk = eligible(primaryCat)
        let sOk = dualCatEnabled && eligible(partnerCat)
        if !pOk && !sOk { return nil }
        let dp = pOk ? hypot(primaryCat.catX - cur.x, primaryCat.catY - cur.y) : .greatestFiniteMagnitude
        let ds = sOk ? hypot(partnerCat.catX - cur.x, partnerCat.catY - cur.y) : .greatestFiniteMagnitude
        let pIn = dp <= maxDist
        let sIn = ds <= maxDist
        if pIn && sIn {
            let hitR = 42 * scale
            if hypot(primaryCat.catX - cur.x, (primaryCat.catY + 6 * scale) - cur.y) <= hitR
                && hypot(partnerCat.catX - cur.x, (partnerCat.catY + 6 * scale) - cur.y) <= hitR {
                return (topCat === partnerCat) ? partnerCat : primaryCat
            }
            return (dp <= ds) ? primaryCat : partnerCat
        }
        if pIn { return primaryCat }
        if sIn { return partnerCat }
        return nil
    }

    private func handleEvent(_ ev: NSEvent, isLocal: Bool) {
        guard !paused, !hiddenForFullscreen else { return }
        switch ev.type {
        case .leftMouseDown:
            notifyUserReturnedOrActive(now: CACurrentMediaTime())
            cancelSocialSkit()
            primaryCat.clearTypingTimers()
            if dualCatEnabled { partnerCat.clearTypingTimers() }
            if laserDot.isActive || yarnBall.isActive || fishTug.isActive {
                return
            }
            if isLocal {
                if ev.window === catBox.backPanel || ev.window === catBox.frontPanel {
                    return
                }
                if primaryCat.ownsPanel(ev.window) || (dualCatEnabled && partnerCat.ownsPanel(ev.window)) {
                    // Exclusively handled by CatCanvasView.mouseDown
                    return
                }
                leftDown = true
                dragAccumDist = 0
                return
            }
            // Global monitor: click already delivered to another app (e.g. Figma)
            leftDown = true
            dragAccumDist = 0
            if let hit = pickTargetCatNearCursor(maxDist: 165 * scale) {
                hit.handleGlobalLeftClickBat()
            }
        case .leftMouseUp:
            let hadLeft = leftDown
            leftDown = false
            dragAccumDist = 0
            primaryCat.handleLeftMouseUp(hostHadLeftDown: hadLeft)
            if dualCatEnabled {
                partnerCat.handleLeftMouseUp(hostHadLeftDown: hadLeft)
            }
        case .rightMouseDown:
            notifyUserReturnedOrActive(now: CACurrentMediaTime())
            cancelSocialSkit()
            primaryCat.clearTypingTimers()
            if dualCatEnabled { partnerCat.clearTypingTimers() }
            if isLocal {
                if ev.window === catBox.backPanel || ev.window === catBox.frontPanel {
                    return
                }
                if let pCat = primaryCat, pCat.isInBox && pCat.ownsPanel(ev.window) {
                    return
                }
                if dualCatEnabled, let sCat = partnerCat, sCat.isInBox && sCat.ownsPanel(ev.window) {
                    return
                }
            }
            if !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive, let hit = pickTargetCatNearCursor(maxDist: 165 * scale) {
                hit.handleRightClickBat()
            }
        case .otherMouseDown:
            notifyUserReturnedOrActive(now: CACurrentMediaTime())
            cancelSocialSkit()
            primaryCat.clearTypingTimers()
            if dualCatEnabled { partnerCat.clearTypingTimers() }
            if !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive, let hit = pickTargetCatNearCursor(maxDist: 165 * scale) {
                hit.handleMiddleClickBat()
            }
        case .scrollWheel:
            notifyUserReturnedOrActive(now: CACurrentMediaTime())
            cancelSocialSkit()
            primaryCat.handleScrollWheelPass()
            if dualCatEnabled { partnerCat.handleScrollWheelPass() }
            let dy = ev.scrollingDeltaY
            if !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive && abs(dy) > 0.1, let hit = pickScrollRollCat(maxDist: 155 * scale) {
                hit.handleScrollRoll(deltaY: dy)
            }
        case .keyDown:
            notifyUserReturnedOrActive(now: CACurrentMediaTime())
            let mods = ev.modifierFlags.intersection([.command, .control, .option])
            if mods == .command {
                let kc = ev.keyCode
                let fullMods = ev.modifierFlags.intersection([.command, .control, .option, .shift])
                if kc == 8 && fullMods == .command { // C key copy gesture (exclude Cmd+Shift+C)
                    handleCopyAction()
                } else if kc == 9 { // V key paste gesture (compatible with Cmd+Shift+V)
                    handlePasteAction()
                }
                return
            }
            if !mods.isEmpty { return }
            let kc = ev.keyCode
            if kc == 53 {
                if laserDot.isActive {
                    stopLaserMode(confused: true)
                }
                if treatStick.isActive && !treatStick.isPopping {
                    putAwayCatTreat(popOut: false)
                }
                if yarnBall.isActive {
                    stopYarnBall(immediate: true)
                }
                if fishTug.isActive {
                    stopFishTug()
                }
                if screenGlass.isActive {
                    screenGlass.cancelImmediate()
                }
                if primaryCat.isSpiderActive {
                    primaryCat.cancelSpiderRighting(snapInside: true)
                }
                if partnerCat.isSpiderActive {
                    partnerCat.cancelSpiderRighting(snapInside: true)
                }
                return
            }
            if kc >= 96 && kc <= 122 { return } // F-keys
            guard keyboardEnabled else { return }
            keystrokeFishAccum += 1
            if keystrokeFishAccum >= 40 {
                keystrokeFishAccum = 0
                awardFishTreats(1)
            }
            cancelSocialSkit()

            caretTracker.notifyKeystroke(primaryScreenHeight: primaryScreenHeight())
            let hand: Int
            if kc == 36 || kc == 76 {
                hand = 2 // Return / Enter
            } else if kc == 51 || kc == 117 {
                hand = 3 // Backspace / Delete
            } else {
                typingHand = (typingHand == 0) ? 1 : 0
                hand = typingHand
            }
            primaryCat.notifyTypingKey(hand: hand, delay: 0)
            if dualCatEnabled && partnerCat.isVisible {
                let partnerHand = (hand == 0) ? 1 : ((hand == 1) ? 0 : hand)
                let stagger = CGFloat.random(in: 0.07...0.13)
                partnerCat.notifyTypingKey(hand: partnerHand, delay: stagger)
            }
        default:
            break
        }
    }

    private func notifyUserReturnedOrActive(now: TimeInterval) {
        let shouldWelcome = awayPendingWelcome
            && (now - lastWelcomeTime >= 180.0)
            && !paused
            && !hiddenForFullscreen
            && !treatStick.isActive
            && !laserDot.isActive
            && !yarnBall.isActive
            && !fishTug.isActive
            && !primaryCat.isSpiderActive
            && !partnerCat.isSpiderActive
        globalIdleSeconds = 0
        if shouldWelcome {
            awayPendingWelcome = false
            lastWelcomeTime = now
            if let pCat = primaryCat, pCat.isVisible && pCat.crushPhase == 0 && !(pCat.boxPhase != 0 && pCat.bedPinnedQuiet) {
                pCat.triggerWelcomeBack(mouse: NSEvent.mouseLocation)
            }
        }
    }

    // MARK: - Main Shared Tick Loop

    private func onTick() {
        guard !paused else { return }
        let now = CACurrentMediaTime()

        // Fullscreen game / video auto-hide check (~every 0.50s)
        if autoHideFullscreen && (now - lastFullscreenCheck >= 0.50) {
            lastFullscreenCheck = now
            let isFs = isFrontmostFullscreen(now: now)
            if isFs != hiddenForFullscreen {
                hiddenForFullscreen = isFs
                clearPendingInteractionState()
                applyHostVisibility()
                if !isFs { lastTime = now }
            }
        } else if !autoHideFullscreen && hiddenForFullscreen {
            hiddenForFullscreen = false
            clearPendingInteractionState()
            applyHostVisibility()
        }
        if hiddenForFullscreen { return }

        let rawDt = now - lastTime
        lastTime = now
        let dt = CGFloat(max(0.001, min(0.05, rawDt)))
        tickCount += 1

        if tickCount % 18 == 0 {
            volumeWatcher.poll()
        }
        if musicVibeEnabled && !paused && !hiddenForFullscreen {
            musicWatcher.poll(now: now)
            if musicWatcher.isOutputRunning {
                musicStopAccum = 0
                musicPlayAccum += dt
                if musicPlayAccum >= 2.5 {
                    musicVibeActive = true
                }
            } else {
                musicPlayAccum = 0
                if musicVibeActive {
                    musicStopAccum += dt
                    if musicStopAccum >= 2.0 {
                        musicVibeActive = false
                    }
                }
            }
        } else {
            musicPlayAccum = 0
            musicStopAccum = 0
            musicVibeActive = false
        }
        let musicTarget: Float = musicVibeActive ? 1.0 : 0.0
        musicEnergy += (musicTarget - musicEnergy) * Float(1.0 - exp(-2.8 * Double(dt)))
        if musicEnergy < 0.005 && !musicVibeActive {
            musicEnergy = 0
        }
        if musicEnergy > 0.005 {
            musicBeatPhase += Float(dt) * 4.8
            if musicBeatPhase >= 628.318 {
                musicBeatPhase -= 628.318
            }
        }
        if !lastAccessibilityTrusted || !lastInputMonitoringTrusted {
            permPollTick += 1
            if permPollTick >= 90 {
                permPollTick = 0
                refreshPermissions()
            }
        } else {
            permPollTick = 0
        }

        // Single shared mouse sampling
        let cur = NSEvent.mouseLocation
        let dxMove = cur.x - lastMouseX
        let dyMove = cur.y - lastMouseY
        let frameDx = cur.x - lastTargetX
        let frameDy = cur.y - lastTargetY
        let moveDelta = hypot(frameDx, frameDy)
        let instantSpeed = moveDelta / dt
        let speedBlend = 1 - exp(-14 * dt)
        mouseSpeedSmooth += (instantSpeed - mouseSpeedSmooth) * speedBlend
        if moveDelta > 3.0 {
            notifyUserReturnedOrActive(now: now)
        } else {
            globalIdleSeconds += Double(dt)
            if globalIdleSeconds >= 180.0 && !paused && !hiddenForFullscreen {
                awayPendingWelcome = true
            }
        }
        if moveDelta > 2.0 || mouseSpeedSmooth >= 120 {
            mouseCalmTime = 0
        } else {
            mouseCalmTime = min(60, mouseCalmTime + dt)
        }
        lastTargetX = cur.x
        lastTargetY = cur.y

        if leftDown && moveDelta > 0.5 {
            dragAccumDist += moveDelta
        }

        // Single shared shake & rapid-circle dizzy detection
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

        if !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive && !primaryCat.isSpiderActive && !partnerCat.isSpiderActive && (now - lastShakeTime) > 1.5 {
            let totalDist = shakeFlips.reduce(CGFloat(0)) { $0 + $1.dist }
            let vigorousShake = (shakeFlips.count >= 6 && totalDist > 850 * scale)
            let dizzyCircle = (abs(circleSpinAccum) >= CGFloat(2.15 * 2.0 * .pi))
            if vigorousShake || dizzyCircle {
                let pDizzy = primaryCat.canTriggerDizzy(at: cur)
                let sDizzy = dualCatEnabled && partnerCat.canTriggerDizzy(at: cur)
                if pDizzy || sDizzy {
                    shakeFlips.removeAll()
                    circleSpinAccum = 0
                    lastShakeTime = now
                    if pDizzy { primaryCat.triggerDizzyNow() }
                    if sDizzy {
                        partnerCat.queueReaction(.spinAndFall, duration: 2.6, delay: pDizzy ? CGFloat.random(in: 0.12...0.26) : 0)
                    }
                }
            }
        }

        // Single shared window snapshot per tick (0 duplicate IPC across both cats!)
        let ownPid = ProcessInfo.processInfo.processIdentifier
        let primaryH = primaryScreenHeight()
        let cachedWindows = windowSnapshotCache.getWindows(now: now, ownPid: ownPid, primaryHeight: primaryH)

        let pVisible = primaryCat.isVisible
        let sVisible = dualCatEnabled && partnerCat.isVisible
        let treatLive = treatStick.isActive && !treatStick.isPopping
        if treatLive {
            let lickingCount = (primaryCat.isLickingTreat ? 1 : 0) + (sVisible && partnerCat.isLickingTreat ? 1 : 0)
            if lickingCount > 0 && soundEnabled {
                treatPurrSoundTimer -= dt
                if treatPurrSoundTimer <= 0 {
                    CatSound.shared.playPurr()
                    treatPurrSoundTimer = 0.90
                }
            }
            let treatEv = treatStick.update(dt: dt, mouse: cur, isLicking: lickingCount > 0, lickingCount: lickingCount)
            if treatEv == .timedOut {
                putAwayCatTreat(popOut: false)
            } else if treatEv == .finished {
                finishCatTreat()
            }
        } else if treatStick.isPopping {
            _ = treatStick.update(dt: dt, mouse: cur, isLicking: false, lickingCount: 0)
        }

        if laserDot.isActive {
            laserDot.update(mousePoint: cur, dt: dt)
            if laserDot.idleTime >= LaserDotController.idleTimeoutSeconds {
                stopLaserMode(confused: true)
            }
        }

        if yarnBall.isActive {
            let mouseVx = frameDx / max(0.001, dt)
            let mouseVy = frameDy / max(0.001, dt)
            let stillActive = yarnBall.update(
                dt: dt,
                mouse: cur,
                mouseVx: mouseVx,
                mouseVy: mouseVy,
                cachedWindows: cachedWindows,
                ownPid: ownPid
            )
            if !stillActive {
                primaryCat.cancelYarnMode()
                partnerCat.cancelYarnMode()
                catBox.setInteractiveBlocked(treatStick.isActive || laserDot.isActive || fullClickThrough)
                syncCatBoxZOrder()
                rebuildMenu()
            }
        }

        // Smooth Night-Lamp Glow ambient warmth (21:30–05:30 auto / on / off)
        let nwTarget = computeNightWarmthTarget()
        let nwBlend = Float(1.0 - exp(-2.2 * Double(dt)))
        nightWarmth += (nwTarget - nightWarmth) * nwBlend
        if abs(nwTarget - nightWarmth) < 0.002 {
            nightWarmth = nwTarget
        }
        catBox.setNightWarmth(CGFloat(nightWarmth))
        if nightWarmth >= 0.85 && !paused && !hiddenForFullscreen && !discoveredEggs.contains("MidnightCompanion") {
            nightEggAccumSec += dt
            if nightEggAccumSec >= 1.5 {
                discoverEgg("MidnightCompanion")
            }
        } else if nightWarmth < 0.85 {
            nightEggAccumSec = 0
        }

        catBox.update(dt: dt)
        catBox.setInteractiveBlocked(treatStick.isActive || laserDot.isActive || yarnBall.isActive || fishTug.isActive || fullClickThrough)

        weatherOverlay.update(
            dt: dt,
            weatherSetting: weatherMode,
            nightWarmth: nightWarmth,
            hostHidden: paused || hiddenForFullscreen,
            cachedWindows: cachedWindows,
            ownPid: ownPid
        )

        if fishTug.isActive {
            updateFishTugTimeline(dt: dt)
        }

        if clipParcel.isActive {
            clipParcel.update(dt: dt)
        }
        if screenGlass.isActive {
            screenGlass.update(dt: dt)
        }

        // Low-frequency ambient dual-cat golden fish tug-of-war (shared >= 180s cooldown)
        let anySpider = (primaryCat.isSpiderActive || (dualCatEnabled && partnerCat.isSpiderActive))
        if autoBigEggsEnabled && dualCatEnabled && sVisible && !treatStick.isActive && !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive && !screenGlass.isActive && !anySpider && socialSkitActive == 0 && !awayPendingWelcome {
            fishTugCooldown -= dt
            if fishTugCooldown <= 0 {
                if mouseCalmTime >= 12.0 && mouseSpeedSmooth < 40 && !leftDown && primaryCat.isGroundFree && partnerCat.isGroundFree && !primaryCat.isExhausted && !partnerCat.isExhausted {
                    startFishTugShow(ambient: true)
                    fishTugCooldown = CGFloat.random(in: 195.0...295.0)
                } else {
                    fishTugCooldown = CGFloat.random(in: 24.0...45.0)
                }
            }
        }

        // Low-frequency ambient anti-gravity spider cat climb (shared >= 240s cooldown)
        if autoBigEggsEnabled && !treatStick.isActive && !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive && !screenGlass.isActive && !anySpider && socialSkitActive == 0 && !awayPendingWelcome {
            spiderCooldown -= dt
            if spiderCooldown <= 0 {
                if mouseCalmTime >= 12.0 && mouseSpeedSmooth < 40 && !leftDown {
                    var spCands: [CatActor] = []
                    if let pCat = primaryCat, pCat.canStartSpider { spCands.append(pCat) }
                    if dualCatEnabled, let sCat = partnerCat, sCat.canStartSpider { spCands.append(sCat) }
                    if let chosen = spCands.randomElement() {
                        triggerSpiderCat(preferredCat: chosen)
                        spiderCooldown = CGFloat.random(in: 250.0...380.0)
                    } else {
                        spiderCooldown = CGFloat.random(in: 30.0...55.0)
                    }
                } else {
                    spiderCooldown = CGFloat.random(in: 22.0...40.0)
                }
            }
        }

        // Low-frequency ambient screen-glass close-up (shared >= 180s cooldown across both cats)
        if autoBigEggsEnabled && !treatStick.isActive && !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive && !anySpider && !screenGlass.isActive && socialSkitActive == 0 && !awayPendingWelcome {
            screenGlassCooldown -= dt
            if screenGlassCooldown <= 0 {
                if mouseCalmTime >= 12.0 && mouseSpeedSmooth < 40 && !leftDown {
                    var gCands: [CatActor] = []
                    if let pCat = primaryCat, pCat.canStartScreenGlass { gCands.append(pCat) }
                    if dualCatEnabled, let sCat = partnerCat, sCat.canStartScreenGlass { gCands.append(sCat) }
                    if let chosen = gCands.randomElement() {
                        triggerScreenGlassShow(preferredCat: chosen)
                        screenGlassCooldown = CGFloat.random(in: 185.0...290.0)
                    } else {
                        screenGlassCooldown = CGFloat.random(in: 35.0...60.0)
                    }
                } else {
                    screenGlassCooldown = CGFloat.random(in: 18.0...35.0)
                }
            }
        }

        // Shared Edge Peek-a-Boo low-frequency ambient trigger (shared cooldown across both cats)
        if !treatStick.isActive && !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive && !anySpider && !screenGlass.isActive && socialSkitActive == 0 && !awayPendingWelcome {
            peekabooCooldown -= dt
            if peekabooCooldown <= 0 {
                if let pCat = primaryCat, let sCat = partnerCat {
                    let anyPeeking = (pCat.peekPhase != 0) || (dualCatEnabled && sCat.peekPhase != 0)
                    let anyCrush = (pCat.crushPhase != 0) || (dualCatEnabled && sCat.crushPhase != 0)
                    if !anyPeeking && !anyCrush {
                        var cands: [CatActor] = []
                        if pCat.canStartPeekaboo { cands.append(pCat) }
                        if dualCatEnabled && sCat.canStartPeekaboo { cands.append(sCat) }
                        if let chosen = cands.randomElement() {
                            let scr = chosen.screenContainingOrNearest(cur) ?? NSScreen.main
                            let vis = scr?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
                            let side: CGFloat = Bool.random() ? -1.0 : 1.0
                            let safeMinY = vis.minY + 0.30 * vis.height
                            let safeMaxY = max(safeMinY, vis.minY + 0.68 * vis.height)
                            let anchorY = CGFloat.random(in: safeMinY...safeMaxY)
                            if chosen.triggerPeekaboo(side: side, anchorY: anchorY, work: vis) {
                                peekabooCooldown = CGFloat.random(in: 90.0...150.0)
                            } else {
                                peekabooCooldown = CGFloat.random(in: 18.0...32.0)
                            }
                        } else {
                            peekabooCooldown = CGFloat.random(in: 18.0...32.0)
                        }
                    } else {
                        peekabooCooldown = CGFloat.random(in: 24.0...42.0)
                    }
                }
            }
        }

        let bedSlot0 = catBox.slotSeat(slotIndex: 0)
        let bedSlot1 = catBox.slotSeat(slotIndex: 1)
        let weatherEff = weatherOverlay.effectiveMode
        let fireflyForP = (weatherEff == "firefly") ? weatherOverlay.nearestFirefly(to: NSPoint(x: primaryCat.catX, y: primaryCat.catY), maxDist: 160 * scale) : nil
        let input = SharedFrameInput(
            now: now,
            dt: dt,
            mouse: cur,
            dxMove: dxMove,
            frameDx: frameDx,
            frameDy: frameDy,
            moveDelta: moveDelta,
            mouseSpeedSmooth: mouseSpeedSmooth,
            leftDown: leftDown,
            dragAccumDist: dragAccumDist,
            ownPid: ownPid,
            primaryScreenHeight: primaryH,
            cachedWindows: cachedWindows,
            windowSnapshotCache: windowSnapshotCache,
            caretTracker: caretTracker,
            treatActive: treatStick.isActive && !treatStick.isPopping,
            treatNozzle: treatStick.nozzlePoint,
            treatIsDual: sVisible,
            laserActive: laserDot.isActive,
            laserPoint: laserDot.dotPoint,
            laserIsDual: sVisible,
            yarnActive: yarnBall.isActive && !yarnBall.isFadingOut,
            yarnPoint: yarnBall.ballPoint,
            yarnIsDual: sVisible,
            fishTugActive: fishTug.isActive,
            fishTugPhase: fishTugPhase,
            fishTugPoint: fishTug.fishPoint,
            fishTugIsDual: fishTugIsDual,
            fishTugLeftSlot: fishTugLeftSlot,
            weatherEffectiveMode: weatherEff,
            nearestFireflyPoint: fireflyForP,
            nightWarmth: nightWarmth,
            boxEnabled: catBoxEnabled,
            boxVisible: catBox.isVisible,
            boxCenterX: catBox.centerWorldX,
            boxSeatY: bedSlot0.y,
            boxRimY: catBox.rimWorldY,
            boxSlot0X: bedSlot0.x,
            boxSlot0Y: bedSlot0.y,
            boxSlot1X: bedSlot1.x,
            boxSlot1Y: bedSlot1.y,
            boxMaxSlots: catBox.maxSlots,
            boxWidth: catBox.bedWidthWorld,
            boxMinY: catBox.groundWorldY,
            boxMaxY: catBox.bedTopWorldY,
            boxSkin: catBox.skin,
            musicVibeActive: musicVibeActive,
            musicBeatPhase: musicBeatPhase,
            musicEnergy: musicEnergy
        )

        // Centralized hit-test overlap arbitration (ONLY topCat or actively interacting cat intercepts!)
        let pInteracting = pVisible && (primaryCat.carryPhase == 1 || primaryCat.pressOwnedByCat || primaryCat.scruffPending)
        let sInteracting = sVisible && (partnerCat.carryPhase == 1 || partnerCat.pressOwnedByCat || partnerCat.scruffPending)

        var allowP = !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive && !primaryCat.isSpiderActive && pVisible && !sInteracting && primaryCat.wantsInteractive(at: cur, fullClickThrough: fullClickThrough, paused: paused, hiddenForFullscreen: hiddenForFullscreen, leftDown: leftDown)
        var allowS = !laserDot.isActive && !yarnBall.isActive && !fishTug.isActive && !partnerCat.isSpiderActive && sVisible && !pInteracting && partnerCat.wantsInteractive(at: cur, fullClickThrough: fullClickThrough, paused: paused, hiddenForFullscreen: hiddenForFullscreen, leftDown: leftDown)
        if allowP && allowS {
            if topCat === partnerCat {
                allowP = false
            } else {
                allowS = false
            }
        }
        primaryCat.applyIgnoresMouseEvents(!allowP)
        if sVisible {
            partnerCat.applyIgnoresMouseEvents(!allowS)
        }

        tryUpdateSocialSkits(dt: dt, cur: cur, moveDelta: moveDelta)

        // Tick both independent living cats with shared input and sibling reference
        let siblingForPrimary: CatActor? = sVisible ? partnerCat : nil
        primaryCat.tick(input: input, sibling: siblingForPrimary)
        if sVisible {
            let fireflyForS = (weatherEff == "firefly") ? weatherOverlay.nearestFirefly(to: NSPoint(x: partnerCat.catX, y: partnerCat.catY), maxDist: 160 * scale) : nil
            let partnerInput = SharedFrameInput(
                now: now,
                dt: dt,
                mouse: cur,
                dxMove: dxMove,
                frameDx: frameDx,
                frameDy: frameDy,
                moveDelta: moveDelta,
                mouseSpeedSmooth: mouseSpeedSmooth,
                leftDown: leftDown,
                dragAccumDist: dragAccumDist,
                ownPid: ownPid,
                primaryScreenHeight: primaryH,
                cachedWindows: cachedWindows,
                windowSnapshotCache: windowSnapshotCache,
                caretTracker: caretTracker,
                treatActive: treatStick.isActive && !treatStick.isPopping,
                treatNozzle: treatStick.nozzlePoint,
                treatIsDual: sVisible,
                laserActive: laserDot.isActive,
                laserPoint: laserDot.dotPoint,
                laserIsDual: sVisible,
                yarnActive: yarnBall.isActive && !yarnBall.isFadingOut,
                yarnPoint: yarnBall.ballPoint,
                yarnIsDual: sVisible,
                fishTugActive: fishTug.isActive,
                fishTugPhase: fishTugPhase,
                fishTugPoint: fishTug.fishPoint,
                fishTugIsDual: fishTugIsDual,
                fishTugLeftSlot: fishTugLeftSlot,
                weatherEffectiveMode: weatherEff,
                nearestFireflyPoint: fireflyForS,
                nightWarmth: nightWarmth,
                boxEnabled: catBoxEnabled,
                boxVisible: catBox.isVisible,
                boxCenterX: catBox.centerWorldX,
                boxSeatY: bedSlot0.y,
                boxRimY: catBox.rimWorldY,
                boxSlot0X: bedSlot0.x,
                boxSlot0Y: bedSlot0.y,
                boxSlot1X: bedSlot1.x,
                boxSlot1Y: bedSlot1.y,
                boxMaxSlots: catBox.maxSlots,
                boxWidth: catBox.bedWidthWorld,
                boxMinY: catBox.groundWorldY,
                boxMaxY: catBox.bedTopWorldY,
                boxSkin: catBox.skin,
                musicVibeActive: musicVibeActive,
                musicBeatPhase: musicBeatPhase,
                musicEnergy: musicEnergy
            )
            partnerCat.tick(input: partnerInput, sibling: primaryCat)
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
        guard statusItem != nil else { return }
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
        m.catBedEnabled = catBoxEnabled
        m.catBedSkin = catBedSkin
        m.catBedLayout = catBedLayout
        m.unlockedBedSkins = unlockedBedSkins
        m.shooEnabled = shooEnabled
        m.fatigueEnabled = fatigueEnabled
        m.keyboardEnabled = keyboardEnabled
        m.musicVibeEnabled = musicVibeEnabled
        m.soundEnabled = soundEnabled
        m.autoHideFullscreen = autoHideFullscreen
        m.fullClickThrough = fullClickThrough
        m.autoBigEggsEnabled = autoBigEggsEnabled
        m.showBones = showBones
        m.dualCatEnabled = dualCatEnabled
        m.partnerSkinOverride = partnerSkinOverride
        m.partnerPersonalityOverride = partnerPersonalityOverride
        m.partnerAccessory = partnerAccessory
        m.paused = paused
        m.isInSelfPlay = primaryCat.selfPlayMode
        m.isInCornerShoo = (primaryCat.shooPhase != 0)
        m.hasAccessibility = AXIsProcessTrusted()
        m.hasInputMonitoring = CGPreflightListenEventAccess()
        m.updateTag = availableRelease?.tagName
        m.fishTreats = fishTreats
        m.unlockedAccessories = unlockedAccessories
        m.treatActive = treatStick.isActive && !treatStick.isPopping
        m.laserActive = laserDot.isActive
        m.yarnActive = yarnBall.isActive && !yarnBall.isFadingOut
        m.fishTugActive = fishTug.isActive
        m.nightGlowMode = nightGlowMode
        m.weatherMode = weatherMode
        m.discoveredEggs = discoveredEggs
        wc.window?.title = T("CatCursor 桌面小猫设置", "CatCursor Preferences")
    }

    private func openSettingsWindow() {
        if settingsWC == nil {
            let actions = SettingsActions(
                selectBuiltInSkin: { [weak self] s in self?.setBuiltInSkin(s) },
                selectCustomSkin: { [weak self] e in self?.selectCustomSkin(e, silent: false) },
                setAccessory: { [weak self] a in _ = self?.unlockOrSelectAccessory(a, isPartner: false) },
                unlockOrSelectAccessory: { [weak self] a, isPartner in _ = self?.unlockOrSelectAccessory(a, isPartner: isPartner) },
                feedCatTreat: { [weak self] in self?.toggleCatTreat() },
                toggleLaser: { [weak self] in self?.toggleLaserMode() },
                toggleYarnBall: { [weak self] in self?.toggleYarnBall() },
                toggleFishTug: { [weak self] in self?.toggleFishTug() },
                setNightGlowMode: { [weak self] mode in
                    guard let self = self else { return }
                    let valid = (mode == "on" || mode == "off") ? mode : "auto"
                    self.nightGlowMode = valid
                    self.saveSettings()
                    self.rebuildMenu()
                },
                setWeatherMode: { [weak self] mode in
                    self?.setWeatherMode(mode)
                },
                setScale: { [weak self] sc, save in
                    guard let self = self else { return }
                    self.scale = CGFloat(max(0.50, min(1.50, sc)))
                    self.syncAllCatSettings()
                    if save { self.saveSettings(); self.rebuildMenu() }
                },
                setPersonality: { [weak self] p in self?.setPersonality(p) },
                setFollowMode: { [weak self] m in self?.setFollowMode(m) },
                setPerchEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.perchEnabled = v
                    self.syncAllCatSettings()
                    self.saveSettings(); self.rebuildMenu()
                },
                setCatBedEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.catBoxEnabled = v
                    self.syncAllCatSettings()
                    self.saveSettings(); self.rebuildMenu()
                },
                setCatBedLayout: { [weak self] l in
                    self?.setCatBedLayout(l)
                },
                selectOrUnlockBedSkin: { [weak self] s in
                    _ = self?.selectOrUnlockBedSkin(s)
                },
                setShooEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.shooEnabled = v
                    self.syncAllCatSettings()
                    self.saveSettings(); self.rebuildMenu()
                },
                setFatigueEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.fatigueEnabled = v
                    self.syncAllCatSettings()
                    self.saveSettings(); self.rebuildMenu()
                },
                setKeyboardEnabled: { [weak self] v in self?.keyboardEnabled = v; self?.syncAllCatSettings(); self?.saveSettings(); self?.rebuildMenu() },
                setMusicVibeEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.musicVibeEnabled = v
                    if !v {
                        self.musicPlayAccum = 0
                        self.musicStopAccum = 0
                        self.musicVibeActive = false
                        self.musicEnergy = 0
                    }
                    self.syncAllCatSettings(); self.saveSettings(); self.rebuildMenu()
                },
                setSoundEnabled: { [weak self] v in self?.soundEnabled = v; self?.syncAllCatSettings(); self?.saveSettings(); self?.rebuildMenu() },
                setAutoHideFullscreen: { [weak self] v in
                    guard let self = self else { return }
                    self.autoHideFullscreen = v
                    if !v && self.hiddenForFullscreen {
                        self.hiddenForFullscreen = false
                        self.clearPendingInteractionState()
                        self.applyHostVisibility()
                    }
                    self.saveSettings(); self.rebuildMenu()
                },
                setFullClickThrough: { [weak self] v in
                    guard let self = self else { return }
                    self.fullClickThrough = v
                    self.syncAllCatSettings()
                    self.saveSettings(); self.rebuildMenu()
                },
                setAutoBigEggsEnabled: { [weak self] v in
                    guard let self = self else { return }
                    self.autoBigEggsEnabled = v
                    self.saveSettings(); self.rebuildMenu()
                },
                setShowBones: { [weak self] v in self?.showBones = v; self?.syncAllCatSettings(); self?.saveSettings(); self?.rebuildMenu() },
                setDualCatEnabled: { [weak self] v in
                    self?.setDualCatEnabled(v)
                },
                setPartnerSkin: { [weak self] raw in self?.partnerSkinOverride = raw; self?.cancelSocialSkit(); self?.syncAllCatSettings(); self?.saveSettings(); self?.rebuildMenu() },
                setPartnerPersonality: { [weak self] raw in
                    guard let self = self else { return }
                    self.partnerPersonalityOverride = (raw == "auto") ? nil : raw
                    self.cancelSocialSkit()
                    self.syncAllCatSettings()
                    if self.dualCatEnabled && self.partnerCat.isVisible {
                        let resolved = CatActor.resolvePartnerPersonality(mainPersonality: self.personality, overrideRaw: self.partnerPersonalityOverride)
                        self.partnerCat.applyPersonality(resolved)
                    }
                    self.saveSettings(); self.rebuildMenu()
                },
                setPartnerAccessory: { [weak self] acc in
                    guard let self = self else { return }
                    _ = self.unlockOrSelectAccessory(acc, isPartner: true)
                },
                setPaused: { [weak self] v in
                    guard let self = self else { return }
                    self.paused = v
                    self.clearPendingInteractionState()
                    self.applyHostVisibility(); self.rebuildMenu()
                },
                setLanguage: { [weak self] zh in self?.setLanguage(chinese: zh) },
                toggleStandbyOrShoo: { [weak self] in
                    guard let self = self else { return }
                    if self.primaryCat.selfPlayMode { self.primaryCat.exitSelfPlayMode(withMeow: true) }
                    else if self.primaryCat.shooPhase != 0 { self.primaryCat.recallFromCorner(withPurr: true) }
                    else { self.primaryCat.shooToCorner() }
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
                    if self.laserDot.isActive {
                        self.stopLaserMode(confused: false)
                    }
                    if self.yarnBall.isActive {
                        self.stopYarnBall(immediate: true)
                    }
                    if self.fishTug.isActive {
                        self.stopFishTug(skipMenuRebuild: true)
                    }
                    self.primaryCat.cancelSpiderRighting(snapInside: true)
                    self.partnerCat.cancelSpiderRighting(snapInside: true)
                    self.clipParcel.hideImmediate()
                    self.screenGlass.cancelImmediate()
                    self.primaryCat.clearClipCarry()
                    self.partnerCat.clearClipCarry()
                    if self.paused {
                        self.paused = false
                        self.clearPendingInteractionState()
                        self.applyHostVisibility()
                        self.rebuildMenu()
                    }
                    self.primaryCat.triggerDemoAction(idx, sibling: self.dualCatEnabled ? self.partnerCat : nil)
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
        let fishHeader = NSMenuItem(title: T("🐟 小鱼干: \(fishTreats)", "🐟 Fish Treats: \(fishTreats)"), action: nil, keyEquivalent: "")
        fishHeader.isEnabled = false
        menu.addItem(fishHeader)
        let treatActiveNow = treatStick.isActive && !treatStick.isPopping
        let treatMenuTitle = treatActiveNow
            ? T("收起猫条", "Put Away Cat Treat")
            : T("🍖 喂一根猫条 (2 🐟)", "🍖 Feed Cat Treat (2 🐟)")
        let treatItem = makeItem(treatMenuTitle) { [weak self] in self?.toggleCatTreat() }
        if !treatActiveNow && fishTreats < TreatStickController.treatCost {
            treatItem.isEnabled = false
        }
        menu.addItem(treatItem)
        let laserMenuTitle = laserDot.isActive
            ? T("⏹ 关闭激光笔", "⏹ Stop Laser Pointer")
            : T("🔴 激光笔逗猫", "🔴 Laser Pointer")
        menu.addItem(makeItem(laserMenuTitle) { [weak self] in self?.toggleLaserMode() })
        let yarnActiveNow = yarnBall.isActive && !yarnBall.isFadingOut
        let yarnMenuTitle = yarnActiveNow
            ? T("⏹ 收毛线球", "⏹ Put Away Yarn Ball")
            : T("🧶 毛线球", "🧶 Yarn Ball")
        menu.addItem(makeItem(yarnMenuTitle) { [weak self] in self?.toggleYarnBall() })
        let glassMenuTitle = screenGlass.isActive
            ? T("🐾 关闭贴贴屏幕", "🐾 Close Screen Press")
            : T("🐾 贴贴屏幕", "🐾 Press on Screen")
        menu.addItem(makeItem(glassMenuTitle, checked: screenGlass.isActive) { [weak self] in self?.toggleScreenGlassShow() })
        let fishTitle = fishTug.isActive
            ? T("⏹ 收起大鱼干", "⏹ Put Away Golden Fish")
            : T("🐟 扔条大鱼干", "🐟 Toss Golden Fish")
        menu.addItem(makeItem(fishTitle) { [weak self] in self?.toggleFishTug() })
        menu.addItem(makeItem(T("🕷️ 爬墙翻正", "🕷️ Spider Cat Climb")) { [weak self] in self?.triggerSpiderCat() })

        let weatherRoot = NSMenuItem(title: T("☔ 桌面微气候", "☔ Desktop Micro-Weather"), action: nil, keyEquivalent: "")
        let weatherSub = NSMenu()
        for (val, label) in weatherMenuOptions() {
            weatherSub.addItem(makeItem(label, checked: weatherMode == val) { [weak self] in
                self?.setWeatherMode(val)
            })
        }
        weatherRoot.submenu = weatherSub
        menu.addItem(weatherRoot)
        menu.addItem(.separator())

        menu.addItem(makeItem(T("暹罗猫 (Siamese)", "Siamese"), checked: customSkin == nil && skin == .siamese) { [weak self] in self?.setBuiltInSkin(.siamese) })
        menu.addItem(makeItem(T("黑烟虎斑狸花 (Dark Tabby)", "Dark Tabby"), checked: customSkin == nil && skin == .darkTabby) { [weak self] in self?.setBuiltInSkin(.darkTabby) })

        // Dress Up (3D Accessories)
        let accRoot = NSMenuItem(title: T("配饰换装 (3D 挂件)", "Dress Up (3D Accessories)"), action: nil, keyEquivalent: "")
        let accSub = NSMenu()
        let allAccItems: [(CatAccessory, String)] = [
            (.none, T("无配饰 (原生态裸猫)", "None (Natural)")),
            (.bellCollar, T("红项圈 + 小金铃铛", "Red Collar & Gold Bell")),
            (.scarf, T("薄荷绿针织围巾", "Mint Knit Scarf")),
            (.sunglasses, T("酷炫飞行员墨镜 (合照同款)", "Aviator Sunglasses")),
            (.pinkBow, T("樱花粉蝴蝶结", "Sakura Pink Bow")),
            (.tangerine, T("头顶小橘子", "Head Tangerine")),
            (.crown, T("主子小皇冠", "Royal Crown")),
            (.headphones, T("头戴小耳机", "Cozy Headphones"))
        ]
        for (val, baseLabel) in allAccItems {
            let locked = !isAccessoryUnlocked(val)
            let label = locked ? "\(baseLabel) (🔒 \(val.fishPrice)🐟)" : baseLabel
            let item = makeItem(label, checked: accessory == val) { [weak self] in
                _ = self?.unlockOrSelectAccessory(val, isPartner: false)
            }
            if locked && fishTreats < val.fishPrice { item.isEnabled = false }
            accSub.addItem(item)
        }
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

        // Dual-Cat Companion Submenu
        let dualRoot = NSMenuItem(title: T("双猫陪伴 (独立性格 / 配饰)", "Dual-Cat Companion"), action: nil, keyEquivalent: "")
        let dualSub = NSMenu()
        dualSub.addItem(makeItem(T("开启双猫同屏陪伴", "Enable Dual-Cat Companion"), checked: dualCatEnabled) { [weak self] in
            guard let self = self else { return }
            self.setDualCatEnabled(!self.dualCatEnabled)
        })
        dualSub.addItem(.separator())
        let pSkinRoot = NSMenuItem(title: T("搭子毛色", "Partner Fur"), action: nil, keyEquivalent: "")
        let pSkinSub = NSMenu()
        let pSkinOpts: [(String?, String)] = [
            (nil, T("自动配对 (反差毛色)", "Auto-Pair")),
            (CatSkin.siamese.rawValue, T("暹罗猫", "Siamese")),
            (CatSkin.darkTabby.rawValue, T("黑烟虎斑狸花", "Dark Tabby"))
        ]
        for (val, label) in pSkinOpts {
            pSkinSub.addItem(makeItem(label, checked: partnerSkinOverride == val) { [weak self] in
                guard let self = self else { return }
                self.partnerSkinOverride = val
                self.cancelSocialSkit()
                self.syncAllCatSettings()
                self.saveSettings()
                self.rebuildMenu()
            })
        }
        pSkinRoot.submenu = pSkinSub
        dualSub.addItem(pSkinRoot)

        let pPersRoot = NSMenuItem(title: T("搭子性格", "Partner Personality"), action: nil, keyEquivalent: "")
        let pPersSub = NSMenu()
        let pPersOpts: [(String?, String)] = [
            (nil, T("自动反差 (推荐)", "Auto Contrast")),
            (CatPersonality.aloof.rawValue, T("高冷主子", "Aloof Boss")),
            (CatPersonality.curious.rawValue, T("好奇宝宝", "Curious Kitty")),
            (CatPersonality.clingy.rawValue, T("热情粘人", "Clingy Puppy-Cat")),
            (CatPersonality.lazy.rawValue, T("佛系懒猫", "Lazy Loaf")),
            (CatPersonality.chaotic.rawValue, T("跑酷戏精", "Chaotic Zoomies"))
        ]
        for (val, label) in pPersOpts {
            pPersSub.addItem(makeItem(label, checked: partnerPersonalityOverride == val) { [weak self] in
                guard let self = self else { return }
                self.partnerPersonalityOverride = val
                self.cancelSocialSkit()
                self.syncAllCatSettings()
                if self.dualCatEnabled && self.partnerCat.isVisible {
                    let resolved = CatActor.resolvePartnerPersonality(mainPersonality: self.personality, overrideRaw: val)
                    self.partnerCat.applyPersonality(resolved)
                }
                self.saveSettings()
                self.rebuildMenu()
            })
        }
        pPersRoot.submenu = pPersSub
        dualSub.addItem(pPersRoot)

        let pAccRoot = NSMenuItem(title: T("搭子配饰", "Partner Accessory"), action: nil, keyEquivalent: "")
        let pAccSub = NSMenu()
        for (val, baseLabel) in allAccItems {
            let locked = !isAccessoryUnlocked(val)
            let label = locked ? "\(baseLabel) (🔒 \(val.fishPrice)🐟)" : baseLabel
            let item = makeItem(label, checked: partnerAccessory == val) { [weak self] in
                _ = self?.unlockOrSelectAccessory(val, isPartner: true)
            }
            if locked && fishTreats < val.fishPrice { item.isEnabled = false }
            pAccSub.addItem(item)
        }
        pAccRoot.submenu = pAccSub
        dualSub.addItem(pAccRoot)
        dualRoot.submenu = dualSub
        menu.addItem(dualRoot)

        menu.addItem(.separator())

        let standbyTitle = primaryCat.selfPlayMode
            ? T("解除待机 · 叫小猫回来 (专注待机中)", "Recall from Solo Standby")
            : T("去屏幕底边专注待机", "Enter Solo Standby on Bottom Edge")
        menu.addItem(makeItem(standbyTitle) { [weak self] in
            guard let self = self else { return }
            if self.primaryCat.selfPlayMode {
                self.primaryCat.exitSelfPlayMode(withMeow: true)
            } else {
                self.primaryCat.enterStandbyOnBottomEdge(cursor: NSEvent.mouseLocation)
            }
        })

        let shooTitle = (primaryCat.shooPhase != 0)
            ? T("把小猫叫回来 (角落睡觉中)", "Call Cat Back (Napping in Corner)")
            : T("去右下角睡觉", "Send Cat to Bottom-Right Corner")
        menu.addItem(makeItem(shooTitle) { [weak self] in
            guard let self = self else { return }
            if self.primaryCat.shooPhase != 0 { self.primaryCat.recallFromCorner(withPurr: true) }
            else { self.primaryCat.shooToCorner() }
        })

        menu.addItem(makeItem(T("🏡 角落猫窝", "🏡 Corner Cat Bed"), checked: catBoxEnabled) { [weak self] in
            guard let self = self else { return }
            self.catBoxEnabled.toggle()
            self.syncAllCatSettings()
            self.saveSettings()
            self.rebuildMenu()
        })

        menu.addItem(makeItem(T("完全鼠标穿透（绝不挡鼠标）", "Full Click-Through"), checked: fullClickThrough) { [weak self] in
            guard let self = self else { return }
            self.fullClickThrough.toggle()
            self.syncAllCatSettings()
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
            self.syncAllCatSettings()
            self.saveSettings()
            self.rebuildMenu()
        })

        menu.addItem(makeItem(T("暂停 / 隐藏小猫", "Pause / Hide Cat"), checked: paused) { [weak self] in
            guard let self = self else { return }
            self.paused.toggle()
            self.clearPendingInteractionState()
            self.applyHostVisibility()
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
        customSkin = nil
        savedCustomSkinName = nil
        skin = s
        syncAllCatSettings()
        saveSettings()
        updateStatusIcon()
        rebuildMenu()
    }

    private static func todayDateString() -> String {
        let fmt = DateFormatter()
        fmt.locale = Locale(identifier: "en_US_POSIX")
        fmt.dateFormat = "yyyy-MM-dd"
        return fmt.string(from: Date())
    }

    private func isAccessoryUnlocked(_ a: CatAccessory) -> Bool {
        return a.isFreeByDefault || unlockedAccessories.contains(a.rawValue)
    }

    private func showTransientTreatHint(_ text: String) {
        guard let wc = settingsWC else { return }
        treatHintWorkItem?.cancel()
        wc.model.treatHint = text
        let item = DispatchWorkItem { [weak self] in
            self?.settingsWC?.model.treatHint = nil
        }
        treatHintWorkItem = item
        DispatchQueue.main.asyncAfter(deadline: .now() + 2.6, execute: item)
    }

    private func awardFishTreats(_ amount: Int) {
        guard amount > 0 else { return }
        fishTreats += amount
        saveSettings()
        settingsWC?.model.fishTreats = fishTreats
        rebuildMenu()
    }

    private func handlePetPurrReward() {
        let now = CACurrentMediaTime()
        if now - lastPetFishTime < 12.0 { return }
        lastPetFishTime = now
        awardFishTreats(2)
    }

    private func handleEasterEggReward() {
        let now = CACurrentMediaTime()
        if now - lastEggFishTime < 15.0 { return }
        lastEggFishTime = now
        awardFishTreats(1)
    }

    private func discoverEgg(_ eggId: String) {
        guard !eggId.isEmpty, Self.allEggIds.contains(eggId) else { return }
        guard !discoveredEggs.contains(eggId) else { return }
        discoveredEggs.insert(eggId)
        fishTreats += 3
        saveSettings()
        if let wc = settingsWC {
            wc.model.discoveredEggs = discoveredEggs
            wc.model.fishTreats = fishTreats
        }
        rebuildMenu()
    }

    @discardableResult
    private func unlockOrSelectAccessory(_ a: CatAccessory, isPartner: Bool) -> Bool {
        if !isAccessoryUnlocked(a) {
            let price = a.fishPrice
            guard fishTreats >= price else {
                showTransientTreatHint(T("小鱼干不足（需要 \(price) 🐟），摸摸头或打字就能攒啦", "Need \(price) 🐟 — pet or type to earn more"))
                return false
            }
            fishTreats -= price
            unlockedAccessories.insert(a.rawValue)
        }
        if isPartner {
            partnerAccessory = a
            cancelSocialSkit()
        } else {
            accessory = a
        }
        syncAllCatSettings()
        saveSettings()
        rebuildMenu()
        return true
    }

    private func toggleCatTreat() {
        if treatStick.isActive && !treatStick.isPopping {
            putAwayCatTreat(popOut: false)
            return
        }
        let cost = TreatStickController.treatCost
        guard fishTreats >= cost else {
            showTransientTreatHint(T("小鱼干不足（需要 \(cost) 🐟），摸摸头或打字就能攒啦", "Need \(cost) 🐟 — pet or type to earn more"))
            return
        }
        if paused {
            paused = false
            applyHostVisibility()
        }
        if hiddenForFullscreen {
            return
        }
        if laserDot.isActive {
            stopLaserMode(confused: false, skipMenuRebuild: true)
        }
        if yarnBall.isActive {
            stopYarnBall(immediate: true, skipMenuRebuild: true)
        }
        if fishTug.isActive {
            stopFishTug(skipMenuRebuild: true)
        }
        primaryCat.cancelSpiderRighting(snapInside: true)
        partnerCat.cancelSpiderRighting(snapInside: true)
        clipParcel.hideImmediate()
        screenGlass.cancelImmediate()
        primaryCat.clearClipCarry()
        partnerCat.clearClipCarry()
        fishTreats -= cost
        saveSettings()
        cancelSocialSkit()
        let cur = NSEvent.mouseLocation
        let isDual = dualCatEnabled && partnerCat.isVisible
        primaryCat.enterTreatMode(nozzle: cur, isDual: isDual)
        if isDual {
            partnerCat.enterTreatMode(nozzle: cur, isDual: true)
        }
        catBox.setInteractiveBlocked(true)
        syncCatBoxZOrder()
        treatStick.show(at: cur)
        treatPurrSoundTimer = 0.25
        rebuildMenu()
    }

    private func putAwayCatTreat(popOut: Bool, skipMenuRebuild: Bool = false) {
        guard treatStick.isActive else { return }
        let shouldRefund = !treatStick.isPopping && !treatStick.startedEating
        if popOut {
            treatStick.hide(popOut: true)
        } else {
            treatStick.hideImmediate()
        }
        primaryCat.cancelTreatMode()
        partnerCat.cancelTreatMode()
        if shouldRefund {
            fishTreats += TreatStickController.treatCost
            saveSettings()
        }
        catBox.setInteractiveBlocked(laserDot.isActive || yarnBall.isActive || fullClickThrough)
        syncCatBoxZOrder()
        if !skipMenuRebuild {
            rebuildMenu()
        }
    }

    private func finishCatTreat() {
        guard treatStick.isActive else { return }
        primaryCat.finishTreatEating()
        if dualCatEnabled && partnerCat.isVisible {
            partnerCat.finishTreatEating()
        } else {
            partnerCat.cancelTreatMode()
        }
        treatStick.hide(popOut: true)
        rebuildMenu()
    }

    private func toggleLaserMode() {
        if laserDot.isActive {
            stopLaserMode(confused: true)
            return
        }
        if paused {
            paused = false
            applyHostVisibility()
        }
        if hiddenForFullscreen {
            return
        }
        if treatStick.isActive {
            putAwayCatTreat(popOut: false, skipMenuRebuild: true)
        }
        if yarnBall.isActive {
            stopYarnBall(immediate: true, skipMenuRebuild: true)
        }
        if fishTug.isActive {
            stopFishTug(skipMenuRebuild: true)
        }
        primaryCat.cancelSpiderRighting(snapInside: true)
        partnerCat.cancelSpiderRighting(snapInside: true)
        clipParcel.hideImmediate()
        screenGlass.cancelImmediate()
        primaryCat.clearClipCarry()
        partnerCat.clearClipCarry()
        cancelSocialSkit()
        leftDown = false
        dragAccumDist = 0
        let cur = NSEvent.mouseLocation
        let isDual = dualCatEnabled && partnerCat.isVisible
        primaryCat.enterLaserMode(dotPoint: cur, isDual: isDual)
        if isDual {
            partnerCat.enterLaserMode(dotPoint: cur, isDual: true)
        }
        catBox.setInteractiveBlocked(true)
        syncCatBoxZOrder()
        laserDot.show(at: cur)
        rebuildMenu()
    }

    private func stopLaserMode(confused: Bool, skipMenuRebuild: Bool = false) {
        guard laserDot.isActive else { return }
        laserDot.hideImmediate()
        primaryCat.cancelLaserMode(confused: confused)
        partnerCat.cancelLaserMode(confused: confused)
        catBox.setInteractiveBlocked((treatStick.isActive && !treatStick.isPopping) || yarnBall.isActive || fullClickThrough)
        syncCatBoxZOrder()
        if !skipMenuRebuild {
            rebuildMenu()
        }
    }

    private func toggleYarnBall() {
        if yarnBall.isActive && !yarnBall.isFadingOut {
            stopYarnBall(immediate: false)
            return
        }
        if paused {
            paused = false
            applyHostVisibility()
        }
        if hiddenForFullscreen {
            return
        }
        if treatStick.isActive {
            putAwayCatTreat(popOut: false, skipMenuRebuild: true)
        }
        if laserDot.isActive {
            stopLaserMode(confused: false, skipMenuRebuild: true)
        }
        if fishTug.isActive {
            stopFishTug(skipMenuRebuild: true)
        }
        primaryCat.cancelSpiderRighting(snapInside: true)
        partnerCat.cancelSpiderRighting(snapInside: true)
        clipParcel.hideImmediate()
        screenGlass.cancelImmediate()
        primaryCat.clearClipCarry()
        partnerCat.clearClipCarry()
        cancelSocialSkit()
        leftDown = false
        dragAccumDist = 0
        let cur = NSEvent.mouseLocation
        let refPt: NSPoint
        if let pCat = primaryCat, pCat.isVisible {
            refPt = NSPoint(x: pCat.catX, y: pCat.catY)
        } else {
            refPt = cur
        }
        yarnBall.throwBall(near: refPt, scale: scale)
        var isDual = false
        if dualCatEnabled, let sCat = partnerCat, sCat.isVisible {
            isDual = true
        }
        if let pCat = primaryCat {
            pCat.enterYarnMode(ballPoint: yarnBall.ballPoint, isDual: isDual)
        }
        if isDual, let sCat = partnerCat {
            sCat.enterYarnMode(ballPoint: yarnBall.ballPoint, isDual: true)
        }
        catBox.setInteractiveBlocked(true)
        syncCatBoxZOrder()
        rebuildMenu()
    }

    private func stopYarnBall(immediate: Bool, skipMenuRebuild: Bool = false) {
        guard yarnBall.isActive else { return }
        if immediate {
            yarnBall.hideImmediate()
        } else {
            yarnBall.startFadeOut()
        }
        primaryCat?.cancelYarnMode()
        partnerCat?.cancelYarnMode()
        catBox.setInteractiveBlocked((treatStick.isActive && !treatStick.isPopping) || laserDot.isActive || fullClickThrough)
        syncCatBoxZOrder()
        if !skipMenuRebuild {
            rebuildMenu()
        }
    }

    private func handleCopyAction() {
        guard !paused, !hiddenForFullscreen, !treatStick.isActive, !laserDot.isActive, !yarnBall.isActive, !fishTug.isActive, !screenGlass.isActive, !primaryCat.isSpiderActive, !partnerCat.isSpiderActive else { return }
        let cur = NSEvent.mouseLocation
        var cands: [CatActor] = []
        if let p = primaryCat, p.canCarryClip { cands.append(p) }
        if dualCatEnabled, let s = partnerCat, s.canCarryClip { cands.append(s) }
        guard !cands.isEmpty else { return }

        // Prefer a cat not already carrying, breaking ties by closest distance to cursor
        let idleCands = cands.filter { !$0.isCarryingClip }
        let pool = idleCands.isEmpty ? cands : idleCands
        if let chosen = pool.min(by: { hypot($0.catX - cur.x, $0.catY - cur.y) < hypot($1.catX - cur.x, $1.catY - cur.y) }) {
            chosen.startClipCarry(mouse: cur)
        }
    }

    private func handlePasteAction() {
        guard !paused, !hiddenForFullscreen, !treatStick.isActive, !laserDot.isActive, !yarnBall.isActive, !fishTug.isActive, !screenGlass.isActive, !primaryCat.isSpiderActive, !partnerCat.isSpiderActive else { return }
        var carriers: [CatActor] = []
        if let p = primaryCat, p.isCarryingClip { carriers.append(p) }
        if dualCatEnabled, let s = partnerCat, s.isCarryingClip { carriers.append(s) }
        guard !carriers.isEmpty else { return }

        let cur = NSEvent.mouseLocation
        guard let carrier = carriers.min(by: { hypot($0.catX - cur.x, $0.catY - cur.y) < hypot($1.catX - cur.x, $1.catY - cur.y) }) else { return }
        let startPt = carrier.clipMouthWorldPoint()
        let targetPt: NSPoint
        if let caret = caretTracker.tryGetCaret(), caret.ageSec < 15.0 {
            targetPt = NSPoint(x: caret.x, y: caret.y)
        } else {
            targetPt = NSPoint(x: cur.x + 12.0, y: cur.y - 8.0)
        }
        carrier.tossClipParcel()
        clipParcel.launch(from: startPt, to: targetPt, scale: scale)
        discoverEgg("ClipboardCourier")
    }

    private func toggleScreenGlassShow() {
        if screenGlass.isActive {
            screenGlass.cancelImmediate()
            return
        }
        triggerScreenGlassShow()
    }

    private func triggerScreenGlassShow(preferredCat: CatActor? = nil) {
        guard !hiddenForFullscreen, !screenGlass.isActive else { return }
        if paused {
            paused = false
            applyHostVisibility()
            rebuildMenu()
        }
        if treatStick.isActive { putAwayCatTreat(popOut: false, skipMenuRebuild: true) }
        if laserDot.isActive { stopLaserMode(confused: false, skipMenuRebuild: true) }
        if yarnBall.isActive { stopYarnBall(immediate: true, skipMenuRebuild: true) }
        if fishTug.isActive { stopFishTug(skipMenuRebuild: true) }
        primaryCat?.cancelSpiderRighting(snapInside: true)
        partnerCat?.cancelSpiderRighting(snapInside: true)
        clipParcel.hideImmediate()
        primaryCat?.clearClipCarry()
        partnerCat?.clearClipCarry()
        cancelSocialSkit()

        var chosen: CatActor? = preferredCat
        if chosen == nil {
            if let p = primaryCat, p.isVisible && !p.screenGlassHidden {
                chosen = p
            } else if dualCatEnabled, let s = partnerCat, s.isVisible && !s.screenGlassHidden {
                chosen = s
            }
        }
        guard let cat = chosen else { return }
        let scr = cat.screenContainingOrNearest(NSEvent.mouseLocation) ?? NSScreen.main
        guard let targetScreen = scr else { return }
        cat.setScreenGlassHidden(true)
        syncCatBoxConfiguration()
        enforceBedCapacity()
        syncCatBoxZOrder()
        screenGlassCooldown = CGFloat.random(in: 185.0...290.0)
        if screenGlass.start(
            catSlot: cat.slotIndex,
            skin: cat.skin,
            accessory: cat.accessory,
            customSkin: cat.customSkin,
            screen: targetScreen
        ) {
            rebuildMenu()
        }
    }

    private func computeNightWarmthTarget() -> Float {
        switch nightGlowMode {
        case "on":
            return 1.0
        case "off":
            return 0.0
        default:
            let comps = Calendar.current.dateComponents([.hour, .minute], from: Date())
            let hour = comps.hour ?? 12
            let minute = comps.minute ?? 0
            let isLateNight = (hour > 21) || (hour == 21 && minute >= 30) || (hour < 5) || (hour == 5 && minute < 30)
            return isLateNight ? 1.0 : 0.0
        }
    }

    // MARK: - Wave 7: Fish Tug-of-War, Spider Cat & Micro-Weather

    private func weatherMenuOptions() -> [(String, String)] {
        return [
            ("off", T("关闭", "Off")),
            ("rain", T("☔ 小雨打伞", "☔ Rain & Umbrella")),
            ("snow", T("❄️ 轻雪留印", "❄️ Snow & Paw Prints")),
            ("firefly", T("✨ 萤火虫", "✨ Fireflies")),
            ("auto", T("🌙 自动（深夜萤火虫）", "🌙 Auto (Night Fireflies)"))
        ]
    }

    private func setWeatherMode(_ mode: String) {
        let valid: String
        switch mode {
        case "rain", "snow", "firefly", "auto":
            valid = mode
        default:
            valid = "off"
        }
        weatherMode = valid
        if valid == "off" {
            weatherOverlay.hideImmediate()
        }
        saveSettings()
        rebuildMenu()
    }

    private func toggleFishTug() {
        if fishTug.isActive {
            stopFishTug()
            return
        }
        startFishTugShow(ambient: false)
    }

    private func startFishTugShow(ambient: Bool) {
        guard !hiddenForFullscreen, !fishTug.isActive else { return }
        if paused {
            if ambient { return }
            paused = false
            applyHostVisibility()
        }
        if treatStick.isActive { putAwayCatTreat(popOut: false, skipMenuRebuild: true) }
        if laserDot.isActive { stopLaserMode(confused: false, skipMenuRebuild: true) }
        if yarnBall.isActive { stopYarnBall(immediate: true, skipMenuRebuild: true) }
        clipParcel.hideImmediate()
        screenGlass.cancelImmediate()
        primaryCat?.cancelSpiderRighting(snapInside: true)
        partnerCat?.cancelSpiderRighting(snapInside: true)
        primaryCat?.clearClipCarry()
        partnerCat?.clearClipCarry()
        cancelSocialSkit()
        leftDown = false
        dragAccumDist = 0

        let refPt = primaryCat.isVisible
            ? NSPoint(x: primaryCat.catX, y: primaryCat.catY)
            : NSEvent.mouseLocation
        let work = primaryCat.screenContainingOrNearest(refPt)?.visibleFrame
            ?? NSScreen.main?.visibleFrame
            ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let isDual = dualCatEnabled && partnerCat.isVisible
        fishTugIsDual = isDual
        if isDual {
            fishTugLeftSlot = (primaryCat.catX <= partnerCat.catX) ? 0 : 1
        } else {
            fishTugLeftSlot = 0
        }
        fishTugPhase = 1
        fishTugPhaseTimer = 0
        fishTugEggFired = false

        fishTug.dropFish(near: refPt, work: work, scale: scale)
        primaryCat.enterFishTugMode(fishPoint: fishTug.fishPoint, isDual: isDual, leftSlot: fishTugLeftSlot)
        if isDual {
            partnerCat.enterFishTugMode(fishPoint: fishTug.fishPoint, isDual: true, leftSlot: fishTugLeftSlot)
        }
        catBox.setInteractiveBlocked(true)
        syncCatBoxZOrder()
        rebuildMenu()
    }

    private func updateFishTugTimeline(dt: CGFloat) {
        fishTugPhaseTimer += dt

        let leftCat: CatActor = (fishTugLeftSlot == 0) ? primaryCat : partnerCat
        let rightCat: CatActor = (fishTugLeftSlot == 0) ? partnerCat : primaryCat
        let leftMouth = fishTugIsDual
            ? NSPoint(x: leftCat.catX + 26.0 * scale, y: leftCat.catY + leftCat.pounceArcLift + 4.0 * scale)
            : NSPoint(x: primaryCat.catX + 16.0 * scale, y: primaryCat.catY + primaryCat.pounceArcLift + 12.0 * scale)
        let rightMouth = NSPoint(x: rightCat.catX - 26.0 * scale, y: rightCat.catY + rightCat.pounceArcLift + 4.0 * scale)
        let singleMouth = NSPoint(x: primaryCat.catX + 14.0 * scale, y: primaryCat.catY + primaryCat.pounceArcLift + 12.0 * scale)

        switch fishTugPhase {
        case 1:
            fishTug.update(dt: dt)
            let pReady = primaryCat.isNearFishTugTarget(fishPoint: fishTug.fishPoint, isDual: fishTugIsDual, leftSlot: fishTugLeftSlot)
            let sReady = !fishTugIsDual || partnerCat.isNearFishTugTarget(fishPoint: fishTug.fishPoint, isDual: true, leftSlot: fishTugLeftSlot)
            if (fishTug.hasLanded && pReady && sReady) || fishTugPhaseTimer >= 2.0 {
                fishTugPhaseTimer = 0
                if fishTugIsDual {
                    fishTugPhase = 2
                    fishTug.beginTug(at: NSPoint(x: fishTug.fishPoint.x, y: fishTug.floorY))
                } else {
                    fishTugPhase = 5
                    fishTug.beginSingleShow(at: singleMouth)
                }
            }
        case 2:
            fishTug.update(dt: dt)
            if fishTugPhaseTimer >= 2.1 {
                // "啪!" Snap into two halves!
                let snapPt = NSPoint(x: fishTug.fishPoint.x, y: fishTug.floorY + 12.0 * scale)
                fishTugPhase = 3
                fishTugPhaseTimer = 0
                fishTug.beginSplitChew(snapCenter: snapPt, leftMouth: leftMouth, rightMouth: rightMouth, duration: 1.2, startShrinking: false)
                if !fishTugEggFired {
                    fishTugEggFired = true
                    discoverEgg("FishTugOfWar")
                }
            }
        case 3:
            fishTug.update(dt: dt, leftMouth: leftMouth, rightMouth: rightMouth)
            if fishTugPhaseTimer >= 0.55 {
                fishTugPhase = 4
                fishTugPhaseTimer = 0
                fishTug.startSplitShrinking(duration: 1.2)
                if soundEnabled { CatSound.shared.playPurr() }
            }
        case 4:
            fishTug.update(dt: dt, leftMouth: leftMouth, rightMouth: rightMouth)
            if fishTugPhaseTimer >= 1.2 {
                let wasDual = fishTugIsDual
                stopFishTug()
                primaryCat.triggerState(.purr, duration: 0.95)
                if wasDual && partnerCat.isVisible {
                    partnerCat.triggerState(.purr, duration: 0.95)
                }
            }
        case 5:
            fishTug.update(dt: dt, singleMouth: singleMouth)
            if fishTugPhaseTimer >= 1.0 {
                fishTugPhase = 6
                fishTugPhaseTimer = 0
                fishTug.beginSingleChew(at: singleMouth, duration: 1.2)
                if soundEnabled { CatSound.shared.playPurr() }
            }
        case 6:
            fishTug.update(dt: dt, singleMouth: singleMouth)
            if fishTugPhaseTimer >= 1.2 {
                if !fishTugEggFired {
                    fishTugEggFired = true
                    discoverEgg("FishTugOfWar")
                }
                stopFishTug()
                primaryCat.triggerState(.purr, duration: 0.95)
            }
        default:
            stopFishTug()
        }
    }

    private func stopFishTug(skipMenuRebuild: Bool = false) {
        let wasActive = fishTug.isActive || fishTugPhase != 0
        fishTugPhase = 0
        fishTugPhaseTimer = 0
        fishTugIsDual = false
        fishTugEggFired = false
        fishTug.hideImmediate()
        primaryCat?.cancelFishTugMode()
        partnerCat?.cancelFishTugMode()
        guard wasActive else { return }
        catBox.setInteractiveBlocked((treatStick.isActive && !treatStick.isPopping) || laserDot.isActive || yarnBall.isActive || fullClickThrough)
        syncCatBoxZOrder()
        if !skipMenuRebuild {
            rebuildMenu()
        }
    }

    private func triggerSpiderCat(preferredCat: CatActor? = nil) {
        guard !hiddenForFullscreen else { return }
        if paused {
            paused = false
            applyHostVisibility()
            rebuildMenu()
        }
        if treatStick.isActive { putAwayCatTreat(popOut: false, skipMenuRebuild: true) }
        if laserDot.isActive { stopLaserMode(confused: false, skipMenuRebuild: true) }
        if yarnBall.isActive { stopYarnBall(immediate: true, skipMenuRebuild: true) }
        if fishTug.isActive { stopFishTug(skipMenuRebuild: true) }
        clipParcel.hideImmediate()
        screenGlass.cancelImmediate()
        primaryCat?.clearClipCarry()
        partnerCat?.clearClipCarry()
        cancelSocialSkit()

        let chosen: CatActor?
        if let pref = preferredCat, pref.isVisible && !pref.screenGlassHidden {
            chosen = pref
        } else if let p = primaryCat, p.isVisible && !p.screenGlassHidden && !p.isSpiderActive {
            chosen = p
        } else if dualCatEnabled, let s = partnerCat, s.isVisible && !s.screenGlassHidden && !s.isSpiderActive {
            chosen = s
        } else {
            chosen = nil
        }
        guard let cat = chosen else { return }
        let scr = cat.screenContainingOrNearest(NSPoint(x: cat.catX, y: cat.catY)) ?? NSScreen.main
        let vis = scr?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        // Prefer nearest vertical wall edge for organic movement
        let side: CGFloat = (cat.catX >= vis.midX) ? 1.0 : -1.0
        _ = cat.triggerSpiderRighting(side: side, work: vis)
        spiderCooldown = CGFloat.random(in: 250.0...380.0)
    }

    private func setAccessory(_ a: CatAccessory) {
        _ = unlockOrSelectAccessory(a, isPartner: false)
    }

    private func selectCustomSkin(_ entry: CustomSkinEntry, silent: Bool) {
        guard let loaded = CustomSkinPack.load(entry: entry) else { return }
        customSkin = loaded
        savedCustomSkinName = loaded.name
        syncAllCatSettings()
        updateStatusIcon()
        rebuildMenu()
        if !silent {
            saveSettings()
            primaryCat.notifyVolumeMeow(volumeScalar: lastVolumeScalar, delay: 0, playSound: true)
        }
    }

    private func setPersonality(_ p: CatPersonality) {
        cancelSocialSkit()
        personality = p
        syncAllCatSettings()
        primaryCat.applyPersonality(p)
        if dualCatEnabled && partnerCat.isVisible && partnerPersonalityOverride == nil {
            let resolvedPartner = CatActor.resolvePartnerPersonality(mainPersonality: p, overrideRaw: nil)
            partnerCat.applyPersonality(resolvedPartner)
        }
        saveSettings()
        rebuildMenu()
    }

    private func setFollowMode(_ m: FollowMode) {
        followMode = m
        syncAllCatSettings()
        saveSettings()
        rebuildMenu()
    }

    private func setScale(_ sc: CGFloat) {
        scale = sc
        syncAllCatSettings()
        saveSettings()
        rebuildMenu()
    }

    private func setDualCatEnabled(_ enabled: Bool) {
        if fishTug.isActive {
            stopFishTug(skipMenuRebuild: true)
        }
        primaryCat.cancelSpiderRighting(snapInside: true)
        partnerCat.cancelSpiderRighting(snapInside: true)
        dualCatEnabled = enabled
        cancelSocialSkit()
        syncPartnerVisibility()
        if enabled && treatStick.isActive && !treatStick.isPopping && partnerCat.isVisible {
            partnerCat.enterTreatMode(nozzle: treatStick.nozzlePoint, isDual: true)
        }
        if enabled && laserDot.isActive && partnerCat.isVisible {
            partnerCat.enterLaserMode(dotPoint: laserDot.dotPoint, isDual: true)
        }
        if enabled && yarnBall.isActive && !yarnBall.isFadingOut && partnerCat.isVisible {
            partnerCat.enterYarnMode(ballPoint: yarnBall.ballPoint, isDual: true)
        }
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
        if d.object(forKey: "music_vibe_enabled") != nil { musicVibeEnabled = d.bool(forKey: "music_vibe_enabled") }
        if d.object(forKey: "fatigue") != nil { fatigueEnabled = d.bool(forKey: "fatigue") }
        if d.object(forKey: "dual_cat") != nil { dualCatEnabled = d.bool(forKey: "dual_cat") }
        if let ps = d.string(forKey: "partner_skin"), !ps.isEmpty { partnerSkinOverride = ps } else { partnerSkinOverride = nil }
        if let ppo = d.string(forKey: "partner_personality"), !ppo.isEmpty, ppo != "auto" { partnerPersonalityOverride = ppo } else { partnerPersonalityOverride = nil }
        if let pac = d.string(forKey: "partner_accessory"), let parsedPA = CatAccessory(rawValue: pac) { partnerAccessory = parsedPA } else { partnerAccessory = .none }
        if d.object(forKey: "window_perch") != nil { perchEnabled = d.bool(forKey: "window_perch") }
        if d.object(forKey: "cat_bed_enabled") != nil {
            catBoxEnabled = d.bool(forKey: "cat_bed_enabled")
        } else if d.object(forKey: "cat_box_enabled") != nil {
            catBoxEnabled = d.bool(forKey: "cat_box_enabled")
        }
        if d.object(forKey: "cat_bed_x_ratio") != nil {
            catBoxXRatio = CGFloat(max(0.04, min(0.96, d.double(forKey: "cat_bed_x_ratio"))))
        } else if d.object(forKey: "cat_box_x_ratio") != nil {
            catBoxXRatio = CGFloat(max(0.04, min(0.96, d.double(forKey: "cat_box_x_ratio"))))
        }
        if let rawBedSkin = d.string(forKey: "cat_bed_skin"), let parsedSkin = CatBedSkin(rawValue: rawBedSkin) {
            catBedSkin = parsedSkin
        } else {
            catBedSkin = .cloudCushion
        }
        if let rawBedLayout = d.string(forKey: "cat_bed_layout"), let parsedLayout = CatBedLayout(rawValue: rawBedLayout) {
            catBedLayout = parsedLayout
        } else {
            catBedLayout = .auto
        }
        if let unlockedBedsRaw = d.string(forKey: "unlocked_bed_skins"), !unlockedBedsRaw.isEmpty {
            var set = Set(unlockedBedsRaw.split(separator: ",").map { String($0).trimmingCharacters(in: .whitespaces) }.filter { CatBedSkin(rawValue: $0) != nil })
            set.insert(CatBedSkin.cloudCushion.rawValue)
            unlockedBedSkins = set
        } else {
            unlockedBedSkins = [CatBedSkin.cloudCushion.rawValue]
        }
        if !isBedSkinUnlocked(catBedSkin) {
            catBedSkin = .cloudCushion
        }
        if let ng = d.string(forKey: "night_glow_mode"), (ng == "auto" || ng == "on" || ng == "off") {
            nightGlowMode = ng
        } else {
            nightGlowMode = "auto"
        }
        if let wm = d.string(forKey: "weather_mode"), (wm == "off" || wm == "rain" || wm == "snow" || wm == "firefly" || wm == "auto") {
            weatherMode = wm
        } else {
            weatherMode = "off"
        }
        nightWarmth = computeNightWarmthTarget()
        if d.object(forKey: "shoo_enabled") != nil { shooEnabled = d.bool(forKey: "shoo_enabled") }
        if d.object(forKey: "autohide_fullscreen") != nil { autoHideFullscreen = d.bool(forKey: "autohide_fullscreen") }
        if d.object(forKey: "fullClickThrough") != nil { fullClickThrough = d.bool(forKey: "fullClickThrough") }
        if d.object(forKey: "auto_big_eggs_enabled") != nil { autoBigEggsEnabled = d.bool(forKey: "auto_big_eggs_enabled") }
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
        if let unlockedRaw = d.string(forKey: "unlocked_accessories"), !unlockedRaw.isEmpty {
            unlockedAccessories = Set(unlockedRaw.split(separator: ",").map { String($0).trimmingCharacters(in: .whitespaces) }.filter { !$0.isEmpty })
        } else {
            unlockedAccessories = []
        }
        if !isAccessoryUnlocked(accessory) {
            accessory = .none
        }
        if !isAccessoryUnlocked(partnerAccessory) {
            partnerAccessory = .none
        }
        if let eggsRaw = d.string(forKey: "discovered_eggs"), !eggsRaw.isEmpty {
            discoveredEggs = Set(eggsRaw.split(separator: ",").map { String($0).trimmingCharacters(in: .whitespaces) }.filter { Self.allEggIds.contains($0) })
        } else {
            discoveredEggs = []
        }
        let today = Self.todayDateString()
        if d.object(forKey: "fish_treats") == nil {
            fishTreats = 12
            lastDailyFishDate = today
            d.set(fishTreats, forKey: "fish_treats")
            d.set(lastDailyFishDate, forKey: "last_daily_fish_date")
        } else {
            fishTreats = max(0, d.integer(forKey: "fish_treats"))
            let savedDate = d.string(forKey: "last_daily_fish_date") ?? ""
            if savedDate != today {
                fishTreats += 5
                lastDailyFishDate = today
                d.set(fishTreats, forKey: "fish_treats")
                d.set(lastDailyFishDate, forKey: "last_daily_fish_date")
            } else {
                lastDailyFishDate = savedDate
            }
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
        d.set(musicVibeEnabled, forKey: "music_vibe_enabled")
        d.set(fatigueEnabled, forKey: "fatigue")
        d.set(dualCatEnabled, forKey: "dual_cat")
        d.set(partnerSkinOverride ?? "", forKey: "partner_skin")
        d.set(partnerPersonalityOverride ?? "auto", forKey: "partner_personality")
        d.set(partnerAccessory.rawValue, forKey: "partner_accessory")
        d.set(perchEnabled, forKey: "window_perch")
        d.set(catBoxEnabled, forKey: "cat_bed_enabled")
        d.set(Double(catBoxXRatio), forKey: "cat_bed_x_ratio")
        d.set(catBedSkin.rawValue, forKey: "cat_bed_skin")
        d.set(catBedLayout.rawValue, forKey: "cat_bed_layout")
        d.set(Array(unlockedBedSkins).sorted().joined(separator: ","), forKey: "unlocked_bed_skins")
        d.set(nightGlowMode, forKey: "night_glow_mode")
        d.set(weatherMode, forKey: "weather_mode")
        d.set(shooEnabled, forKey: "shoo_enabled")
        d.set(autoHideFullscreen, forKey: "autohide_fullscreen")
        d.set(fullClickThrough, forKey: "fullClickThrough")
        d.set(autoBigEggsEnabled, forKey: "auto_big_eggs_enabled")
        d.set(showBones, forKey: "bones")
        d.set(isChinese ? "zh" : "en", forKey: "lang")
        d.set(fishTreats, forKey: "fish_treats")
        d.set(Array(unlockedAccessories).sorted().joined(separator: ","), forKey: "unlocked_accessories")
        d.set(Array(discoveredEggs).sorted().joined(separator: ","), forKey: "discovered_eggs")
        d.set(lastDailyFishDate, forKey: "last_daily_fish_date")
    }
}

private final class MenuActionBox: NSObject {
    let handler: () -> Void
    init(_ handler: @escaping () -> Void) { self.handler = handler }
    @objc func invoke() { handler() }
}
