import Cocoa
import ApplicationServices

// MARK: - Overlay View

final class CatCanvasView: NSView {
    var drawHandler: ((CGContext, CGRect) -> Void)?
    var onMouseDown: ((NSPoint) -> Void)?
    var onMouseDownEvent: ((NSPoint, Int) -> Void)?
    var onRightMouseDown: ((NSPoint) -> Void)?
    var onMouseUp: (() -> Void)?

    override var isOpaque: Bool { false }

    override func acceptsFirstMouse(for event: NSEvent?) -> Bool { true }

    override func mouseDown(with event: NSEvent) {
        let pt = NSEvent.mouseLocation
        if let handler = onMouseDownEvent {
            handler(pt, event.clickCount)
        } else {
            onMouseDown?(pt)
        }
    }

    override func rightMouseDown(with event: NSEvent) {
        if let handler = onRightMouseDown {
            handler(NSEvent.mouseLocation)
        } else {
            super.rightMouseDown(with: event)
        }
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

// MARK: - Shared Per-Frame Input & Settings Snapshot

struct SharedFrameInput {
    let now: CFTimeInterval
    let dt: CGFloat
    let mouse: NSPoint
    let dxMove: CGFloat
    let frameDx: CGFloat
    let frameDy: CGFloat
    let moveDelta: CGFloat
    let mouseSpeedSmooth: CGFloat
    let leftDown: Bool
    let dragAccumDist: CGFloat
    let ownPid: pid_t
    let primaryScreenHeight: CGFloat
    let cachedWindows: [VisibleWindowInfo]
    let windowSnapshotCache: SharedWindowSnapshotCache
    let caretTracker: AXCaretTracker
    let treatActive: Bool
    let treatNozzle: NSPoint
    let treatIsDual: Bool
    let laserActive: Bool
    let laserPoint: NSPoint
    let laserIsDual: Bool
    let yarnActive: Bool
    let yarnPoint: NSPoint
    let yarnIsDual: Bool
    let fishTugActive: Bool
    let fishTugPhase: Int // 0=idle, 1=dash, 2=dualTug, 3=dualRecoil, 4=dualChew, 5=singleShow, 6=singleChew
    let fishTugPoint: NSPoint
    let fishTugIsDual: Bool
    let fishTugLeftSlot: Int
    let weatherEffectiveMode: String
    let nearestFireflyPoint: NSPoint?
    let nightWarmth: Float
    let boxEnabled: Bool
    let boxVisible: Bool
    let boxCenterX: CGFloat
    let boxSeatY: CGFloat
    let boxRimY: CGFloat
    let boxSlot0X: CGFloat
    let boxSlot0Y: CGFloat
    let boxSlot1X: CGFloat
    let boxSlot1Y: CGFloat
    let boxMaxSlots: Int
    let boxWidth: CGFloat
    let boxMinY: CGFloat
    let boxMaxY: CGFloat
    let boxSkin: CatBedSkin
    let musicVibeActive: Bool
    let musicBeatPhase: Float
    let musicEnergy: Float
}

struct CatSettingsSnapshot {
    var skin: CatSkin = .siamese
    var customSkin: CustomSkinPack? = nil
    var accessory: CatAccessory = .none
    var scale: CGFloat = 0.78
    var personality: CatPersonality = .curious
    var followMode: FollowMode = .yarnChase
    var soundEnabled: Bool = false
    var keyboardEnabled: Bool = true
    var musicVibeEnabled: Bool = true
    var fatigueEnabled: Bool = true
    var perchEnabled: Bool = true
    var catBoxEnabled: Bool = true
    var shooEnabled: Bool = true
    var fullClickThrough: Bool = false
    var showBones: Bool = false
    var lastVolumeScalar: Float = 0.5
}

// MARK: - Independent Living Cat Actor

final class CatActor {
    let slotIndex: Int
    let canvasPx: CGFloat = 220
    let panel: NSPanel
    private let canvasView: CatCanvasView
    private let sdfRenderer = CatSdfRenderer()
    private let windowSnapshotCache: SharedWindowSnapshotCache

    // Callbacks wired by AppDelegate (global shared host)
    var onRequestFront: ((CatActor) -> Void)?
    var onMouseDownOwned: ((CatActor, NSPoint) -> Void)?
    var onMouseUpReleased: ((CatActor) -> Void)?
    var onStateSummaryChanged: (() -> Void)?
    var onPetPurrReward: (() -> Void)?
    var onEasterEggReward: (() -> Void)?
    var onEggDiscovered: ((String) -> Void)?
    var onYarnBallBatted: ((CGFloat, CGFloat, Int) -> Void)?
    var onSnowPawPrint: ((NSPoint, CGFloat) -> Void)?
    var onBoxPhaseChanged: ((CatActor) -> Void)?
    var onBoxSqueezeTriggered: (() -> Void)?
    var onBedDropRequested: ((CatActor, NSPoint) -> Int?)?
    var onBedMagnetStateChanged: ((CatActor, Bool) -> Void)?
    var onBedHeadClicked: ((CatActor, NSPoint) -> Void)?
    var onBedDoubleClicked: (() -> Void)?
    var onBedRightClicked: ((NSPoint) -> Void)?

    // Mirrored settings (partner keeps independent 3D fur via resolvePartnerSkin)
    private(set) var skin: CatSkin = .siamese
    private(set) var customSkin: CustomSkinPack? = nil
    private(set) var accessory: CatAccessory = .none
    private(set) var scale: CGFloat = 0.78
    private(set) var personality: CatPersonality = .curious
    private(set) var followMode: FollowMode = .yarnChase
    private(set) var soundEnabled: Bool = false
    private(set) var keyboardEnabled: Bool = true
    private(set) var fatigueEnabled: Bool = true
    private(set) var perchEnabled: Bool = true
    private(set) var catBoxEnabled: Bool = true
    private(set) var shooEnabled: Bool = true
    private(set) var fullClickThrough: Bool = false
    private(set) var showBones: Bool = false
    private(set) var lastVolumeScalar: Float = 0.5
    private var hostPaused: Bool = false
    private var hostHiddenForFullscreen: Bool = false

    // Render cadence state (dynamic FPS: active full-rate, calm ~33fps, deep sleep ~28fps)
    private var lastRenderTime: CFTimeInterval = -1
    private var lastRenderedOrigin: NSPoint = NSPoint(x: -99999, y: -99999)
    private var lastRenderedState: CatState = .idle
    private var lastRenderedYaw: CGFloat = 22
    private var lastRenderedLookX: Float = 0
    private var lastRenderedLookY: Float = 0
    private var lastRenderedNightWarmth: Float = 0
    private var lastRenderedMouthFish: Float = 0
    private var forceRedraw: Bool = true
    private var initializedPos: Bool = false

    // Staggered duet timers (no DispatchQueue spam)
    private var pendingTypingActive: Bool = false
    private var pendingTypingTimer: CGFloat = 0
    private var pendingTypingHand: Int = 0
    private var pendingMeowActive: Bool = false
    private var pendingMeowTimer: CGFloat = 0
    private var pendingMeowDuration: CGFloat = 0
    private var pendingMeowVolume: Float = 0.5
    private var pendingMeowPlaySound: Bool = false
    private var pendingReactionActive: Bool = false
    private var pendingReactionTimer: CGFloat = 0
    private var pendingReactionState: CatState = .idle
    private var pendingReactionDuration: CGFloat = 0
    private var pendingReactionRollVel: CGFloat = 0
    private(set) var isWatchingCarriedSibling: Bool = false
    private(set) var socialSkitKind: Int = 0 // 0=None, 1=CuddleNuzzle, 2=PlayfulTap, 3=CuddleNap
    private var socialSkitTimer: CGFloat = 0
    private var socialSkitDelay: CGFloat = 0
    private var socialSkitElapsed: CGFloat = 0
    private var socialSkitGoalX: CGFloat = 0
    private var socialSkitGoalY: CGFloat = 0
    private var socialSkitLookX: CGFloat = 0
    private var socialSkitLookY: CGFloat = 0
    private var socialSkitIsInitiator: Bool = false
    private var socialSkitDidAct: Bool = false
    private var socialSkitOwnsOverride: Bool = false
    private weak var activeCaretTracker: AXCaretTracker? = nil

    // Per-cat state machine, physics, anchors, animations
    private(set) var moodIgnoreTimer: CGFloat = 0
    private(set) var aloofRejectPet: Bool = false
    private(set) var wasCursorOnCat: Bool = false
    private var aloofDodgeCooldown: CGFloat = 0
    private(set) var zoomiesCooldown: CGFloat = 8.0
    private(set) var zoomiesActiveTimer: CGFloat = 0
    private var zoomiesVx: CGFloat = 0
    private var zoomiesVy: CGFloat = 0
    private(set) var pressOwnedByCat: Bool = false
    private(set) var lockedWorkArea: CGRect? = nil
    private(set) var stamina: CGFloat = 1.0
    private(set) var isExhausted: Bool = false
    private var pounceForcedDemo: Bool = false
    private var lastTeaseDx: CGFloat = 0
    private var lastTeaseDy: CGFloat = 0
    private(set) var perchPhase: Int = 0 // 0 = None, 1 = WalkingToPerch, 2 = Perched, 3 = Pre-leave telegraph
    private(set) var perchX: CGFloat = 0
    private(set) var perchY: CGFloat = 0
    private(set) var perchYawDeg: CGFloat = 38
    private(set) var perchSitTimer: CGFloat = 0
    private var perchRestBudget: CGFloat = 28
    private var awakePlayBudget: CGFloat = 32
    private var perchIdleBudget: CGFloat = 12
    private(set) var perchNapBudget: CGFloat = 18
    private(set) var floorNapBudget: CGFloat = 11
    private var perchWalkSpeed: CGFloat = 150
    private var perchPrepTimer: CGFloat = 0
    private var lastCursorNearTime: CGFloat = -999
    private var perchTeaseWake: CGFloat = 0
    private var awakeSessionTimer: CGFloat = 0
    private var lastUserActivityTime: CGFloat = 0
    private(set) var perchDropStickyTimer: CGFloat = 0
    private(set) var perchTravelMode: Int = 0 // 0=None, 1=Hop, 2=PortalDiveIn, 3=PortalPopOut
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
    private(set) var carrySnapSettling: Bool = false
    private var carrySnapSettleTimer: CGFloat = 0
    private var carrySnapStartX: CGFloat = 0
    private var carrySnapStartY: CGFloat = 0
    private(set) let windowAnchor = WindowAnchorTracker()
    private(set) var selfPlayMode: Bool = false
    private var selfPlayHomeX: CGFloat = 0
    private var selfPlayHomeY: CGFloat = 0
    private var selfPlayMinX: CGFloat = 0
    private var selfPlayMaxX: CGFloat = 0
    private var selfPlayWalkX: CGFloat = 0
    private(set) var selfPlayAct: Int = 0
    private var selfPlayActTimer: CGFloat = 0
    private var selfPlayActElapsed: CGFloat = 0
    private var selfPlayYawDeg: CGFloat = 38
    private var selfPlayWakeAccum: CGFloat = 0
    private(set) var scruffPending: Bool = false
    private var scruffPressX: CGFloat = 0
    private var scruffPressY: CGFloat = 0
    private var scruffHoldTime: CGFloat = 0
    private(set) var carryPhase: Int = 0 // 0 = None, 1 = Carried by scruff, 2 = Falling
    private(set) var carrySwing: CGFloat = 0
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
    private(set) var squeezeTarget: CGFloat = 0
    private(set) var squeezeVisual: CGFloat = 0
    private var squeezeVel: CGFloat = 0
    private(set) var crushPhase: Int = 0 // 0=None, 1=Flat2D, 2=FlutterFall, 3=CreamBoom, 4=PauseAndRevive
    private var crushTimer: CGFloat = 0
    private var crushCooldown: CGFloat = 0
    private var haloTimer: CGFloat = 0
    private var crushWorkArea: NSRect = .zero
    private var crushBoomX: CGFloat = 0
    private var crushBoomY: CGFloat = 0
    private var paperCatImage: CGImage? = nil
    private(set) var paperCatDirty: Bool = true
    private var anchorHopY: CGFloat = 0
    private var anchorHopVy: CGFloat = 0
    private var prevAnchorWinUpSpeed: CGFloat = 0
    private(set) var flingPhase: Int = 0 // 0=None, 1=Airborne, 2=LandCrouch, 3=AngryDash, 4=Bite, 5=Retreat, 6=GiveUpHuff
    private var flingTimer: CGFloat = 0
    private var flingCooldown: CGFloat = 0
    private var flingWorkArea: NSRect = .zero
    private var flingRetreatX: CGFloat = 0
    private var flingRetreatY: CGFloat = 0
    private var flingRetreatRetries: Int = 0
    private(set) var flingPostPassThrough: Bool = false
    private var flingBiteYawDeg: CGFloat = 0
    private var landSquash: CGFloat = 0
    private var brakeAmount: Float = 0
    private var chaseRunDist: CGFloat = 0
    private var chaseRunTime: CGFloat = 0
    private var chasePeakSpeed: CGFloat = 0
    private(set) var skidPhase: Int = 0
    private var skidTimer: CGFloat = 0
    private var skidDirX: CGFloat = 1
    private var skidDirY: CGFloat = 0
    private var skidSpeed: CGFloat = 0
    private var skidFriction: CGFloat = 6.0
    private var skidIntensity: Float = 0
    private var skidAnchorMouseX: CGFloat = 0
    private var skidAnchorMouseY: CGFloat = 0
    private var petHoverTime: CGFloat = 0
    private(set) var landPauseTimer: CGFloat = 0
    private var headSquash: CGFloat = 0
    private(set) var scrollPassTimer: CGFloat = 0
    private(set) var shooPhase: Int = 0 // 0 = Normal, 1 = Scampering to corner, 2 = Corner nap
    private var shooX: CGFloat = 0
    private var shooY: CGFloat = 0
    private var shooSitTimer: CGFloat = 0
    private var shooCooldown: CGFloat = 0
    private(set) var pouncePhase: Int = 0 // 0 = None, 1 = Crouch + Butt-Wiggle, 2 = Parabolic Leap
    private var pounceTimer: CGFloat = 0
    private var pounceDuration: CGFloat = 0.85
    private var pounceCooldown: CGFloat = 0
    private var pounceTeaseAccum: CGFloat = 0
    private var pounceStartX: CGFloat = 0
    private var pounceStartY: CGFloat = 0
    private var pounceEndX: CGFloat = 0
    private var pounceEndY: CGFloat = 0
    private var pounceArcHeight: CGFloat = 0
    private(set) var pounceArcLift: CGFloat = 0

    // Physics & Animation
    private(set) var catX: CGFloat = 0
    private(set) var catY: CGFloat = 0
    private(set) var catVx: CGFloat = 0
    private(set) var catVy: CGFloat = 0
    private var approachDirX: CGFloat = 0.56
    private var approachDirY: CGFloat = -0.83
    private(set) var isChasing: Bool = false
    private(set) var chasePendingTime: CGFloat = 0
    private var fastFlickCooldown: CGFloat = 0
    private var mouseCalmTime: CGFloat = 0
    private(set) var settlingCircle: Bool = false
    private(set) var didSettleCircle: Bool = false
    private var settleTime: CGFloat = 0
    private var settleStartAng: CGFloat = 0
    private var settleSweepAng: CGFloat = 0
    private var settleRadius: CGFloat = 52
    private var teaseTimer: CGFloat = 0
    private(set) var petRubAccum: CGFloat = 0
    private var petSoundCooldown: CGFloat = 0
    private var lungeAmount: CGFloat = 0
    private var lungeDirX: CGFloat = 0
    private var lungeDirY: CGFloat = 0
    private var lookTargetX: Float = 0
    private var lookTargetY: Float = 0
    private(set) var catSpeedSmooth: CGFloat = 0
    private(set) var targetX: CGFloat = 0
    private(set) var targetY: CGFloat = 0
    private var facingX: CGFloat = 1
    private var facingAccumX: CGFloat = 0
    private var yawDeg: CGFloat = 22
    private var targetYawDeg: CGFloat = 22
    private var runHeadingHoldTimer: CGFloat = 0
    private var anchorOnLeft: Bool = false
    private var anchorAbove: Bool = false
    private var anchorOffsetX: CGFloat = 28
    private var anchorOffsetY: CGFloat = -45
    private var walkPhase: Float = 0
    private var rollAngle: CGFloat = 0
    private(set) var rollVel: CGFloat = 0
    private(set) var state: CatState = .idle
    private var stateTime: CGFloat = 0
    private var globalTime: CGFloat = 0
    private(set) var idleSeconds: CGFloat = 0
    private(set) var overrideDuration: CGFloat = 0
    private(set) var meowBubbleTimer: CGFloat = 0
    private var blendedPose: Pose3D = Pose3D.rest()

    // Interaction counters
    private(set) var typingHand: Int = 0
    private(set) var typingCombo: Int = 0
    private(set) var typingStrokeCount: Int = 0
    private(set) var typingComboDecay: CGFloat = 0
    private(set) var typingGazeTimer: CGFloat = 0
    private(set) var imeAvoidActive: Bool = false
    private(set) var imeAvoidTargetX: CGFloat = 0
    private(set) var imeAvoidTargetY: CGFloat = 0
    private var imeAvoidLineY: CGFloat = 0
    private var imeAvoidHoldTimer: CGFloat = 0
    private var imeAvoidIsFallback: Bool = false
    private let sustainedTypingPerchThreshold: CGFloat = 5.5
    private(set) var sustainedTypingTimer: CGFloat = 0
    private(set) var timeSinceLastKey: CGFloat = 99
    private(set) var treatActive: Bool = false
    private(set) var isLickingTreat: Bool = false
    private(set) var didLickTreat: Bool = false
    private var treatTargetOffsetX: CGFloat = 0
    private(set) var laserActive: Bool = false
    private(set) var laserConfusedTimer: CGFloat = 0
    private var laserHuntElapsed: CGFloat = 0
    private var laserEggTriggered: Bool = false
    private var laserLastDotX: CGFloat = 0
    private var laserLastDotY: CGFloat = 0
    private var laserDotSpeedSmooth: CGFloat = 0
    private var laserPounceCooldown: CGFloat = 0
    private var laserBatTimer: CGFloat = 0
    private var laserConfusedDidTap: Bool = false
    private(set) var yarnActive: Bool = false
    private var yarnBatCooldown: CGFloat = 0
    private var yarnBatAnimTimer: CGFloat = 0
    private var yarnEggTriggered: Bool = false
    private(set) var fishTugActive: Bool = false
    private var fishTugRecoilStartX: CGFloat = 0
    private var fishTugRecoilStartY: CGFloat = 0
    private var fishTugRecoilEndX: CGFloat = 0
    private var fishTugPhaseSeen: Int = 0
    private var fishTugPhaseTimer: CGFloat = 0
    private var fishTugHeartTimer: CGFloat = 0
    private(set) var spiderPhase: Int = 0 // 0=none, 1=toEdge, 2=climbWall, 3=ceilingWalk, 4=dropRighting, 5=landGroom
    private var spiderSide: CGFloat = 1 // -1=left wall, +1=right wall
    private var spiderTimer: CGFloat = 0
    private var spiderStartX: CGFloat = 0
    private var spiderStartY: CGFloat = 0
    private var spiderEdgeX: CGFloat = 0
    private var spiderWallStartY: CGFloat = 0
    private var spiderCeilingWalkStartX: CGFloat = 0
    private var spiderCeilingWalkEndX: CGFloat = 0
    private var spiderCeilingY: CGFloat = 0
    private var spiderCanvasRotDeg: CGFloat = 0
    private var spiderWorkArea: NSRect = .zero
    private var spiderLandY: CGFloat = 0
    private var spiderLandWindowID: CGWindowID? = nil
    private var spiderLandWindowRect: CGRect? = nil
    private var spiderDidFireEgg: Bool = false
    private var currentWeatherMode: String = "off"
    private var snowPawAccumDist: CGFloat = 0
    private var snowLastFootX: CGFloat = 0
    private var snowLastFootY: CGFloat = 0
    private var snowHopCooldown: CGFloat = CGFloat.random(in: 18.0...32.0)
    private var snowHopLift: CGFloat = 0
    private var snowHopVy: CGFloat = 0
    private var fireflyPounceCooldown: CGFloat = CGFloat.random(in: 15.0...28.0)
    private var fireflySwipeTimer: CGFloat = 0
    private var fireflySwipeTarget: NSPoint = .zero
    private var currentNightWarmth: Float = 0
    private var didNotifyLiquidEgg: Bool = false

    // Wave 4: Cat Bed, Edge Peek-a-Boo, Welcome Back & Slow Blink
    private(set) var boxPhase: Int = 0 // 0=none, 1=approach/hop-in, 2=cozy inside, 3=dual-cat squeeze
    private(set) var boxSlotIndex: Int = 0
    private(set) var bedPinnedQuiet: Bool = false
    private(set) var isMagnetizingToBed: Bool = false
    private var bedScruffPending: Bool = false
    private var bedScruffPressPt: NSPoint = .zero
    private var boxLastSkin: CatBedSkin = .cloudCushion
    private var boxEnterCooldown: CGFloat = CGFloat.random(in: 22.0...45.0)
    private var boxSitTimer: CGFloat = 0
    private var boxStayBudget: CGFloat = 34.0
    private var boxAttractPending: Bool = false
    private var boxInJumpArc: Bool = false
    private var boxJumpExiting: Bool = false
    private var boxJumpTimer: CGFloat = 0
    private var boxJumpDuration: CGFloat = 0.36
    private var boxJumpStartX: CGFloat = 0
    private var boxJumpStartY: CGFloat = 0
    private var boxJumpEndX: CGFloat = 0
    private var boxJumpEndY: CGFloat = 0
    private var boxJumpArcLift: CGFloat = 0
    private var boxSqueezeTimer: CGFloat = 0
    private var boxSlotOffsetX: CGFloat = 0
    private var boxPokeReactTimer: CGFloat = 0
    private var boxMouseShakeAccum: CGFloat = 0
    private var boxLastRimY: CGFloat = 0
    private var boxLastGroundY: CGFloat = 0
    private var boxLastSeatY: CGFloat = 0
    private var boxLastCenterX: CGFloat = 0

    private(set) var peekPhase: Int = 0 // 0=none, 1=to edge, 2=peek, 3=hide-shift, 4=re-peek, 5=hop back
    private var peekSide: CGFloat = 1 // -1=left edge, +1=right edge
    private var peekAnchorY: CGFloat = 0
    private var peekTimer: CGFloat = 0
    private var peekDuration: CGFloat = 0
    private var peekStartX: CGFloat = 0
    private var peekStartY: CGFloat = 0
    private var peekTargetX: CGFloat = 0
    private var peekTargetY: CGFloat = 0
    private var peekCanvasRotDeg: CGFloat = 0
    private var peekWorkArea: NSRect = .zero
    private var peekWasCaught: Bool = false
    private var peekPortalActive: Bool = false
    private var peekPortalOpen: CGFloat = 0
    private var peekPortalCatSink: CGFloat = 0
    private var peekPortalCatVisible: Bool = true

    // Wave 6: Music Vibe, Cmd+C/V Origami Clip Parcel, Screen-Glass Close-Up
    private struct MusicNoteParticle {
        var offsetX: CGFloat
        var offsetY: CGFloat
        var age: CGFloat
        var maxAge: CGFloat
        var driftFreq: CGFloat
        var driftPhase: CGFloat
        var isDouble: Bool
    }
    private var musicVibeEnabled: Bool = true
    private var musicVisualEnergy: Float = 0
    private var musicNotes: [MusicNoteParticle] = []
    private var musicNoteSpawnCooldown: CGFloat = CGFloat.random(in: 2.5...4.0)

    private(set) var clipCarryTimer: CGFloat = 0
    private var clipApproachActive: Bool = false
    private var clipApproachTargetX: CGFloat = 0
    private var clipApproachTargetY: CGFloat = 0
    private var clipTossAnimTimer: CGFloat = 0
    private var clipCursorX: CGFloat = 0
    private var clipCursorY: CGFloat = 0

    private(set) var screenGlassHidden: Bool = false
    private var lastProjectedHead: CGPoint = CGPoint(x: 110, y: 120)
    private var lastProjectedMouth: CGPoint = CGPoint(x: 122, y: 114)

    var isCarryingClip: Bool { clipCarryTimer > 0 }
    var isSpiderActive: Bool { spiderPhase != 0 }
    var canCarryClip: Bool {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, !screenGlassHidden else { return false }
        return crushPhase == 0 && flingPhase == 0 && carryPhase == 0 && shooPhase == 0
            && peekPhase == 0 && welcomePhase == 0 && perchTravelMode == 0 && !carrySnapSettling
            && !treatActive && !laserActive && !yarnActive && !fishTugActive && spiderPhase == 0 && laserConfusedTimer <= 0
            && socialSkitKind == 0 && state != .sleep && state != .lieDown
            && state != .spinAndFall && state != .tired
    }
    var canStartScreenGlass: Bool {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, !screenGlassHidden else { return false }
        guard !(boxPhase != 0 && bedPinnedQuiet) else { return false }
        return crushPhase == 0 && flingPhase == 0 && carryPhase == 0 && shooPhase == 0
            && peekPhase == 0 && welcomePhase == 0 && perchTravelMode == 0 && !carrySnapSettling
            && !treatActive && !laserActive && !yarnActive && !fishTugActive && spiderPhase == 0 && laserConfusedTimer <= 0
            && socialSkitKind == 0 && !isChasing && !settlingCircle && catSpeedSmooth <= 35
            && state != .sleep && state != .lieDown && state != .spinAndFall && state != .tired
            && state != .typing && overrideDuration <= 0
    }

    private(set) var welcomePhase: Int = 0 // 0=none, 1=stretch, 2=trot near cursor, 3=slow blink greet
    private var welcomeTimer: CGFloat = 0
    private var welcomeTargetMouseX: CGFloat = 0
    private var welcomeTargetMouseY: CGFloat = 0

    private var slowBlinkTimer: CGFloat = 0
    private var slowBlinkWithHeart: Bool = false
    private var slowBlinkIdleCooldown: CGFloat = CGFloat.random(in: 15.0...28.0)

    var isInBox: Bool { boxPhase == 2 || boxPhase == 3 }
    var hasBoxMate: Bool { abs(boxSlotOffsetX) > 2.0 }
    var canStartPeekaboo: Bool {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen else { return false }
        return isGroundFree && !isExhausted && pouncePhase == 0 && skidPhase == 0
            && overrideDuration <= 0 && !isChasing && !settlingCircle
            && catSpeedSmooth <= 28 && !imeAvoidActive && !isWatchingCarriedSibling
            && socialSkitKind == 0 && boxPhase == 0 && peekPhase == 0 && welcomePhase == 0
            && !isCarryingClip && (state == .idle || state == .sit)
    }
    var canStartSpider: Bool {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, !screenGlassHidden else { return false }
        return isGroundFree && !isExhausted && pouncePhase == 0 && skidPhase == 0
            && overrideDuration <= 0 && !isChasing && !settlingCircle
            && catSpeedSmooth <= 28 && !imeAvoidActive && !isWatchingCarriedSibling
            && socialSkitKind == 0 && boxPhase == 0 && peekPhase == 0 && welcomePhase == 0
            && !isCarryingClip && spiderPhase == 0 && (state == .idle || state == .sit)
    }

    var isVisible: Bool { panel.isVisible }
    var anchoredWindowID: CGWindowID? { windowAnchor.hasAnchor ? windowAnchor.windowID : nil }
    var isGroundFree: Bool {
        return carryPhase == 0 && shooPhase == 0 && flingPhase == 0 && crushPhase == 0
            && perchPhase == 0 && !selfPlayMode && perchTravelMode == 0 && !carrySnapSettling && !treatActive
            && !laserActive && !yarnActive && !fishTugActive && spiderPhase == 0 && laserConfusedTimer <= 0 && boxPhase == 0 && peekPhase == 0 && welcomePhase == 0
    }
    var isBusyMoving: Bool {
        return isChasing || (catSpeedSmooth > 45) || settlingCircle || (perchPhase == 1) || (shooPhase == 1) || (pouncePhase != 0) || (skidPhase != 0) || treatActive || laserActive || yarnActive || fishTugActive || (spiderPhase != 0) || (boxPhase == 1) || (peekPhase != 0) || (welcomePhase == 2)
    }
    var canAcceptClickOrRoll: Bool {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, !treatActive, !laserActive, !yarnActive, !fishTugActive, spiderPhase == 0 else { return false }
        return flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling
            && shooPhase == 0 && carryPhase == 0 && perchPhase == 0 && !selfPlayMode
            && boxPhase == 0 && peekPhase == 0 && welcomePhase == 0
            && !isChasing && catSpeedSmooth <= 45 && !settlingCircle && pouncePhase == 0 && skidPhase == 0
            && state != .sleep && state != .lieDown && state != .tired && state != .spinAndFall
    }
    var isPerchedStationary: Bool {
        return (perchPhase == 2) || (selfPlayMode && selfPlayAct != 2)
    }

    var canJoinSocialSkit: Bool {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen else { return false }
        return isGroundFree && !isExhausted && pouncePhase == 0 && skidPhase == 0
            && overrideDuration <= 0 && !isChasing && !settlingCircle
            && catSpeedSmooth <= 30 && !imeAvoidActive && !isWatchingCarriedSibling
            && socialSkitKind == 0 && boxPhase == 0 && peekPhase == 0 && welcomePhase == 0
            && state != .sleep && state != .lieDown && state != .spinAndFall
            && state != .roll && state != .tired && state != .meow && state != .typing
    }

    func startSocialSkit(kind: Int, goalX: CGFloat, goalY: CGFloat, lookX: CGFloat, lookY: CGFloat, duration: CGFloat, delay: CGFloat = 0, isInitiator: Bool = true) {
        socialSkitKind = kind
        socialSkitTimer = duration
        socialSkitDelay = delay
        socialSkitElapsed = 0
        socialSkitGoalX = goalX
        socialSkitGoalY = goalY
        socialSkitLookX = lookX
        socialSkitLookY = lookY
        socialSkitIsInitiator = isInitiator
        socialSkitDidAct = false
        socialSkitOwnsOverride = false
        isChasing = false
        settlingCircle = false
        chasePendingTime = 0
        pounceTeaseAccum = 0
        forceRedraw = true
    }

    func clearSocialSkit() {
        guard socialSkitKind != 0 else { return }
        socialSkitKind = 0
        socialSkitTimer = 0
        socialSkitDelay = 0
        socialSkitElapsed = 0
        socialSkitDidAct = false
        socialSkitIsInitiator = false
        if socialSkitOwnsOverride {
            overrideDuration = 0
            socialSkitOwnsOverride = false
            if state == .purr || state == .leftPaw || state == .rightPaw {
                state = .idle
                stateTime = 0
            }
        } else if state == .purr {
            overrideDuration = 0
        }
    }

    static func resolvePartnerSkin(mainSkin: CatSkin, overrideRaw: String?) -> CatSkin {
        if let raw = overrideRaw, let parsed = CatSkin(rawValue: raw) {
            return parsed
        }
        return (mainSkin == .siamese) ? .darkTabby : .siamese
    }

    static func resolvePartnerPersonality(mainPersonality: CatPersonality, overrideRaw: String?) -> CatPersonality {
        if let raw = overrideRaw, raw != "auto", let parsed = CatPersonality(rawValue: raw) {
            return parsed
        }
        switch mainPersonality {
        case .curious, .clingy, .chaotic:
            return .lazy
        case .lazy, .aloof:
            return .clingy
        }
    }

    init(slotIndex: Int, windowSnapshotCache: SharedWindowSnapshotCache) {
        self.slotIndex = slotIndex
        self.windowSnapshotCache = windowSnapshotCache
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
        p.collectionBehavior = [.canJoinAllSpaces, .fullScreenAuxiliary, .stationary, .ignoresCycle]
        p.hidesOnDeactivate = false

        let view = CatCanvasView(frame: NSRect(x: 0, y: 0, width: canvasPx, height: canvasPx))
        p.contentView = view
        self.panel = p
        self.canvasView = view

        anchorOffsetX = (slotIndex == 0 ? 36 : -36) * scale
        anchorOffsetY = -58 * scale
        yawDeg = (slotIndex == 0) ? 22 : -18
        targetYawDeg = yawDeg
        rollAllBehaviorBudgets()

        view.drawHandler = { [weak self] ctx, bounds in
            self?.render(in: ctx, bounds: bounds)
        }
        view.onMouseDown = { [weak self] pt in
            self?.handleCatPanelMouseDown(at: pt, clickCount: 1)
        }
        view.onMouseDownEvent = { [weak self] pt, clickCount in
            self?.handleCatPanelMouseDown(at: pt, clickCount: clickCount)
        }
        view.onRightMouseDown = { [weak self] pt in
            guard let self = self, self.isInBox else { return }
            self.onBedRightClicked?(pt)
        }
        view.onMouseUp = { [weak self] in
            self?.handleLeftMouseUp()
        }
    }

    func ownsPanel(_ window: NSWindow?) -> Bool {
        guard let w = window else { return false }
        return w === panel
    }

    func setHostVisibility(paused: Bool, hiddenForFullscreen: Bool) {
        hostPaused = paused
        hostHiddenForFullscreen = hiddenForFullscreen
    }

    func markForceRedraw() {
        forceRedraw = true
    }

    func hide() {
        panel.orderOut(nil)
    }

    func prepareForScreenGlass() {
        if boxPhase != 0 { exitBox(hop: false) }
        if spiderPhase != 0 { cancelSpiderRighting(snapInside: true) }
        if fishTugActive { cancelFishTugMode() }
        if selfPlayMode { exitSelfPlayMode(withMeow: false) }
        if shooPhase != 0 { recallFromCorner(withPurr: false) }
        clearPendingInteractionState()
        perchPhase = 0
        perchTravelMode = 0
        windowAnchor.detach()
        lockedWorkArea = nil
        isChasing = false
        settlingCircle = false
        pouncePhase = 0
        pounceArcLift = 0
        skidPhase = 0
        overrideDuration = 0
        catVx = 0
        catVy = 0
        catSpeedSmooth = 0
        state = .idle
        stateTime = 0
        panel.ignoresMouseEvents = true
    }

    func setScreenGlassHidden(_ hidden: Bool) {
        guard screenGlassHidden != hidden else { return }
        screenGlassHidden = hidden
        if hidden {
            prepareForScreenGlass()
            panel.ignoresMouseEvents = true
            panel.orderOut(nil)
        } else {
            let work = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame
                ?? NSScreen.main?.visibleFrame
                ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
            let padX = 48.0 * scale
            let padY = 44.0 * scale
            catX = max(work.minX + padX, min(work.maxX - padX, catX))
            catY = max(work.minY + padY, min(work.maxY - padY, catY))
            forceRedraw = true
            // Visibility restoration is exclusively owned by AppDelegate (onCatRestored / applyHostVisibility).
        }
    }

    func clipMouthWorldPoint() -> NSPoint {
        let origin = panel.frame.origin
        return NSPoint(x: origin.x + lastProjectedMouth.x, y: origin.y + lastProjectedMouth.y)
    }

    func startClipCarry(mouse: NSPoint) {
        guard canCarryClip else { return }
        clipCarryTimer = 14.0
        clipTossAnimTimer = 0
        clipCursorX = mouse.x
        clipCursorY = mouse.y
        if isGroundFree && !selfPlayMode {
            let work = screenContainingOrNearest(mouse)?.visibleFrame
                ?? NSScreen.main?.visibleFrame
                ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
            let side: CGFloat = (catX >= mouse.x) ? 1.0 : -1.0
            let safeOffset = 105.0 * scale
            let padX = 52.0 * scale
            let padY = 42.0 * scale
            clipApproachTargetX = max(work.minX + padX, min(work.maxX - padX, mouse.x + side * safeOffset))
            clipApproachTargetY = max(work.minY + padY, min(work.maxY - padY, mouse.y - 18.0 * scale))
            clipApproachActive = true
            isChasing = false
            settlingCircle = false
            idleSeconds = 0
        } else {
            clipApproachActive = false
        }
        forceRedraw = true
    }

    func tossClipParcel() {
        clipCarryTimer = 0
        clipApproachActive = false
        clipTossAnimTimer = 0.25
        blendedPose.mouthFish = 0
        forceRedraw = true
    }

    func clearClipCarry() {
        guard clipCarryTimer > 0 || clipApproachActive || clipTossAnimTimer > 0 else { return }
        clipCarryTimer = 0
        clipApproachActive = false
        clipTossAnimTimer = 0
        blendedPose.mouthFish = 0
        forceRedraw = true
    }

    func resetPosition(x: CGFloat, y: CGFloat, mouseX: CGFloat, mouseY: CGFloat) {
        catX = x
        catY = y
        targetX = mouseX
        targetY = mouseY
        catVx = 0
        catVy = 0
        catSpeedSmooth = 0
        initializedPos = true
        forceRedraw = true
    }

    func ensureInitializedNear(mainX: CGFloat, mainY: CGFloat, mouseX: CGFloat, mouseY: CGFloat, work: NSRect) {
        guard !initializedPos else { return }
        let catHalfW: CGFloat = 38 * scale
        let side: CGFloat = (mainX - 68 * scale - catHalfW < work.minX + 8) ? 1 : -1
        let sx = max(work.minX + catHalfW, min(work.maxX - catHalfW, mainX + side * 68 * scale))
        let sy = max(work.minY + 36 * scale, min(work.maxY - 42 * scale, mainY - 4 * scale))
        resetPosition(x: sx, y: sy, mouseX: mouseX, mouseY: mouseY)
    }

    func applySettings(_ s: CatSettingsSnapshot) {
        let appearanceChanged = (skin != s.skin)
            || (customSkin?.name != s.customSkin?.name)
            || ((customSkin == nil) != (s.customSkin == nil))
            || (accessory != s.accessory)
            || (abs(scale - s.scale) > 0.0005)
            || (showBones != s.showBones)
        let scaleChanged = abs(scale - s.scale) > 0.0005
        let skinChanged = (skin != s.skin) || ((customSkin == nil) != (s.customSkin == nil)) || (customSkin?.name != s.customSkin?.name)
        let perchTurnedOff = (perchEnabled && !s.perchEnabled)
        let catBoxTurnedOff = (catBoxEnabled && !s.catBoxEnabled)
        let shooTurnedOff = (shooEnabled && !s.shooEnabled)
        let fatigueTurnedOff = (fatigueEnabled && !s.fatigueEnabled)
        let clickThroughTurnedOn = (!fullClickThrough && s.fullClickThrough)
        let personalityChanged = (personality != s.personality)

        skin = s.skin
        customSkin = s.customSkin
        accessory = s.accessory
        scale = s.scale
        personality = s.personality
        followMode = s.followMode
        soundEnabled = s.soundEnabled
        keyboardEnabled = s.keyboardEnabled
        musicVibeEnabled = s.musicVibeEnabled
        if !musicVibeEnabled {
            musicVisualEnergy = 0
            musicNotes.removeAll()
        }
        fatigueEnabled = s.fatigueEnabled
        perchEnabled = s.perchEnabled
        catBoxEnabled = s.catBoxEnabled
        shooEnabled = s.shooEnabled
        fullClickThrough = s.fullClickThrough
        showBones = s.showBones
        lastVolumeScalar = s.lastVolumeScalar

        if skinChanged {
            resetLiquidAndCrushState()
            paperCatDirty = true
        }
        if scaleChanged || appearanceChanged {
            paperCatDirty = true
        }
        if scaleChanged {
            let work = resolveWorkArea(fallbackCursor: NSEvent.mouseLocation)
            reconcileLockedTargets(work: work, screenLost: false)
        }
        if personalityChanged {
            rollAllBehaviorBudgets()
        }
        if perchTurnedOff {
            if perchTravelMode != 0 && perchTravelTargetWindow {
                windowAnchor.detach()
                perchTravelTargetWindow = false
                if perchTravelMode == 3 {
                    perchTravelMode = 0
                    perchPortalOpen = 0
                    perchPortalCatSink = 0
                    perchPortalCatVisible = true
                    panel.ignoresMouseEvents = true
                    triggerAnchorStepOffFall(returnToPerch: false, lostWindowID: nil)
                } else {
                    let catHalfW: CGFloat = 38 * scale
                    let fallbackWork = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame
                        ?? lockedWorkArea
                        ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
                    lockedWorkArea = fallbackWork
                    perchX = pickOrganicPerchX(
                        minX: fallbackWork.minX + catHalfW + 40 * scale,
                        maxX: fallbackWork.maxX - catHalfW - 40 * scale
                    )
                    perchY = fallbackWork.minY + 34 * scale
                }
            } else if !selfPlayMode {
                perchPhase = 0
                windowAnchor.detach()
                lockedWorkArea = nil
            }
        }
        if shooTurnedOff && shooPhase != 0 {
            recallFromCorner(withPurr: false)
        }
        if catBoxTurnedOff {
            bedScruffPending = false
            if isMagnetizingToBed {
                isMagnetizingToBed = false
                onBedMagnetStateChanged?(self, false)
            }
            if boxPhase != 0 {
                exitBox(hop: false)
            }
        }
        if fatigueTurnedOff {
            stamina = 1.0
            isExhausted = false
        }
        if clickThroughTurnedOn {
            pressOwnedByCat = false
            scruffPending = false
            panel.ignoresMouseEvents = true
        }
        if appearanceChanged {
            paperCatDirty = true
            forceRedraw = true
            canvasView.needsDisplay = true
        }
    }

    func applyPersonality(_ p: CatPersonality) {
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
        zoomiesCooldown = 5.5 + (slotIndex == 1 ? 2.0 : 0)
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
            if slotIndex == 0 && soundEnabled { CatSound.shared.playPurr() }
        case .lazy:
            isChasing = false
            triggerState(.lieDown, duration: 1.8)
        case .chaotic:
            rollVel = (slotIndex == 0) ? 560 : -560
            triggerState(.roll, duration: 0.85)
        case .curious:
            triggerState(.wakeUp, duration: 0.55)
        }
    }

    func clearPendingInteractionState() {
        pressOwnedByCat = false
        scruffPending = false
        bedScruffPending = false
        if isMagnetizingToBed {
            isMagnetizingToBed = false
            onBedMagnetStateChanged?(self, false)
        }
        pendingTypingActive = false
        pendingTypingTimer = 0
        pendingMeowActive = false
        pendingMeowTimer = 0
        pendingReactionActive = false
        pendingReactionTimer = 0
        isWatchingCarriedSibling = false
        clearSocialSkit()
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
        if boxPhase != 0 { exitBox(hop: false) }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        peekPortalActive = false
        peekPortalOpen = 0
        peekPortalCatSink = 0
        peekPortalCatVisible = true
        musicVisualEnergy = 0
        musicNotes.removeAll()
        clipCarryTimer = 0
        clipApproachActive = false
        clipTossAnimTimer = 0
        welcomePhase = 0
        welcomeTimer = 0
        slowBlinkTimer = 0
        slowBlinkWithHeart = false
        typingGazeTimer = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        sustainedTypingTimer = 0
        timeSinceLastKey = 99
        treatActive = false
        isLickingTreat = false
        didLickTreat = false
        laserActive = false
        laserConfusedTimer = 0
        laserHuntElapsed = 0
        laserEggTriggered = false
        laserDotSpeedSmooth = 0
        laserPounceCooldown = 0
        laserBatTimer = 0
        laserConfusedDidTap = false
        yarnActive = false
        yarnBatCooldown = 0
        yarnBatAnimTimer = 0
        yarnEggTriggered = false
        fishTugActive = false
        fishTugPhaseSeen = 0
        fishTugPhaseTimer = 0
        fishTugHeartTimer = 0
        if spiderPhase != 0 { cancelSpiderRighting(snapInside: true) }
        snowHopLift = 0
        snowHopVy = 0
        snowPawAccumDist = 0
        fireflySwipeTimer = 0
        pounceArcLift = 0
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
        panel.ignoresMouseEvents = true
    }

    func wantsInteractive(at cur: NSPoint, fullClickThrough: Bool, paused: Bool, hiddenForFullscreen: Bool, leftDown: Bool) -> Bool {
        guard isVisible, !fullClickThrough, !paused, !hiddenForFullscreen, !screenGlassHidden else { return false }
        if isInBox && !treatActive && !laserActive && !yarnActive && !fishTugActive && spiderPhase == 0 && crushPhase == 0 && carryPhase == 0 && flingPhase == 0 {
            if bedScruffPending || pressOwnedByCat {
                return true
            }
            guard !leftDown else { return false }
            let headCenterX = catX
            let headOffsetY: CGFloat = (state == .sleep || state == .lieDown) ? -21.0 * scale : -9.5 * scale
            let headCenterY = catY + headOffsetY
            let headDist = hypot(cur.x - headCenterX, cur.y - headCenterY)
            if boxLastSkin == .catTree && boxSlotIndex == 0 {
                // 2F lookout platform cat has no base drag handle blocking it
                return headDist <= 30 * scale && cur.y >= catY - 30 * scale
            }
            if boxLastSkin == .catTree && boxSlotIndex == 1 {
                // 1F cave opening sits below rimWorldY; keep grab zone centered on peeking loaf head
                return headDist <= 28 * scale && cur.y >= catY - 24 * scale
            }
            // Strictly above the bed base drag strip so dragging the bed never conflicts with picking up an awake or sleeping cat!
            return headDist <= 28 * scale && cur.y >= boxLastGroundY + 18 * scale
        }
        let hitDist = hypot(cur.x - catX, cur.y - (catY + 6 * scale))
        if flingPostPassThrough && hitDist > 42 * scale + 16 * scale {
            flingPostPassThrough = false
        }
        let effSqueezePre = max(squeezeVisual, squeezeTarget * 0.92)
        return flingPhase == 0
            && crushPhase == 0
            && !treatActive
            && !laserActive
            && !yarnActive
            && !fishTugActive
            && spiderPhase == 0
            && boxPhase == 0
            && peekPhase == 0
            && squeezeTarget <= 0.08
            && effSqueezePre <= 0.08
            && perchTravelMode == 0
            && !carrySnapSettling
            && carryPhase != 2
            && !flingPostPassThrough
            && scrollPassTimer <= 0
            && (carryPhase == 1 || scruffPending || pressOwnedByCat || (!leftDown && shooPhase != 1 && hitDist <= 42 * scale))
    }

    func applyIgnoresMouseEvents(_ ignore: Bool) {
        if panel.ignoresMouseEvents != ignore {
            panel.ignoresMouseEvents = ignore
        }
    }

    // MARK: - Event Triggers (Dispatched by AppDelegate)

    func handleGlobalLeftClickBat() {
        sustainedTypingTimer = 0
        if laserConfusedTimer > 0 { laserConfusedTimer = 0; laserConfusedDidTap = false }
        guard canAcceptClickOrRoll, overrideDuration <= 0 else { return }
        if perchDropStickyTimer <= 0 && hypot(catX - targetX, catY - targetY) <= 165 * scale {
            idleSeconds = 0
            startPlayfulBatLunge(9.5 * scale)
            triggerState(.leftPaw, duration: 0.55)
        }
    }

    func handleRightClickBat() {
        sustainedTypingTimer = 0
        if laserConfusedTimer > 0 { laserConfusedTimer = 0; laserConfusedDidTap = false }
        guard canAcceptClickOrRoll, overrideDuration <= 0 else { return }
        if hypot(catX - targetX, catY - targetY) <= 165 * scale {
            idleSeconds = 0
            isChasing = false
            startPlayfulBatLunge(9.5 * scale)
            triggerState(.rightPaw, duration: 0.58)
        }
    }

    func handleMiddleClickBat() {
        sustainedTypingTimer = 0
        if laserConfusedTimer > 0 { laserConfusedTimer = 0; laserConfusedDidTap = false }
        guard canAcceptClickOrRoll, overrideDuration <= 0 else { return }
        if hypot(catX - targetX, catY - targetY) <= 165 * scale {
            idleSeconds = 0
            isChasing = false
            startPlayfulBatLunge(12.0 * scale)
            triggerState(.bothPaws, duration: 0.72)
        }
    }

    func handleScrollWheelPass() {
        scrollPassTimer = 0.65
        panel.ignoresMouseEvents = true
    }

    func handleScrollRoll(deltaY: CGFloat) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, !treatActive, !laserActive, !yarnActive, !fishTugActive, spiderPhase == 0 else { return }
        if laserConfusedTimer > 0 { laserConfusedTimer = 0; laserConfusedDidTap = false }
        guard flingPhase == 0, crushPhase == 0, perchTravelMode == 0, !carrySnapSettling, shooPhase == 0, carryPhase == 0, perchPhase == 0, !selfPlayMode,
              boxPhase == 0, peekPhase == 0, welcomePhase == 0,
              !isChasing, catSpeedSmooth <= 45, !settlingCircle, pouncePhase == 0,
              (overrideDuration <= 0 || state == .roll),
              state != .sleep, state != .lieDown, state != .tired, state != .spinAndFall else { return }
        if abs(deltaY) > 0.1 && hypot(catX - targetX, catY - targetY) <= 155 * scale {
            idleSeconds = 0
            isChasing = false
            rollVel = deltaY > 0 ? 540 : -540
            triggerState(.roll, duration: 0.55)
        }
    }

    func notifyTypingKey(hand: Int, delay: CGFloat) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, keyboardEnabled, !treatActive, !laserActive, !yarnActive, !fishTugActive, spiderPhase == 0 else { return }
        if laserConfusedTimer > 0 { laserConfusedTimer = 0; laserConfusedDidTap = false }
        if carryPhase != 0 {
            timeSinceLastKey = 0
            return
        }
        if delay <= 0.001 {
            executeTypingBeat(hand: hand)
        } else {
            // Preserve existing countdown so rapid typing / key-repeat never starves partner's half-beat!
            if pendingTypingActive && pendingTypingTimer > 0 {
                pendingTypingHand = hand
            } else {
                pendingTypingActive = true
                pendingTypingTimer = delay
                pendingTypingHand = hand
            }
            timeSinceLastKey = 0
        }
    }

    private func executeTypingBeat(hand: Int) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, keyboardEnabled, carryPhase == 0, !fishTugActive, spiderPhase == 0 else { return }
        let unavailable = (flingPhase != 0 || crushPhase != 0 || perchTravelMode != 0 || carrySnapSettling || shooPhase != 0 || perchPhase == 1 || perchPhase == 3 || pouncePhase != 0 || peekPhase != 0 || welcomePhase != 0 || state == .sleep || state == .lieDown || state == .tired || state == .spinAndFall || state == .meow)
        guard !unavailable && (!isBusyMoving || isPerchedStationary || isInBox) && (overrideDuration <= 0 || state == .typing) else { return }

        idleSeconds = 0
        typingStrokeCount += 1
        typingCombo = min(99, typingCombo + 1)
        typingComboDecay = 1.2
        typingGazeTimer = 6.0
        timeSinceLastKey = 0
        if isPerchedStationary || isInBox {
            imeAvoidActive = false
            imeAvoidHoldTimer = 0
            imeAvoidIsFallback = false
            if perchPhase == 2 {
                perchSitTimer = min(perchSitTimer, max(0, perchNapBudget - 2.0))
            }
        } else if imeAvoidActive && landPauseTimer <= 0 && perchDropStickyTimer <= 0 {
            imeAvoidHoldTimer = 3.0
        }

        typingHand = hand
        let dur: CGFloat = (hand == 2) ? (slotIndex == 0 ? 0.44 : 0.40) : (slotIndex == 0 ? 0.40 : 0.36)
        triggerState(.typing, duration: dur)
    }

    func notifyVolumeMeow(volumeScalar: Float, delay: CGFloat, playSound: Bool) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, shooPhase == 0, flingPhase == 0, crushPhase == 0, perchTravelMode == 0, !carrySnapSettling else { return }
        if delay <= 0.001 {
            lastVolumeScalar = volumeScalar
            idleSeconds = 0
            triggerState(.meow, duration: 1.15)
            meowBubbleTimer = 1.25
            if playSound && soundEnabled {
                CatSound.shared.playMeow(volumeScalar: volumeScalar, customWavURL: customSkin?.customMeowWavURL)
            }
        } else {
            pendingMeowActive = true
            pendingMeowTimer = delay
            pendingMeowDuration = 1.05
            pendingMeowVolume = volumeScalar
            pendingMeowPlaySound = playSound
        }
    }

    func queueReaction(_ next: CatState, duration: CGFloat, delay: CGFloat, rollVel rv: CGFloat = 0) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen else { return }
        if delay <= 0.001 {
            if state == .spinAndFall && next != .spinAndFall { return }
            if next == .roll { rollVel = rv }
            triggerState(next, duration: duration)
        } else {
            pendingReactionActive = true
            pendingReactionTimer = delay
            pendingReactionState = next
            pendingReactionDuration = duration
            pendingReactionRollVel = rv
        }
    }

    func canTriggerDizzy(at cur: NSPoint) -> Bool {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, !treatActive, !laserActive, !yarnActive, !fishTugActive, spiderPhase == 0 else { return false }
        let preDist = hypot(cur.x - catX, cur.y - (catY + 6 * scale))
        return flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling
            && shooPhase == 0 && carryPhase == 0 && !selfPlayMode
            && boxPhase == 0 && peekPhase == 0 && welcomePhase == 0
            && state != .spinAndFall && state != .sleep && state != .lieDown
            && (preDist <= 480 * scale || isChasing)
    }

    func triggerDizzyNow() {
        skidPhase = 0
        pouncePhase = 0
        pounceArcLift = 0
        pounceTeaseAccum = 0
        perchPhase = 0
        windowAnchor.detach()
        isChasing = false
        catVx = 0; catVy = 0
        idleSeconds = 0
        triggerState(.spinAndFall, duration: 2.8)
    }

    func enterStandbyOnBottomEdge(cursor: NSPoint) {
        if boxPhase != 0 { exitBox(hop: false) }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        if welcomePhase != 0 { cancelWelcomeBack() }
        if shooPhase != 0 { shooPhase = 0 }
        let work = resolveWorkArea(fallbackCursor: cursor)
        let catHalfW: CGFloat = 38 * scale
        let landX = max(work.minX + catHalfW + 18 * scale, min(work.maxX - catHalfW - 18 * scale, catX))
        let landY = work.minY + 34 * scale
        perchX = landX
        perchY = landY
        windowAnchor.detach()
        lockedWorkArea = work
        selfPlayMode = false
        beginPerchTravel(toSelfPlay: true)
    }

    func triggerDemoAction(_ idx: Int, sibling: CatActor? = nil) {
        if boxPhase != 0 { exitBox(hop: false) }
        if spiderPhase != 0 { cancelSpiderRighting(snapInside: true) }
        if fishTugActive { cancelFishTugMode() }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        if welcomePhase != 0 { cancelWelcomeBack() }
        if selfPlayMode { exitSelfPlayMode(withMeow: false) }
        if shooPhase != 0 { recallFromCorner(withPurr: false) }
        switch idx {
        case 0: beginPounceCrouch(forcedDemo: true)
        case 1: triggerState(.butterfly, duration: 4.8)
        case 2: triggerState(.purr, duration: 2.2); if soundEnabled { CatSound.shared.playPurr() }
        case 3: triggerState(.spinAndFall, duration: 2.8)
        case 4: rollVel = 540; triggerState(.roll, duration: 1.4)
        case 5:
            triggerState(.meow, duration: 1.25); meowBubbleTimer = 1.25
            if soundEnabled { CatSound.shared.playMeow(volumeScalar: lastVolumeScalar, customWavURL: customSkin?.customMeowWavURL) }
        case 6: triggerState(.stretch, duration: 1.8)
        case 7: triggerState(.tired, duration: 4.0)
        case 8: carrySwing = 0.65; triggerState(.carried, duration: 2.6)
        case 9: startPerchNow(sibling: sibling)
        case 10: isChasing = false; settlingCircle = false; perchPhase = 0; windowAnchor.detach(); triggerState(.sleep, duration: 6.5)
        default: triggerState(.wakeUp, duration: 0.9)
        }
    }

    func setTypingTimestampNow() {
        timeSinceLastKey = 0
        sustainedTypingTimer = 0
    }

    func clearTypingTimers() {
        sustainedTypingTimer = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
    }

    func clearTypingGaze() {
        typingGazeTimer = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
    }

    // MARK: - Extracted Single-Cat Physics & Helpers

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

    func rollAllBehaviorBudgets() {
        perchRestBudget = rollPerchRestBudget()
        awakePlayBudget = rollAwakePlayBudget()
        perchIdleBudget = rollPerchIdleBudget()
        perchNapBudget = rollPerchNapBudget()
        floorNapBudget = rollFloorNapBudget()
        perchWalkSpeed = rollRange(125, 185)
    }

    func pickOrganicPerchX(minX: CGFloat, maxX: CGFloat) -> CGFloat {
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

    func screenContainingOrNearest(_ pt: NSPoint) -> NSScreen? {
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

    func resetLiquidAndCrushState() {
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
        didNotifyLiquidEgg = false
    }

    func resolveWorkArea(fallbackCursor cur: NSPoint) -> NSRect {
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

    func reconcileLockedTargets(work: NSRect, screenLost: Bool) {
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

    func findWindowPerchTarget(work: NSRect, sibling: CatActor? = nil) -> (px: CGFloat, py: CGFloat, windowID: CGWindowID?, rect: CGRect?) {
        let catHalfW: CGFloat = 38 * scale
        let catTopClearance: CGFloat = 58 * scale
        let ownPid = ProcessInfo.processInfo.processIdentifier
        let primaryMaxY = primaryScreenHeight()

        if let front = NSWorkspace.shared.frontmostApplication,
           front.processIdentifier != ownPid,
           front.bundleIdentifier != "com.apple.finder" {
            let frontPid = front.processIdentifier
            let visibleWindows = windowSnapshotCache.getWindows(now: CACurrentMediaTime(), ownPid: ownPid, primaryHeight: primaryMaxY)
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
                        var px = max(minX, min(maxX, catX))
                        if let sib = sibling, sib.isVisible, sib.anchoredWindowID == w.id {
                            let desiredGap = min(56 * scale, max(0, (maxX - minX) * 0.90))
                            if abs(px - sib.catX) < desiredGap {
                                let leftCand = sib.catX - desiredGap
                                let rightCand = sib.catX + desiredGap
                                let placeRight: Bool
                                if rightCand <= maxX && leftCand >= minX {
                                    placeRight = (slotIndex == 1) ? true : (catX >= sib.catX)
                                } else if rightCand <= maxX {
                                    placeRight = true
                                } else {
                                    placeRight = false
                                }
                                px = max(minX, min(maxX, placeRight ? rightCand : leftCand))
                            }
                        }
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

    func triggerAnchorStepOffFall(returnToPerch: Bool, lostWindowID: CGWindowID?, skipHighDropAnger: Bool = false) {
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
        activeCaretTracker?.clearCaret()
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
        panel.ignoresMouseEvents = true

        let ownPid = ProcessInfo.processInfo.processIdentifier
        let primaryH = primaryScreenHeight()
        let freshWindows = windowSnapshotCache.getWindows(now: CACurrentMediaTime(), ownPid: ownPid, primaryHeight: primaryH, force: true)
        let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
            x: catX,
            y: catY,
            work: dropWork,
            scale: scale,
            ownPid: ownPid,
            primaryHeight: primaryH,
            excludeWindowID: lostWindowID,
            cachedWindows: freshWindows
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
        activeCaretTracker?.clearCaret()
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
        panel.ignoresMouseEvents = true

        let ownPid = ProcessInfo.processInfo.processIdentifier
        let primaryH = primaryScreenHeight()
        let freshWindows = windowSnapshotCache.getWindows(now: CACurrentMediaTime(), ownPid: ownPid, primaryHeight: primaryH, force: true)
        let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
            x: catX,
            y: catY,
            work: popWork,
            scale: scale,
            ownPid: ownPid,
            primaryHeight: primaryH,
            excludeWindowID: nil,
            cachedWindows: freshWindows
        )
        fallLandY = ly
        fallSurfaceY = ly
        fallLandWindowID = winID
        fallLandWindowRect = winRect
        onEggDiscovered?("WindowPopUp")
    }

    private func triggerCrushFlat(lostWindowID: CGWindowID?, crushWork: NSRect) {
        if crushCooldown > 0 {
            // Cooldown active: graceful fallback drop without high-drop anger
            let wasPerch = (perchPhase == 2)
            windowAnchor.detach()
            squeezeTarget = 0
            squeezeVisual = 0
            squeezeVel = 0
            panel.ignoresMouseEvents = true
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
        onEggDiscovered?("PaperGameOver")
        paperCatDirty = true
        anchorHopY = 0
        anchorHopVy = 0
        prevAnchorWinUpSpeed = 0
        panel.ignoresMouseEvents = true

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
        activeCaretTracker?.clearCaret()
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
        var vy = max(-120 * scale, min(320 * scale, winVy * 0.35)) + 520 * scale
        if slotIndex == 1 {
            // Subtle ±7° natural takeoff angle difference so same-window twin flings diverge organically
            let ang: CGFloat = (vx >= 0 ? 7.0 : -7.0) * .pi / 180.0
            let c = cos(ang), s = sin(ang)
            let rvx = vx * c - vy * s
            let rvy = vx * s + vy * c
            vx = rvx
            vy = rvy
        }
        catVx = vx
        // AppKit y-up: positive Y is upward
        catVy = vy
        facingX = (catVx >= 0) ? 1 : -1
        targetYawDeg = (catVx >= 0) ? 58 : -58

        flingPhase = 1
        flingTimer = 0
        flingRetreatRetries = 0
        state = .flingAirborne
        stateTime = 0
        panel.ignoresMouseEvents = true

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

    func beginPerchTravel(toSelfPlay: Bool) {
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
        panel.ignoresMouseEvents = true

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
            onEasterEggReward?()
            onEggDiscovered?("PortalHop")
        }
    }

    func startPerchNow(sibling: CatActor? = nil) {
        let cur = NSEvent.mouseLocation
        let activeScreen = screenContainingOrNearest(cur)
        let work = activeScreen?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        lockedWorkArea = work
        let (px, py, winID, winRect) = findWindowPerchTarget(work: work, sibling: sibling)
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

    func enterSelfPlayMode(landX: CGFloat, landY: CGFloat, work: NSRect, windowID: CGWindowID? = nil, windowRect: CGRect? = nil) {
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
        onStateSummaryChanged?()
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

    func exitSelfPlayMode(withMeow: Bool) {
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
        onStateSummaryChanged?()
    }

    func isCursorInPetZone(_ mx: CGFloat, _ my: CGFloat) -> Bool {
        // Tight body+head silhouette ellipse with strictly +14pt margin (within 10-20px around the cat)
        let dx = mx - catX
        let dy = my - (catY + 4 * scale)
        let rx = 24 * scale + 14
        let ry = 26 * scale + 14
        let nx = dx / rx
        let ny = dy / ry
        return (nx * nx + ny * ny) <= 1.0
    }

    private func isMusicVibeEligible(input: SharedFrameInput) -> Bool {
        guard musicVibeEnabled, input.musicEnergy > 0.02, !screenGlassHidden else { return false }
        guard crushPhase == 0, flingPhase == 0, carryPhase == 0, shooPhase == 0,
              peekPhase == 0, welcomePhase == 0, perchTravelMode == 0, !carrySnapSettling,
              !treatActive, !laserActive, !yarnActive, !fishTugActive,
              spiderPhase == 0, laserConfusedTimer <= 0,
              socialSkitKind == 0, !isChasing, !settlingCircle,
              overrideDuration <= 0, typingGazeTimer <= 0, catSpeedSmooth < 18 else { return false }
        return (isGroundFree && (state == .idle || state == .sit))
            || (perchPhase == 2 && state == .windowPeek)
            || (boxPhase == 2 && state == .windowPeek)
    }

    private func musicImmersionWeight(input: SharedFrameInput, eligible: Bool, energy: Float) -> Float {
        guard eligible, energy > 0.25 else { return 0 }
        guard boxPokeReactTimer <= 0, !isWatchingCarriedSibling,
              snowHopLift <= 1.0, fireflySwipeTimer <= 0,
              clipCarryTimer <= 0, clipTossAnimTimer <= 0 else { return 0 }
        guard !wasCursorOnCat, petHoverTime <= 0.02, petRubAccum <= 1.0,
              !pressOwnedByCat, !scruffPending,
              !(input.leftDown && input.dragAccumDist > 2) else { return 0 }
        let distToMouse = hypot(input.mouse.x - catX, input.mouse.y - catY)
        guard distToMouse > 72 * scale, !isCursorInPetZone(input.mouse.x, input.mouse.y) else { return 0 }
        return min(1.0, max(0.0, (energy - 0.25) / 0.35))
    }

    func shooToCorner() {
        if boxPhase != 0 { exitBox(hop: false) }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        if welcomePhase != 0 { cancelWelcomeBack() }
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
        activeCaretTracker?.clearCaret()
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
        onStateSummaryChanged?()
    }

    func beginPounceCrouch(forcedDemo: Bool) {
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

    func recallFromCorner(withPurr: Bool) {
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
        onStateSummaryChanged?()
    }

    func handleCatPanelMouseDown(at cur: NSPoint, clickCount: Int = 1) {
        let effSq = max(squeezeVisual, squeezeTarget * 0.92)
        guard !hostPaused, !hostHiddenForFullscreen, !fullClickThrough, !flingPostPassThrough, !treatActive, !laserActive, !yarnActive, !fishTugActive, spiderPhase == 0, peekPhase == 0, crushPhase == 0, squeezeTarget <= 0.08, effSq <= 0.08, perchTravelMode == 0, !carrySnapSettling else { return }
        if isInBox {
            if clickCount >= 2 {
                bedScruffPending = false
                pressOwnedByCat = false
                onBedDoubleClicked?()
                return
            }
            onMouseDownOwned?(self, cur)
            onRequestFront?(self)
            pressOwnedByCat = true
            bedScruffPending = true
            bedScruffPressPt = cur
            return
        }
        guard boxPhase == 0 else { return }
        if laserConfusedTimer > 0 { laserConfusedTimer = 0; laserConfusedDidTap = false }
        if welcomePhase != 0 { cancelWelcomeBack() }
        onMouseDownOwned?(self, cur)
        onRequestFront?(self)
        clearSocialSkit()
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

    func handleLeftMouseUp(hostHadLeftDown: Bool = false) {
        // Idempotent guard so view.mouseUp + local/global monitors never double-trigger short-click shoo/recall
        let hadOwnership = pressOwnedByCat || scruffPending || bedScruffPending || (carryPhase == 1)
        guard hostHadLeftDown || hadOwnership else { return }
        if hadOwnership {
            onMouseUpReleased?(self)
        }
        pressOwnedByCat = false
        if bedScruffPending {
            let pt = bedScruffPressPt
            bedScruffPending = false
            onBedHeadClicked?(self, pt)
            return
        }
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


    private func updateImeAvoidance(work: NSRect, caretTracker: AXCaretTracker, sibling: CatActor?) {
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
                var bias: CGFloat
                if nearBottom {
                    // Near screen bottom: prefer left or higher above, avoid below
                    bias = (idx == 2) ? 0 : (idx == 1 ? 20 : (idx == 0 ? 35 : 400))
                } else {
                    // Normal position: prefer above / upper-left, then left, fallback below
                    bias = (idx == 0) ? 0 : (idx == 1 ? 20 : (idx == 2 ? 90 : 280))
                }
                var sibPenalty: CGFloat = 0
                if let sib = sibling, sib.isVisible, sib.imeAvoidActive {
                    let sd = hypot(cx - sib.imeAvoidTargetX, cy - sib.imeAvoidTargetY)
                    if sd < 58 * scale { sibPenalty = (58 * scale - sd) * 3.0 }
                }
                if slotIndex == 1 && idx == 0 { bias += 26 }
                let score = dist + bias * scale + sibPenalty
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

    func startPlayfulBatLunge(_ amount: CGFloat) {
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

    private func tryStartOvershootSkid(cursorVisX: CGFloat, cursorVisY: CGFloat, catVisY: CGFloat, minSafeDist: CGFloat, mouseSpeedSmooth: CGFloat) -> Bool {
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

    func enterTreatMode(nozzle: NSPoint, isDual: Bool) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen else { return }
        bedScruffPending = false
        if isMagnetizingToBed {
            isMagnetizingToBed = false
            onBedMagnetStateChanged?(self, false)
        }
        if boxPhase != 0 { exitBox(hop: false) }
        if spiderPhase != 0 { cancelSpiderRighting(snapInside: true) }
        if fishTugActive { cancelFishTugMode() }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        if welcomePhase != 0 { cancelWelcomeBack() }
        clearSocialSkit()
        resetLiquidAndCrushState()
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
        shooPhase = 0
        shooSitTimer = 0
        if flingPhase != 0 {
            flingPhase = 0
            flingTimer = 0
            flingRetreatRetries = 0
            flingWorkArea = .zero
            flingPostPassThrough = false
        }
        flingCooldown = 0
        carryPhase = 0
        carrySnapActive = false
        carrySnapWindowID = nil
        carrySnapSettling = false
        scruffPending = false
        pressOwnedByCat = false
        pouncePhase = 0
        pounceArcLift = 0
        skidPhase = 0
        isExhausted = false
        stamina = 1.0
        overrideDuration = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        typingGazeTimer = 0
        moodIgnoreTimer = 0
        settlingCircle = false
        didSettleCircle = false
        lockedWorkArea = nil
        treatTargetOffsetX = isDual ? ((slotIndex == 0 ? -32 : 32) * scale) : (-18 * scale)
        treatActive = true
        isLickingTreat = false
        didLickTreat = false
        laserActive = false
        laserConfusedTimer = 0
        laserConfusedDidTap = false
        yarnActive = false
        yarnBatCooldown = 0
        yarnBatAnimTimer = 0
        yarnEggTriggered = false
        isChasing = true
        idleSeconds = 0
        panel.ignoresMouseEvents = true
        let dx = (nozzle.x + treatTargetOffsetX) - catX
        if abs(dx) > 6 { facingX = (dx >= 0) ? 1 : -1 }
        state = .run
        stateTime = 0
        forceRedraw = true
        onStateSummaryChanged?()
    }

    func finishTreatEating() {
        guard treatActive else { return }
        let licked = didLickTreat
        treatActive = false
        isLickingTreat = false
        didLickTreat = false
        isChasing = false
        catVx = 0
        catVy = 0
        if licked {
            onEggDiscovered?("TreatLick")
            triggerState(.purr, duration: 1.05)
        } else {
            state = .idle
            stateTime = 0
        }
        forceRedraw = true
    }

    func cancelTreatMode() {
        guard treatActive else { return }
        treatActive = false
        isLickingTreat = false
        didLickTreat = false
        isChasing = false
        if state == .lickTreat {
            state = .idle
            stateTime = 0
        }
        forceRedraw = true
    }

    func enterLaserMode(dotPoint: NSPoint, isDual: Bool) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, crushPhase == 0 else { return }
        bedScruffPending = false
        if isMagnetizingToBed {
            isMagnetizingToBed = false
            onBedMagnetStateChanged?(self, false)
        }
        if boxPhase != 0 { exitBox(hop: false) }
        if spiderPhase != 0 { cancelSpiderRighting(snapInside: true) }
        if fishTugActive { cancelFishTugMode() }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        if welcomePhase != 0 { cancelWelcomeBack() }
        let wasHighPerch = (perchPhase == 2 || selfPlayMode) && windowAnchor.hasAnchor
        clearSocialSkit()
        resetLiquidAndCrushState()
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
        shooPhase = 0
        shooSitTimer = 0
        if flingPhase != 0 {
            flingPhase = 0
            flingTimer = 0
            flingRetreatRetries = 0
            flingWorkArea = .zero
            flingPostPassThrough = false
        }
        flingCooldown = 0
        carryPhase = 0
        carrySnapActive = false
        carrySnapWindowID = nil
        carrySnapSettling = false
        scruffPending = false
        pressOwnedByCat = false
        pouncePhase = 0
        pounceArcLift = wasHighPerch ? (12 * scale) : 0
        skidPhase = 0
        isExhausted = false
        stamina = 1.0
        overrideDuration = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        typingGazeTimer = 0
        moodIgnoreTimer = 0
        settlingCircle = false
        didSettleCircle = false
        lockedWorkArea = nil
        treatActive = false
        isLickingTreat = false
        didLickTreat = false
        yarnActive = false
        yarnBatCooldown = 0
        yarnBatAnimTimer = 0
        yarnEggTriggered = false
        laserActive = true
        laserConfusedTimer = 0
        laserConfusedDidTap = false
        laserHuntElapsed = 0
        laserEggTriggered = false
        laserLastDotX = dotPoint.x
        laserLastDotY = dotPoint.y
        laserDotSpeedSmooth = 0
        laserPounceCooldown = 0.25
        laserBatTimer = 0
        isChasing = true
        idleSeconds = 0
        panel.ignoresMouseEvents = true
        let dx = dotPoint.x - catX
        if abs(dx) > 6 { facingX = (dx >= 0) ? 1 : -1 }
        if wasHighPerch {
            catVx = max(-260 * scale, min(260 * scale, dx * 1.4))
            catVy = 150 * scale
            state = .pounceLeap
        } else {
            state = .run
        }
        stateTime = 0
        forceRedraw = true
        onStateSummaryChanged?()
    }

    func cancelLaserMode(confused: Bool) {
        guard laserActive else { return }
        let wasHunting = (laserHuntElapsed > 0.05) || (catSpeedSmooth > 20) || isChasing
        laserActive = false
        laserDotSpeedSmooth = 0
        laserBatTimer = 0
        laserPounceCooldown = 0
        pounceArcLift = 0
        isChasing = false
        catVx = 0
        catVy = 0
        if confused && wasHunting && crushPhase == 0 && flingPhase == 0 && carryPhase == 0 {
            laserConfusedTimer = 1.4
            laserConfusedDidTap = false
            laserEggTriggered = true
            onEggDiscovered?("LaserHunt")
            overrideDuration = 0
            pouncePhase = 0
            skidPhase = 0
            state = .idle
            stateTime = 0
            lookTargetX = 0
            lookTargetY = 0.25
        } else {
            laserConfusedTimer = 0
            laserConfusedDidTap = false
            if state == .pounceLeap || state == .pounceCrouch || state == .run || state == .leftPaw || state == .rightPaw {
                state = .idle
                stateTime = 0
            }
        }
        laserHuntElapsed = 0
        laserEggTriggered = false
        forceRedraw = true
    }

    func enterYarnMode(ballPoint: NSPoint, isDual: Bool) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, crushPhase == 0 else { return }
        bedScruffPending = false
        if isMagnetizingToBed {
            isMagnetizingToBed = false
            onBedMagnetStateChanged?(self, false)
        }
        if boxPhase != 0 { exitBox(hop: false) }
        if spiderPhase != 0 { cancelSpiderRighting(snapInside: true) }
        if fishTugActive { cancelFishTugMode() }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        if welcomePhase != 0 { cancelWelcomeBack() }
        let wasHighPerch = (perchPhase == 2 || selfPlayMode) && windowAnchor.hasAnchor
        clearSocialSkit()
        resetLiquidAndCrushState()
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
        shooPhase = 0
        shooSitTimer = 0
        if flingPhase != 0 {
            flingPhase = 0
            flingTimer = 0
            flingRetreatRetries = 0
            flingWorkArea = .zero
            flingPostPassThrough = false
        }
        flingCooldown = 0
        carryPhase = 0
        carrySnapActive = false
        carrySnapWindowID = nil
        carrySnapSettling = false
        scruffPending = false
        pressOwnedByCat = false
        pouncePhase = 0
        pounceArcLift = wasHighPerch ? (12 * scale) : 0
        skidPhase = 0
        isExhausted = false
        stamina = 1.0
        overrideDuration = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        typingGazeTimer = 0
        moodIgnoreTimer = 0
        settlingCircle = false
        didSettleCircle = false
        lockedWorkArea = nil
        treatActive = false
        isLickingTreat = false
        didLickTreat = false
        laserActive = false
        laserConfusedTimer = 0
        laserConfusedDidTap = false
        yarnActive = true
        yarnBatCooldown = isDual && slotIndex == 1 ? 0.25 : 0.12
        yarnBatAnimTimer = 0
        yarnEggTriggered = false
        isChasing = true
        idleSeconds = 0
        panel.ignoresMouseEvents = true
        let dx = ballPoint.x - catX
        if abs(dx) > 6 { facingX = (dx >= 0) ? 1 : -1 }
        if wasHighPerch {
            catVx = max(-240 * scale, min(240 * scale, dx * 1.2))
            catVy = 140 * scale
            state = .pounceLeap
        } else {
            state = .run
        }
        stateTime = 0
        forceRedraw = true
        onStateSummaryChanged?()
    }

    func cancelYarnMode() {
        guard yarnActive else { return }
        yarnActive = false
        yarnBatCooldown = 0
        yarnBatAnimTimer = 0
        pounceArcLift = 0
        isChasing = false
        catVx = 0
        catVy = 0
        if state == .pounceLeap || state == .pounceCrouch || state == .run || state == .walk || state == .leftPaw || state == .rightPaw {
            state = .idle
            stateTime = 0
        }
        forceRedraw = true
    }

    // MARK: - Wave 7: Fish Tug-of-War & Anti-Gravity Spider Cat

    func enterFishTugMode(fishPoint: NSPoint, isDual: Bool, leftSlot: Int) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, !screenGlassHidden else { return }
        bedScruffPending = false
        if isMagnetizingToBed {
            isMagnetizingToBed = false
            onBedMagnetStateChanged?(self, false)
        }
        if boxPhase != 0 { exitBox(hop: false) }
        if spiderPhase != 0 { cancelSpiderRighting(snapInside: true) }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        if welcomePhase != 0 { cancelWelcomeBack() }
        clearSocialSkit()
        clearClipCarry()
        resetLiquidAndCrushState()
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
        shooPhase = 0
        shooSitTimer = 0
        if flingPhase != 0 {
            flingPhase = 0
            flingTimer = 0
            flingRetreatRetries = 0
            flingWorkArea = .zero
            flingPostPassThrough = false
        }
        flingCooldown = 0
        carryPhase = 0
        carrySnapActive = false
        carrySnapWindowID = nil
        carrySnapSettling = false
        scruffPending = false
        pressOwnedByCat = false
        pouncePhase = 0
        pounceArcLift = 0
        skidPhase = 0
        isExhausted = false
        stamina = 1.0
        overrideDuration = 0
        imeAvoidActive = false
        imeAvoidHoldTimer = 0
        imeAvoidIsFallback = false
        typingGazeTimer = 0
        moodIgnoreTimer = 0
        settlingCircle = false
        didSettleCircle = false
        lockedWorkArea = nil
        treatActive = false
        isLickingTreat = false
        didLickTreat = false
        laserActive = false
        laserConfusedTimer = 0
        laserConfusedDidTap = false
        yarnActive = false
        yarnBatCooldown = 0
        yarnBatAnimTimer = 0
        fishTugActive = true
        fishTugPhaseSeen = 0
        fishTugPhaseTimer = 0
        fishTugHeartTimer = 0
        snowHopLift = 0
        snowHopVy = 0
        fireflySwipeTimer = 0
        isChasing = true
        idleSeconds = 0
        panel.ignoresMouseEvents = true
        let side: CGFloat = isDual ? ((slotIndex == leftSlot) ? -1.0 : 1.0) : -1.0
        let goalX = fishPoint.x + side * (isDual ? 46.0 : 26.0) * scale
        let dx = goalX - catX
        if abs(dx) > 4 { facingX = (dx >= 0) ? 1 : -1 }
        state = .run
        stateTime = 0
        forceRedraw = true
        onStateSummaryChanged?()
    }

    func cancelFishTugMode() {
        guard fishTugActive else { return }
        fishTugActive = false
        fishTugPhaseSeen = 0
        fishTugPhaseTimer = 0
        fishTugHeartTimer = 0
        pounceArcLift = 0
        isChasing = false
        catVx = 0
        catVy = 0
        if state == .drag || state == .lickTreat || state == .run || state == .walk || state == .pounceLeap {
            state = .idle
            stateTime = 0
        }
        forceRedraw = true
    }

    func isNearFishTugTarget(fishPoint: NSPoint, isDual: Bool, leftSlot: Int) -> Bool {
        let side: CGFloat = isDual ? ((slotIndex == leftSlot) ? -1.0 : 1.0) : -1.0
        let gx = fishPoint.x + side * (isDual ? 46.0 : 26.0) * scale
        let gy = fishPoint.y
        return hypot(catX - gx, catY - gy) <= 18.0 * scale
    }

    @discardableResult
    func triggerSpiderRighting(side: CGFloat, work: NSRect) -> Bool {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, !screenGlassHidden, !treatActive, !laserActive, !yarnActive, !fishTugActive else { return false }
        if boxPhase != 0 { exitBox(hop: false) }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        if welcomePhase != 0 { cancelWelcomeBack() }
        if selfPlayMode { exitSelfPlayMode(withMeow: false) }
        if shooPhase != 0 { recallFromCorner(withPurr: false) }
        clearSocialSkit()
        clearClipCarry()
        resetLiquidAndCrushState()
        windowAnchor.detach()
        perchPhase = 0
        perchTravelMode = 0
        lockedWorkArea = work
        isChasing = false
        settlingCircle = false
        pouncePhase = 0
        pounceArcLift = 0
        skidPhase = 0
        snowHopLift = 0
        snowHopVy = 0
        fireflySwipeTimer = 0
        overrideDuration = 0
        isExhausted = false
        stamina = 1.0
        catVx = 0
        catVy = 0
        catSpeedSmooth = 0
        idleSeconds = 0

        spiderSide = (side >= 0) ? 1.0 : -1.0
        spiderWorkArea = work
        spiderStartX = catX
        spiderStartY = catY
        spiderEdgeX = (spiderSide < 0) ? (work.minX + 26.0 * scale) : (work.maxX - 26.0 * scale)
        spiderWallStartY = max(work.minY + 34.0 * scale, min(work.minY + work.height * 0.42, work.minY + work.height * CGFloat.random(in: 0.28...0.40)))
        spiderCeilingY = work.maxY - 26.0 * scale
        spiderCeilingWalkStartX = spiderEdgeX
        let walkDist = min(140.0 * scale, max(80.0 * scale, work.width * 0.16))
        // Walk inward toward mid-screen (keeps well away from top-right buttons!)
        let rawEnd = spiderEdgeX - spiderSide * walkDist
        spiderCeilingWalkEndX = max(work.minX + 110.0 * scale, min(work.maxX - 180.0 * scale, rawEnd))
        spiderCanvasRotDeg = 0
        spiderLandY = work.minY + 34.0 * scale
        spiderLandWindowID = nil
        spiderLandWindowRect = nil
        spiderDidFireEgg = false
        spiderPhase = 1
        spiderTimer = 0
        facingX = spiderSide
        targetYawDeg = (spiderSide > 0) ? 62 : -62
        state = .run
        stateTime = 0
        panel.ignoresMouseEvents = true
        forceRedraw = true
        return true
    }

    func cancelSpiderRighting(snapInside: Bool) {
        guard spiderPhase != 0 else { return }
        spiderPhase = 0
        spiderTimer = 0
        spiderCanvasRotDeg = 0
        spiderWorkArea = .zero
        spiderLandWindowID = nil
        spiderLandWindowRect = nil
        spiderDidFireEgg = false
        lockedWorkArea = nil
        catVx = 0
        catVy = 0
        if snapInside {
            let work = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame
                ?? NSScreen.main?.visibleFrame
                ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
            let padX = 48.0 * scale
            let padY = 44.0 * scale
            catX = max(work.minX + padX, min(work.maxX - padX, catX))
            catY = max(work.minY + padY, min(work.maxY - padY, catY))
        }
        if state == .run || state == .walk || state == .falling || state == .pounceLeap {
            state = .idle
            stateTime = 0
        }
        forceRedraw = true
    }

    private func rollBoxEnterCooldown() -> CGFloat {
        let base = CGFloat.random(in: 22.0...45.0)
        return (currentNightWarmth > 0.5) ? (base * 0.65) : base
    }

    private func rollSlowBlinkCooldown() -> CGFloat {
        return (currentNightWarmth > 0.5) ? CGFloat.random(in: 10.0...19.0) : CGFloat.random(in: 15.0...28.0)
    }

    func triggerState(_ next: CatState, duration: CGFloat) {
        state = next
        stateTime = 0
        overrideDuration = duration
        forceRedraw = true
    }


    // MARK: - Wave 4: Cat Bed, Peek-a-Boo, Welcome Back & Slow Blink API

    private func seatPoint(for input: SharedFrameInput, slot: Int) -> NSPoint {
        if slot == 1 && input.boxMaxSlots >= 2 {
            return NSPoint(x: input.boxSlot1X, y: input.boxSlot1Y)
        }
        return NSPoint(x: input.boxSlot0X, y: input.boxSlot0Y)
    }

    func moveToBedSlot(_ slot: Int, seat: NSPoint, centerX: CGFloat, rimY: CGFloat) {
        guard boxPhase != 0 else { return }
        boxSlotIndex = slot
        boxSlotOffsetX = seat.x - centerX
        boxLastCenterX = centerX
        boxLastSeatY = seat.y
        boxLastRimY = rimY
        if boxPhase == 1 && boxInJumpArc && !boxJumpExiting {
            boxJumpEndX = seat.x
            boxJumpEndY = seat.y
        } else if boxPhase == 2 || boxPhase == 3 {
            catX = seat.x
            catY = seat.y
            forceRedraw = true
        }
        onBoxPhaseChanged?(self)
    }

    func syncBoxPosition(seatX: CGFloat, seatY: CGFloat, centerX: CGFloat, rimY: CGFloat) {
        boxLastCenterX = centerX
        boxLastSeatY = seatY
        boxLastRimY = rimY
        if boxPhase == 2 || boxPhase == 3 {
            catX = seatX
            catY = seatY
            forceRedraw = true
        }
    }

    func placeIntoBedDropArc(slotIndex slot: Int, seat: NSPoint, centerX: CGFloat, rimY: CGFloat, skin: CatBedSkin, quietPinned: Bool) {
        clearSocialSkit()
        if isMagnetizingToBed {
            isMagnetizingToBed = false
            onBedMagnetStateChanged?(self, false)
        }
        carrySnapActive = false
        carrySnapWindowID = nil
        carrySnapSettling = false
        carryPhase = 0
        carrySwing = 0
        carrySwingVel = 0
        scruffPending = false
        bedScruffPending = false
        pressOwnedByCat = false
        windowAnchor.detach()
        shooPhase = 0
        perchPhase = 0
        selfPlayMode = false
        lockedWorkArea = nil
        perchDropStickyTimer = 0
        pouncePhase = 0
        pounceArcLift = 0
        settlingCircle = false
        isChasing = false
        isExhausted = false
        overrideDuration = 0
        catVx = 0
        catVy = 0

        boxLastCenterX = centerX
        boxLastSeatY = seat.y
        boxLastRimY = rimY
        boxLastSkin = skin
        boxSlotIndex = slot
        boxSlotOffsetX = seat.x - centerX
        bedPinnedQuiet = quietPinned
        boxAttractPending = false
        boxPhase = 1
        boxInJumpArc = true
        boxJumpExiting = false
        boxJumpTimer = 0
        boxJumpDuration = 0.22
        boxJumpStartX = catX
        boxJumpStartY = catY
        boxJumpEndX = seat.x
        boxJumpEndY = seat.y
        boxJumpArcLift = 0
        state = .pounceLeap
        stateTime = 0
        forceRedraw = true
        onBoxPhaseChanged?(self)
    }

    func attractToEmptyBox(slotIndex slot: Int, seatX: CGFloat, seatY: CGFloat, centerX: CGFloat, rimY: CGFloat) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, catBoxEnabled else { return }
        guard isGroundFree, !isExhausted, pouncePhase == 0, skidPhase == 0, boxPhase == 0, peekPhase == 0, welcomePhase == 0 else { return }
        let dist = hypot(centerX - catX, rimY - catY)
        guard dist < 460 * scale else { return }
        clearSocialSkit()
        boxLastCenterX = centerX
        boxLastRimY = rimY
        boxLastSeatY = seatY
        boxSlotIndex = slot
        boxSlotOffsetX = seatX - centerX
        bedPinnedQuiet = false
        boxAttractPending = true
        boxEnterCooldown = 0
        isChasing = false
        settlingCircle = false
        moodIgnoreTimer = 0
        overrideDuration = 0
        forceRedraw = true
    }

    func reactToBoxPoke(from mousePt: NSPoint) {
        guard boxPhase == 2 || boxPhase == 3 else { return }
        boxPokeReactTimer = 0.78
        boxSitTimer = 0
        idleSeconds = 0
        targetYawDeg = max(-36, min(36, ((mousePt.x - catX) / max(50 * scale, 1)) * 28))
        if soundEnabled && petSoundCooldown <= 0 {
            if Bool.random() {
                CatSound.shared.playPurr()
            } else {
                CatSound.shared.playMeow(volumeScalar: 0.50, customWavURL: customSkin?.customMeowWavURL)
            }
            petSoundCooldown = 1.4
        }
        forceRedraw = true
    }

    func setBoxMateOffsetX(_ offX: CGFloat) {
        guard boxPhase == 2 || boxPhase == 3 else { return }
        boxPhase = 2
        boxSqueezeTimer = 0
        boxSlotOffsetX = offX
        catX = boxLastCenterX + offX
        catY = boxLastSeatY
        forceRedraw = true
        onBoxPhaseChanged?(self)
    }

    func ejectFromBoxConfused(awayFrom centerX: CGFloat) {
        guard boxPhase != 0 else { return }
        let oldCenterX = boxLastCenterX > 0 ? boxLastCenterX : centerX
        boxPhase = 0
        boxSlotIndex = 0
        bedPinnedQuiet = false
        bedScruffPending = false
        boxInJumpArc = false
        boxJumpExiting = false
        boxJumpArcLift = 0
        boxSqueezeTimer = 0
        boxSlotOffsetX = 0
        boxPokeReactTimer = 0
        boxEnterCooldown = rollBoxEnterCooldown()
        boxMouseShakeAccum = 0
        let work = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let dir: CGFloat = (catX >= oldCenterX) ? 1.0 : -1.0
        let targetX = max(work.minX + 42 * scale, min(work.maxX - 42 * scale, oldCenterX + dir * 96 * scale))
        let targetY = work.minY + 38 * scale
        catX = targetX
        catY = targetY
        catVx = dir * 85 * scale
        catVy = 0
        targetYawDeg = (dir >= 0) ? -28 : 28
        landSquash = 0.65
        triggerState(.loading, duration: 1.35)
        forceRedraw = true
        onBoxPhaseChanged?(self)
    }

    func exitBox(hop: Bool) {
        guard boxPhase != 0 else { return }
        if !hop {
            let wasInside = (boxPhase == 2 || boxPhase == 3)
            boxPhase = 0
            boxSlotIndex = 0
            bedPinnedQuiet = false
            bedScruffPending = false
            boxInJumpArc = false
            boxJumpExiting = false
            boxJumpArcLift = 0
            boxSqueezeTimer = 0
            boxSlotOffsetX = 0
            boxPokeReactTimer = 0
            boxMouseShakeAccum = 0
            boxAttractPending = false
            boxEnterCooldown = rollBoxEnterCooldown()
            if wasInside {
                let work = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
                let side: CGFloat = (catX > work.midX) ? -1.0 : 1.0
                catX = max(work.minX + 42 * scale, min(work.maxX - 42 * scale, catX + side * 68 * scale))
                catY = work.minY + 38 * scale
            }
            onBoxPhaseChanged?(self)
            forceRedraw = true
            return
        }
        guard !boxJumpExiting else { return }
        let work = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
        let preferLeft = (catX > work.midX)
        let landX = max(work.minX + 46 * scale, min(work.maxX - 46 * scale, catX + (preferLeft ? -84 : 84) * scale))
        let landY = work.minY + 38 * scale
        boxPhase = 1
        boxInJumpArc = true
        boxJumpExiting = true
        bedPinnedQuiet = false
        bedScruffPending = false
        boxJumpTimer = 0
        boxJumpDuration = 0.36
        boxJumpStartX = catX
        boxJumpStartY = catY
        boxJumpEndX = landX
        boxJumpEndY = landY
        boxSlotOffsetX = 0
        boxSqueezeTimer = 0
        boxPokeReactTimer = 0
        boxMouseShakeAccum = 0
        boxAttractPending = false
        boxEnterCooldown = rollBoxEnterCooldown()
        facingX = (landX >= catX) ? 1 : -1
        targetYawDeg = (landX >= catX) ? 45 : -45
        state = .pounceLeap
        stateTime = 0
        onBoxPhaseChanged?(self)
        forceRedraw = true
    }

    func triggerSlowBlink(withHeart: Bool) {
        slowBlinkTimer = 0.95
        slowBlinkWithHeart = withHeart
        slowBlinkIdleCooldown = rollSlowBlinkCooldown()
        forceRedraw = true
    }

    @discardableResult
    func triggerPeekaboo(side: CGFloat, anchorY: CGFloat, work: NSRect) -> Bool {
        guard canStartPeekaboo, !screenGlassHidden else { return false }
        clearSocialSkit()
        clearClipCarry()
        isChasing = false
        settlingCircle = false
        chasePendingTime = 0
        pounceTeaseAccum = 0
        pouncePhase = 0
        skidPhase = 0
        overrideDuration = 0
        peekSide = (side >= 0) ? 1.0 : -1.0
        peekWorkArea = work
        let safeMinY = work.minY + 0.30 * work.height
        let safeMaxY = max(safeMinY, work.minY + 0.68 * work.height)
        peekAnchorY = max(safeMinY, min(safeMaxY, anchorY))
        // Phase 1: Dive straight into an in-place spatial cat portal (~0.38s dive + 0.10s hidden pause)
        peekPhase = 1
        peekTimer = 0
        peekDuration = 0.48
        peekStartX = catX
        peekStartY = catY
        let edgeX = (peekSide < 0) ? work.minX : work.maxX
        peekTargetX = edgeX + peekSide * (46.0 * scale)
        peekTargetY = peekAnchorY
        peekWasCaught = false
        peekCanvasRotDeg = 0
        peekPortalActive = true
        peekPortalOpen = 0
        peekPortalCatSink = 0
        peekPortalCatVisible = true
        panel.ignoresMouseEvents = true
        facingX = (peekSide < 0) ? -1 : 1
        targetYawDeg = 0
        state = .pounceCrouch
        stateTime = 0
        forceRedraw = true
        return true
    }

    func cancelPeekaboo(snapInside: Bool) {
        guard peekPhase != 0 || peekPortalActive else { return }
        peekPhase = 0
        peekTimer = 0
        peekCanvasRotDeg = 0
        peekWasCaught = false
        peekWorkArea = .zero
        peekPortalActive = false
        peekPortalOpen = 0
        peekPortalCatSink = 0
        peekPortalCatVisible = true
        if snapInside {
            let work = screenContainingOrNearest(NSPoint(x: catX, y: catY))?.visibleFrame
                ?? NSScreen.main?.visibleFrame
                ?? NSRect(x: 0, y: 0, width: 1440, height: 900)
            let padX = 48.0 * scale
            let padY = 44.0 * scale
            catX = max(work.minX + padX, min(work.maxX - padX, catX))
            catY = max(work.minY + padY, min(work.maxY - padY, catY))
        }
        catVx = 0
        catVy = 0
        if state == .run || state == .pounceLeap || state == .pounceCrouch || state == .wakeUp {
            state = .idle
            stateTime = 0
        }
        forceRedraw = true
    }

    func triggerWelcomeBack(mouse: NSPoint) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, crushPhase == 0, flingPhase == 0, carryPhase == 0, !treatActive, !laserActive, !yarnActive else { return }
        guard !(boxPhase != 0 && bedPinnedQuiet) else { return }
        clearSocialSkit()
        if boxPhase != 0 { exitBox(hop: false) }
        if peekPhase != 0 { cancelPeekaboo(snapInside: true) }
        if selfPlayMode { exitSelfPlayMode(withMeow: false) }
        if shooPhase != 0 { shooPhase = 0; lockedWorkArea = nil }
        if perchPhase != 0 { perchPhase = 0; windowAnchor.detach(); lockedWorkArea = nil }
        isChasing = false
        settlingCircle = false
        moodIgnoreTimer = 0
        idleSeconds = 0
        pouncePhase = 0
        skidPhase = 0
        welcomePhase = 1
        welcomeTimer = 1.05
        welcomeTargetMouseX = mouse.x
        welcomeTargetMouseY = mouse.y
        overrideDuration = 0
        state = .stretch
        stateTime = 0
        forceRedraw = true
    }

    func cancelWelcomeBack() {
        guard welcomePhase != 0 else { return }
        welcomePhase = 0
        welcomeTimer = 0
        forceRedraw = true
    }

    // MARK: - Main Per-Frame Tick

    func tick(input: SharedFrameInput, sibling: CatActor?) {
        guard isVisible, !hostPaused, !hostHiddenForFullscreen, !screenGlassHidden else { return }
        activeCaretTracker = input.caretTracker

        let dt = input.dt
        let now = input.now
        currentNightWarmth = input.nightWarmth
        currentWeatherMode = input.weatherEffectiveMode

        globalTime += dt
        stateTime += dt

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
        if keyboardEnabled && timeSinceLastKey < 2.2 && flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling && perchPhase == 0 && !selfPlayMode && shooPhase == 0 && carryPhase == 0 && boxPhase == 0 && peekPhase == 0 && welcomePhase == 0 && !fishTugActive && spiderPhase == 0 {
            sustainedTypingTimer += dt
        } else if timeSinceLastKey >= 2.2 {
            sustainedTypingTimer = 0
        }
        if runHeadingHoldTimer > 0 { runHeadingHoldTimer = max(0, runHeadingHoldTimer - dt) }
        if boxPokeReactTimer > 0 { boxPokeReactTimer = max(0, boxPokeReactTimer - dt) }
        if slowBlinkTimer > 0 {
            slowBlinkTimer = max(0, slowBlinkTimer - dt)
            if slowBlinkTimer <= 0 { slowBlinkWithHeart = false }
        }
        if clipTossAnimTimer > 0 {
            clipTossAnimTimer = max(0, clipTossAnimTimer - dt)
        }
        if clipCarryTimer > 0 {
            if !canCarryClip {
                clearClipCarry()
            } else {
                clipCarryTimer = max(0, clipCarryTimer - dt)
                if clipCarryTimer <= 0 {
                    clipApproachActive = false
                }
            }
        }
        if !musicNotes.isEmpty {
            for i in stride(from: musicNotes.count - 1, through: 0, by: -1) {
                musicNotes[i].age += dt
                if musicNotes[i].age >= musicNotes[i].maxAge {
                    musicNotes.remove(at: i)
                }
            }
        }
        if boxPhase == 0 && peekPhase == 0 && welcomePhase == 0 && boxEnterCooldown > 0 && isGroundFree && !isChasing {
            boxEnterCooldown = max(0, boxEnterCooldown - dt)
        }
        let canSlowBlinkIdle = (slowBlinkTimer <= 0 && overrideDuration <= 0 && !isChasing && !treatActive && !laserActive && !yarnActive && !fishTugActive && spiderPhase == 0 && peekPhase == 0 && welcomePhase == 0 && (state == .sit || state == .idle || (boxPhase == 2 && state != .sleep && state != .lieDown)))
        if canSlowBlinkIdle {
            slowBlinkIdleCooldown -= dt
            if slowBlinkIdleCooldown <= 0 {
                triggerSlowBlink(withHeart: false)
            }
        }

        // Flush staggered duet timers
        if pendingTypingActive {
            pendingTypingTimer -= dt
            if pendingTypingTimer <= 0 {
                pendingTypingActive = false
                executeTypingBeat(hand: pendingTypingHand)
            }
        }
        if pendingMeowActive {
            pendingMeowTimer -= dt
            if pendingMeowTimer <= 0 {
                pendingMeowActive = false
                if shooPhase == 0 && flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling {
                    lastVolumeScalar = pendingMeowVolume
                    idleSeconds = 0
                    triggerState(.meow, duration: pendingMeowDuration)
                    meowBubbleTimer = pendingMeowDuration + 0.1
                    if pendingMeowPlaySound && soundEnabled {
                        CatSound.shared.playMeow(volumeScalar: pendingMeowVolume, customWavURL: customSkin?.customMeowWavURL)
                    }
                }
            }
        }
        if pendingReactionActive {
            pendingReactionTimer -= dt
            if pendingReactionTimer <= 0 {
                pendingReactionActive = false
                if state != .spinAndFall || pendingReactionState == .spinAndFall {
                    if pendingReactionState == .roll { rollVel = pendingReactionRollVel }
                    triggerState(pendingReactionState, duration: pendingReactionDuration)
                }
            }
        }

        // Sibling coordination flags
        let siblingCarried = (sibling?.isVisible == true && sibling?.carryPhase == 1)
        let canWatchSibling = isGroundFree && state != .sleep && state != .lieDown && overrideDuration <= 0
        isWatchingCarriedSibling = siblingCarried && canWatchSibling
        let hasActiveGroundSibling = (sibling?.isVisible == true && sibling?.isGroundFree == true && !siblingCarried)

        if input.moveDelta > 0.8 && !laserActive && !yarnActive && laserConfusedTimer <= 0 {
            lastUserActivityTime = globalTime
            let dNear = hypot(input.mouse.x - catX, input.mouse.y - catY)
            let nearCatForWake = (dNear <= max(220, 240 * scale))
            if nearCatForWake { lastCursorNearTime = globalTime }
            let eagerMode = (personality == .clingy)
            if flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling && !selfPlayMode && shooPhase == 0 && perchPhase == 0 && (state == .sleep || state == .lieDown) && (nearCatForWake || eagerMode) && !input.leftDown {
                triggerState(.wakeUp, duration: 0.55)
            }
            if flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling && !selfPlayMode && ((perchPhase == 0 && state != .sleep && state != .lieDown) || nearCatForWake || eagerMode) {
                idleSeconds = 0
                settlingCircle = false
                didSettleCircle = false
            }
            if input.moveDelta > 4.0 && carryPhase == 0 && flingPhase == 0 && crushPhase == 0 && perchTravelMode == 0 && !carrySnapSettling {
                if perchPhase != 0 && perchDropStickyTimer <= 0 && !input.leftDown {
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
                        perchTeaseWake += min(0.16, input.moveDelta * 0.0042)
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
                if input.moveDelta > 14 {
                    sustainedTypingTimer = 0
                }
                if input.moveDelta > 16 {
                    typingGazeTimer = 0
                    input.caretTracker.clearCaret()
                    imeAvoidActive = false
                    imeAvoidHoldTimer = 0
                    imeAvoidIsFallback = false
                }
                if state == .typing { overrideDuration = 0 }
            }
        } else {
            idleSeconds += input.dt
        }

        if abs(input.frameDx) > 0.5 && abs(input.frameDx) > abs(input.frameDy) * 0.8 {
            if (input.frameDx > 0 && facingAccumX < 0) || (input.frameDx < 0 && facingAccumX > 0) {
                facingAccumX = 0
            }
            facingAccumX += input.frameDx
            if facingAccumX >= 18 { facingX = 1; facingAccumX = 18 }
            else if facingAccumX <= -18 { facingX = -1; facingAccumX = -18 }
        }

        targetX = input.mouse.x
        targetY = input.mouse.y

        // 2. Living Kitten Yarn-Ball Play Physics vs Instant Lock
        var work = resolveWorkArea(fallbackCursor: input.mouse)
        let catHalfW: CGFloat = 38 * scale
        let catTop: CGFloat = 42 * scale
        let catBottom: CGFloat = 36 * scale

        if lungeAmount > 0.05 {
            lungeAmount *= exp(-14 * input.dt)
            if lungeAmount < 0.05 { lungeAmount = 0 }
        }

        if bedScruffPending {
            if input.leftDown {
                if hypot(input.mouse.x - bedScruffPressPt.x, input.mouse.y - bedScruffPressPt.y) > 6.0 {
                    bedScruffPending = false
                    boxPhase = 0
                    boxSlotIndex = 0
                    bedPinnedQuiet = false
                    boxInJumpArc = false
                    boxJumpExiting = false
                    boxJumpArcLift = 0
                    boxSqueezeTimer = 0
                    boxSlotOffsetX = 0
                    boxPokeReactTimer = 0
                    boxMouseShakeAccum = 0
                    boxAttractPending = false
                    boxEnterCooldown = rollBoxEnterCooldown()
                    onBoxPhaseChanged?(self)

                    carryPhase = 1
                    windowSnapshotCache.invalidate()
                    fallReturnToPerch = false
                    fallExcludeWindowID = nil
                    fallLandWindowID = nil
                    fallLandWindowRect = nil
                    carrySwing = 0; carrySwingVel = 0
                    state = .carried; stateTime = 0
                    if soundEnabled && petSoundCooldown <= 0 {
                        CatSound.shared.playMeow(volumeScalar: 0.42, customWavURL: customSkin?.customMeowWavURL)
                        petSoundCooldown = 1.2
                    }
                }
            } else {
                let pt = bedScruffPressPt
                bedScruffPending = false
                pressOwnedByCat = false
                onBedHeadClicked?(self, pt)
            }
        }

        if scruffPending {
            let dragFromPress = hypot(input.mouse.x - scruffPressX, input.mouse.y - scruffPressY)
            if input.leftDown {
                scruffHoldTime += input.dt
                if dragFromPress >= 12 || scruffHoldTime >= 0.22 {
                    scruffPending = false
                    carryPhase = 1
                    windowSnapshotCache.invalidate()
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
                    input.caretTracker.clearCaret()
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
            let ownPid = input.ownPid
            let primaryH = input.primaryScreenHeight
            let cachedWins = input.cachedWindows
            let anchorRes = windowAnchor.update(
                dt: input.dt,
                currentCatX: catX,
                scale: scale,
                ownPid: ownPid,
                primaryHeight: primaryH,
                cachedWindows: cachedWins,
                snapshotCache: windowSnapshotCache,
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
                            panel.ignoresMouseEvents = true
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
                                anchorHopVy -= 2150 * scale * input.dt
                                anchorHopY += anchorHopVy * input.dt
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
                                    onEggDiscovered?("WindowPopUp")
                                }
                            }
                            prevAnchorWinUpSpeed = max(winUpSpeed, prevAnchorWinUpSpeed * exp(-14 * input.dt))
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
                            panel.ignoresMouseEvents = true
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
                                anchorHopVy -= 2150 * scale * input.dt
                                anchorHopY += anchorHopVy * input.dt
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
                                    onEggDiscovered?("WindowPopUp")
                                }
                            }
                            prevAnchorWinUpSpeed = max(winUpSpeed, prevAnchorWinUpSpeed * exp(-14 * input.dt))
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
        squeezeVel += sqForce * input.dt
        squeezeVisual = max(-0.22, min(1.05, squeezeVisual + squeezeVel * input.dt))
        if abs(squeezeTarget) < 0.002 && abs(squeezeVisual) < 0.002 && abs(squeezeVel) < 0.01 {
            squeezeVisual = 0
            squeezeVel = 0
        }
        if squeezeTarget > 0.08 || squeezeVisual > 0.08 {
            panel.ignoresMouseEvents = true
        }
        if !didNotifyLiquidEgg && crushPhase == 0 && windowAnchor.hasAnchor && max(squeezeVisual, squeezeTarget) >= 0.45 {
            didNotifyLiquidEgg = true
            onEggDiscovered?("LiquidPancake")
        }

        // Snapshot post-anchor position so gentle window dragging never consumes stamina or spins walkPhase
        let prevCatX = catX, prevCatY = catY

        if carryPhase == 0 && shooPhase == 0 && flingPhase == 0 && crushPhase == 0 && !treatActive && !laserActive && !yarnActive && !fishTugActive && spiderPhase == 0 && laserConfusedTimer <= 0 && !handledAnchorFall {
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
                let (px, py, winID, winRect) = findWindowPerchTarget(work: work, sibling: sibling)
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
                updateImeAvoidance(work: work, caretTracker: input.caretTracker, sibling: sibling)
            }
        }

        if handledAnchorFall {
            // Transitioned into step-off gravity fall, window fling, or crush on this frame; skip movement branches until next tick
        } else if input.fishTugActive && !fishTugActive && crushPhase == 0 && flingPhase == 0 && carryPhase == 0 && !treatActive && !laserActive && !yarnActive {
            enterFishTugMode(fishPoint: input.fishTugPoint, isDual: input.fishTugIsDual, leftSlot: input.fishTugLeftSlot)
        } else if fishTugActive && !input.fishTugActive {
            cancelFishTugMode()
        } else if fishTugActive && input.fishTugActive {
            panel.ignoresMouseEvents = true
            settlingCircle = false
            idleSeconds = 0
            let minX = work.minX + catHalfW
            let maxX = max(minX, work.maxX - catHalfW)
            let minY = work.minY + catBottom
            let maxY = max(minY, work.maxY - catTop)
            let isLeft = input.fishTugIsDual ? (slotIndex == input.fishTugLeftSlot) : true
            let side: CGFloat = isLeft ? -1.0 : 1.0
            let fishX = input.fishTugPoint.x
            let fishY = max(minY, min(maxY, input.fishTugPoint.y))

            if fishTugPhaseSeen != input.fishTugPhase {
                fishTugPhaseSeen = input.fishTugPhase
                fishTugPhaseTimer = 0
                if input.fishTugPhase == 3 {
                    fishTugRecoilStartX = catX
                    fishTugRecoilStartY = catY
                    fishTugRecoilEndX = max(minX, min(maxX, fishX + side * 98.0 * scale))
                }
            }
            fishTugPhaseTimer += input.dt

            switch input.fishTugPhase {
            case 1:
                // Dash to bite head/tail of golden dried fish
                let goalX = max(minX, min(maxX, fishX + side * (input.fishTugIsDual ? 46.0 : 26.0) * scale))
                let dx = goalX - catX
                let dy = fishY - catY
                let dist = hypot(dx, dy)
                let spd = min(640.0 * scale, max(180.0 * scale, dist * 5.2))
                let blend = 1.0 - exp(-15.0 * input.dt)
                if dist > 4.0 * scale {
                    catVx += ((dx / dist) * spd - catVx) * blend
                    catVy += ((dy / dist) * spd - catVy) * blend
                    catX = max(minX, min(maxX, catX + catVx * input.dt))
                    catY = max(minY, min(maxY, catY + catVy * input.dt))
                    isChasing = true
                    facingX = (dx >= 0) ? 1 : -1
                    targetYawDeg = (dx >= 0) ? 62 : -62
                    state = (hypot(catVx, catVy) > 220 * scale) ? .run : .walk
                } else {
                    catX = goalX
                    catY = fishY
                    catVx = 0
                    catVy = 0
                    isChasing = false
                    facingX = isLeft ? 1 : -1
                    targetYawDeg = isLeft ? 68 : -68
                    state = .sit
                }
                pounceArcLift = 0
            case 2:
                // 2.1s in-place dual tug-of-war leaning back!
                let pullJitter = sin(globalTime * 46.0 + (isLeft ? 0 : .pi)) * 2.4 * scale
                let holdX = max(minX, min(maxX, fishX + side * (46.0 + 3.5) * scale + pullJitter))
                catX += (holdX - catX) * min(1.0, 18.0 * input.dt)
                catY += (fishY - catY) * min(1.0, 18.0 * input.dt)
                catVx = 0
                catVy = 0
                isChasing = false
                facingX = isLeft ? 1 : -1
                targetYawDeg = isLeft ? 74 : -74
                pounceArcLift = 0
                state = .drag
            case 3:
                // 0.55s joyful backward recoil hop after the snap!
                let u = max(0.0, min(1.0, fishTugPhaseTimer / 0.55))
                let easeOut = 1.0 - pow(1.0 - u, 2.4)
                catX = fishTugRecoilStartX + (fishTugRecoilEndX - fishTugRecoilStartX) * easeOut
                catY = fishTugRecoilStartY + (fishY - fishTugRecoilStartY) * easeOut
                pounceArcLift = sin(u * .pi) * 28.0 * scale
                catVx = 0
                catVy = 0
                isChasing = false
                facingX = isLeft ? 1 : -1
                targetYawDeg = isLeft ? 58 : -58
                state = .pounceLeap
                if u >= 0.92 {
                    landSquash = max(landSquash, 0.35)
                }
            case 4, 6:
                // 1.2s happy squint chewing with occasional soft purr
                pounceArcLift = 0
                catVx = 0
                catVy = 0
                isChasing = false
                facingX = isLeft ? 1 : -1
                targetYawDeg = isLeft ? 48 : -48
                state = .lickTreat
            case 5:
                // 1.0s proud single-cat whole-fish show-off bob
                pounceArcLift = 0
                catVx = 0
                catVy = 0
                isChasing = false
                facingX = (slotIndex == 0) ? 1 : -1
                targetYawDeg = sin(globalTime * 5.2) * 28.0
                state = .sit
            default:
                pounceArcLift = 0
                state = .idle
            }
        } else if spiderPhase != 0 {
            panel.ignoresMouseEvents = true
            settlingCircle = false
            isChasing = false
            idleSeconds = 0
            let sWork = (spiderWorkArea.width > 10) ? spiderWorkArea : work
            spiderTimer += input.dt

            switch spiderPhase {
            case 1:
                // Beat 1 (~0.35s): brisk trot to left/right wall mid-lower anchor
                let u = min(1.0, spiderTimer / 0.35)
                let ease = 1.0 - pow(1.0 - u, 2.2)
                catX = spiderStartX + (spiderEdgeX - spiderStartX) * ease
                catY = spiderStartY + (spiderWallStartY - spiderStartY) * ease
                spiderCanvasRotDeg = 0
                facingX = spiderSide
                targetYawDeg = (spiderSide > 0) ? 62 : -62
                state = .run
                if u >= 1.0 {
                    spiderPhase = 2
                    spiderTimer = 0
                    state = .walk
                    stateTime = 0
                }
            case 2:
                // Beat 2 (~1.10s): vertical wall climb rotated ±90° (feet press wall edge!)
                let u = min(1.0, spiderTimer / 1.10)
                let rotU = min(1.0, spiderTimer / 0.22)
                spiderCanvasRotDeg = spiderSide * 90.0 * (1.0 - pow(1.0 - rotU, 2.0))
                catX = spiderEdgeX
                catY = spiderWallStartY + (spiderCeilingY - spiderWallStartY) * u
                targetYawDeg = 0
                walkPhase += Float(input.dt) * 14.0
                state = .walk
                if u >= 1.0 {
                    spiderPhase = 3
                    spiderTimer = 0
                    state = .walk
                    stateTime = 0
                }
            case 3:
                // Beat 3 (~1.50s): upside-down ceiling walk rotated 180°, peeking down at cursor
                let u = min(1.0, spiderTimer / 1.50)
                let rotU = min(1.0, spiderTimer / 0.26)
                let rotEase = 1.0 - pow(1.0 - rotU, 2.0)
                spiderCanvasRotDeg = spiderSide * (90.0 + 90.0 * rotEase)
                catX = spiderCeilingWalkStartX + (spiderCeilingWalkEndX - spiderCeilingWalkStartX) * u
                catY = spiderCeilingY
                facingX = -spiderSide
                targetYawDeg = max(-42, min(42, (catX - input.mouse.x) * 0.14))
                walkPhase += Float(input.dt) * 10.5
                state = .walk
                if u >= 1.0 {
                    spiderPhase = 4
                    spiderTimer = 0
                    catVx = -spiderSide * 18.0 * scale
                    catVy = -20.0 * scale
                    let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
                        x: catX,
                        y: catY,
                        work: sWork,
                        scale: scale,
                        ownPid: input.ownPid,
                        primaryHeight: input.primaryScreenHeight,
                        excludeWindowID: nil,
                        cachedWindows: input.cachedWindows
                    )
                    spiderLandY = ly
                    spiderLandWindowID = winID
                    spiderLandWindowRect = winRect
                    state = .falling
                    stateTime = 0
                }
            case 4:
                // Beat 4: slip & free-fall with 0.32s feline aerial righting reflex (180° -> 0°)
                let fallPrevY = catY
                let rU = min(1.0, spiderTimer / 0.32)
                let rEase = 1.0 - pow(1.0 - rU, 3.0)
                spiderCanvasRotDeg = spiderSide * 180.0 * (1.0 - rEase)

                catVy -= 1950.0 * scale * input.dt
                catX = max(sWork.minX + catHalfW, min(sWork.maxX - catHalfW, catX + catVx * input.dt))
                catY += catVy * input.dt

                // Swept drop-ledge detection via cached window snapshot (0 sync IPC!)
                let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
                    x: catX,
                    y: fallPrevY,
                    work: sWork,
                    scale: scale,
                    ownPid: input.ownPid,
                    primaryHeight: input.primaryScreenHeight,
                    excludeWindowID: nil,
                    cachedWindows: input.cachedWindows
                )
                spiderLandY = ly
                spiderLandWindowID = winID
                spiderLandWindowRect = winRect
                state = (rU < 0.72) ? .falling : .pounceLeap
                if catY <= spiderLandY && catVy <= 0 {
                    catY = spiderLandY
                    catVx = 0
                    catVy = 0
                    spiderCanvasRotDeg = 0
                    landSquash = 0.85
                    if let winID = spiderLandWindowID, let winRect = spiderLandWindowRect {
                        windowAnchor.attach(windowID: winID, rect: winRect, initialCatX: catX, scale: scale, workArea: sWork)
                        lockedWorkArea = sWork
                        perchX = catX
                        perchY = catY
                        perchSitTimer = 0
                        perchRestBudget = rollPerchRestBudget()
                        perchNapBudget = rollPerchNapBudget()
                        perchWalkSpeed = rollRange(125, 185)
                        perchTeaseWake = 0
                        perchYawDeg = 0
                        perchPhase = 2
                    } else {
                        windowAnchor.detach()
                        lockedWorkArea = nil
                    }
                    if !spiderDidFireEgg {
                        spiderDidFireEgg = true
                        onEggDiscovered?("SpiderRighting")
                    }
                    spiderPhase = 5
                    spiderTimer = 0
                    state = .purr
                    stateTime = 0
                }
            case 5:
                // Cool calm post-landing pause (~0.85s) before resuming normal life
                spiderCanvasRotDeg = 0
                targetYawDeg = 0
                state = .sit
                if spiderTimer >= 0.85 {
                    spiderPhase = 0
                    spiderTimer = 0
                    spiderWorkArea = .zero
                    if !(windowAnchor.hasAnchor && perchPhase == 2) {
                        lockedWorkArea = nil
                    }
                    spiderLandWindowID = nil
                    spiderLandWindowRect = nil
                    spiderDidFireEgg = false
                    state = .idle
                    stateTime = 0
                }
            default:
                cancelSpiderRighting(snapInside: true)
            }
        } else if input.yarnActive && !yarnActive && crushPhase == 0 && flingPhase == 0 && carryPhase == 0 && !treatActive && !laserActive {
            enterYarnMode(ballPoint: input.yarnPoint, isDual: input.yarnIsDual)
        } else if yarnActive && !input.yarnActive {
            cancelYarnMode()
        } else if yarnActive && input.yarnActive {
            panel.ignoresMouseEvents = true
            settlingCircle = false
            idleSeconds = 0
            if pounceArcLift > 0 {
                pounceArcLift = max(0, pounceArcLift - input.dt * 54 * scale)
            }
            if yarnBatCooldown > 0 {
                yarnBatCooldown = max(0, yarnBatCooldown - input.dt)
            }
            if yarnBatAnimTimer > 0 {
                yarnBatAnimTimer = max(0, yarnBatAnimTimer - input.dt)
            }

            let minX = work.minX + catHalfW
            let maxX = max(minX, work.maxX - catHalfW)
            let minY = work.minY + catBottom
            let maxY = max(minY, work.maxY - catTop)

            let ballX = input.yarnPoint.x
            let ballY = input.yarnPoint.y
            let distToBall = hypot(ballX - catX, ballY - catY)

            // Bat the ball when within paw reach and bat cooldown is ready!
            if yarnBatAnimTimer > 0 {
                let brake = exp(-16 * input.dt)
                catVx *= brake
                catVy *= brake
                isChasing = false
                let toBallX = ballX - catX
                targetYawDeg = max(-45, min(45, toBallX * 0.9))
                if abs(toBallX) > 4 { facingX = (toBallX >= 0) ? 1 : -1 }
            } else if distToBall <= 42 * scale && yarnBatCooldown <= 0 {
                yarnBatCooldown = 0.45
                yarnBatAnimTimer = 0.28
                let toBallX = ballX - catX
                targetYawDeg = max(-45, min(45, toBallX * 0.9))
                if abs(toBallX) > 3 { facingX = (toBallX >= 0) ? 1 : -1 }
                startPlayfulBatLunge(10.0 * scale)
                state = Bool.random() ? .leftPaw : .rightPaw
                stateTime = 0
                onYarnBallBatted?(catX, catY, slotIndex)
                if !yarnEggTriggered {
                    yarnEggTriggered = true
                    onEggDiscovered?("YarnBallSoccer")
                }
            } else {
                // Dual-cat soccer pacing: cooling cat slows down slightly & flanks aside so sibling can take the return kick
                let flankOffsetX: CGFloat = (input.yarnIsDual && yarnBatCooldown > 0)
                    ? ((slotIndex == 0 ? -74 : 74) * scale)
                    : 0
                let goalX = max(minX, min(maxX, ballX + flankOffsetX))
                let goalY = max(minY, min(maxY, ballY - 12 * scale))
                let dx = goalX - catX
                let dy = goalY - catY
                let dGoal = hypot(dx, dy)
                let yieldFactor: CGFloat = (input.yarnIsDual && yarnBatCooldown > 0) ? 0.62 : 1.0
                let maxSpd: CGFloat = ((slotIndex == 0) ? 700 : 675) * scale * yieldFactor
                let spd = min(maxSpd, max(210 * scale * yieldFactor, dGoal * 5.0))
                let vBlend = 1 - exp(-14.5 * input.dt)
                if dGoal > 1.0 {
                    catVx += ((dx / dGoal) * spd - catVx) * vBlend
                    catVy += ((dy / dGoal) * spd - catVy) * vBlend
                } else {
                    catVx *= exp(-12 * input.dt)
                    catVy *= exp(-12 * input.dt)
                }
                catX = max(minX, min(maxX, catX + catVx * input.dt))
                catY = max(minY, min(maxY, catY + catVy * input.dt))
                isChasing = (dGoal > 16 * scale)
                targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                if abs(catVx) > 12 { facingX = (catVx >= 0) ? 1 : -1 }
                if pounceArcLift > 1.0 || ((ballY - catY) > 58 * scale && abs(ballX - catX) < 120 * scale) {
                    state = .pounceLeap
                } else {
                    state = (hypot(catVx, catVy) > 240 * scale) ? .run : .walk
                }
            }

            // Dual-cat anti-overlap repulsion (>= 46 * scale)
            if input.yarnIsDual, let sib = sibling, sib.isVisible, sib.yarnActive {
                let minPairGap = min(46 * scale, maxX - minX)
                let sdx = catX - sib.catX
                let sdy = catY - sib.catY
                let sDist = hypot(sdx, sdy)
                if sDist < minPairGap {
                    let ux: CGFloat
                    let uy: CGFloat
                    if sDist < 1 {
                        ux = (slotIndex == 0) ? -1 : 1
                        uy = 0
                    } else {
                        ux = sdx / sDist
                        uy = sdy / sDist
                    }
                    let push = (minPairGap - sDist) * min(1.0, 12.0 * input.dt) * 0.60
                    catX = max(minX, min(maxX, catX + ux * push))
                    catY = max(minY, min(maxY, catY + uy * push))
                }
            }
        } else if input.laserActive && !laserActive && crushPhase == 0 && flingPhase == 0 && carryPhase == 0 && !treatActive {
            enterLaserMode(dotPoint: input.laserPoint, isDual: input.laserIsDual)
        } else if laserActive && input.laserActive {
            panel.ignoresMouseEvents = true
            settlingCircle = false
            laserHuntElapsed += input.dt
            if !laserEggTriggered && laserHuntElapsed >= 1.8 {
                laserEggTriggered = true
                onEggDiscovered?("LaserHunt")
            }
            if pounceArcLift > 0 {
                pounceArcLift = max(0, pounceArcLift - input.dt * 52 * scale)
            }
            if laserPounceCooldown > 0 {
                laserPounceCooldown = max(0, laserPounceCooldown - input.dt)
            }
            if laserBatTimer > 0 {
                laserBatTimer = max(0, laserBatTimer - input.dt)
            }
            let dotDx = input.laserPoint.x - laserLastDotX
            let dotDy = input.laserPoint.y - laserLastDotY
            let dotSpd = hypot(dotDx, dotDy) / max(0.001, input.dt)
            laserDotSpeedSmooth += (dotSpd - laserDotSpeedSmooth) * (1 - exp(-12 * input.dt))
            laserLastDotX = input.laserPoint.x
            laserLastDotY = input.laserPoint.y

            let minX = work.minX + catHalfW
            let maxX = max(minX, work.maxX - catHalfW)
            let minY = work.minY + catBottom
            let maxY = max(minY, work.maxY - catTop)
            let goalX: CGFloat
            let goalY: CGFloat
            if input.laserIsDual {
                let desiredHalf = 68 * scale
                let pairHalf = min(desiredHalf, max(0, (maxX - minX) * 0.5))
                let pairCenter = max(minX + pairHalf, min(maxX - pairHalf, input.laserPoint.x))
                let offX = (slotIndex == 0) ? -pairHalf : pairHalf
                goalX = pairCenter + offX
                goalY = max(minY, min(maxY, input.laserPoint.y - 26 * scale))
            } else {
                let fdx = catX - input.laserPoint.x
                let fdy = catY - input.laserPoint.y
                let fd = hypot(fdx, fdy)
                let safeR: CGFloat = 64 * scale
                if fd > 1 {
                    goalX = max(minX, min(maxX, input.laserPoint.x + (fdx / fd) * safeR))
                    goalY = max(minY, min(maxY, input.laserPoint.y + (fdy / fd) * safeR - 4 * scale))
                } else {
                    goalX = max(minX, min(maxX, input.laserPoint.x - safeR))
                    goalY = max(minY, min(maxY, input.laserPoint.y - 16 * scale))
                }
            }
            let dx = goalX - catX
            let dy = goalY - catY
            let distToGoal = hypot(dx, dy)
            let catSpdNow = hypot(catVx, catVy)
            let dotMoveLen = hypot(dotDx, dotDy)
            // Organic sharp-turn slide braking
            if catSpdNow > 220 * scale && dotSpd > 240 && dotMoveLen > 1.5 {
                let cosTurn = (catVx * dotDx + catVy * dotDy) / max(1, catSpdNow * dotMoveLen)
                if cosTurn < -0.25 {
                    brakeAmount = max(brakeAmount, 0.62)
                }
            }
            // Sudden dot stop while sprinting -> slide brake & occasional paw bat
            if catSpdNow > 220 * scale && laserDotSpeedSmooth < 95 && distToGoal < 78 * scale {
                brakeAmount = max(brakeAmount, 0.55)
            }

            if laserBatTimer > 0 {
                let brake = exp(-18 * input.dt)
                catVx *= brake
                catVy *= brake
                isChasing = false
                let toDotX = input.laserPoint.x - catX
                targetYawDeg = max(-42, min(42, toDotX * 0.95))
                if abs(toDotX) > 4 { facingX = (toDotX >= 0) ? 1 : -1 }
            } else if distToGoal < 16 * scale && laserDotSpeedSmooth < 115 {
                let brake = exp(-18 * input.dt)
                catVx *= brake
                catVy *= brake
                if catVx * catVx + catVy * catVy < 16 { catVx = 0; catVy = 0 }
                isChasing = false
                let toDotX = input.laserPoint.x - catX
                targetYawDeg = max(-42, min(42, toDotX * 0.95))
                if abs(toDotX) > 4 { facingX = (toDotX >= 0) ? 1 : -1 }
                if laserPounceCooldown <= 0 && laserDotSpeedSmooth < 80 {
                    laserBatTimer = 0.34
                    laserPounceCooldown = CGFloat.random(in: 0.75...1.30)
                    startPlayfulBatLunge(8.5 * scale)
                    state = Bool.random() ? .leftPaw : .rightPaw
                    stateTime = 0
                } else {
                    state = (catSpeedSmooth < 75) ? .pounceCrouch : .idle
                }
            } else {
                isChasing = true
                let maxSpd: CGFloat = ((slotIndex == 0) ? 720 : 695) * scale
                let spd = min(maxSpd, max(240 * scale, distToGoal * 5.2))
                let vBlend = 1 - exp(-15.5 * input.dt)
                if distToGoal > 1.0 {
                    catVx += ((dx / distToGoal) * spd - catVx) * vBlend
                    catVy += ((dy / distToGoal) * spd - catVy) * vBlend
                }
                catX = max(minX, min(maxX, catX + catVx * input.dt))
                catY = max(minY, min(maxY, catY + catVy * input.dt))
                targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                if abs(catVx) > 12 { facingX = (catVx >= 0) ? 1 : -1 }
                if pounceArcLift > 1.0 {
                    state = .pounceLeap
                } else {
                    state = (hypot(catVx, catVy) > 250 * scale) ? .run : .walk
                }
            }

            // Dual-cat anti-overlap repulsion so two cats never stack into a two-headed cat
            if input.laserIsDual, let sib = sibling, sib.isVisible, sib.laserActive {
                let minPairGap = min(86 * scale, maxX - minX)
                let sdx = catX - sib.catX
                let sdy = catY - sib.catY
                let sDist = hypot(sdx, sdy)
                if sDist < minPairGap {
                    let ux: CGFloat
                    let uy: CGFloat
                    if sDist < 1 {
                        ux = (slotIndex == 0) ? -1 : 1
                        uy = 0
                    } else {
                        ux = sdx / sDist
                        uy = sdy / sDist
                    }
                    let push = (minPairGap - sDist) * min(1.0, 12.0 * input.dt) * 0.60
                    catX = max(minX, min(maxX, catX + ux * push))
                    catY = max(minY, min(maxY, catY + uy * push))
                }
            }
        } else if laserConfusedTimer > 0 {
            laserConfusedTimer = max(0, laserConfusedTimer - input.dt)
            catVx = 0
            catVy = 0
            isChasing = false
            settlingCircle = false
            if laserConfusedTimer <= 0.85 && laserConfusedTimer >= 0.45 {
                if !laserConfusedDidTap {
                    laserConfusedDidTap = true
                    state = (slotIndex == 0) ? .leftPaw : .rightPaw
                    stateTime = 0
                }
            } else if state != .idle {
                state = .idle
                stateTime = 0
            }
            if laserConfusedTimer <= 0 {
                laserConfusedDidTap = false
                state = .idle
                stateTime = 0
                forceRedraw = true
            }
        } else if treatActive && input.treatActive {
            panel.ignoresMouseEvents = true
            isChasing = false
            settlingCircle = false
            let minX = work.minX + catHalfW
            let maxX = max(minX, work.maxX - catHalfW)
            let goalX: CGFloat
            if input.treatIsDual {
                // Keep >= 52 * scale separation even when treat nozzle is pinned near a screen edge
                let desiredHalf = 32 * scale
                let pairHalf = min(desiredHalf, max(0, (maxX - minX) * 0.5))
                let pairCenter = max(minX + pairHalf, min(maxX - pairHalf, input.treatNozzle.x))
                let offX = (slotIndex == 0) ? -pairHalf : pairHalf
                treatTargetOffsetX = offX
                goalX = pairCenter + offX
            } else {
                let offX: CGFloat = -18 * scale
                treatTargetOffsetX = offX
                goalX = max(minX, min(maxX, input.treatNozzle.x + offX))
            }
            let goalY = max(work.minY + catBottom, min(work.maxY - catTop, input.treatNozzle.y - 34 * scale))
            let dx = goalX - catX
            let dy = goalY - catY
            let distToGoal = hypot(dx, dy)
            // Measure eating distance: dual mode uses slot reach (prevents clamped-corner right cat missing nozzle at 1.25x/1.5x); single mode checks goal or nozzle
            let distToNozzle = hypot(catX - input.treatNozzle.x, (catY + 34 * scale) - input.treatNozzle.y)
            let maxGoalDist: CGFloat = input.treatIsDual ? (14 * scale) : (36 * scale)
            let canLickAtSlot = input.treatIsDual
                ? (distToGoal <= maxGoalDist)
                : (distToGoal <= maxGoalDist || distToNozzle <= 48 * scale)
            if input.mouseSpeedSmooth < 220 && canLickAtSlot {
                let brake = exp(-18 * input.dt)
                catVx *= brake
                catVy *= brake
                if catVx * catVx + catVy * catVy < 16 { catVx = 0; catVy = 0 }
                // Gently align onto exact slot target while licking & enforce >= 48 * scale separation from sibling already licking
                let alignAlpha = min(1.0, 6.5 * input.dt)
                catX = max(minX, min(maxX, catX + (goalX - catX) * alignAlpha))
                catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + (goalY - catY) * alignAlpha))
                if input.treatIsDual, let sib = sibling, sib.isVisible, sib.isLickingTreat {
                    let minPairGap = min(48 * scale, maxX - minX)
                    if abs(catX - sib.catX) < minPairGap {
                        let sepTarget = (slotIndex == 0) ? (sib.catX - minPairGap) : (sib.catX + minPairGap)
                        catX = max(minX, min(maxX, sepTarget))
                    }
                }
                isLickingTreat = true
                didLickTreat = true
                let toNozX = input.treatNozzle.x - catX
                targetYawDeg = max(-36, min(36, toNozX * 0.85))
                if abs(toNozX) > 4 { facingX = (toNozX >= 0) ? 1 : -1 }
                if state != .lickTreat {
                    state = .lickTreat
                    stateTime = 0
                }
            } else {
                isLickingTreat = false
                isChasing = true
                let spd = min(560, max(195, distToGoal * 3.8)) * scale
                let vBlend = 1 - exp(-12 * input.dt)
                if distToGoal > 1.0 {
                    catVx += ((dx / distToGoal) * spd - catVx) * vBlend
                    catVy += ((dy / distToGoal) * spd - catVy) * vBlend
                }
                catX = max(minX, min(maxX, catX + catVx * input.dt))
                catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * input.dt))
                targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                if abs(catVx) > 12 { facingX = (catVx >= 0) ? 1 : -1 }
                state = (hypot(catVx, catVy) > 295) ? .run : .walk
            }
        } else if crushPhase != 0 {
            catVx = 0
            catVy = 0
            crushTimer += input.dt
            panel.ignoresMouseEvents = true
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
                let flutterPhase: CGFloat = (slotIndex == 1) ? 0.55 : 0.0
                catX = max(cWork.minX + catHalfW, min(cWork.maxX - catHalfW, crushBoomX + sin(u * .pi * 2.5 + flutterPhase) * 34 * scale))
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
                    onEasterEggReward?()
                    // Pre-position to bottom-right Dock shelf during dramatic pause
                    catX = max(cWork.minX + catHalfW + 18 * scale, cWork.maxX - (slotIndex == 1 ? 153 * scale : 95 * scale))
                    catY = cWork.minY + 34 * scale
                    state = .idle
                    stateTime = 0
                }
            default:
                // Beat 4 (0 ~ 0.45s pause + 0.45 ~ 1.10s angel-halo revive pop)
                catX = max(cWork.minX + catHalfW + 18 * scale, cWork.maxX - (slotIndex == 1 ? 153 * scale : 95 * scale))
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
            carrySnapSettleTimer += input.dt
            let u = max(0, min(1, carrySnapSettleTimer / 0.12))
            let inv = 1 - u
            let ease = 1 - inv * inv * inv
            catX = carrySnapStartX + (carrySnapX - carrySnapStartX) * ease
            catY = carrySnapStartY + (carrySnapY - carrySnapStartY) * ease
            catVx = 0; catVy = 0
            carrySwing *= exp(-18 * input.dt)
            state = .falling
            if u >= 1 {
                carrySnapSettling = false
                let targetWinID = carrySnapWindowID
                carrySnapWindowID = nil
                if let winID = targetWinID {
                    let ownPid = input.ownPid
                    let primaryH = input.primaryScreenHeight
                    let visible = windowSnapshotCache.getWindows(now: input.now, ownPid: ownPid, primaryHeight: primaryH, force: true)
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
                            onEggDiscovered?("WindowMagnet")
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
            perchTravelTimer += input.dt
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
                            let ownPid = input.ownPid
                            let primaryH = input.primaryScreenHeight
                            let freshWins = windowSnapshotCache.getWindows(now: input.now, ownPid: ownPid, primaryHeight: primaryH, force: true)
                            let exitRes = windowAnchor.update(
                                dt: input.dt,
                                currentCatX: perchX,
                                scale: scale,
                                ownPid: ownPid,
                                primaryHeight: primaryH,
                                cachedWindows: freshWins,
                                snapshotCache: windowSnapshotCache,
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
            let twinFlingOffsetX: CGFloat = (sibling?.isVisible == true && sibling?.flingPhase != 0) ? (slotIndex == 1 ? -24 * scale : 18 * scale) : 0
            let cursorVisX = targetX + 10 + twinFlingOffsetX
            let cursorVisY = targetY - 12
            let minSafeDist: CGFloat = 35 * scale + 19 + 10

            switch flingPhase {
            case 1:
                // Airborne parabola in AppKit y-up (gravity is negative Y)
                catVy -= 2100 * scale * input.dt
                catVx *= exp(-0.55 * input.dt)
                catX += catVx * input.dt
                catY += catVy * input.dt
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
                flingTimer -= input.dt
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
                flingTimer -= input.dt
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
                        onEasterEggReward?()
                        onEggDiscovered?("FlingBite")
                        if soundEnabled {
                            CatSound.shared.playMeow(volumeScalar: 0.78, customWavURL: customSkin?.customMeowWavURL)
                        }
                    } else {
                        let dashSpeed = max(680, min(1180, 680 + dist * 2.4)) * scale
                        catVx = (dx / dist) * dashSpeed
                        catVy = (dy / dist) * dashSpeed
                        catX = max(fMinX, min(fMaxX, catX + catVx * input.dt))
                        catY = max(floorY, min(fMaxY, catY + catVy * input.dt))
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
                flingTimer -= input.dt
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
                flingTimer -= input.dt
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
                            panel.ignoresMouseEvents = true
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
                    catX = max(fMinX, min(fMaxX, catX + catVx * input.dt))
                    catY = max(floorY, min(fMaxY, catY + catVy * input.dt))
                    state = .walk
                }

            default:
                // Stage 6: short huff pause before returning control
                catVx = 0; catVy = 0
                state = .flingLandCrouch
                flingTimer -= input.dt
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
            headSquash *= exp(-18 * input.dt)
            if carryPhase == 1 {
                let unionVisible = unionVisibleScreensFrame(fallback: work)
                let carryWork = screenContainingOrNearest(NSPoint(x: targetX, y: targetY))?.visibleFrame ?? work
                let holdGoalX = max(unionVisible.minX + catHalfW, min(unionVisible.maxX - catHalfW, targetX))
                let holdGoalY = max(carryWork.minY + catBottom, min(carryWork.maxY - catTop, targetY - 30 * scale))
                let snapC = 1 - exp(-30 * input.dt)
                catX += (holdGoalX - catX) * snapC
                catY += (holdGoalY - catY) * snapC

                carrySwingVel += max(-15, min(15, -input.frameDx * 0.14))
                carrySwingVel += (-34 * carrySwing - 5.2 * carrySwingVel) * input.dt
                carrySwing = max(-1, min(1, carrySwing + carrySwingVel * input.dt))

                catVx = max(-380, min(380, input.frameDx / input.dt * 0.28))
                catVy = max(-220, min(120, input.frameDy / input.dt * 0.18))
                targetYawDeg = max(-24, min(24, carrySwing * -18))
                state = .carried

                // Check Cat Bed magnetic drop zone FIRST (suppresses window-ledge snap!)
                var occupiedBed = Set<Int>()
                if let sib = sibling, sib.isVisible && (sib.boxPhase == 1 || sib.boxPhase == 2 || sib.boxPhase == 3) && !sib.boxJumpExiting {
                    occupiedBed.insert(sib.boxSlotIndex)
                }
                let bedHasFreeSlot = (0..<max(1, input.boxMaxSlots)).contains(where: { !occupiedBed.contains($0) })
                let bedInRange = input.boxEnabled && input.boxVisible && bedHasFreeSlot
                    && abs(catX - input.boxCenterX) <= input.boxWidth * 0.65
                    && catY >= input.boxMinY - 24 * scale
                    && catY <= input.boxMaxY + 64 * scale

                if bedInRange != isMagnetizingToBed {
                    isMagnetizingToBed = bedInRange
                    onBedMagnetStateChanged?(self, bedInRange)
                }

                // Live magnetic window-ledge hover check (zero extra windows; suppressed when over Cat Bed)
                if bedInRange {
                    carrySnapActive = false
                    carrySnapWindowID = nil
                } else {
                    let snapFallbackWork = work
                    let snapOwnPid = input.ownPid
                    let snapPrimaryH = input.primaryScreenHeight
                    let snapCachedWins = input.cachedWindows
                    if let hit = WindowAnchorTracker.findMagneticCarryLedge(
                        catX: catX,
                        catY: catY,
                        scale: scale,
                        ownPid: snapOwnPid,
                        primaryHeight: snapPrimaryH,
                        cachedWindows: snapCachedWins,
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
                }

                if !input.leftDown {
                    if bedInRange, let assignedSlot = onBedDropRequested?(self, NSPoint(x: catX, y: catY)) {
                        let seat = seatPoint(for: input, slot: assignedSlot)
                        placeIntoBedDropArc(
                            slotIndex: assignedSlot,
                            seat: seat,
                            centerX: input.boxCenterX,
                            rimY: input.boxRimY,
                            skin: input.boxSkin,
                            quietPinned: true
                        )
                    } else if carrySnapActive, carrySnapWindowID != nil {
                        if isMagnetizingToBed {
                            isMagnetizingToBed = false
                            onBedMagnetStateChanged?(self, false)
                        }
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
                        panel.ignoresMouseEvents = true
                        state = .falling
                        stateTime = 0
                    } else {
                        if isMagnetizingToBed {
                            isMagnetizingToBed = false
                            onBedMagnetStateChanged?(self, false)
                        }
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
                        panel.ignoresMouseEvents = true
                        state = .falling; stateTime = 0
                        let dropOwnPid = input.ownPid
                        let dropPrimaryH = input.primaryScreenHeight
                        let dropFreshWins = windowSnapshotCache.getWindows(now: input.now, ownPid: dropOwnPid, primaryHeight: dropPrimaryH, force: true)
                        let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
                            x: catX,
                            y: catY,
                            work: dropWork,
                            scale: scale,
                            ownPid: dropOwnPid,
                            primaryHeight: dropPrimaryH,
                            excludeWindowID: nil,
                            cachedWindows: dropFreshWins
                        )
                        fallLandY = ly; fallSurfaceY = ly; fallLandWindowID = winID; fallLandWindowRect = winRect
                    }
                }
            } else {
                // Preserve pre-step Y for swept ledge detection so fast drops never tunnel through window tops
                let fallPrevY = catY
                catVy -= 2150 * scale * input.dt
                catVx *= exp(-1.6 * input.dt)
                catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * input.dt))
                catY += catVy * input.dt
                if catY > work.maxY - catTop {
                    catY = work.maxY - catTop
                    if catVy > 0 { catVy = 0 }
                }
                fallPeakY = max(fallPeakY, catY)
                carrySwing *= exp(-8 * input.dt)
                targetYawDeg = max(-20, min(20, catVx * 0.04))
                state = .falling

                // Re-probe every frame during free fall and bounces using fallPrevY (anti-tunneling)
                let fallOwnPid = input.ownPid
                let fallPrimaryH = input.primaryScreenHeight
                let fallCachedWins = input.cachedWindows
                let (ly, winID, winRect) = WindowAnchorTracker.findDropLedgeBelow(
                    x: catX,
                    y: fallPrevY,
                    work: work,
                    scale: scale,
                    ownPid: fallOwnPid,
                    primaryHeight: fallPrimaryH,
                    excludeWindowID: fallExcludeWindowID,
                    cachedWindows: fallCachedWins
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
                        panel.ignoresMouseEvents = true
                        if timeSinceLastKey < 1.2 && input.mouseSpeedSmooth < 60 {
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
                    let blendS = 1 - exp(-11 * input.dt)
                    catVx += ((sdx / sDist) * spd - catVx) * blendS
                    catVy += ((sdy / sDist) * spd - catVy) * blendS
                    catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * input.dt))
                    catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * input.dt))
                    targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                    if abs(catVx) > 20 { facingX = (catVx >= 0) ? 1 : -1 }
                }
            } else {
                shooSitTimer += input.dt
                let snap = 1 - exp(-14 * input.dt)
                catX += (shooX - catX) * snap
                catY += (shooY - catY) * snap
                catVx = 0; catVy = 0
                targetYawDeg = -22

                if isCursorInPetZone(targetX, targetY) && input.moveDelta > 1.1 && input.moveDelta < 75 * scale && shooCooldown <= 0 {
                    petRubAccum += input.moveDelta
                    if petRubAccum >= 46 * scale {
                        recallFromCorner(withPurr: true)
                    }
                } else {
                    petRubAccum = max(0, petRubAccum - input.dt * 110 * scale)
                }
            }
        } else if selfPlayMode {
            let onSelfCat = isCursorInPetZone(targetX, targetY)
            if onSelfCat && input.moveDelta > 0.6 {
                headSquash = min(1.0, headSquash + input.dt * 3.8)
            } else {
                headSquash = max(0, headSquash - input.dt * 2.8)
            }

            // Explicit recall only: passing cursor nearby never breaks solo standby.
            // User can click the cat, rub gently directly on the cat to coax it back, or use menu/settings.
            if landPauseTimer <= 0 && onSelfCat && input.moveDelta > 1.1 && input.moveDelta < 75 * scale && !input.leftDown {
                selfPlayWakeAccum += input.moveDelta
                if selfPlayWakeAccum >= 46 * scale {
                    exitSelfPlayMode(withMeow: true)
                }
            } else {
                selfPlayWakeAccum = max(0, selfPlayWakeAccum - input.dt * 110 * scale)
            }

            if selfPlayMode {
                let ySnap = 1 - exp(-10 * input.dt)
                if anchorHopY > 0 {
                    catY = selfPlayHomeY + anchorHopY
                } else {
                    catY += (selfPlayHomeY - catY) * ySnap
                }
                if !onSelfCat {
                    selfPlayActElapsed += input.dt
                    selfPlayActTimer -= input.dt
                }
                if selfPlayAct == 2 {
                    let dxW = selfPlayWalkX - catX
                    if abs(dxW) > 6 * scale {
                        let spd = min(155 * scale, 65 * scale + abs(dxW) * 1.1)
                        let desiredVx: CGFloat = (dxW >= 0 ? 1 : -1) * spd
                        catVx += (desiredVx - catVx) * (1 - exp(-10 * input.dt))
                        catVy = 0
                        catX = max(selfPlayMinX, min(selfPlayMaxX, catX + catVx * input.dt))
                        if windowAnchor.hasAnchor { windowAnchor.syncOffsetFromCatX(catX) }
                        targetYawDeg = (catVx >= 0) ? 88 : -88
                        facingX = (catVx >= 0) ? 1 : -1
                    } else {
                        catVx *= exp(-16 * input.dt)
                        if abs(catVx) < 4 { catVx = 0 }
                        catVy = 0
                        targetYawDeg = selfPlayYawDeg
                    }
                } else {
                    catVx *= exp(-14 * input.dt)
                    if abs(catVx) < 4 { catVx = 0 }
                    catVy = 0
                    targetYawDeg = selfPlayYawDeg
                }
                if selfPlayActTimer <= 0 {
                    pickNextSelfPlayAct()
                }
            }
        } else if pouncePhase != 0 {
            pounceTimer += input.dt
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
                let aIme = 1 - exp(-11 * input.dt)
                let step = min(iDist * aIme, 420 * scale * input.dt)
                catX += (idx / iDist) * step
                catY += (idy / iDist) * step
            }
            catVx *= exp(-14 * input.dt)
            catVy *= exp(-14 * input.dt)
            if abs(catVx) < 4 { catVx = 0 }
            if abs(catVy) < 4 { catVy = 0 }
            if let caret = input.caretTracker.tryGetCaret() {
                targetYawDeg = max(-24, min(24, (caret.x - catX) * 0.25))
            } else {
                targetYawDeg = 12
            }
        } else if isWatchingCarriedSibling, let sib = sibling {
            // Politely step back from the dangling sibling & cursor, sit down, tilt head and gaze upward!
            let sideSign: CGFloat
            let distFromMouseLeft = input.mouse.x - work.minX
            let distFromMouseRight = work.maxX - input.mouse.x
            if catX < input.mouse.x - 10 { sideSign = -1 }
            else if catX > input.mouse.x + 10 { sideSign = 1 }
            else { sideSign = (slotIndex == 0 ? -1 : 1) }
            let effSide: CGFloat
            if sideSign < 0 && distFromMouseLeft < 86 * scale + catHalfW && distFromMouseRight > distFromMouseLeft { effSide = 1 }
            else if sideSign > 0 && distFromMouseRight < 86 * scale + catHalfW && distFromMouseLeft > distFromMouseRight { effSide = -1 }
            else { effSide = sideSign }
            let safeOffsetX = max(84 * scale, 76 * scale)
            let watchX = max(work.minX + catHalfW, min(work.maxX - catHalfW, input.mouse.x + effSide * safeOffsetX))
            let watchY = max(work.minY + catBottom, min(work.maxY - catTop, min(sib.catY - 90 * scale, input.mouse.y - 72 * scale)))
            let wx = watchX - catX
            let wy = watchY - catY
            let wDist = hypot(wx, wy)
            isChasing = false
            settlingCircle = false
            chasePendingTime = 0
            pounceTeaseAccum = 0
            if wDist > 12 * scale {
                let spd = min(320 * scale, 120 * scale + wDist * 2.2)
                let blendW = 1 - exp(-9.5 * input.dt)
                catVx += ((wx / wDist) * spd - catVx) * blendW
                catVy += ((wy / wDist) * spd - catVy) * blendW
                catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * input.dt))
                catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * input.dt))
                targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                if abs(catVx) > 18 { facingX = (catVx >= 0) ? 1 : -1 }
            } else {
                let brake = exp(-14 * input.dt)
                catVx *= brake; catVy *= brake
                if catVx * catVx + catVy * catVy < 16 { catVx = 0; catVy = 0 }
                let toSibX = sib.catX - catX
                targetYawDeg = max(-26, min(26, (toSibX / max(60 * scale, 1)) * 22))
                if abs(toSibX) > 16 * scale { facingX = (toSibX >= 0) ? 1 : -1 }
            }
        } else if welcomePhase != 0 {
            if !isVisible || treatActive || laserActive || crushPhase != 0 || flingPhase != 0 || carryPhase != 0 {
                cancelWelcomeBack()
            } else {
                isChasing = false
                settlingCircle = false
                welcomeTargetMouseX = input.mouse.x
                welcomeTargetMouseY = input.mouse.y
                if welcomePhase == 1 {
                    catVx = 0; catVy = 0
                    welcomeTimer -= dt
                    if welcomeTimer <= 0 {
                        welcomePhase = 2
                        welcomeTimer = 2.2
                        state = .run
                        stateTime = 0
                    }
                } else if welcomePhase == 2 {
                    welcomeTimer -= dt
                    let dxM = welcomeTargetMouseX - catX
                    let dyM = welcomeTargetMouseY - catY
                    let dM = hypot(dxM, dyM)
                    let stopDist = 115.0 * scale
                    if dM <= stopDist + 14 * scale || welcomeTimer <= 0 {
                        catVx = 0; catVy = 0
                        welcomePhase = 3
                        welcomeTimer = 1.35
                        targetYawDeg = max(-42, min(42, (dxM / max(60 * scale, 1)) * 32))
                        facingX = (dxM >= 0) ? 1 : -1
                        triggerSlowBlink(withHeart: true)
                        state = .sit
                        stateTime = 0
                    } else {
                        let gx = welcomeTargetMouseX - (dxM / max(1, dM)) * stopDist
                        let gy = welcomeTargetMouseY - (dyM / max(1, dM)) * stopDist
                        let vx = gx - catX
                        let vy = gy - catY
                        let gd = hypot(vx, vy)
                        if gd > 6 {
                            let spd = min(310 * scale, 130 * scale + gd * 2.2)
                            let blend = 1 - exp(-10 * dt)
                            catVx += ((vx / gd) * spd - catVx) * blend
                            catVy += ((vy / gd) * spd - catVy) * blend
                            catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                            catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * dt))
                            targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                            if abs(catVx) > 12 { facingX = (catVx >= 0) ? 1 : -1 }
                        }
                    }
                } else {
                    catVx *= exp(-14 * dt)
                    catVy *= exp(-14 * dt)
                    let dxM = welcomeTargetMouseX - catX
                    targetYawDeg = max(-42, min(42, (dxM / max(60 * scale, 1)) * 32))
                    welcomeTimer -= dt
                    if welcomeTimer <= 0 {
                        cancelWelcomeBack()
                    }
                }
            }
        } else if peekPhase != 0 {
            panel.ignoresMouseEvents = true
            let pWork = (peekWorkArea.width > 10) ? peekWorkArea : work
            let edgeX = (peekSide < 0) ? pWork.minX : pWork.maxX
            let leanDeg: CGFloat = (peekSide < 0) ? -82.0 : 82.0
            let safeMinY = pWork.minY + 0.30 * pWork.height
            let safeMaxY = max(safeMinY, pWork.minY + 0.68 * pWork.height)

            func portalEaseOutBack(_ x: CGFloat) -> CGFloat {
                let c1: CGFloat = 1.70158
                let c3 = c1 + 1.0
                let d = max(0, min(1, x)) - 1.0
                return 1.0 + c3 * d * d * d + c1 * d * d
            }

            func pickPeekReturnSpot() -> NSPoint {
                let padX = 72.0 * scale
                let minX = pWork.minX + padX
                let maxX = max(minX, pWork.maxX - padX)
                let retY = pWork.minY + 38.0 * scale
                var rx = edgeX - peekSide * CGFloat.random(in: 94.0...176.0) * scale
                if input.boxEnabled && input.boxVisible {
                    let avoidHalf = max(68.0 * scale, input.boxWidth * 0.5 + 68.0 * scale)
                    if abs(rx - input.boxCenterX) < avoidHalf {
                        let leftOpt = input.boxCenterX - avoidHalf
                        let rightOpt = input.boxCenterX + avoidHalf
                        if leftOpt >= minX && rightOpt <= maxX {
                            rx = (abs(leftOpt - rx) <= abs(rightOpt - rx)) ? leftOpt : rightOpt
                        } else if leftOpt >= minX {
                            rx = leftOpt
                        } else if rightOpt <= maxX {
                            rx = rightOpt
                        }
                    }
                }
                return NSPoint(x: max(minX, min(maxX, rx)), y: retY)
            }

            peekTimer += dt
            if peekPhase == 1 {
                // In-place spatial portal dive-in (0.00..0.38s), brief hidden pause (0.38..0.48s)
                catX = peekStartX
                catY = peekStartY
                peekCanvasRotDeg = 0
                targetYawDeg = 0
                peekPortalActive = true
                if peekTimer < 0.38 {
                    let diveU = min(1.0, peekTimer / 0.38)
                    if diveU < 0.22 {
                        peekPortalOpen = max(0, portalEaseOutBack(diveU / 0.22))
                        peekPortalCatSink = 0
                        peekPortalCatVisible = true
                        state = .pounceCrouch
                    } else if diveU < 0.80 {
                        let sinkP = (diveU - 0.22) / 0.58
                        let sinkEase = sinkP * sinkP * (2.2 - 1.2 * sinkP)
                        peekPortalOpen = 1.0
                        peekPortalCatSink = sinkEase * 76.0 * scale
                        peekPortalCatVisible = true
                        state = .pounceLeap
                    } else {
                        let closeP = (diveU - 0.80) / 0.20
                        peekPortalOpen = max(0, 1.0 - closeP * closeP)
                        peekPortalCatSink = 76.0 * scale
                        peekPortalCatVisible = false
                        state = .pounceLeap
                    }
                } else if peekTimer < peekDuration {
                    peekPortalOpen = 0
                    peekPortalCatSink = 76.0 * scale
                    peekPortalCatVisible = false
                } else {
                    // Instantly pop to screen edge and begin gentle peek-out
                    peekPortalActive = false
                    peekPortalOpen = 0
                    peekPortalCatSink = 0
                    peekPortalCatVisible = true
                    peekPhase = 2
                    peekTimer = 0
                    peekDuration = CGFloat.random(in: 3.5...6.0)
                    peekStartX = edgeX + peekSide * (46.0 * scale)
                    peekTargetX = edgeX - peekSide * (6.0 * scale)
                    catX = peekStartX
                    catY = peekAnchorY
                    facingX = (peekSide < 0) ? -1 : 1
                    targetYawDeg = (peekSide < 0) ? -65 : 65
                    state = .sit
                    stateTime = 0
                }
            } else if peekPhase == 2 {
                let popU = min(1.0, peekTimer / 0.28)
                let ease = 1 - pow(1 - popU, 3)
                catX = peekStartX + (peekTargetX - peekStartX) * ease
                catY = peekAnchorY
                peekCanvasRotDeg = leanDeg
                let distCursor = hypot(input.mouse.x - catX, input.mouse.y - catY)
                if distCursor <= 145.0 * scale {
                    peekWasCaught = true
                    onEggDiscovered?("EdgePeekaboo")
                    peekPhase = 3
                    peekTimer = 0
                    peekDuration = 0.22
                    peekStartX = catX
                    peekTargetX = edgeX + peekSide * (62.0 * scale)
                } else if peekTimer >= peekDuration {
                    peekWasCaught = false
                    peekPhase = 3
                    peekTimer = 0
                    peekDuration = 0.28
                    peekStartX = catX
                    peekTargetX = edgeX + peekSide * (62.0 * scale)
                }
            } else if peekPhase == 3 {
                if peekTimer <= peekDuration {
                    let u = min(1.0, peekTimer / max(0.01, peekDuration))
                    catX = peekStartX + (peekTargetX - peekStartX) * (u * u)
                    peekCanvasRotDeg = leanDeg
                } else if peekWasCaught {
                    if peekTimer >= (peekDuration + 0.70) {
                        let shiftSign: CGFloat = (peekAnchorY + 55.0 * scale <= safeMaxY) ? 1.0 : -1.0
                        peekAnchorY = max(safeMinY, min(safeMaxY, peekAnchorY + shiftSign * 55.0 * scale))
                        catY = peekAnchorY
                        peekPhase = 4
                        peekTimer = 0
                        peekDuration = 1.0
                        peekStartX = edgeX + peekSide * (62.0 * scale)
                        peekTargetX = edgeX + peekSide * (14.0 * scale)
                    }
                } else {
                    let ret = pickPeekReturnSpot()
                    peekPhase = 5
                    peekTimer = 0
                    peekDuration = 0.38
                    peekTargetX = ret.x
                    peekTargetY = ret.y
                    catX = ret.x
                    catY = ret.y
                    peekCanvasRotDeg = 0
                    peekPortalActive = true
                    peekPortalOpen = 0
                    peekPortalCatSink = 76.0 * scale
                    peekPortalCatVisible = false
                    targetYawDeg = (peekSide < 0) ? 28 : -28
                    state = .wakeUp
                    stateTime = 0
                }
            } else if peekPhase == 4 {
                if peekTimer < peekDuration - 0.20 {
                    let inU = min(1.0, peekTimer / 0.20)
                    let ease = 1 - pow(1 - inU, 3)
                    catX = peekStartX + (peekTargetX - peekStartX) * ease
                } else {
                    let outU = min(1.0, (peekTimer - (peekDuration - 0.20)) / 0.20)
                    catX = peekTargetX + (peekStartX - peekTargetX) * (outU * outU)
                }
                peekCanvasRotDeg = leanDeg
                if peekTimer >= peekDuration {
                    let ret = pickPeekReturnSpot()
                    peekPhase = 5
                    peekTimer = 0
                    peekDuration = 0.38
                    peekTargetX = ret.x
                    peekTargetY = ret.y
                    catX = ret.x
                    catY = ret.y
                    peekCanvasRotDeg = 0
                    peekPortalActive = true
                    peekPortalOpen = 0
                    peekPortalCatSink = 76.0 * scale
                    peekPortalCatVisible = false
                    targetYawDeg = (peekSide < 0) ? 28 : -28
                    state = .wakeUp
                    stateTime = 0
                }
            } else {
                // Phase 5: Pop out cleanly from a spatial cat portal on the bottom bar safe spot (~0.38s)
                catX = peekTargetX
                catY = peekTargetY
                peekCanvasRotDeg = 0
                peekPortalActive = true
                let u = min(1.0, peekTimer / max(0.01, peekDuration))
                if u < 0.20 {
                    peekPortalOpen = max(0, portalEaseOutBack(u / 0.20))
                    peekPortalCatSink = 76.0 * scale
                    peekPortalCatVisible = false
                    state = .wakeUp
                } else if u < 0.78 {
                    let riseP = (u - 0.20) / 0.58
                    let riseEase = portalEaseOutBack(riseP)
                    peekPortalOpen = 1.0
                    peekPortalCatSink = max(-10.0 * scale, (1.0 - riseEase) * 76.0 * scale)
                    peekPortalCatVisible = true
                    state = (riseP < 0.65) ? .pounceLeap : .wakeUp
                } else {
                    let closeP = (u - 0.78) / 0.22
                    if peekPortalCatSink > 0.1 {
                        landSquash = max(landSquash, 0.35)
                    }
                    peekPortalOpen = max(0, 1.0 - closeP * closeP)
                    peekPortalCatSink = 0
                    peekPortalCatVisible = true
                    state = .sit
                }
                if u >= 1.0 {
                    landSquash = max(landSquash, 0.30)
                    cancelPeekaboo(snapInside: true)
                }
            }
        } else if boxPhase != 0 {
            if !input.boxEnabled || !input.boxVisible {
                exitBox(hop: false)
            } else {
                if boxSlotIndex >= input.boxMaxSlots {
                    let sibTakesSlot0 = (sibling?.isVisible == true && (sibling?.boxPhase == 1 || sibling?.boxPhase == 2 || sibling?.boxPhase == 3) && sibling?.boxSlotIndex == 0)
                    if input.boxMaxSlots == 1 && !sibTakesSlot0 {
                        boxSlotIndex = 0
                    } else {
                        exitBox(hop: false)
                        return
                    }
                }
                let targetSeat = seatPoint(for: input, slot: boxSlotIndex)
                boxLastCenterX = input.boxCenterX
                boxLastSeatY = targetSeat.y
                boxLastRimY = input.boxRimY
                boxLastGroundY = input.boxMinY
                boxLastSkin = input.boxSkin
                if boxPhase == 1 {
                    if !boxInJumpArc {
                        let gx = targetSeat.x
                        let gy = (input.boxSkin == .catTree && boxSlotIndex == 0) ? (input.boxRimY + 34.0 * scale) : (input.boxRimY + 12.0 * scale)
                        let dxB = gx - catX
                        let dyB = gy - catY
                        let dB = hypot(dxB, dyB)
                        if dB <= 18.0 * scale {
                            boxInJumpArc = true
                            boxJumpExiting = false
                            boxJumpTimer = 0
                            boxJumpDuration = 0.36
                            boxJumpStartX = catX
                            boxJumpStartY = catY
                            boxJumpEndX = targetSeat.x
                            boxJumpEndY = targetSeat.y
                            boxJumpArcLift = 0
                            state = .pounceLeap
                            stateTime = 0
                        } else {
                            let spd = min(185 * scale, 95 * scale + dB * 1.4)
                            let blend = 1 - exp(-9.5 * dt)
                            catVx += ((dxB / dB) * spd - catVx) * blend
                            catVy += ((dyB / dB) * spd - catVy) * blend
                            catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * dt))
                            catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * dt))
                            targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                            if abs(catVx) > 12 { facingX = (catVx >= 0) ? 1 : -1 }
                        }
                    } else {
                        boxJumpTimer += dt
                        let u = min(1.0, boxJumpTimer / max(0.01, boxJumpDuration))
                        let ease = 1 - pow(1 - u, 2.4)
                        if !boxJumpExiting {
                            boxJumpEndX = targetSeat.x
                            boxJumpEndY = targetSeat.y
                        }
                        catX = boxJumpStartX + (boxJumpEndX - boxJumpStartX) * ease
                        catY = boxJumpStartY + (boxJumpEndY - boxJumpStartY) * ease
                        let liftH: CGFloat = boxJumpExiting ? 34.0 : (bedPinnedQuiet ? 18.0 : 38.0)
                        boxJumpArcLift = sin(u * .pi) * liftH * scale
                        if u >= 1.0 {
                            boxInJumpArc = false
                            boxJumpArcLift = 0
                            catVx = 0; catVy = 0
                            if boxJumpExiting {
                                boxJumpExiting = false
                                boxPhase = 0
                                boxSlotIndex = 0
                                bedPinnedQuiet = false
                                landSquash = 0.45
                                onBoxPhaseChanged?(self)
                                state = .idle
                                stateTime = 0
                            } else {
                                boxSitTimer = 0
                                boxStayBudget = CGFloat.random(in: 24.0...48.0)
                                boxMouseShakeAccum = 0
                                if !bedPinnedQuiet && input.boxMaxSlots == 1, let sib = sibling, sib.isVisible && sib.boxPhase == 2 && !sib.hasBoxMate {
                                    if sib.bedPinnedQuiet {
                                        // Never squeeze or eject a manually quiet-pinned cat
                                        exitBox(hop: true)
                                        return
                                    }
                                    boxPhase = 3
                                    boxSqueezeTimer = 0.85
                                    boxSlotOffsetX = (slotIndex == 0 ? -10 : 10) * scale
                                    onBoxSqueezeTriggered?()
                                } else {
                                    boxPhase = 2
                                    boxSlotOffsetX = targetSeat.x - input.boxCenterX
                                }
                                targetYawDeg = (input.mouse.x >= targetSeat.x) ? 24 : -24
                                onBoxPhaseChanged?(self)
                                state = .windowPeek
                                stateTime = 5.0
                            }
                        }
                    }
                } else {
                    catVx = 0; catVy = 0
                    catX = targetSeat.x
                    catY = targetSeat.y
                    boxSitTimer += dt
                    if boxPhase == 3 {
                        boxSqueezeTimer -= dt
                        if boxSqueezeTimer <= 0 {
                            if let sib = sibling, sib.isVisible && sib.isInBox {
                                if sib.bedPinnedQuiet {
                                    // Never eject a manually quiet-pinned cat
                                    exitBox(hop: true)
                                } else if CGFloat.random(in: 0...1) < 0.70 {
                                    let myOff: CGFloat = (slotIndex == 0 ? -18.0 : 18.0) * scale
                                    let sibOff: CGFloat = (sib.slotIndex == 0 ? -18.0 : 18.0) * scale
                                    boxPhase = 2
                                    boxSlotOffsetX = myOff
                                    sib.setBoxMateOffsetX(sibOff)
                                    onBoxPhaseChanged?(self)
                                } else {
                                    boxPhase = 2
                                    boxSlotOffsetX = 0
                                    sib.ejectFromBoxConfused(awayFrom: input.boxCenterX)
                                    onBoxPhaseChanged?(self)
                                }
                            } else {
                                boxPhase = 2
                                boxSlotOffsetX = 0
                                onBoxPhaseChanged?(self)
                            }
                        }
                    } else if !bedPinnedQuiet {
                        let nearBoxDist = hypot(input.mouse.x - targetSeat.x, input.mouse.y - input.boxRimY)
                        if nearBoxDist < 130 * scale && input.moveDelta > 6.5 {
                            boxMouseShakeAccum += min(0.28, input.moveDelta * 0.012)
                        } else {
                            boxMouseShakeAccum = max(0, boxMouseShakeAccum - dt * 0.55)
                        }
                        if boxMouseShakeAccum >= 1.0 || boxSitTimer >= boxStayBudget {
                            exitBox(hop: true)
                        }
                    }
                }
            }
        } else if socialSkitKind != 0 {
            if !isGroundFree || isExhausted {
                clearSocialSkit()
            } else {
                socialSkitElapsed += input.dt
                socialSkitTimer -= input.dt
                isChasing = false
                settlingCircle = false
                chasePendingTime = 0
                pounceTeaseAccum = 0

                let toLookX = socialSkitLookX - catX
                let toLookY = socialSkitLookY - (catY + 2 * scale)
                let lookYaw: CGFloat = (hypot(toLookX, toLookY) > 4) ? max(-62, min(62, (toLookX / max(52 * scale, 1)) * 52)) : targetYawDeg

                if socialSkitKind == 1 {
                    // Cuddle Nuzzle: softly glide side-by-side and purr together
                    let gx = socialSkitGoalX - catX
                    let gy = socialSkitGoalY - catY
                    let gDist = hypot(gx, gy)
                    if gDist > 5 * scale && !socialSkitDidAct {
                        let spd = min(135 * scale, 58 * scale + gDist * 1.9)
                        let blend = 1 - exp(-9.5 * input.dt)
                        catVx += ((gx / gDist) * spd - catVx) * blend
                        catVy += ((gy / gDist) * spd - catVy) * blend
                        catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * input.dt))
                        catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * input.dt))
                        targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                        if abs(catVx) > 12 { facingX = (catVx >= 0) ? 1 : -1 }
                        if socialSkitElapsed > 0.75 { socialSkitDidAct = true }
                    } else {
                        let brake = exp(-14 * input.dt)
                        catVx *= brake; catVy *= brake
                        if catVx * catVx + catVy * catVy < 16 { catVx = 0; catVy = 0 }
                        targetYawDeg = lookYaw
                        if abs(toLookX) > 6 { facingX = (toLookX >= 0) ? 1 : -1 }
                        if !socialSkitDidAct {
                            socialSkitDidAct = true
                            socialSkitOwnsOverride = true
                            triggerState(.purr, duration: max(0.8, socialSkitTimer))
                        }
                    }
                    if socialSkitTimer <= 0 {
                        clearSocialSkit()
                    }
                } else if socialSkitKind == 2 {
                    // Playful Tap: initiator steps up and gently bats; sibling replies 0.22s later
                    if socialSkitIsInitiator {
                        let gx = socialSkitGoalX - catX
                        let gy = socialSkitGoalY - catY
                        let gDist = hypot(gx, gy)
                        if gDist > 7 * scale && !socialSkitDidAct && socialSkitElapsed < 0.45 {
                            let spd = min(195 * scale, 85 * scale + gDist * 2.4)
                            let blend = 1 - exp(-11 * input.dt)
                            catVx += ((gx / gDist) * spd - catVx) * blend
                            catVy += ((gy / gDist) * spd - catVy) * blend
                            catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * input.dt))
                            catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * input.dt))
                            targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                            if abs(catVx) > 12 { facingX = (catVx >= 0) ? 1 : -1 }
                        } else {
                            let brake = exp(-14 * input.dt)
                            catVx *= brake; catVy *= brake
                            if catVx * catVx + catVy * catVy < 16 { catVx = 0; catVy = 0 }
                            targetYawDeg = lookYaw
                            if abs(toLookX) > 6 { facingX = (toLookX >= 0) ? 1 : -1 }
                            if !socialSkitDidAct {
                                socialSkitDidAct = true
                                socialSkitOwnsOverride = true
                                triggerState((toLookX >= 0) ? .leftPaw : .rightPaw, duration: 0.48)
                            }
                        }
                    } else {
                        let brake = exp(-14 * input.dt)
                        catVx *= brake; catVy *= brake
                        if catVx * catVx + catVy * catVy < 16 { catVx = 0; catVy = 0 }
                        targetYawDeg = lookYaw
                        if abs(toLookX) > 6 { facingX = (toLookX >= 0) ? 1 : -1 }
                        if !socialSkitDidAct && socialSkitElapsed >= socialSkitDelay {
                            socialSkitDidAct = true
                            socialSkitOwnsOverride = true
                            triggerState((toLookX >= 0) ? .leftPaw : .rightPaw, duration: 0.44)
                        }
                    }
                    if socialSkitTimer <= 0 {
                        clearSocialSkit()
                    }
                } else {
                    // Cuddle Nap: stroll calmly beside sleeping sibling and curl up to sleep
                    let gx = socialSkitGoalX - catX
                    let gy = socialSkitGoalY - catY
                    let gDist = hypot(gx, gy)
                    if gDist > 8 * scale && socialSkitTimer > 0 {
                        let spd = min(145 * scale, 60 * scale + gDist * 1.4)
                        let blend = 1 - exp(-9.0 * input.dt)
                        catVx += ((gx / gDist) * spd - catVx) * blend
                        catVy += ((gy / gDist) * spd - catVy) * blend
                        catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * input.dt))
                        catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * input.dt))
                        targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                        if abs(catVx) > 12 { facingX = (catVx >= 0) ? 1 : -1 }
                    } else {
                        catVx = 0; catVy = 0
                        targetYawDeg = max(-24, min(24, (toLookX / max(50 * scale, 1)) * 20))
                        idleSeconds = max(idleSeconds, floorNapBudget + 0.1)
                        state = .lieDown
                        stateTime = 0
                        clearSocialSkit()
                    }
                }
            }
        } else if clipApproachActive && clipCarryTimer > 0 && isGroundFree {
            // Brisk happy trot to safe spot near cursor while carrying the origami copy parcel
            let dxC = clipApproachTargetX - catX
            let dyC = clipApproachTargetY - catY
            let distC = hypot(dxC, dyC)
            if distC <= 14.0 * scale {
                clipApproachActive = false
                catVx = 0
                catVy = 0
                catSpeedSmooth = 0
                let ldx = input.mouse.x - catX
                if abs(ldx) > 8 {
                    facingX = (ldx >= 0) ? 1 : -1
                    targetYawDeg = (ldx >= 0) ? 28 : -28
                }
            } else {
                let speed = min(410.0 * scale, max(195.0 * scale, distC * 3.8))
                let ux = dxC / max(distC, 0.001)
                let uy = dyC / max(distC, 0.001)
                catVx = ux * speed
                catVy = uy * speed
                catX += catVx * dt
                catY += catVy * dt
                catSpeedSmooth = speed
                if abs(catVx) > 8 {
                    facingX = (catVx >= 0) ? 1 : -1
                }
                targetYawDeg = atan2(catVx, -catVy) * 180.0 / .pi
                walkPhase += Float(dt) * Float(min(18.0, max(8.0, speed / max(24.0 * scale, 1.0))))
                idleSeconds = 0
            }
        } else {
            // === YARN-BALL PLAY PHYSICS (Treat mouse pointer as a yarn ball!) ===
            // Cursor visual center (macOS y-up: tip is top-left, arrow extends right and down -> +10, -12)
            let pairSide: CGFloat = (slotIndex == 0) ? -1 : 1
            let pairBiasX: CGFloat = hasActiveGroundSibling ? (pairSide * 29 * scale) : 0
            let cursorVisX = targetX + 10 + pairBiasX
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
                : max(minSafeDist, (input.leftDown && input.dragAccumDist > 12) ? (56 * scale) : (basePlayRadius * scale))
            let startChaseDist: CGFloat = (followMode == .instantLock)
                ? (minSafeDist + 14)
                : ((followMode == .snappy) ? (playRadius + 28 * scale) : (playRadius + chaseBuffer * scale))
            let stopChaseDist: CGFloat = (followMode == .instantLock) ? (minSafeDist + 6) : (playRadius + 10 * scale)
            let petZone: CGFloat = 24 * scale + 14
            let pounceMin: CGFloat = 95 * scale
            let pounceMax: CGFloat = 580 * scale

            let inPounceRing = !isExhausted && (!isChasing || (followMode == .instantLock && chaseRunTime < 0.55)) && skidPhase == 0 && perchPhase == 0 && pounceCooldown <= 0
                && moodIgnoreTimer <= 0 && !(input.leftDown && input.dragAccumDist > 12) && overrideDuration <= 0
                && state != .sleep && state != .lieDown && state != .spinAndFall
                && distToMouse >= pounceMin && distToMouse <= pounceMax
            var activePounceTease = false
            if inPounceRing && input.moveDelta > 1.2 && input.mouseSpeedSmooth < 1250 {
                pounceTeaseAccum += input.dt
                let revDot = input.frameDx * lastTeaseDx + input.frameDy * lastTeaseDy
                if revDot < -2.0 { pounceTeaseAccum += 0.24 }
                lastTeaseDx = input.frameDx; lastTeaseDy = input.frameDy
                activePounceTease = (pounceTeaseAccum > 0.16)
                let pounceNeed: CGFloat = (personality == .chaotic) ? 0.42
                                        : (personality == .curious) ? 0.62
                                        : (personality == .clingy) ? 0.78
                                        : (personality == .aloof) ? 1.25 : 1.65
                if pounceTeaseAccum >= pounceNeed {
                    beginPounceCrouch(forcedDemo: false)
                }
            } else if inPounceRing && pounceTeaseAccum > 0 {
                pounceTeaseAccum = max(0, pounceTeaseAccum - input.dt * 0.65)
            } else {
                pounceTeaseAccum = max(0, pounceTeaseAccum - input.dt * 1.6)
            }

            if input.mouseSpeedSmooth > 760 {
                fastFlickCooldown = (personality == .clingy || personality == .chaotic) ? 0.08 : 0.42
                mouseCalmTime = 0
            } else {
                if fastFlickCooldown > 0 { fastFlickCooldown = max(0, fastFlickCooldown - input.dt) }
                if input.mouseSpeedSmooth < 340 { mouseCalmTime = min(3.0, mouseCalmTime + input.dt) }
                else { mouseCalmTime = 0 }
            }

            let restingOrSleeping = (perchPhase != 0 || state == .sleep || state == .lieDown)
            if restingOrSleeping || skidPhase != 0 {
                isChasing = false
                chasePendingTime = 0
            } else if followMode == .instantLock && !activePounceTease && input.mouseSpeedSmooth > 18 && distToMouse > minSafeDist + 2 {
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
                    chasePendingTime += input.dt
                    if followMode == .snappy || chasePendingTime >= 0.08 {
                        isChasing = true
                    }
                } else if !isChasing {
                    let isDraggingNow = (input.leftDown && input.dragAccumDist > 12)
                    let curiousFarOverride = (personality == .curious && distToMouse > 380 * scale)
                    if moodIgnoreTimer <= 0 || isDraggingNow || curiousFarOverride {
                        chasePendingTime += input.dt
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
                            || (fastFlickCooldown <= 0 && input.mouseSpeedSmooth < 620 && chasePendingTime >= gentleLureWait)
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
                if followMode != .instantLock || input.mouseSpeedSmooth <= 35 {
                    isChasing = false
                    chasePendingTime = 0
                }
            } else if !isChasing {
                chasePendingTime = max(0, chasePendingTime - input.dt * 2.5)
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
            if cursorOnCat && !isBusyMoving && state != .spinAndFall && state != .meow {
                petHoverTime += input.dt
                if !(personality == .aloof && aloofRejectPet) {
                    targetHeadSquash = (input.moveDelta > 1.0 && input.moveDelta < 45 * scale) ? 0.95 : 0.48
                }
                if input.moveDelta > 1.1 && input.moveDelta < 45 * scale {
                    sustainedTypingTimer = 0
                    petRubAccum += input.moveDelta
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
                            onPetPurrReward?()
                            if soundEnabled && petSoundCooldown <= 0 {
                                CatSound.shared.playPurr()
                                petSoundCooldown = 1.8
                            }
                        }
                    }
                } else {
                    petRubAccum = max(0, petRubAccum - input.dt * 80 * scale)
                }
            } else {
                petHoverTime = max(0, petHoverTime - input.dt * 2.5)
                petRubAccum = max(0, petRubAccum - input.dt * 140 * scale)
            }
            let sqBlend = 1 - exp(-(targetHeadSquash > headSquash ? 18 : 12) * input.dt)
            headSquash += (targetHeadSquash - headSquash) * sqBlend
            if headSquash < 0.005 { headSquash = 0 }

            let teaseThreshold: CGFloat = (personality == .chaotic) ? 0.35 : (personality == .curious) ? 0.48 : (personality == .clingy) ? 0.55 : 99
            let inCloseBatZone = (distToMouse > petZone) && (distToMouse <= max(pounceMin, startChaseDist + 16 * scale))
            if pouncePhase == 0 && skidPhase == 0 && !isExhausted && !isChasing && !cursorOnCat && input.moveDelta > 1.2 && inCloseBatZone && overrideDuration <= 0
                && state != .sleep && state != .lieDown {
                teaseTimer += input.dt
                if input.frameDx * lastTeaseDx + input.frameDy * lastTeaseDy < -2.0 { teaseTimer += 0.22 }
                if !inPounceRing { lastTeaseDx = input.frameDx; lastTeaseDy = input.frameDy }
                if teaseTimer > teaseThreshold {
                    teaseTimer = 0
                    startPlayfulBatLunge(8.5 * scale)
                    triggerState((targetX >= catX) ? .leftPaw : .rightPaw, duration: 0.52)
                }
            } else {
                teaseTimer = max(0, teaseTimer - input.dt * 1.5)
            }

            if personality == .chaotic && !isExhausted && !isChasing && !cursorOnCat && perchPhase == 0
                && typingGazeTimer <= 0 && !imeAvoidActive && overrideDuration <= 0 && idleSeconds >= 4.5 {
                zoomiesCooldown -= input.dt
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
                awakeSessionTimer += input.dt
            }
            if perchTeaseWake > 0 && input.moveDelta <= 2.0 {
                perchTeaseWake = max(0, perchTeaseWake - input.dt * 0.45)
            }

            let idleReadyForRest = (idleSeconds >= perchIdleBudget)
            var playBudgetDone = (awakeSessionTimer >= awakePlayBudget && !isChasing && pouncePhase == 0 && distToMouse > 95 * scale)
            if playBudgetDone && (globalTime - lastCursorNearTime) < 3.5 && personality != .aloof {
                awakePlayBudget += rollRange(8, 16)
                playBudgetDone = false
            }
            let readyForRest = idleReadyForRest || playBudgetDone
            // Natural curious/sleepy urge to hop into the Cat Bed (picks free slot if Double layout!)
            var occupiedSlotsNow = Set<Int>()
            if let sib = sibling, sib.isVisible && (sib.boxPhase == 1 || sib.boxPhase == 2 || sib.boxPhase == 3) && !sib.boxJumpExiting {
                occupiedSlotsNow.insert(sib.boxSlotIndex)
            }
            let freeBedSlot: Int? = (0..<max(1, input.boxMaxSlots)).first(where: { !occupiedSlotsNow.contains($0) })
            let siblingInBox = (sibling?.isVisible == true && sibling?.boxPhase == 2)
            let boxAllowed = input.boxEnabled && input.boxVisible && (freeBedSlot != nil) && boxPhase == 0 && perchPhase == 0 && skidPhase == 0 && !isExhausted && !cursorOnCat && !isChasing && timeSinceLastKey >= 2.2 && !imeAvoidActive && overrideDuration <= 0 && state != .spinAndFall
            if boxAllowed && (boxAttractPending || (boxEnterCooldown <= 0 && (idleSeconds >= 4.0 || siblingInBox))) {
                let dBox = hypot(input.boxCenterX - catX, input.boxRimY - catY)
                if boxAttractPending || dBox < (siblingInBox ? 560 : 620) * scale {
                    let sibApproaching = (sibling?.isVisible == true && sibling?.boxPhase == 1)
                    if !sibApproaching, let pickedSlot = freeBedSlot {
                        let chosenSeat = seatPoint(for: input, slot: pickedSlot)
                        boxAttractPending = false
                        boxPhase = 1
                        boxSlotIndex = pickedSlot
                        boxSlotOffsetX = chosenSeat.x - input.boxCenterX
                        bedPinnedQuiet = false
                        boxInJumpArc = false
                        boxJumpExiting = false
                        boxJumpArcLift = 0
                        boxEnterCooldown = rollBoxEnterCooldown()
                        settlingCircle = false
                        didSettleCircle = false
                        isChasing = false
                        catVx = 0; catVy = 0
                        boxLastCenterX = input.boxCenterX
                        boxLastSeatY = chosenSeat.y
                        boxLastRimY = input.boxRimY
                        boxLastGroundY = input.boxMinY
                        boxLastSkin = input.boxSkin
                        state = .walk
                        stateTime = 0
                        forceRedraw = true
                    }
                }
            }
            if boxPhase == 0 && perchEnabled && perchPhase == 0 && skidPhase == 0 && !isExhausted && !cursorOnCat && !isChasing
                && readyForRest && timeSinceLastKey >= 2.2 && !imeAvoidActive && overrideDuration <= 0
                && state != .spinAndFall {
                let (px, py, winID, winRect) = findWindowPerchTarget(work: work, sibling: sibling)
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
                var preferredSide: CGFloat = hasActiveGroundSibling ? ((slotIndex == 0) ? -2.72 : -0.42) : ((catX >= targetX) ? -0.42 : -2.72)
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
                    catVx *= exp(-14 * input.dt)
                    catVy *= exp(-14 * input.dt)
                    if cursorOnCat && input.moveDelta > 0.8 {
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
                        perchPrepTimer -= input.dt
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
                        let blendP = 1 - exp(-8 * input.dt)
                        catVx += ((pdx / pDist) * spd - catVx) * blendP
                        catVy += ((pdy / pDist) * spd - catVy) * blendP
                        let minPerchY = min(work.minY + catBottom, perchY)
                        let maxPerchY = max(work.maxY - catTop, perchY)
                        catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * input.dt))
                        catY = max(minPerchY, min(maxPerchY, catY + catVy * input.dt))
                        targetYawDeg = atan2(catVx, -catVy) * 180 / .pi
                        if abs(catVx) > 20 { facingX = (catVx >= 0) ? 1 : -1 }
                    }
                } else {
                    if !cursorOnCat { perchSitTimer += input.dt }
                    let snap = 1 - exp(-14 * input.dt)
                    catX += (perchX - catX) * snap
                    if anchorHopY > 0 {
                        catY = perchY + anchorHopY
                    } else {
                        catY += (perchY - catY) * snap
                    }
                    catVx = 0; catVy = 0
                    targetYawDeg = perchYawDeg

                    if perchDropStickyTimer <= 0 && !input.leftDown && timeSinceLastKey >= 2.2 && perchSitTimer >= perchRestBudget && (globalTime - lastUserActivityTime) < 45 {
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
                settleTime += input.dt
                let u = max(0, min(1, settleTime / settleDuration))
                let ease = u * u * (3 - 2 * u)
                let ang = settleStartAng + settleSweepAng * ease
                let orbitX = max(work.minX + catHalfW, min(work.maxX - catHalfW, targetX + cos(ang) * settleRadius))
                let orbitY = max(work.minY + catBottom, min(work.maxY - catTop, targetY + sin(ang) * settleRadius))
                catVx = (orbitX - catX) / input.dt
                catVy = (orbitY - catY) / input.dt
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
                    skidSpeed *= exp(-skidFriction * input.dt)
                    catVx = skidDirX * skidSpeed
                    catVy = skidDirY * skidSpeed
                    let sNextX = catX + catVx * input.dt
                    let sNextY = catY + catVy * input.dt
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
                    skidTimer -= input.dt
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
                    brakeAmount = max(0, brakeAmount - Float(input.dt) * 7.5)
                    isChasing = false

                    if rDist <= 8 * scale || distToMouse <= stopChaseDist {
                        catVx = 0; catVy = 0
                        skidPhase = 0
                    } else {
                        let retSpeed = max(165, min(340, 165 + rDist * 1.9)) * scale
                        let vBlend = 1 - exp(-12 * input.dt)
                        catVx += ((rx / rDist) * retSpeed - catVx) * vBlend
                        catVy += ((ry / rDist) * retSpeed - catVy) * vBlend
                        catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * input.dt))
                        catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * input.dt))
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
                        let vBlend = 1 - exp(-accel * input.dt)
                        catVx += ((gx / gDist) * maxSpeed - catVx) * vBlend
                        catVy += ((gy / gDist) * maxSpeed - catVy) * vBlend
                        if gDist < 12 && !(followMode == .instantLock && input.mouseSpeedSmooth > 35) {
                            let damp = exp(-dragRate * input.dt)
                            catVx *= damp; catVy *= damp
                        }
                    }
                } else if zoomiesActiveTimer > 0 {
                    catVx = zoomiesVx; catVy = zoomiesVy
                    zoomiesVx *= exp(-2.2 * input.dt); zoomiesVy *= exp(-2.2 * input.dt)
                } else {
                    let brakeRate: CGFloat = (followMode == .instantLock) ? 16.5 : 9.5
                    let brake = exp(-brakeRate * input.dt)
                    catVx *= brake; catVy *= brake
                    if catVx * catVx + catVy * catVy < 16 { catVx = 0; catVy = 0 }
                }

                var nextX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + catVx * input.dt))
                var nextY = max(work.minY + catBottom, min(work.maxY - catTop, catY + catVy * input.dt))
                let ndx = nextX - cursorVisX
                let ndy = (nextY + 2 * scale) - cursorVisY
                let nd = hypot(ndx, ndy)

                if isChasing && distToMouse >= minSafeDist && nd < minSafeDist {
                    if !tryStartOvershootSkid(cursorVisX: cursorVisX, cursorVisY: cursorVisY, catVisY: catVisY, minSafeDist: minSafeDist, mouseSpeedSmooth: input.mouseSpeedSmooth) {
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
                let holdRunHeading = (runHeadingHoldTimer > 0) || (followMode == .instantLock && input.mouseSpeedSmooth > 45)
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

        // Dual-cat anti-overlap: ground soft repulsion (< 55*scale) + same-window ledge spacing (>= 56*scale)
        if let sib = sibling, sib.isVisible {
            if let myWin = anchoredWindowID, myWin == sib.anchoredWindowID,
               (perchPhase == 2 || selfPlayMode), (sib.perchPhase == 2 || sib.selfPlayMode),
               crushPhase == 0, sib.crushPhase == 0, flingPhase == 0, sib.flingPhase == 0,
               !(selfPlayMode && selfPlayAct == 2) {
                let (wMinX, wMaxX) = WindowAnchorTracker.computeHorizontalBounds(rect: windowAnchor.currentRect, workArea: work, scale: scale)
                let avail = max(0, wMaxX - wMinX)
                let targetGap = min(56 * scale, avail * 0.90)
                let curGap = abs(catX - sib.catX)
                if targetGap > 1 && curGap < targetGap {
                    let isRight: Bool
                    if abs(catX - sib.catX) > 2 {
                        isRight = catX > sib.catX
                    } else {
                        isRight = (slotIndex == 1)
                    }
                    let mid = (catX + sib.catX) * 0.5
                    let rawGoal = isRight ? (mid + targetGap * 0.5) : (mid - targetGap * 0.5)
                    let clampedGoal = max(wMinX, min(wMaxX, rawGoal))
                    let blendSep = 1 - exp(-12 * input.dt)
                    let nudgedX = catX + (clampedGoal - catX) * blendSep
                    catX = max(wMinX, min(wMaxX, nudgedX))
                    if perchPhase == 2 { perchX = catX }
                    if selfPlayMode { selfPlayHomeX = catX }
                    windowAnchor.syncOffsetFromCatX(catX)
                }
            } else if isGroundFree && hasActiveGroundSibling && !isWatchingCarriedSibling
                && socialSkitKind == 0 && sib.socialSkitKind == 0
                && state != .sleep && state != .lieDown && sib.state != .sleep && sib.state != .lieDown
                && pouncePhase == 0 && skidPhase == 0 && shooPhase == 0 && sib.shooPhase == 0
                && sib.pouncePhase == 0 && sib.skidPhase == 0 {
                let sdx = catX - sib.catX
                let sdy = catY - sib.catY
                let sDist = hypot(sdx, sdy)
                let minSocial: CGFloat = 55 * scale
                if sDist < minSocial {
                    let ux: CGFloat
                    let uy: CGFloat
                    if sDist < 1 {
                        ux = (slotIndex == 0) ? -1 : 1
                        uy = 0
                    } else {
                        ux = sdx / sDist
                        uy = sdy / sDist
                    }
                    let push = (minSocial - sDist) * min(1.0, 10.0 * input.dt) * 0.55
                    catX = max(work.minX + catHalfW, min(work.maxX - catHalfW, catX + ux * push))
                    catY = max(work.minY + catBottom, min(work.maxY - catTop, catY + uy * push))
                }
            }
        }

        if wasChasing && !isChasing && skidPhase == 0 {
            let curVisX = targetX + 10
            let curVisY = targetY - 12
            let cVisY = catY + 2 * scale
            let mSafe: CGFloat = 35 * scale + 19 + 10
            if !tryStartOvershootSkid(cursorVisX: curVisX, cursorVisY: curVisY, catVisY: cVisY, minSafeDist: mSafe, mouseSpeedSmooth: input.mouseSpeedSmooth) {
                let spd = Float(catSpeedSmooth)
                brakeAmount = max(brakeAmount, max(0, min(0.30, (spd - 140) / 520)))
            }
        }

        let catStep = hypot(catX - prevCatX, catY - prevCatY)
        catSpeedSmooth += (catStep / input.dt - catSpeedSmooth) * (1 - exp(-14 * input.dt))
        if isChasing && skidPhase == 0 {
            chaseRunDist += catStep
            chaseRunTime += input.dt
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
        } else if flingPhase != 0 || crushPhase != 0 || perchTravelMode != 0 || carrySnapSettling || treatActive || laserActive || yarnActive || laserConfusedTimer > 0 || boxPhase != 0 || peekPhase != 0 || welcomePhase != 0 || fishTugActive || spiderPhase != 0 {
            isExhausted = false
        } else if shooPhase != 0 {
            isExhausted = false
            if shooPhase == 2 { stamina = min(1.0, stamina + input.dt * 0.45) }
        } else if isExhausted {
            isChasing = false
            settlingCircle = false
            stamina = min(1.0, stamina + input.dt * 0.21)
            if stamina >= 0.96 {
                isExhausted = false
                triggerState(.wakeUp, duration: 0.48)
            }
        } else {
            let drainMult: CGFloat = (personality == .lazy) ? 1.85 : (personality == .clingy) ? 0.55 : (personality == .chaotic) ? 0.65 : 1.0
            if catSpeedSmooth > 295 {
                stamina -= (input.dt * 0.105 + catStep / 28000.0) * drainMult
            } else if catSpeedSmooth > 65 {
                stamina -= input.dt * 0.030 * drainMult
            } else if state == .sleep || state == .lieDown {
                stamina += input.dt * 0.42
            } else {
                stamina += input.dt * 0.24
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

        let musicEligiblePre = isMusicVibeEligible(input: input)
        let targetMusicVisPre: Float = musicEligiblePre ? input.musicEnergy : 0.0
        musicVisualEnergy += (targetMusicVisPre - musicVisualEnergy) * Float(1.0 - exp(-3.5 * Double(dt)))
        if musicVisualEnergy < 0.005 && !musicEligiblePre {
            musicVisualEnergy = 0
        }
        let musicImmPre = musicImmersionWeight(input: input, eligible: musicEligiblePre, energy: musicVisualEnergy)
        if musicImmPre > 0.001 {
            // Relax torso yaw back toward center when immersed in music instead of tracking distant cursor
            targetYawDeg *= CGFloat(1.0 - musicImmPre)
        }

        let yawDiff = (targetYawDeg - yawDeg + 540).truncatingRemainder(dividingBy: 360) - 180
        yawDeg += yawDiff * (1 - exp(-13.5 * input.dt))
        if yawDeg > 180 { yawDeg -= 360 }
        if yawDeg < -180 { yawDeg += 360 }

        var desiredLookX: Float = 0, desiredLookY: Float = 0
        if yarnActive && input.yarnActive {
            let headScreenY = catY + 14 * scale
            let lookVecX = Float(input.yarnPoint.x - catX)
            let lookVecY = Float(-(input.yarnPoint.y - headScreenY))
            let range = 52.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(1, lookVecY / range))
        } else if laserActive && input.laserActive {
            let headScreenY = catY + 14 * scale
            let lookVecX = Float(input.laserPoint.x - catX)
            let lookVecY = Float(-(input.laserPoint.y - headScreenY))
            let range = 52.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(1, lookVecY / range))
        } else if laserConfusedTimer > 0 {
            let confElapsed = Float(1.4 - laserConfusedTimer)
            let scan = sinf(confElapsed * 6.8)
            desiredLookX = scan * 0.72
            desiredLookY = (laserConfusedTimer <= 0.85 && laserConfusedTimer >= 0.45) ? 0.58 : 0.30
        } else if treatActive && input.treatActive {
            let headScreenY = catY + 14 * scale
            let lookVecX = Float(input.treatNozzle.x - catX)
            let lookVecY = Float(-(input.treatNozzle.y - headScreenY))
            let range = 62.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(1, lookVecY / range))
        } else if fishTugActive && input.fishTugActive {
            let headScreenY = catY + 14 * scale
            let lookVecX = Float(input.fishTugPoint.x - catX)
            let lookVecY = Float(-(input.fishTugPoint.y - headScreenY))
            let range = 58.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(1, lookVecY / range))
        } else if spiderPhase == 3 {
            let dx = Float(input.mouse.x - catX)
            let range = 140.0 * Float(scale)
            desiredLookX = max(-0.8, min(0.8, -dx / range))
            desiredLookY = -0.35
        } else if snowHopLift > 1.0 {
            desiredLookX = sinf(Float(globalTime) * 4.0) * 0.25
            desiredLookY = -0.78
        } else if isWatchingCarriedSibling, let sib = sibling {
            let headScreenY = catY + 14 * scale
            let lookVecX = Float(sib.catX - catX)
            let lookVecY = Float(-(sib.catY - headScreenY))
            let range = 68.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(-0.32, lookVecY / range))
        } else if peekPhase == 2 || peekPhase == 4 || welcomePhase == 3 || isInBox {
            let headScreenY = catY + 14 * scale
            let lookVecX = Float(targetX - catX)
            let lookVecY = Float(-(targetY - headScreenY))
            let range = 62.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(1, lookVecY / range))
        } else if socialSkitKind != 0 {
            let headScreenY = catY + 14 * scale
            let lookVecX = Float(socialSkitLookX - catX)
            let lookVecY = Float(-(socialSkitLookY - headScreenY))
            let range = 68.0 * Float(scale)
            desiredLookX = max(-1, min(1, lookVecX / range))
            desiredLookY = max(-1, min(1, lookVecY / range))
        } else if typingGazeTimer > 0, let caret = input.caretTracker.tryGetCaret() {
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
        if carryPhase == 1 && (carrySnapActive || isMagnetizingToBed) {
            // Gaze softly downward toward the magnetized window ledge or cat bed (screen-down positive)
            desiredLookY = max(desiredLookY, 0.72)
        }
        if musicImmPre > 0.001 {
            // Stop staring at the cursor while enjoying music; decay gaze smoothly back to center
            desiredLookX *= (1.0 - musicImmPre)
            desiredLookY *= (1.0 - musicImmPre)
        }
        let lookBlend = 1 - expf(-22 * Float(input.dt))
        lookTargetX += (desiredLookX - lookTargetX) * lookBlend
        lookTargetY += (desiredLookY - lookTargetY) * lookBlend

        // 3. Roll decay
        if state == .roll {
            rollAngle = (rollAngle + rollVel * input.dt).truncatingRemainder(dividingBy: 360)
            rollVel *= pow(0.06, input.dt)
        }

        // 4. Automatic state transitions (skip while perch travel, treat mode, laser mode, yarn mode, fish tug, spider climb, or magnetic settle owns its pose)
        if !treatActive && !laserActive && !yarnActive && !fishTugActive && spiderPhase == 0 && overrideDuration <= 0 && perchTravelMode == 0 && !carrySnapSettling {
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
            } else if welcomePhase == 1 {
                state = .stretch
            } else if welcomePhase == 2 {
                state = .run
            } else if welcomePhase == 3 {
                state = .sit
            } else if peekPhase == 1 || peekPhase == 5 {
                // Keep exact portal dive-in / pop-out animation state set by peek state machine
            } else if peekPhase == 2 || peekPhase == 3 || peekPhase == 4 {
                state = .sit
            } else if boxPhase == 1 {
                state = boxInJumpArc ? .pounceLeap : .walk
            } else if boxPhase == 2 || boxPhase == 3 {
                if boxPokeReactTimer > 0 {
                    if state != .windowPeek { state = .windowPeek; stateTime = 5.0 }
                } else if boxSitTimer > (bedPinnedQuiet ? 14.0 : 20.0) && boxPhase == 2 {
                    state = .sleep
                } else if boxSitTimer > (bedPinnedQuiet ? 12.0 : 18.0) && boxPhase == 2 {
                    if state != .lieDown { state = .lieDown; stateTime = 0.8 }
                } else {
                    if state != .windowPeek { state = .windowPeek; stateTime = 5.0 }
                }
            } else if isWatchingCarriedSibling {
                state = (motion > 28) ? .walk : .sit
            } else if socialSkitKind == 1 {
                state = (motion > 18) ? .walk : .purr
            } else if socialSkitKind == 3 {
                state = (motion > 18) ? .walk : .lieDown
            } else if input.leftDown && input.dragAccumDist > 12 && pressOwnedByCat && !siblingCarried {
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

        // Wave 7: Minimalist Desktop Micro-Weather Reactions (snow footprints, snow hop, firefly air-pounce)
        if currentWeatherMode == "snow" && (isGroundFree || perchPhase == 2) && (state == .walk || state == .run) {
            let footX = catX
            let footY = catY - 26.0 * scale
            let stepD = hypot(footX - snowLastFootX, footY - snowLastFootY)
            if stepD < 200.0 * scale {
                snowPawAccumDist += stepD
                if snowPawAccumDist >= 32.0 * scale {
                    snowPawAccumDist = 0
                    onSnowPawPrint?(NSPoint(x: footX, y: footY), scale)
                }
            }
            snowLastFootX = footX
            snowLastFootY = footY
        } else {
            snowLastFootX = catX
            snowLastFootY = catY - 26.0 * scale
        }

        if snowHopLift > 0 || snowHopVy > 0 {
            snowHopVy -= 1250.0 * scale * input.dt
            snowHopLift += snowHopVy * input.dt
            if snowHopLift <= 0 {
                snowHopLift = 0
                snowHopVy = 0
                landSquash = max(landSquash, 0.24)
            }
        } else if currentWeatherMode == "snow" && isGroundFree && !isChasing && overrideDuration <= 0 && (state == .idle || state == .sit) {
            snowHopCooldown -= input.dt
            if snowHopCooldown <= 0 {
                snowHopCooldown = CGFloat.random(in: 18.0...32.0)
                snowHopVy = 175.0 * scale
                snowHopLift = 1.0
                triggerState(.pounceLeap, duration: 0.34)
            }
        }

        if fireflySwipeTimer > 0 {
            fireflySwipeTimer = max(0, fireflySwipeTimer - input.dt)
        } else if currentWeatherMode == "firefly" && isGroundFree && !isChasing && overrideDuration <= 0 && (state == .idle || state == .sit),
                  let ff = input.nearestFireflyPoint {
            fireflyPounceCooldown -= input.dt
            if fireflyPounceCooldown <= 0 && hypot(ff.x - catX, ff.y - catY) <= 155.0 * scale {
                fireflyPounceCooldown = CGFloat.random(in: 15.0...28.0)
                fireflySwipeTimer = 0.55
                fireflySwipeTarget = ff
                facingX = (ff.x >= catX) ? 1 : -1
                targetYawDeg = (ff.x >= catX) ? 38 : -38
                triggerState(Bool.random() ? .leftPaw : .rightPaw, duration: 0.52)
            }
        }

        let origin = NSPoint(x: round(catX + lungeDirX * lungeAmount - canvasPx * 0.5), y: round(catY + lungeDirY * lungeAmount + pounceArcLift + boxJumpArcLift + snowHopLift - canvasPx * 0.42))
        let originChanged = (origin != lastRenderedOrigin)
        if originChanged && panel.frame.origin != origin {
            panel.setFrameOrigin(origin)
        }

        var isRenderActive = forceRedraw || originChanged || (state != lastRenderedState)
        if !isRenderActive {
            isRenderActive = isChasing || settlingCircle || catSpeedSmooth > 15 || (input.leftDown && input.dragAccumDist > 2)
        }
        if !isRenderActive {
            isRenderActive = carryPhase != 0 || carrySnapActive || carrySnapSettling || shooPhase == 1
        }
        if !isRenderActive {
            isRenderActive = perchPhase == 1 || perchPhase == 3 || perchTravelMode != 0 || perchPortalOpen > 0.005 || peekPortalActive || peekPortalOpen > 0.005
        }
        if !isRenderActive {
            isRenderActive = pouncePhase != 0 || skidPhase != 0 || flingPhase != 0 || crushPhase != 0 || haloTimer > 0
        }
        if !isRenderActive {
            isRenderActive = anchorHopY > 0.01 || abs(anchorHopVy) > 1 || abs(squeezeTarget) > 0.005 || abs(squeezeVisual) > 0.005 || abs(squeezeVel) > 0.01
        }
        if !isRenderActive {
            isRenderActive = headSquash > 0.005 || landSquash > 0.005 || lungeAmount > 0.05 || brakeAmount > 0.01 || abs(rollVel) > 1
        }
        if !isRenderActive {
            isRenderActive = meowBubbleTimer > 0 || zoomiesActiveTimer > 0 || overrideDuration > 0 || isWatchingCarriedSibling || socialSkitKind != 0 || treatActive || laserActive || yarnActive || fishTugActive || spiderPhase != 0 || snowHopLift > 0.1 || fireflySwipeTimer > 0 || laserConfusedTimer > 0 || boxPhase == 1 || boxPhase == 3 || boxInJumpArc || boxPokeReactTimer > 0 || peekPhase != 0 || welcomePhase != 0 || slowBlinkTimer > 0 || musicVisualEnergy > 0.02 || !musicNotes.isEmpty || clipCarryTimer > 0 || clipTossAnimTimer > 0
        }
        if !isRenderActive {
            isRenderActive = selfPlayMode && (selfPlayAct == 2 || selfPlayAct == 3 || selfPlayAct == 4 || selfPlayAct == 5)
        }
        if !isRenderActive {
            isRenderActive = (state != .idle && state != .sit && state != .windowPeek && state != .lieDown && state != .sleep)
                || abs(yawDeg - lastRenderedYaw) > 0.35
                || abs(lookTargetX - lastRenderedLookX) > 0.02
                || abs(lookTargetY - lastRenderedLookY) > 0.02
                || abs(currentNightWarmth - lastRenderedNightWarmth) > 0.015
                || abs(blendedPose.mouthFish - lastRenderedMouthFish) > 0.01
                || blendedPose.mouthFish > 0.01
        }

        // Music vibe eligibility: only awake idle/sit, window perch, or awake bed peek
        let canVibeMusic = isMusicVibeEligible(input: input)
        if !canVibeMusic && musicEligiblePre {
            // State exited idle/sit/windowPeek during this frame's state machine step
            musicVisualEnergy = 0
        }
        let musicImm = musicImmersionWeight(input: input, eligible: canVibeMusic, energy: musicVisualEnergy)
        if canVibeMusic && input.musicVibeActive {
            musicNoteSpawnCooldown -= dt
            if musicNoteSpawnCooldown <= 0 {
                musicNoteSpawnCooldown = CGFloat.random(in: 2.5...4.0)
                if musicNotes.count < 4 {
                    let sideSign: CGFloat = Bool.random() ? 1.0 : -1.0
                    musicNotes.append(MusicNoteParticle(
                        offsetX: sideSign * CGFloat.random(in: 12.0...22.0) * scale,
                        offsetY: CGFloat.random(in: 16.0...24.0) * scale,
                        age: 0,
                        maxAge: CGFloat.random(in: 1.55...2.05),
                        driftFreq: CGFloat.random(in: 2.4...3.8),
                        driftPhase: CGFloat.random(in: 0...(2.0 * .pi)),
                        isDouble: Bool.random()
                    ))
                }
            }
        }

        let targetInterval: CFTimeInterval
        if isRenderActive {
            targetInterval = 0
        } else if state == .sleep || state == .lieDown {
            targetInterval = 0.036
        } else {
            targetInterval = 0.030
        }

        let shouldRender = isRenderActive || lastRenderTime < 0 || (input.now - lastRenderTime) >= targetInterval
        if shouldRender {
            let renderDt: Float = (lastRenderTime < 0) ? Float(input.dt) : Float(max(0.001, min(0.05, input.now - lastRenderTime)))
            if customSkin == nil {
                // Preserve signed overshoot [-0.22, 1.0] for true 3D SDF melt & "duang!" rebound
                let effSqSigned: CGFloat = (squeezeTarget > 0.001) ? max(squeezeVisual, squeezeTarget * 0.92) : squeezeVisual
                let effSqPose = Float(max(-0.22, min(1.0, effSqSigned)))
                let lickPhaseOffset: Float = (state == .lickTreat && slotIndex == 1) ? 0.12 : 0
                let targetPose = CatRig3D.evaluateClip(
                    state: state,
                    stateTime: Float(stateTime) + lickPhaseOffset,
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
                var adjustedTargetPose = targetPose
                adjustedTargetPose.nightWarmth = currentNightWarmth
                if (laserActive && input.laserActive) || (yarnActive && input.yarnActive) {
                    // Alert predator ears perked forward while locked on the red dot or yarn ball
                    adjustedTargetPose.earLPitch = max(adjustedTargetPose.earLPitch, 0.28)
                    adjustedTargetPose.earRPitch = max(adjustedTargetPose.earRPitch, 0.28)
                    adjustedTargetPose.earLSplay *= 0.35
                    adjustedTargetPose.earRSplay *= 0.35
                } else if laserConfusedTimer > 0 {
                    // Confused dot-seeking: left-right tilted head scan + mid-phase ground sniff
                    let confElapsed = Float(1.4 - laserConfusedTimer)
                    let scan = sinf(confElapsed * 6.8)
                    let isSniffTap = (laserConfusedTimer <= 0.85 && laserConfusedTimer >= 0.45)
                    adjustedTargetPose.headYaw = scan * 0.58
                    adjustedTargetPose.headRoll = scan * 0.24
                    adjustedTargetPose.headPitch = isSniffTap ? 0.44 : 0.22
                    adjustedTargetPose.earLPitch = 0.20
                    adjustedTargetPose.earRPitch = 0.14
                    adjustedTargetPose.eyeLookX = scan * 0.65
                    adjustedTargetPose.eyeLookY = isSniffTap ? 0.55 : 0.30
                } else if isWatchingCarriedSibling, let sib = sibling {
                    let tiltSign: Float = (sib.catX >= catX) ? 1.0 : -1.0
                    adjustedTargetPose.headRoll += 0.22 * tiltSign
                    adjustedTargetPose.headPitch = min(adjustedTargetPose.headPitch, -0.22)
                }
                if boxPokeReactTimer > 0 {
                    let k = Float(min(1.0, boxPokeReactTimer / 0.78))
                    let pop = sinf(k * Float.pi)
                    adjustedTargetPose.headY += pop * 4.5
                    adjustedTargetPose.earLPitch = max(adjustedTargetPose.earLPitch, 0.34)
                    adjustedTargetPose.earRPitch = max(adjustedTargetPose.earRPitch, 0.34)
                    adjustedTargetPose.eyeHappy = max(adjustedTargetPose.eyeHappy, 0.75 * k)
                }
                if slowBlinkTimer > 0 {
                    let elapsed = Float(0.95 - slowBlinkTimer)
                    if elapsed < 0.25 {
                        let u = elapsed / 0.25
                        adjustedTargetPose.eyeOpen = min(adjustedTargetPose.eyeOpen, 1.0 - u)
                        adjustedTargetPose.eyeHappy = max(adjustedTargetPose.eyeHappy, 0.22 * u)
                    } else if elapsed < 0.70 {
                        adjustedTargetPose.eyeOpen = 0
                        adjustedTargetPose.eyeHappy = max(adjustedTargetPose.eyeHappy, 0.38)
                    } else {
                        let u = min(1.0, max(0.0, (elapsed - 0.70) / 0.25))
                        adjustedTargetPose.eyeOpen = min(adjustedTargetPose.eyeOpen, u)
                        adjustedTargetPose.eyeHappy = max(adjustedTargetPose.eyeHappy, 0.38 * (1.0 - u))
                        if slowBlinkWithHeart {
                            adjustedTargetPose.fxHearts = max(adjustedTargetPose.fxHearts, 0.42 * sinf(u * Float.pi))
                        }
                    }
                }
                if musicVisualEnergy > 0.01 && canVibeMusic {
                    let me = musicVisualEnergy
                    let phase = input.musicBeatPhase
                    let nod = 0.5 - 0.5 * cosf(phase)       // 0..1 smooth one-way beat nod
                    let sway = sinf(phase * 0.5)            // -1..1 gentle half-frequency sway (wraps cleanly at 200*pi)
                    // Pure rotational/ear/tail bobbing: NEVER alters headY or rootY so cat never clips bed roof
                    adjustedTargetPose.headPitch += nod * 0.085 * me
                    adjustedTargetPose.headRoll += sway * 0.045 * me
                    adjustedTargetPose.earLPitch += max(0, sinf(phase)) * 0.11 * me
                    adjustedTargetPose.earRPitch += max(0, -sinf(phase)) * 0.11 * me
                    adjustedTargetPose.tailSide += sway * 0.18 * me
                    adjustedTargetPose.tailWave = max(adjustedTargetPose.tailWave, 0.24 * me)
                    adjustedTargetPose.tailPhase = phase * 0.65
                    if musicImm > 0.001 {
                        adjustedTargetPose.eyeLookX *= (1.0 - musicImm)
                        adjustedTargetPose.eyeLookY *= (1.0 - musicImm)
                        adjustedTargetPose.headYaw *= (1.0 - musicImm)
                        adjustedTargetPose.eyeHappy = max(adjustedTargetPose.eyeHappy, 0.82 * musicImm)
                    }
                }
                if clipCarryTimer > 0 {
                    // Calm attentive posture while holding the mini dried fish steadily across the mouth
                    adjustedTargetPose.earLPitch = max(adjustedTargetPose.earLPitch, 0.18)
                    adjustedTargetPose.earRPitch = max(adjustedTargetPose.earRPitch, 0.18)
                    adjustedTargetPose.eyeHappy = max(adjustedTargetPose.eyeHappy, 0.24)
                    // Smooth pop-in (first 0.18s) and gentle retract (last 0.60s) for true 3D SDF mouth fish
                    let popU = Float(min(1.0, max(0.0, (14.0 - clipCarryTimer) / 0.18)))
                    let popIn = 1.0 - (1.0 - popU) * (1.0 - popU) * (1.0 - popU)
                    let retU = Float(min(1.0, max(0.0, clipCarryTimer / 0.60)))
                    let retract = retU * retU * (3.0 - 2.0 * retU)
                    let mouthFish = min(popIn, retract)
                    adjustedTargetPose.mouthFish = mouthFish
                    adjustedTargetPose.mouthOpen = max(adjustedTargetPose.mouthOpen, 0.24 * mouthFish)
                } else if clipTossAnimTimer > 0 {
                    let tossU = Float(1.0 - clipTossAnimTimer / 0.25)
                    let flick = sinf(tossU * Float.pi)
                    adjustedTargetPose.headPitch -= 0.26 * flick
                    adjustedTargetPose.headY += 2.6 * flick
                    adjustedTargetPose.eyeHappy = max(adjustedTargetPose.eyeHappy, 0.85 * flick)
                }
                if fishTugActive && input.fishTugActive {
                    if input.fishTugPhase == 4 || input.fishTugPhase == 6 {
                        // Happy chewing squint + floating hearts!
                        adjustedTargetPose.eyeHappy = max(adjustedTargetPose.eyeHappy, 0.92)
                        adjustedTargetPose.eyeOpen = min(adjustedTargetPose.eyeOpen, 0.22)
                        adjustedTargetPose.fxHearts = max(adjustedTargetPose.fxHearts, 0.72)
                        adjustedTargetPose.headPitch += sinf(Float(globalTime) * 18.0) * 0.08
                    } else if input.fishTugPhase == 5 {
                        // Proud head bob showing off whole golden fish
                        adjustedTargetPose.eyeHappy = max(adjustedTargetPose.eyeHappy, 0.85)
                        adjustedTargetPose.headRoll += sinf(Float(globalTime) * 7.5) * 0.14
                        adjustedTargetPose.earLPitch = max(adjustedTargetPose.earLPitch, 0.30)
                        adjustedTargetPose.earRPitch = max(adjustedTargetPose.earRPitch, 0.30)
                    } else if input.fishTugPhase == 2 {
                        // Tug-of-war determination ears back slightly & focused pull
                        adjustedTargetPose.earLSplay = max(adjustedTargetPose.earLSplay, 0.35)
                        adjustedTargetPose.earRSplay = max(adjustedTargetPose.earRSplay, 0.35)
                        adjustedTargetPose.headPitch += 0.14
                    }
                } else if spiderPhase == 2 || spiderPhase == 3 {
                    adjustedTargetPose.earLPitch = max(adjustedTargetPose.earLPitch, 0.26)
                    adjustedTargetPose.earRPitch = max(adjustedTargetPose.earRPitch, 0.26)
                    adjustedTargetPose.eyeOpen = max(adjustedTargetPose.eyeOpen, 1.06)
                } else if fireflySwipeTimer > 0 {
                    adjustedTargetPose.headPitch = -0.18
                    adjustedTargetPose.earLPitch = max(adjustedTargetPose.earLPitch, 0.30)
                    adjustedTargetPose.earRPitch = max(adjustedTargetPose.earRPitch, 0.30)
                    adjustedTargetPose.eyeOpen = max(adjustedTargetPose.eyeOpen, 1.08)
                }
                let rate: Float = (laserActive || yarnActive || fishTugActive || spiderPhase != 0 || laserConfusedTimer > 0 || state == .roll || state == .purr || state == .lickTreat || state == .spinAndFall || state == .pounceCrouch || state == .pounceLeap || state == .carried || state == .falling || state == .flingAirborne || state == .flingLandCrouch || state == .flingAngryDash || state == .flingBite) ? 28.0 : (brakeAmount > 0.05 ? 26.0 : 17.0)
                let poseAlpha = 1.0 - expf(-rate * renderDt)
                blendedPose = Pose3D.lerp(blendedPose, adjustedTargetPose, poseAlpha)
                let projected = CatSdfRenderer.projectHeadAndMouth(
                    bounds: CGRect(x: 0, y: 0, width: canvasPx, height: canvasPx),
                    scale: scale,
                    skin: skin,
                    pose: blendedPose,
                    baseYawDeg: Float(yawDeg)
                )
                lastProjectedHead = projected.head
                lastProjectedMouth = projected.mouth
            } else {
                let dir: CGFloat = (facingX >= 0) ? 1.0 : -1.0
                lastProjectedHead = CGPoint(x: canvasPx * 0.5, y: canvasPx * 0.42 + 40.0 * scale)
                lastProjectedMouth = CGPoint(x: canvasPx * 0.5 + dir * 20.0 * scale, y: canvasPx * 0.42 + 24.0 * scale)
            }
            lastRenderTime = input.now
            lastRenderedOrigin = origin
            lastRenderedState = state
            lastRenderedYaw = yawDeg
            lastRenderedLookX = lookTargetX
            lastRenderedLookY = lookTargetY
            lastRenderedNightWarmth = currentNightWarmth
            lastRenderedMouthFish = blendedPose.mouthFish
            forceRedraw = false
            canvasView.needsDisplay = true
        }

    }

    // MARK: - Rendering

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
                let flutterPhase: CGFloat = (slotIndex == 1) ? 0.55 : 0.0
                let rotRad = cos(u * .pi * 2.5 + flutterPhase) * (26.0 * .pi / 180.0)
                let absCos = abs(cos(u * .pi * 2.2 + flutterPhase * 0.6))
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

        if perchTravelMode == 2 || perchTravelMode == 3 || peekPortalActive {
            let open = max(0, peekPortalActive ? peekPortalOpen : perchPortalOpen)
            let catVis = peekPortalActive ? peekPortalCatVisible : perchPortalCatVisible
            let catSink = peekPortalActive ? peekPortalCatSink : perchPortalCatSink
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
            if catVis {
                ctx.saveGState()
                let clipBottom = portalCy - ry * 0.25
                ctx.clip(to: CGRect(x: 0, y: clipBottom, width: bounds.width, height: max(0, bounds.height - clipBottom)))
                // AppKit y-up: sinking into the portal is a negative Y translation
                ctx.translateBy(x: 0, y: -catSink)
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
        let totalCanvasRotDeg = peekCanvasRotDeg + spiderCanvasRotDeg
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
        } else if abs(totalCanvasRotDeg) > 0.15 {
            ctx.saveGState()
            let pivotY = bounds.height * 0.42 - 4.0 * scale
            ctx.translateBy(x: portalCx, y: pivotY)
            ctx.rotate(by: totalCanvasRotDeg * .pi / 180.0)
            ctx.translateBy(x: -portalCx, y: -pivotY)
            renderCatBody(in: ctx, bounds: bounds)
            ctx.restoreGState()
        } else {
            renderCatBody(in: ctx, bounds: bounds)
        }

        // Wave 7: Mini pastel cream/sky-blue rain umbrella (automatically stowed inside cat bed / toys / spider / screen glass!)
        let shouldShowUmbrella = (currentWeatherMode == "rain")
            && boxPhase == 0
            && carryPhase == 0
            && squeezeTarget <= 0.08
            && !treatActive
            && !laserActive
            && !yarnActive
            && !fishTugActive
            && !screenGlassHidden
            && spiderPhase == 0
            && crushPhase == 0
            && flingPhase == 0
            && peekPhase == 0
        if shouldShowUmbrella {
            drawMiniRainUmbrella(in: ctx, headCenter: lastProjectedHead, scale: scale, time: globalTime)
        }

        if haloTimer > 0 {
            let hAlpha = (haloTimer < 0.35) ? max(0, haloTimer / 0.35) : 1.0
            drawAngelHalo(in: ctx, cx: portalCx, cy: portalCy, scale: scale, alpha: hAlpha)
        }

        // Wave 6: Floating restrained vector music notes (warm gold when wearing headphones)
        if !musicNotes.isEmpty {
            let isHeadphones = (accessory == .headphones)
            let noteColor: NSColor = isHeadphones
                ? NSColor(calibratedRed: 0.98, green: 0.78, blue: 0.34, alpha: 1.0)
                : NSColor(calibratedRed: 0.56, green: 0.74, blue: 0.96, alpha: 1.0)
            let outlineColor = NSColor(calibratedWhite: 1.0, alpha: 0.72)
            for note in musicNotes {
                let u = max(0.0, min(1.0, note.age / max(0.01, note.maxAge)))
                let fadeIn = min(1.0, u / 0.18)
                let fadeOut = (u > 0.65) ? max(0.0, 1.0 - (u - 0.65) / 0.35) : 1.0
                let alpha = fadeIn * fadeOut * 0.86
                guard alpha > 0.02 else { continue }
                let nx = lastProjectedHead.x + note.offsetX + sin(note.age * note.driftFreq + note.driftPhase) * 5.5 * scale
                let ny = lastProjectedHead.y + note.offsetY + u * 34.0 * scale
                let rot = sin(note.age * note.driftFreq + note.driftPhase) * 0.16
                drawVectorMusicNote(in: ctx, center: CGPoint(x: nx, y: ny), size: 9.0 * scale, isDouble: note.isDouble, rotRad: rot, fill: noteColor, outline: outlineColor, alpha: alpha)
            }
        }
    }

    private func drawVectorMusicNote(
        in ctx: CGContext,
        center: CGPoint,
        size: CGFloat,
        isDouble: Bool,
        rotRad: CGFloat,
        fill: NSColor,
        outline: NSColor,
        alpha: CGFloat
    ) {
        ctx.saveGState()
        ctx.setAlpha(max(0.0, min(1.0, alpha)))
        ctx.translateBy(x: center.x, y: center.y)
        ctx.rotate(by: rotRad)
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)

        let headRx = size * 0.30
        let headRy = size * 0.22
        let stemH = size * 1.05

        if !isDouble {
            // Single eighth note (♪)
            ctx.setStrokeColor(outline.cgColor)
            ctx.setLineWidth(max(2.4, size * 0.30))
            ctx.move(to: CGPoint(x: headRx * 0.72, y: -headRy * 0.1))
            ctx.addLine(to: CGPoint(x: headRx * 0.72, y: stemH))
            ctx.addQuadCurve(to: CGPoint(x: headRx * 2.1, y: stemH * 0.56), control: CGPoint(x: headRx * 2.35, y: stemH * 0.92))
            ctx.strokePath()

            ctx.setFillColor(outline.cgColor)
            ctx.fillEllipse(in: CGRect(x: -headRx - 1.0, y: -headRy - 1.0, width: (headRx + 1.0) * 2.0, height: (headRy + 1.0) * 2.0))

            ctx.setStrokeColor(fill.cgColor)
            ctx.setLineWidth(max(1.3, size * 0.16))
            ctx.move(to: CGPoint(x: headRx * 0.72, y: -headRy * 0.1))
            ctx.addLine(to: CGPoint(x: headRx * 0.72, y: stemH))
            ctx.addQuadCurve(to: CGPoint(x: headRx * 2.1, y: stemH * 0.56), control: CGPoint(x: headRx * 2.35, y: stemH * 0.92))
            ctx.strokePath()

            ctx.setFillColor(fill.cgColor)
            ctx.fillEllipse(in: CGRect(x: -headRx, y: -headRy, width: headRx * 2.0, height: headRy * 2.0))
        } else {
            // Beamed double eighth notes (♫)
            let dx = size * 0.62
            let hL = stemH * 0.92
            let hR = stemH * 1.06

            ctx.setStrokeColor(outline.cgColor)
            ctx.setLineWidth(max(2.3, size * 0.28))
            ctx.move(to: CGPoint(x: -dx * 0.5 + headRx * 0.65, y: 0))
            ctx.addLine(to: CGPoint(x: -dx * 0.5 + headRx * 0.65, y: hL))
            ctx.addLine(to: CGPoint(x: dx * 0.5 + headRx * 0.65, y: hR))
            ctx.addLine(to: CGPoint(x: dx * 0.5 + headRx * 0.65, y: size * 0.14))
            ctx.strokePath()

            ctx.setStrokeColor(fill.cgColor)
            ctx.setLineWidth(max(1.25, size * 0.15))
            ctx.move(to: CGPoint(x: -dx * 0.5 + headRx * 0.65, y: 0))
            ctx.addLine(to: CGPoint(x: -dx * 0.5 + headRx * 0.65, y: hL))
            ctx.addLine(to: CGPoint(x: dx * 0.5 + headRx * 0.65, y: hR))
            ctx.addLine(to: CGPoint(x: dx * 0.5 + headRx * 0.65, y: size * 0.14))
            ctx.strokePath()

            // Heavier top beam
            ctx.setLineWidth(max(2.0, size * 0.22))
            ctx.move(to: CGPoint(x: -dx * 0.5 + headRx * 0.65, y: hL))
            ctx.addLine(to: CGPoint(x: dx * 0.5 + headRx * 0.65, y: hR))
            ctx.strokePath()

            ctx.setFillColor(fill.cgColor)
            ctx.fillEllipse(in: CGRect(x: -dx * 0.5 - headRx, y: -headRy, width: headRx * 2.0, height: headRy * 2.0))
            ctx.fillEllipse(in: CGRect(x: dx * 0.5 - headRx, y: size * 0.14 - headRy, width: headRx * 2.0, height: headRy * 2.0))
        }
        ctx.restoreGState()
    }

    private func drawMiniRainUmbrella(in ctx: CGContext, headCenter: CGPoint, scale s: CGFloat, time: CGFloat) {
        let sway = sin(time * 2.2 + (slotIndex == 1 ? 1.1 : 0.0)) * 0.055
        let baseX = headCenter.x + 2.0 * s
        let canopyR = 26.5 * s
        let canopyH = 18.0 * s
        let baseY = min(headCenter.y + 24.0 * s, canvasPx - canopyH - 9.0 * s)

        ctx.saveGState()
        ctx.translateBy(x: baseX, y: baseY)
        ctx.rotate(by: sway - 0.06)

        // 1. Slender warm wood handle & ferrule tip
        ctx.setLineCap(.round)
        ctx.setLineJoin(.round)
        ctx.setStrokeColor(NSColor(calibratedWhite: 1.0, alpha: 0.85).cgColor)
        ctx.setLineWidth(max(2.6, 3.6 * s))
        ctx.move(to: CGPoint(x: 0, y: -18.0 * s))
        ctx.addLine(to: CGPoint(x: 0, y: canopyH + 4.5 * s))
        ctx.strokePath()

        ctx.setStrokeColor(NSColor(calibratedRed: 0.46, green: 0.30, blue: 0.18, alpha: 0.94).cgColor)
        ctx.setLineWidth(max(1.4, 2.0 * s))
        ctx.move(to: CGPoint(x: 0, y: -18.0 * s))
        ctx.addLine(to: CGPoint(x: 0, y: canopyH + 4.2 * s))
        ctx.strokePath()

        // Cute J-hook bottom handle
        let hookR = 3.6 * s
        ctx.beginPath()
        ctx.addArc(center: CGPoint(x: -hookR, y: -18.0 * s), radius: hookR, startAngle: 0, endAngle: .pi, clockwise: true)
        ctx.strokePath()

        // 2. Scalloped dome canopy path
        let dome = CGMutablePath()
        dome.move(to: CGPoint(x: -canopyR, y: 0))
        dome.addCurve(
            to: CGPoint(x: 0, y: canopyH),
            control1: CGPoint(x: -canopyR * 0.88, y: canopyH * 0.86),
            control2: CGPoint(x: -canopyR * 0.35, y: canopyH * 1.04)
        )
        dome.addCurve(
            to: CGPoint(x: canopyR, y: 0),
            control1: CGPoint(x: canopyR * 0.35, y: canopyH * 1.04),
            control2: CGPoint(x: canopyR * 0.88, y: canopyH * 0.86)
        )
        // 3 gentle bottom scallops
        let segW = (canopyR * 2.0) / 3.0
        for i in stride(from: 2, through: 0, by: -1) {
            let xStart = -canopyR + CGFloat(i + 1) * segW
            let xEnd = -canopyR + CGFloat(i) * segW
            dome.addQuadCurve(to: CGPoint(x: xEnd, y: 0), control: CGPoint(x: (xStart + xEnd) * 0.5, y: 4.0 * s))
        }
        dome.closeSubpath()

        // Sticker white halo behind canopy
        ctx.setStrokeColor(NSColor(calibratedWhite: 1.0, alpha: 0.94).cgColor)
        ctx.setLineWidth(max(3.0, 4.2 * s))
        ctx.addPath(dome)
        ctx.strokePath()

        // Alternating pastel sky-blue & warm cream 3D gradient panels
        ctx.saveGState()
        ctx.addPath(dome)
        ctx.clip()
        let cs = CGColorSpaceCreateDeviceRGB()
        let blueCols = [
            NSColor(calibratedRed: 0.78, green: 0.90, blue: 1.00, alpha: 0.96).cgColor,
            NSColor(calibratedRed: 0.48, green: 0.73, blue: 0.94, alpha: 0.96).cgColor
        ] as CFArray
        let locs: [CGFloat] = [0.0, 1.0]
        if let grad = CGGradient(colorsSpace: cs, colors: blueCols, locations: locs) {
            ctx.drawLinearGradient(grad, start: CGPoint(x: -canopyR * 0.3, y: canopyH), end: CGPoint(x: canopyR * 0.3, y: -2.0 * s), options: [.drawsBeforeStartLocation, .drawsAfterEndLocation])
        }
        // Center cream stripe wedge for charming retro parasol look
        let cream = CGMutablePath()
        cream.move(to: CGPoint(x: 0, y: canopyH + 2.0 * s))
        cream.addLine(to: CGPoint(x: -canopyR * 0.36, y: -2.0 * s))
        cream.addLine(to: CGPoint(x: canopyR * 0.36, y: -2.0 * s))
        cream.closeSubpath()
        ctx.addPath(cream)
        ctx.setFillColor(NSColor(calibratedRed: 1.0, green: 0.97, blue: 0.90, alpha: 0.96).cgColor)
        ctx.fillPath()

        // Glossy top-left dome sheen
        ctx.setFillColor(NSColor(calibratedWhite: 1.0, alpha: 0.42).cgColor)
        ctx.fillEllipse(in: CGRect(x: -canopyR * 0.56, y: canopyH * 0.40, width: canopyR * 0.44, height: canopyH * 0.30))
        ctx.restoreGState()

        // Crisp slender canopy outline & rib lines
        ctx.setStrokeColor(NSColor(calibratedRed: 0.28, green: 0.44, blue: 0.62, alpha: 0.78).cgColor)
        ctx.setLineWidth(max(0.95, 1.25 * s))
        ctx.addPath(dome)
        ctx.strokePath()

        // Tiny gold top ferrule dot
        let tipR = max(1.4, 2.0 * s)
        ctx.setFillColor(NSColor(calibratedRed: 0.96, green: 0.78, blue: 0.38, alpha: 0.98).cgColor)
        ctx.fillEllipse(in: CGRect(x: -tipR, y: canopyH + 3.2 * s - tipR, width: tipR * 2.0, height: tipR * 2.0))

        ctx.restoreGState()
    }


}
