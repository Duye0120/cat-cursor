using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Imaging;
using System.IO;
using System.Runtime.InteropServices;
using System.Threading;
using System.Windows.Forms;

namespace CatCursorApp
{
    // =========================================================================
    // Main Overlay Form + Companion State Machine + System Tray
    // =========================================================================
    public partial class CatOverlayForm : Form
    {
        private const int CanvasPx = 220;
        private readonly VolumeWatcher _volumeWatcher;
        private GpuSdfRenderer _gpuSdf;
        private Thread _vsyncThread;
        private volatile bool _vsyncRunning = false;
        private volatile bool _isCalmIdle = false;
        private volatile bool _hiddenForFullscreen = false;
        private int _vsyncPosted = 0;
        private PartnerCatForm _partnerCat;
        private IntPtr _cachedHwnd = IntPtr.Zero;
        private IntPtr _cachedHMon = IntPtr.Zero;
        private Rectangle _cachedWorkArea = new Rectangle(0, 0, 1920, 1080);
        private readonly NotifyIcon _tray;
        private bool _rawInputRegistered = false;
        private IntPtr _rawBuf = IntPtr.Zero;
        private const int RawBufSize = 256;

        private readonly IntPtr _waitCursor;
        private readonly IntPtr _appStartingCursor;

        private CatSkin _skin = CatSkin.Siamese;
        private CatAccessory _accessory = CatAccessory.None;
        private CustomSkinPack _customSkin = null;
        private List<CustomSkinEntry> _discoveredSkins = new List<CustomSkinEntry>();
        private ToolStripMenuItem _miCustomSkinsRoot;
        private CatState _state = CatState.Idle;
        private FollowMode _followMode = FollowMode.YarnChase;
        private CatPersonality _personality = CatPersonality.Curious;
        private readonly Random _rng = new Random();
        private float _moodIgnoreTimer = 0f;
        private bool _aloofRejectPet = false;
        private bool _wasCursorOnCat = false;
        private float _aloofDodgeCooldown = 0f;
        private float _zoomiesCooldown = 8.0f;
        private float _zoomiesActiveTimer = 0f;
        private float _zoomiesVx = 0f, _zoomiesVy = 0f;
        private float _scale = 0.78f;
        private bool _soundEnabled = false;
        private bool _keyboardEnabled = true;
        private bool _fatigueEnabled = true;
        private bool _dualCatEnabled = false;
        private int _partnerSkinOverride = -1; // -1 = Smart Auto-Pair (Siamese <-> DarkTabby, Black <-> Orange)
        private bool _perchEnabled = true;
        private bool _shooEnabled = true;
        private bool _fullClickThrough = false;
        private bool _pressOwnedByCat = false;
        private int _pendingCatPress = 0;
        private int _catPressX = 0, _catPressY = 0;
        private bool _autoHideFullscreen = true;
        private bool _paused = false;
        private bool _isFirstRun = false;
        private Rectangle _lockedWorkArea;
        private bool _hasLockedWorkArea = false;
        private static readonly int WM_SHOW_SETTINGS = Native.RegisterWindowMessage("CatCursor.ShowSettings.v1");
        private float _stamina = 1.0f;
        private bool _isExhausted = false;
        private double _lastFullscreenCheckSec = -1.0;

        // Window-Edge Perch choreography (0 = None, 1 = StrollingToPerch, 2 = Perched on taskbar/window rim, 3 = Pre-leave telegraph)
        private int _perchPhase = 0;
        private float _perchX = 0f, _perchY = 0f;
        private float _perchYawDeg = 38f; // cozy 3/4 angle on taskbar / window rim (like Cindy Pet!)
        private float _perchSitTimer = 0f;
        private float _perchRestBudget = 28f; // randomized rest-then-visit cycle while loafing on taskbar
        private float _perchTeaseWake = 0f;   // accumulates when user teases the resting cat nearby
        private float _awakeSessionTimer = 0f; // tracks current awake play session
        private float _awakePlayBudget = 32f;  // randomized awake play appetite (re-rolled every session)
        private float _perchIdleBudget = 12f;  // randomized idle wait before strolling to perch
        private float _perchNapBudget = 18f;   // randomized perched sit duration before lying down to sleep
        private float _floorNapBudget = 11f;   // randomized floor sit duration before lying down (when perch off / lazy)
        private float _perchWalkSpeed = 155f;  // randomized leisurely stroll speed (125..185 px/s, never vertical elevator drop!)
        private float _perchPrepTimer = 0f;    // pre-leave telegraph animation countdown (yawn-stretch / aloof swat)
        private float _lastCursorNearTime = 0f; // tracks active close play so cat never abruptly quits mid-play
        private float _lastUserActivityTime = 0f; // tracks desktop activity without disturbing resting cat
        private float _perchDropStickyTimer = 0f; // keeps dropped cat perched even while user moves mouse away to work!
        private int _perchTravelMode = 0; // 0=none, 1=short hop, 2=portal dive-in, 3=portal pop-out
        private bool _perchTravelToSelfPlay = false;
        private bool _perchTravelTargetWindow = false;
        private float _perchTravelTimer = 0f;
        private float _perchTravelDuration = 0f;
        private float _perchStartX = 0f, _perchStartY = 0f;
        private float _perchHopArcH = 0f;
        private bool _perchPopLandedSquash = false;
        private readonly WindowAnchorTracker _windowAnchor = new WindowAnchorTracker();

        // Drag-to-Drop "Self-Play Standby Mode":
        // When user deliberately picks up & drops the cat aside (busy working), it NEVER auto-chases back;
        // instead it plays independently inside a bounded zone (loaf, nap, stroll, spin, catch butterfly, stretch)
        // until user clicks it or strolls around nearby to call it back!
        private bool _selfPlayMode = false;
        private float _selfPlayHomeX = 0f, _selfPlayHomeY = 0f;
        private float _selfPlayMinX = 0f, _selfPlayMaxX = 0f;
        private float _selfPlayWalkX = 0f;
        private int _selfPlayAct = 0;       // 0=Loaf, 1=Nap, 2=Stroll, 3=Spin, 4=Butterfly, 5=Stretch
        private float _selfPlayActTimer = 0f;
        private float _selfPlayActElapsed = 0f;
        private float _selfPlayYawDeg = 38f;
        private float _selfPlayWakeAccum = 0f;

        // Scruff-Grab Carry & Gravity Drop choreography (0 = None, 1 = Carried by scruff, 2 = Free-falling to ledge/floor)
        private bool _scruffPending = false;
        private float _scruffPressX = 0f, _scruffPressY = 0f;
        private float _scruffHoldTime = 0f;
        private int _carryPhase = 0;
        private float _carrySwing = 0f;
        private float _carrySwingVel = 0f;
        private bool _carrySnapActive = false;
        private IntPtr _carrySnapHwnd = IntPtr.Zero;
        private Native.RECT _carrySnapRect;
        private float _carrySnapX = 0f, _carrySnapY = 0f;
        private Rectangle _carrySnapWorkArea = Rectangle.Empty;
        private bool _carrySnapSettling = false;
        private float _carrySnapSettleTimer = 0f;
        private float _carrySnapStartX = 0f, _carrySnapStartY = 0f;
        private float _fallLandY = 0f;
        private float _fallPeakY = 0f;
        private float _fallSurfaceY = 0f;
        private float _fallMaxDropHeight = 0f;
        private bool _skipHighDropAngry = false;
        private IntPtr _fallLandHwnd = IntPtr.Zero;

        // "Cats are Liquid" top-edge squeeze spring & extreme-crush 4-beat easter egg + angel halo revive
        private float _squeezeTarget = 0f;
        private float _squeezeVisual = 0f;
        private float _squeezeVel = 0f;
        private int _crushPhase = 0; // 0=none, 1=paper freeze, 2=paper flutter fall, 3=cream BOOM + GAME OVER, 4=pause + angel revive
        private float _crushTimer = 0f;
        private float _crushCooldown = 0f;
        private float _haloTimer = 0f;
        private Rectangle _crushWorkArea = Rectangle.Empty;
        private float _crushStartX = 0f, _crushStartY = 0f;
        private float _crushBoomX = 0f, _crushBoomY = 0f;
        private Bitmap _squashScratchBmp = null;
        private Bitmap _paperCatBmp = null;
        private bool _paperCatDirty = true;
        private float _paperCatScale = 0f;
        private CatSkin _paperCatSkin = CatSkin.Siamese;
        private string _paperCatCustomName = null;
        // Anchored vertical hop above the window rim (never detaches the anchor when lifting windows!)
        private float _anchorHopY = 0f;
        private float _anchorHopVy = 0f;
        private float _prevAnchorWinUpSpeed = 0f;
        private bool _fallReturnToPerch = false;
        private IntPtr _fallExcludeHwnd = IntPtr.Zero;
        private int _flingPhase = 0; // 0=none, 1=Airborne, 2=LandCrouch, 3=AngryDash, 4=Bite, 5=Retreat, 6=GiveUpHuff
        private float _flingTimer = 0f;
        private float _flingCooldown = 0f;
        private Rectangle _flingWorkArea = Rectangle.Empty;
        private float _flingRetreatX = 0f, _flingRetreatY = 0f;
        private int _flingRetreatRetries = 0;
        private bool _flingPostPassThrough = false;
        private float _flingBiteYawDeg = 0f;
        private int _fallBounceCount = 0;
        private float _landSquash = 0f;
        private float _brakeAmount = 0f;
        private float _chaseRunDist = 0f;
        private float _chaseRunTime = 0f;
        private float _chasePeakSpeed = 0f;
        private int _skidPhase = 0; // 0=none, 1=overshoot skid slide, 2=dazed pause, 3=trot back to cursor
        private float _skidTimer = 0f;
        private float _skidDirX = 1f, _skidDirY = 0f;
        private float _skidSpeed = 0f;
        private float _skidFriction = 6.0f;
        private float _skidIntensity = 0f;
        private float _skidAnchorMouseX = 0f, _skidAnchorMouseY = 0f;
        private float _petHoverTime = 0f;
        private float _landPauseTimer = 0f;
        private float _headSquash = 0f;
        private bool _isClickThrough = true;
        private float _scrollPassTimer = 0f;

        // Click-to-Shoo choreography (0 = Normal, 1 = Scampering to bottom-right corner, 2 = Napping in bottom-right corner)
        private int _shooPhase = 0;
        private float _shooX = 0f, _shooY = 0f;
        private float _shooSitTimer = 0f;
        private float _shooCooldown = 0f;

        // Playful Tease-to-Pounce choreography (0 = None, 1 = Crouch + Butt-Wiggle charge, 2 = Parabolic Mid-Air Leap)
        private int _pouncePhase = 0;
        private float _pounceTimer = 0f;
        private float _pounceDuration = 0.85f;
        private float _pounceCooldown = 0f;
        private float _pounceTeaseAccum = 0f;
        private float _pounceStartX = 0f, _pounceStartY = 0f;
        private float _pounceEndX = 0f, _pounceEndY = 0f;
        private float _pounceArcHeight = 0f;
        private float _pounceArcLift = 0f;
        private bool _pounceForcedDemo = false;
        private float _lastTeaseDx = 0f, _lastTeaseDy = 0f;

        // High-precision frame timing & physics
        private readonly Stopwatch _clock = new Stopwatch();
        private double _lastClockSec = 0.0;
        private float _catX, _catY;
        private float _catVx = 0f, _catVy = 0f;
        private float _approachDirX = 0.56f, _approachDirY = 0.83f; // persistent unit vector from cursor -> cat (prevents 0-dist flip jitter)
        private bool _isChasing = false;
        private float _chasePendingTime = 0f;
        private float _fastFlickCooldown = 0f;
        private float _mouseCalmTime = 0f;
        // Cozy "circle around the mouse cursor before sitting down facing user" choreography
        private bool _settlingCircle = false;
        private bool _didSettleCircle = false;
        private float _settleTime = 0f;
        private float _settleStartAng = 0f;
        private float _settleSweepAng = 0f;
        private float _settleRadius = 52f;
        private float _teaseTimer = 0f; // playful auto-bat when user wiggles mouse right near the cat's face
        private float _petRubAccum = 0f; // accumulated gentle rubbing distance right on top of the cat
        private float _petSoundCooldown = 0f;
        private float _lungeAmount = 0f;
        private float _lungeDirX = 0f, _lungeDirY = 0f;
        private float _lookTargetX = 0f, _lookTargetY = 0f;
        private float _targetX, _targetY;
        private float _facingX = 1f, _facingY = 0f;
        private float _facingAccumX = 0f;
        private float _yawDeg = 22f;
        private float _targetYawDeg = 22f;
        private float _runHeadingHoldTimer = 0f;
        private float _mouseSpeedSmooth = 0f;
        private float _catSpeedSmooth = 0f;
        private float _prevCatSpeed = 0f;
        private float _turnRateSmooth = 0f;
        private float _accelSmooth = 0f;
        private float _walkPhase = 0f;
        private float _rollAngle = 0f;
        private float _rollVel = 0f;
        private float _stateTime = 0f;
        private float _globalTime = 0f;
        private float _idleSeconds = 0f;
        private float _overrideDuration = 0f;
        private bool _demoSleepPending = false;
        private float _meowBubbleTimer = 0f;
        private float _lastVolumeScalar = 0.5f;
        private int _tickCount = 0;
        private Pose3D _blendedPose = Pose3D.Rest();
        private bool _showBones = false;

        // Thread-safe event flags from WH_MOUSE_LL / VolumeWatcher
        private volatile bool _leftDown = false;
        private int _pendingLeftClick = 0;
        private int _pendingLeftUp = 0;
        private int _pendingRightClick = 0;
        private int _pendingMiddleClick = 0;
        private int _pendingWheelDelta = 0;
        private int _pendingVolumeEvent = 0;
        private volatile int _pendingVolumeMilli = 500;
        // Privacy-safe keyboard activity counters (zero keylogging: never stores characters or text)
        private int _pendingKeyNormal = 0;
        private int _pendingKeyEnter = 0;
        private int _pendingKeyBackspace = 0;
        private int _typingHand = 0;
        private int _typingCombo = 0;
        private int _typingStrokeCount = 0;
        private float _typingComboDecay = 0f;
        private bool _imeAvoidActive = false;
        private float _imeAvoidTargetX = 0f;
        private float _imeAvoidTargetY = 0f;
        private float _imeAvoidLineY = 0f;
        private float _imeAvoidHoldTimer = 0f;
        private const float SustainedTypingPerchThreshold = 5.5f;
        private float _sustainedTypingTimer = 0f;
        private float _timeSinceLastKey = 99f;
        private float _typingGazeTimer = 0f;
        private CaretTracker _caretTracker;
        private string _savedCustomSkinName = null;

        // Shake detection sliding window (X/Y reversals + circular spin angular momentum)
        private readonly Queue<ShakeFlip> _shakeFlips = new Queue<ShakeFlip>();
        private int _lastMouseX = 0;
        private int _lastMouseY = 0;
        private int _lastMoveDir = 0;
        private int _lastMoveDirY = 0;
        private float _circleSpinAccum = 0f;
        private float _lastSpinDirX = 0f, _lastSpinDirY = 0f;
        private int _dragAccumDist = 0;
        private long _lastShakeTriggerTick = 0;

        private struct ShakeFlip
        {
            public long Tick;
            public int Dist;
        }

        // Persistent zero-copy DIBSection + Graphics (eliminates per-frame HBITMAP/DC churn)
        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _frameBmp;
        private Graphics _frameGraphics;
        private double _lastRenderSec = -1.0;
        private bool _forceRender = true;
        private CatState _lastRenderedState = CatState.Idle;
        private int _lastWinX = int.MinValue, _lastWinY = int.MinValue;

        private bool _isChinese = true;
        private string _githubToken = null;
        private volatile bool _updateCheckRunning = false;
        private ReleaseInfo _availableRelease = null;
        private SettingsForm _settingsForm = null;
        private ToolStripMenuItem _miSiamese, _miDarkTabby;
        private ToolStripMenuItem _miAccNone, _miAccBell, _miAccScarf, _miAccShades, _miAccBow;
        private ToolStripMenuItem _miSelfPlayAction, _miShooAction, _miClickThrough, _miMuteSound, _miPause, _miUpdate;
        private ToolStripMenuItem _miPersAloof, _miPersCurious, _miPersClingy, _miPersLazy, _miPersChaotic;

        private string T(string zh, string en) { return _isChinese ? zh : en; }

        private void InitPersistentSurface()
        {
            _screenDc = Native.GetDC(IntPtr.Zero);
            _memDc = Native.CreateCompatibleDC(_screenDc);

            Native.BITMAPINFO bmi = new Native.BITMAPINFO();
            bmi.bmiHeader.biSize = (uint)Marshal.SizeOf(typeof(Native.BITMAPINFOHEADER));
            bmi.bmiHeader.biWidth = CanvasPx;
            bmi.bmiHeader.biHeight = -CanvasPx; // top-down DIB matches GDI+ row order
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0; // BI_RGB

            _hDib = Native.CreateDIBSection(_memDc, ref bmi, 0, out _dibBitsPtr, IntPtr.Zero, 0);
            _hOldObj = Native.SelectObject(_memDc, _hDib);

            _frameBmp = new Bitmap(CanvasPx, CanvasPx, CanvasPx * 4, PixelFormat.Format32bppPArgb, _dibBitsPtr);
            _frameGraphics = Graphics.FromImage(_frameBmp);
        }

        public CatOverlayForm()
        {
            Native.timeBeginPeriod(1);

            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Width = CanvasPx;
            Height = CanvasPx;

            InitPersistentSurface();
            _waitCursor = Native.LoadCursor(IntPtr.Zero, (IntPtr)Native.IDC_WAIT);
            _appStartingCursor = Native.LoadCursor(IntPtr.Zero, (IntPtr)Native.IDC_APPSTARTING);

            Native.POINT pt;
            Native.GetCursorPos(out pt);
            _catX = pt.x + 56f * _scale;
            _catY = pt.y + 18f * _scale;
            _targetX = pt.x;
            _targetY = pt.y;
            _lastMouseX = pt.x;

            CatSound.Init();

            // Background text caret tracker (0% CPU when idle, tracks blinking '|' caret while typing)
            _caretTracker = new CaretTracker();

            // Volume watcher
            _volumeWatcher = new VolumeWatcher();
            _volumeWatcher.VolumeChanged += OnSystemVolumeChanged;
            _volumeWatcher.Start();

            // Pre-allocate reusable buffer for 100% async non-blocking Raw Input (mouse + keyboard; never drops on timeout)
            _rawBuf = Marshal.AllocHGlobal(RawBufSize);

            // Load portable user settings (catcursor.ini next to exe)
            _isFirstRun = !File.Exists(GetSettingsPath());
            LoadSettings();
            RollAllBehaviorBudgets();

            // Tray icon & menu
            _tray = new NotifyIcon();
            _tray.Text = T("桌面小猫光标（左键设置面板｜右键快捷菜单）", "Cat Cursor (Left-click: Settings | Right-click: Menu)");
            _tray.Icon = CatRenderer.CreateTrayIcon(_skin);
            _tray.Visible = true;
            _tray.MouseClick += OnTrayClick;
            _tray.ContextMenuStrip = BuildTrayMenu();

            // Restore previously selected custom skin if present
            if (!string.IsNullOrEmpty(_savedCustomSkinName))
            {
                for (int i = 0; i < _discoveredSkins.Count; i++)
                {
                    if (string.Equals(_discoveredSkins[i].Name, _savedCustomSkinName, StringComparison.OrdinalIgnoreCase))
                    {
                        SelectCustomSkin(_discoveredSkins[i], true);
                        break;
                    }
                }
            }

            // Trim one-time startup buffers (WAV synthesis, tray icon) so steady working set stays lean
            GC.Collect(2, GCCollectionMode.Optimized);
            GC.WaitForPendingFinalizers();
            try
            {
                using (Process p = Process.GetCurrentProcess())
                {
                    Native.SetProcessWorkingSetSize(p.Handle, (IntPtr)(-1), (IntPtr)(-1));
                }
            }
            catch { }

            // Initialize hardware Direct3D 11 GPU SDF raymarcher (zero-stutter ~0.3ms/frame; automatic CPU fallback)
            _gpuSdf = new GpuSdfRenderer(CanvasPx, CanvasPx);

            // DWM VSync-locked animation loop (exact display refresh sync — zero WM_TIMER beat stutter!)
            _clock.Start();
            _lastClockSec = 0.0;
            StartVsyncLoop();

            // Non-blocking silent update check a few seconds after launch
            StartDelayedUpdateCheck();
        }

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            SyncPartnerVisibility();
            if (_isFirstRun)
            {
                _isFirstRun = false;
                try
                {
                    _tray.ShowBalloonTip(
                        4500,
                        T("CatCursor 小猫已就位", "CatCursor Ready"),
                        T("左键托盘图标打开设置与玩法指南；按住小猫身体可拎去任务栏休息。",
                          "Click the tray icon for preferences & play guide; drag cat to taskbar to rest."),
                        ToolTipIcon.Info);
                }
                catch { }
            }
        }

        private void SyncPartnerVisibility()
        {
            bool shouldShow = _dualCatEnabled && !_paused && !_hiddenForFullscreen;
            if (shouldShow)
            {
                if (_partnerCat == null || _partnerCat.IsDisposed)
                {
                    _partnerCat = new PartnerCatForm();
                    _partnerCat.ResetNear(_catX, _catY, _scale);
                }
                if (!_partnerCat.Visible)
                {
                    _partnerCat.ResetNear(_catX, _catY, _scale);
                    _partnerCat.Show();
                }
                _partnerCat.MarkDirty();
            }
            else
            {
                if (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.Visible)
                {
                    _partnerCat.Hide();
                }
            }
        }

        private float RollRange(float minVal, float maxVal)
        {
            return minVal + (float)(_rng.NextDouble() * (maxVal - minVal));
        }

        private float RollPerchRestBudget()
        {
            switch (_personality)
            {
                case CatPersonality.Aloof:   return RollRange(85f, 155f);
                case CatPersonality.Lazy:    return RollRange(105f, 185f);
                case CatPersonality.Clingy:  return RollRange(14f, 28f);
                case CatPersonality.Chaotic: return RollRange(28f, 62f);
                default:                     return RollRange(48f, 96f);
            }
        }

        private float RollAwakePlayBudget()
        {
            switch (_personality)
            {
                case CatPersonality.Aloof:   return RollRange(10f, 28f);
                case CatPersonality.Lazy:    return RollRange(8f, 24f);
                case CatPersonality.Clingy:  return RollRange(45f, 110f);
                case CatPersonality.Chaotic: return RollRange(22f, 65f);
                default:                     return RollRange(18f, 55f);
            }
        }

        private float RollPerchIdleBudget()
        {
            switch (_personality)
            {
                case CatPersonality.Aloof:   return RollRange(5f, 13f);
                case CatPersonality.Lazy:    return RollRange(4f, 11f);
                case CatPersonality.Clingy:  return RollRange(18f, 38f);
                case CatPersonality.Chaotic: return RollRange(12f, 26f);
                default:                     return RollRange(7f, 18f);
            }
        }

        private float RollPerchNapBudget()
        {
            switch (_personality)
            {
                case CatPersonality.Lazy:    return RollRange(8f, 18f);
                case CatPersonality.Chaotic: return RollRange(18f, 36f);
                default:                     return RollRange(12f, 30f);
            }
        }

        private float RollFloorNapBudget()
        {
            return (_personality == CatPersonality.Lazy) ? RollRange(4.5f, 9.5f) : RollRange(9f, 20f);
        }

        private void RollAllBehaviorBudgets()
        {
            _perchRestBudget = RollPerchRestBudget();
            _awakePlayBudget = RollAwakePlayBudget();
            _perchIdleBudget = RollPerchIdleBudget();
            _perchNapBudget = RollPerchNapBudget();
            _floorNapBudget = RollFloorNapBudget();
            _perchWalkSpeed = RollRange(125f, 185f);
        }

        private float PickOrganicPerchX(float minX, float maxX)
        {
            if (maxX <= minX + 10f) return Clamp(_catX, minX, maxX);
            // Organic diagonal stroll offset (80..220px * scale) instead of robotic 90-deg vertical drop!
            float mag = RollRange(80f, 220f) * _scale;
            float spaceLeft = _catX - minX;
            float spaceRight = maxX - _catX;
            float preferDir;
            if (spaceRight < mag * 0.65f && spaceLeft >= spaceRight) preferDir = -1f;
            else if (spaceLeft < mag * 0.65f && spaceRight >= spaceLeft) preferDir = 1f;
            else if (Math.Abs(_targetX - _catX) > 35f * _scale)
            {
                // Slightly favor the side away from the cursor (70%) with organic randomness (30%)
                float awayDir = (_catX >= _targetX) ? 1f : -1f;
                preferDir = (_rng.NextDouble() < 0.72) ? awayDir : -awayDir;
            }
            else
            {
                preferDir = (_rng.NextDouble() < 0.5) ? 1f : -1f;
            }
            return Clamp(_catX + preferDir * mag, minX, maxX);
        }

        private IntPtr GetSettingsHwnd()
        {
            return (_settingsForm != null && !_settingsForm.IsDisposed && _settingsForm.IsHandleCreated) ? _settingsForm.Handle : IntPtr.Zero;
        }

        private void TriggerWindowFling(float winVx, float winVy, Rectangle flingWork)
        {
            _windowAnchor.Detach();
            _perchPhase = 0;
            _perchDropStickyTimer = 0f;
            _perchTeaseWake = 0f;
            _selfPlayMode = false;
            _selfPlayWakeAccum = 0f;
            _isChasing = false;
            _settlingCircle = false;
            _imeAvoidActive = false;
            _imeAvoidHoldTimer = 0f;
            _skidPhase = 0;
            _pouncePhase = 0;
            _pounceArcLift = 0f;
            _shooPhase = 0;
            _carryPhase = 0;
            _fallReturnToPerch = false;
            _fallExcludeHwnd = IntPtr.Zero;
            _overrideDuration = 0f;
            _sustainedTypingTimer = 0f;
            _scruffPending = false;
            _pressOwnedByCat = false;
            SetClickThrough(true);
            if (IsHandleCreated)
            {
                try { Native.ReleaseCapture(); } catch { }
            }

            _flingCooldown = WindowAnchorTracker.FlingCooldownSeconds;
            _flingWorkArea = flingWork;
            LockWorkArea(flingWork);

            _catVx = Clamp(winVx * 0.60f, -1100f * _scale, 1100f * _scale);
            if (Math.Abs(_catVx) < 140f * _scale)
            {
                _catVx = (_facingX >= 0f ? 180f : -180f) * _scale;
            }
            _catVy = Clamp(winVy * 0.35f, -320f * _scale, 120f * _scale) - 520f * _scale;
            _flingPhase = 1;
            _flingTimer = 0f;
            _state = CatState.FlingAirborne;
            _stateTime = 0f;
            if (_soundEnabled)
            {
                CatSound.PlayMeow(0.62f, GetActiveMeowWav());
            }
            _forceRender = true;
        }

        private void ComputeFlingRetreatTarget(float cursorVisX, float cursorVisY, float minSafeDist, float fwMinX, float fwMaxX, float fwMinY, float fwFloorY)
        {
            float rx = _catX - cursorVisX;
            float ry = (_catY - 2f * _scale) - cursorVisY;
            float rDist = (float)Math.Sqrt(rx * rx + ry * ry);
            if (rDist < 1f) { rx = -_facingX; ry = 0f; }
            else { rx /= rDist; ry /= rDist; }

            float goalDist = minSafeDist + 48f * _scale;
            float candX = Clamp(cursorVisX + rx * goalDist, fwMinX, fwMaxX);
            float candY = Clamp(cursorVisY + ry * goalDist, fwMinY, fwFloorY);
            float cdx = candX - cursorVisX;
            float cdy = candY - cursorVisY;
            if ((float)Math.Sqrt(cdx * cdx + cdy * cdy) < minSafeDist + 40f * _scale)
            {
                float tDist = minSafeDist + 46f * _scale;
                float tx1 = Clamp(cursorVisX - ry * tDist, fwMinX, fwMaxX);
                float ty1 = Clamp(cursorVisY + rx * tDist, fwMinY, fwFloorY);
                float tx2 = Clamp(cursorVisX + ry * tDist, fwMinX, fwMaxX);
                float ty2 = Clamp(cursorVisY - rx * tDist, fwMinY, fwFloorY);
                float d1 = (tx1 - cursorVisX) * (tx1 - cursorVisX) + (ty1 - cursorVisY) * (ty1 - cursorVisY);
                float d2 = (tx2 - cursorVisX) * (tx2 - cursorVisX) + (ty2 - cursorVisY) * (ty2 - cursorVisY);
                if (d1 >= d2) { candX = tx1; candY = ty1; }
                else { candX = tx2; candY = ty2; }
            }

            _flingRetreatX = candX;
            _flingRetreatY = candY;
        }

        private void TriggerAnchorStepOffFall(bool returnToPerch, IntPtr lostHwnd)
        {
            float carryHopVy = _anchorHopVy;
            _anchorHopY = 0f;
            _anchorHopVy = 0f;
            _prevAnchorWinUpSpeed = 0f;
            _windowAnchor.Detach();
            _fallReturnToPerch = returnToPerch;
            _fallExcludeHwnd = lostHwnd;
            _perchPhase = 0;
            _perchDropStickyTimer = 0f;
            _perchTeaseWake = 0f;
            _selfPlayMode = false;
            _selfPlayWakeAccum = 0f;
            _isChasing = false;
            _settlingCircle = false;
            _pouncePhase = 0;
            _pounceArcLift = 0f;
            _skidPhase = 0;
            _overrideDuration = 0f;
            _imeAvoidActive = false;
            _imeAvoidHoldTimer = 0f;
            _sustainedTypingTimer = 0f;
            _carryPhase = 2;
            _fallBounceCount = 0;
            _fallPeakY = _catY;
            _fallSurfaceY = _catY;
            _fallMaxDropHeight = 0f;
            _catVx = 0f;
            _catVy = (carryHopVy < 0f) ? carryHopVy : (30f * _scale);
            _carrySwing = 0f;
            _carrySwingVel = 0f;
            _state = CatState.Falling;
            _stateTime = 0f;
            SetClickThrough(true);
            if (IsHandleCreated)
            {
                try { Native.ReleaseCapture(); } catch { }
            }
            Native.POINT catPt = new Native.POINT { x = (int)Math.Round(_catX), y = (int)Math.Round(_catY) };
            Rectangle dropWork = GetWorkAreaFast(catPt);
            LockWorkArea(dropWork);
            IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
            Native.FindDropLedgeBelow(_catX, _catY, dropWork, Handle, partnerHwnd, GetSettingsHwnd(), lostHwnd, _scale, out _fallLandY, out _fallLandHwnd);
            _forceRender = true;
        }

        private void TriggerAnchorPopUp(bool returnToPerch, float upSpeed, Rectangle popWork)
        {
            _windowAnchor.Detach();
            _fallReturnToPerch = returnToPerch;
            _fallExcludeHwnd = IntPtr.Zero;
            _perchPhase = 0;
            _perchDropStickyTimer = 0f;
            _perchTeaseWake = 0f;
            _selfPlayMode = false;
            _selfPlayWakeAccum = 0f;
            _isChasing = false;
            _settlingCircle = false;
            _pouncePhase = 0;
            _pounceArcLift = 0f;
            _skidPhase = 0;
            _imeAvoidActive = false;
            _imeAvoidHoldTimer = 0f;
            _sustainedTypingTimer = 0f;
            _overrideDuration = 0f;
            _scruffPending = false;
            _pressOwnedByCat = false;

            LockWorkArea(popWork);
            float popSpeed = Clamp(upSpeed * 0.55f, 190f * _scale, 660f * _scale);
            float availRise = Math.Max(0f, _catY - (popWork.Top + 42f * _scale));
            float maxSafePop = (float)Math.Sqrt(2f * 2150f * _scale * availRise);
            popSpeed = Math.Min(popSpeed, maxSafePop);

            _catVx = 0f;
            _catVy = -popSpeed;
            _carryPhase = 2;
            _fallBounceCount = 0;
            _fallPeakY = _catY;
            _fallSurfaceY = _catY;
            _fallMaxDropHeight = 0f;
            _carrySwing = 0f;
            _carrySwingVel = 0f;
            _state = CatState.Falling;
            _stateTime = 0f;
            SetClickThrough(true);
            if (IsHandleCreated)
            {
                try { Native.ReleaseCapture(); } catch { }
            }
            IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
            Native.FindDropLedgeBelow(_catX, _catY, popWork, Handle, partnerHwnd, GetSettingsHwnd(), IntPtr.Zero, _scale, out _fallLandY, out _fallLandHwnd);
            _forceRender = true;
        }

        private bool FindWindowPerchTarget(Rectangle workArea, out float px, out float py, out IntPtr targetHwnd, out Native.RECT targetRect)
        {
            px = _catX;
            py = workArea.Bottom - 26f * _scale;
            targetHwnd = IntPtr.Zero;
            targetRect = new Native.RECT();

            float catHalfW = 38f * _scale;
            IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
            IntPtr settingsHwnd = GetSettingsHwnd();
            IntPtr fg = Native.GetForegroundWindow();

            if (fg != IntPtr.Zero && fg != Handle && fg != partnerHwnd && fg != settingsHwnd && !Native.IsShellDesktopClass(fg))
            {
                Native.RECT r;
                if (Native.TryGetVisibleWindowBounds(fg, out r))
                {
                    int w = r.Right - r.Left;
                    int h = r.Bottom - r.Top;
                    // Floating window with enough headroom above its top border to perch cleanly on the frame!
                    if (w >= 300 && h >= 160 && r.Top >= workArea.Top + (int)(58f * _scale + 6f) && r.Top <= workArea.Bottom - (int)(85f * _scale))
                    {
                        float minX = Math.Max(workArea.Left + catHalfW + 10f, r.Left + 70f * _scale);
                        float maxX = Math.Min(workArea.Right - catHalfW - 10f, r.Right - 175f * _scale); // keep clear of min/max/close buttons
                        if (maxX > minX + 20f)
                        {
                            float candX = PickOrganicPerchX(minX, maxX);
                            if (!Native.IsTopEdgeStripOccluded(fg, candX, r.Top, 24f * _scale, Handle, partnerHwnd, settingsHwnd))
                            {
                                px = candX;
                                py = r.Top - 16f * _scale;
                                targetHwnd = fg;
                                targetRect = r;
                                return true;
                            }
                        }
                    }
                }
            }

            // Maximized or desktop foreground -> cozy perch flush on top of the bottom taskbar shelf!
            // Feet sit right on workArea.Bottom (groundCy = cy + 32*scale) so belly & paws rest on the bar
            // while the dangling tail gently curls over the taskbar rim!
            float tbMinX = workArea.Left + catHalfW + 40f * _scale;
            float tbMaxX = workArea.Right - catHalfW - 40f * _scale;
            px = PickOrganicPerchX(tbMinX, tbMaxX);
            py = workArea.Bottom - 34f * _scale;
            targetHwnd = IntPtr.Zero;
            return true;
        }

        private void LockWorkArea(Rectangle wa)
        {
            _lockedWorkArea = wa;
            _hasLockedWorkArea = true;
        }

        private void EvaluateImeAvoidance(Rectangle workArea, float catHalfW, float catTop, float catBottom)
        {
            float catBoxHalfW = 36f * _scale;
            float catBoxTop = 44f * _scale;
            float catBoxBottom = 34f * _scale;
            float pad = 42f * _scale;

            float caretX, caretY;
            long caretAge;
            if (_caretTracker != null && _caretTracker.TryGetCaret(out caretX, out caretY, out caretAge))
            {
                Native.POINT cPt = new Native.POINT { x = (int)Math.Round(caretX), y = (int)Math.Round(caretY) };
                Rectangle cWork = GetWorkAreaFast(cPt);
                bool nearBottom = (cWork.Bottom - caretY) < 160f * _scale;

                float boxMinX = caretX - 45f * _scale;
                float boxMaxX = caretX + 320f * _scale;
                float boxMinY = nearBottom ? (caretY - 125f * _scale) : (caretY - 36f * _scale);
                float boxMaxY = nearBottom ? (caretY + 60f * _scale) : (caretY + 115f * _scale);

                float catMinX = _catX - catBoxHalfW;
                float catMaxX = _catX + catBoxHalfW;
                float catMinY = _catY - catBoxTop;
                float catMaxY = _catY + catBoxBottom;

                bool overlaps = (catMaxX > boxMinX && catMinX < boxMaxX && catMaxY > boxMinY && catMinY < boxMaxY);
                if (!overlaps) return;

                // Hysteresis lock: if already avoiding and the locked safe spot still clears the updated box
                // (and caret hasn't jumped to a new line), keep parked steadily with zero per-keystroke jitter.
                if (_imeAvoidActive)
                {
                    float lockMinX = _imeAvoidTargetX - catBoxHalfW;
                    float lockMaxX = _imeAvoidTargetX + catBoxHalfW;
                    float lockMinY = _imeAvoidTargetY - catBoxTop;
                    float lockMaxY = _imeAvoidTargetY + catBoxBottom;
                    bool lockStillOverlaps = (lockMaxX > boxMinX && lockMinX < boxMaxX && lockMaxY > boxMinY && lockMinY < boxMaxY);
                    bool lineChanged = Math.Abs(caretY - _imeAvoidLineY) > 28f * _scale;
                    if (!lockStillOverlaps || (!lineChanged && !overlaps)) return;
                }

                float safeMinX = cWork.Left + catHalfW;
                float safeMaxX = Math.Max(safeMinX, cWork.Right - catHalfW);
                float safeMinY = cWork.Top + catTop;
                float safeMaxY = Math.Max(safeMinY, cWork.Bottom - catBottom);

                // Candidates: 0=Above, 1=Above-Left, 2=Left, 3=Below (fallback)
                float[] candX = new float[4];
                float[] candY = new float[4];
                candX[0] = Clamp(_catX, safeMinX, safeMaxX);
                candY[0] = Clamp(boxMinY - catBoxBottom - pad, safeMinY, safeMaxY);
                candX[1] = Clamp(boxMinX - catBoxHalfW - pad, safeMinX, safeMaxX);
                candY[1] = Clamp(Math.Min(_catY, caretY - 24f * _scale), safeMinY, safeMaxY);
                candX[2] = Clamp(boxMinX - catBoxHalfW - pad, safeMinX, safeMaxX);
                candY[2] = Clamp(_catY, safeMinY, safeMaxY);
                candX[3] = Clamp(_catX, safeMinX, safeMaxX);
                candY[3] = Clamp(boxMaxY + catBoxTop + pad, safeMinY, safeMaxY);

                // Preference tiers: normal favors Above / Above-Left; near-bottom favors Left / higher Above
                int[] tier = nearBottom ? new int[] { 0, 1, 0, 2 } : new int[] { 0, 0, 1, 2 };
                int bestIdx = -1;
                int bestTier = 99;
                float bestDistSq = float.MaxValue;
                for (int i = 0; i < 4; i++)
                {
                    float cxMin = candX[i] - catBoxHalfW;
                    float cxMax = candX[i] + catBoxHalfW;
                    float cyMin = candY[i] - catBoxTop;
                    float cyMax = candY[i] + catBoxBottom;
                    bool stillHits = (cxMax > boxMinX && cxMin < boxMaxX && cyMax > boxMinY && cyMin < boxMaxY);
                    if (stillHits) continue;

                    float dx = candX[i] - _catX;
                    float dy = candY[i] - _catY;
                    float distSq = dx * dx + dy * dy;
                    if (tier[i] < bestTier || (tier[i] == bestTier && distSq < bestDistSq))
                    {
                        bestTier = tier[i];
                        bestDistSq = distSq;
                        bestIdx = i;
                    }
                }

                if (bestIdx < 0)
                {
                    bestIdx = nearBottom ? 2 : 0;
                }

                _imeAvoidActive = true;
                _imeAvoidTargetX = candX[bestIdx];
                _imeAvoidTargetY = candY[bestIdx];
                _imeAvoidLineY = caretY;
                _imeAvoidHoldTimer = 3.0f;
                return;
            }

            // Conservative fallback when the app exposes no OS caret (e.g., GPU terminal / game):
            // nudge aside once only if the cat actually sits right under the pointer's lower-right IME zone.
            if (!_imeAvoidActive
                && _catX >= _targetX - 30f * _scale && _catX <= _targetX + 120f * _scale
                && _catY >= _targetY - 25f * _scale && _catY <= _targetY + 95f * _scale)
            {
                float safeMinX = workArea.Left + catHalfW;
                float safeMaxX = Math.Max(safeMinX, workArea.Right - catHalfW);
                float safeMinY = workArea.Top + catTop;
                float safeMaxY = Math.Max(safeMinY, workArea.Bottom - catBottom);

                float rawLeftX = _targetX - 30f * _scale - catBoxHalfW - pad;
                float rawUpY = _targetY - 25f * _scale - catBoxBottom - pad;
                float leftX = Clamp(rawLeftX, safeMinX, safeMaxX);
                float leftY = Clamp(_catY, safeMinY, safeMaxY);
                float upX = Clamp(_catX, safeMinX, safeMaxX);
                float upY = Clamp(rawUpY, safeMinY, safeMaxY);

                bool leftFits = (rawLeftX >= safeMinX);
                bool upFits = (rawUpY >= safeMinY);
                float dLeft = Math.Abs(leftX - _catX) + Math.Abs(leftY - _catY);
                float dUp = Math.Abs(upX - _catX) + Math.Abs(upY - _catY);

                if (upFits && (!leftFits || dUp <= dLeft))
                {
                    _imeAvoidTargetX = upX;
                    _imeAvoidTargetY = upY;
                }
                else
                {
                    _imeAvoidTargetX = leftX;
                    _imeAvoidTargetY = leftY;
                }
                _imeAvoidLineY = _targetY;
                _imeAvoidHoldTimer = 3.0f;
                _imeAvoidActive = true;
            }
        }

        private bool IsSqueezedPassThrough()
        {
            float eff = (_squeezeTarget > _squeezeVisual)
                ? Math.Max(_squeezeVisual, _squeezeTarget * 0.92f)
                : _squeezeVisual;
            return _squeezeTarget > 0.08f || eff > 0.08f;
        }

        internal void InvalidatePaperCatSnapshot()
        {
            _paperCatDirty = true;
        }

        internal void ResetLiquidAndCrushState()
        {
            _squeezeTarget = 0f;
            _squeezeVisual = 0f;
            _squeezeVel = 0f;
            _anchorHopY = 0f;
            _anchorHopVy = 0f;
            _prevAnchorWinUpSpeed = 0f;
            _crushPhase = 0;
            _crushTimer = 0f;
            _haloTimer = 0f;
            _crushWorkArea = Rectangle.Empty;
        }

        private void TriggerCrushFlat(IntPtr anchorHwnd, Rectangle workArea)
        {
            if (_crushCooldown > 0f)
            {
                // Cooldown fallback: gracefully detach & drop to taskbar without triggering high-drop anger.
                _windowAnchor.Detach();
                _squeezeTarget = 0f;
                _squeezeVisual = 0f;
                _squeezeVel = 0f;
                _skipHighDropAngry = true;
                SetClickThrough(true);
                if (IsHandleCreated) { try { Native.ReleaseCapture(); } catch { } }
                TriggerAnchorStepOffFall(_perchPhase == 2, anchorHwnd);
                return;
            }

            _crushCooldown = 10.0f;
            _windowAnchor.Detach();
            _perchPhase = 0;
            _perchTravelMode = 0;
            _perchTravelTargetWindow = false;
            _perchDropStickyTimer = 0f;
            _perchTeaseWake = 0f;
            _selfPlayMode = false;
            _selfPlayWakeAccum = 0f;
            _carryPhase = 0;
            _carrySnapActive = false;
            _carrySnapSettling = false;
            _flingPhase = 0;
            _flingTimer = 0f;
            _isChasing = false;
            _settlingCircle = false;
            _imeAvoidActive = false;
            _imeAvoidHoldTimer = 0f;
            _sustainedTypingTimer = 0f;
            _pouncePhase = 0;
            _pounceArcLift = 0f;
            _skidPhase = 0;
            _overrideDuration = 0f;
            _scruffPending = false;
            _pressOwnedByCat = false;
            _squeezeTarget = 0f;
            _squeezeVisual = 0f;
            _squeezeVel = 0f;

            SetClickThrough(true);
            if (IsHandleCreated) { try { Native.ReleaseCapture(); } catch { } }

            _crushWorkArea = workArea;
            LockWorkArea(workArea);
            _catVx = 0f;
            _catVy = 0f;
            _catY = Math.Max(_catY, workArea.Top + 26f * _scale);
            _crushStartX = _catX;
            _crushStartY = _catY;
            _crushBoomX = _catX;
            _crushBoomY = _catY;
            _crushPhase = 1;
            _crushTimer = 0f;
            _state = CatState.Idle;
            _stateTime = 0f;
            if (_soundEnabled)
            {
                CatSound.PlayMeow(0.45f, GetActiveMeowWav());
            }
            _forceRender = true;
        }

        private void ClearPendingInteractionQueues()
        {
            Interlocked.Exchange(ref _pendingWheelDelta, 0);
            Interlocked.Exchange(ref _pendingLeftClick, 0);
            Interlocked.Exchange(ref _pendingLeftUp, 0);
            Interlocked.Exchange(ref _pendingRightClick, 0);
            Interlocked.Exchange(ref _pendingMiddleClick, 0);
            Interlocked.Exchange(ref _pendingKeyEnter, 0);
            Interlocked.Exchange(ref _pendingKeyBackspace, 0);
            Interlocked.Exchange(ref _pendingKeyNormal, 0);
            Interlocked.Exchange(ref _pendingVolumeEvent, 0);
            Interlocked.Exchange(ref _pendingCatPress, 0);
            _shakeFlips.Clear();
            _circleSpinAccum = 0f;
            _leftDown = false;
            _dragAccumDist = 0;
            _scruffPending = false;
            _pressOwnedByCat = false;
            _imeAvoidActive = false;
            _imeAvoidHoldTimer = 0f;
            _sustainedTypingTimer = 0f;
            _timeSinceLastKey = 99f;
            _flingPostPassThrough = false;
            if (_perchPhase == 1 || _perchTravelMode != 0)
            {
                _perchPhase = 0;
                _windowAnchor.Detach();
            }
            _perchTravelMode = 0;
            _perchTravelTargetWindow = false;
            _perchTravelTimer = 0f;
            _perchPopLandedSquash = false;
            _carrySnapActive = false;
            _carrySnapHwnd = IntPtr.Zero;
            _carrySnapSettling = false;
            _carrySnapSettleTimer = 0f;
            _skipHighDropAngry = false;
            ResetLiquidAndCrushState();
            if (_carryPhase != 0 || _flingPhase != 0)
            {
                _carryPhase = 0;
                _flingPhase = 0;
                _flingTimer = 0f;
                _flingRetreatRetries = 0;
                _flingWorkArea = Rectangle.Empty;
                _hasLockedWorkArea = false;
                _fallReturnToPerch = false;
                _fallExcludeHwnd = IntPtr.Zero;
                _carrySwing = 0f;
                _carrySwingVel = 0f;
                _fallBounceCount = 0;
                _catVx = 0f;
                _catVy = 0f;
                _state = CatState.Idle;
                _stateTime = 0f;
            }
            if (IsHandleCreated)
            {
                try { Native.ReleaseCapture(); } catch { }
            }
            if (_partnerCat != null && !_partnerCat.IsDisposed)
            {
                _partnerCat.ClearQueuedReaction();
            }
        }

        private void ReclampActiveTargets(Rectangle workArea, bool monitorLost)
        {
            float catHalfW = 38f * _scale;
            float catTop = 42f * _scale;
            float catBottom = 36f * _scale;
            float minX = workArea.Left + catHalfW;
            float maxX = Math.Max(minX, workArea.Right - catHalfW);
            float minY = workArea.Top + catTop;
            float maxY = Math.Max(minY, workArea.Bottom - catBottom);

            if (monitorLost)
            {
                _carrySnapSettling = false;
                _carrySnapActive = false;
                _skipHighDropAngry = false;
                ResetLiquidAndCrushState();
            }
            if (_flingPhase != 0 && monitorLost)
            {
                _flingPhase = 0;
                _flingTimer = 0f;
                _flingWorkArea = Rectangle.Empty;
                _catX = Clamp(_catX, minX, maxX);
                _catY = Clamp(_catY, minY, maxY);
                _catVx = 0f;
                _catVy = 0f;
            }
            if (_carryPhase == 2 && monitorLost)
            {
                _catX = Clamp(_catX, minX, maxX);
                _catY = Clamp(_catY, minY, maxY);
                _catVx = 0f;
                _catVy = 0f;
                _fallExcludeHwnd = IntPtr.Zero;
                _fallLandHwnd = IntPtr.Zero;
                _fallLandY = workArea.Bottom - 34f * _scale;
            }
            if (_shooPhase != 0)
            {
                _shooX = Clamp(workArea.Right - 48f * _scale, minX, maxX);
                _shooY = Clamp(workArea.Bottom - 40f * _scale, minY, maxY);
                if (monitorLost)
                {
                    _catX = Clamp(_catX, minX, maxX);
                    _catY = Clamp(_catY, minY, maxY);
                    _catVx = 0f;
                    _catVy = 0f;
                }
            }
            if (_selfPlayMode && (!_windowAnchor.HasAnchor || monitorLost))
            {
                float zoneMin = Clamp(workArea.Left + catHalfW + 18f * _scale, minX, maxX);
                float zoneMax = Clamp(workArea.Right - catHalfW - 18f * _scale, zoneMin, maxX);
                if (monitorLost || _catX < zoneMin || _catX > zoneMax)
                {
                    _catX = Clamp(_catX, zoneMin, Math.Max(zoneMin, zoneMax));
                    _catY = Clamp(_catY, minY, maxY);
                    _catVx = 0f;
                    _catVy = 0f;
                    _selfPlayHomeX = _catX;
                    if (monitorLost)
                    {
                        _windowAnchor.Detach();
                        _selfPlayHomeY = workArea.Bottom - 34f * _scale;
                        _catY = _selfPlayHomeY;
                    }
                    else
                    {
                        _selfPlayHomeY = Clamp(_selfPlayHomeY, minY, Math.Max(minY, workArea.Bottom - 34f * _scale));
                    }
                    float halfSpan = 175f * _scale;
                    _selfPlayMinX = Clamp(_selfPlayHomeX - halfSpan, zoneMin, Math.Max(zoneMin, zoneMax));
                    _selfPlayMaxX = Clamp(_selfPlayHomeX + halfSpan, _selfPlayMinX, Math.Max(_selfPlayMinX, zoneMax));
                    _selfPlayWalkX = Clamp(_selfPlayWalkX, _selfPlayMinX, _selfPlayMaxX);
                }
                else
                {
                    _selfPlayHomeX = Clamp(_selfPlayHomeX, minX, maxX);
                    _selfPlayHomeY = Clamp(_selfPlayHomeY, minY, Math.Max(minY, workArea.Bottom - 34f * _scale));
                    _selfPlayMinX = Clamp(_selfPlayMinX, zoneMin, zoneMax);
                    _selfPlayMaxX = Clamp(_selfPlayMaxX, _selfPlayMinX, zoneMax);
                    _selfPlayWalkX = Clamp(_selfPlayWalkX, _selfPlayMinX, _selfPlayMaxX);
                }
            }
            if (_perchPhase != 0 && (!_windowAnchor.HasAnchor || monitorLost))
            {
                if (monitorLost)
                {
                    _perchPhase = 0;
                    _perchTravelMode = 0;
                    _perchTravelTargetWindow = false;
                    _carrySnapSettling = false;
                    _carrySnapActive = false;
                    _windowAnchor.Detach();
                    _catX = Clamp(_catX, minX, maxX);
                    _catY = Clamp(_catY, minY, maxY);
                    _catVx = 0f;
                    _catVy = 0f;
                }
                else
                {
                    _perchX = Clamp(_perchX, minX, maxX);
                    _perchY = Clamp(_perchY, minY, Math.Max(minY, workArea.Bottom - 34f * _scale));
                }
            }
        }

        private void BeginPerchTravel(bool toSelfPlay)
        {
            _perchTravelToSelfPlay = toSelfPlay;
            _perchTravelTargetWindow = _windowAnchor.HasAnchor;
            _perchStartX = _catX;
            _perchStartY = _catY;
            _perchTravelTimer = 0f;
            _perchPopLandedSquash = false;
            _perchSitTimer = 0f;
            _catVx = 0f;
            _catVy = 0f;
            _isChasing = false;
            _settlingCircle = false;
            _pouncePhase = 0;
            _pounceArcLift = 0f;
            _skidPhase = 0;
            _imeAvoidActive = false;
            _imeAvoidHoldTimer = 0f;
            _sustainedTypingTimer = 0f;
            _overrideDuration = 0f;
            _scruffPending = false;
            _pressOwnedByCat = false;
            _carrySnapActive = false;
            _carrySnapSettling = false;
            SetClickThrough(true);
            if (IsHandleCreated)
            {
                try { Native.ReleaseCapture(); } catch { }
            }

            float dx = _perchX - _catX;
            float dy = _perchY - _catY;
            float travelDist = (float)Math.Sqrt(dx * dx + dy * dy);
            if (travelDist <= 260f * _scale)
            {
                _perchTravelMode = 1;
                _perchTravelDuration = Clamp(0.32f + travelDist / Math.Max(1f, 1600f * _scale), 0.32f, 0.42f);
                _perchHopArcH = Clamp(26f * _scale + travelDist * 0.14f, 26f * _scale, 68f * _scale);
                _perchPhase = 1;
                _targetYawDeg = (Math.Abs(dx) > 6f) ? Clamp(dx / Math.Max(120f * _scale, 1f) * 42f, -45f, 45f) : 0f;
                if (Math.Abs(dx) > 6f) _facingX = (dx >= 0f) ? 1f : -1f;
                _state = CatState.PounceLeap;
                _stateTime = 0f;
            }
            else
            {
                _perchTravelMode = 2;
                _perchTravelDuration = 0.36f;
                _perchPhase = 1;
                _targetYawDeg = 0f;
                _state = CatState.PounceCrouch;
                _stateTime = 0f;
            }
            _forceRender = true;
        }

        private void StartPerchNow()
        {
            _shooPhase = 0;
            _selfPlayMode = false;
            Native.POINT cur;
            Native.GetCursorPos(out cur);
            Rectangle workArea = GetWorkAreaFast(cur);
            IntPtr targetHwnd;
            Native.RECT targetRect;
            if (FindWindowPerchTarget(workArea, out _perchX, out _perchY, out targetHwnd, out targetRect))
            {
                LockWorkArea(workArea);
                if (targetHwnd != IntPtr.Zero)
                    _windowAnchor.Attach(targetHwnd, targetRect, _perchX, _scale, workArea);
                else
                    _windowAnchor.Detach();
                _perchWalkSpeed = RollRange(135f, 185f);
                _perchNapBudget = RollPerchNapBudget();
                _perchRestBudget = RollPerchRestBudget();
                _perchYawDeg = (_targetX >= _perchX) ? 38f : -38f;
                BeginPerchTravel(false);
            }
        }

        private void SendToTaskbarSelfPlay()
        {
            _shooPhase = 0;
            _selfPlayMode = false;
            Native.POINT cur;
            Native.GetCursorPos(out cur);
            Rectangle workArea = GetWorkAreaFast(cur);
            float catHalfW = 38f * _scale;
            float tbMinX = workArea.Left + catHalfW + 40f * _scale;
            float tbMaxX = workArea.Right - catHalfW - 40f * _scale;
            _perchX = PickOrganicPerchX(tbMinX, tbMaxX);
            _perchY = workArea.Bottom - 34f * _scale;
            _windowAnchor.Detach();
            LockWorkArea(workArea);
            BeginPerchTravel(true);
        }

        private void EnterSelfPlayMode(float landX, float landY, IntPtr landHwnd, Rectangle workArea)
        {
            float catHalfW = 38f * _scale;
            LockWorkArea(workArea);
            _selfPlayMode = true;
            _selfPlayHomeX = landX;
            _selfPlayHomeY = landY;
            float zoneMin = workArea.Left + catHalfW + 18f * _scale;
            float zoneMax = workArea.Right - catHalfW - 18f * _scale;
            if (landHwnd != IntPtr.Zero)
            {
                Native.RECT wr;
                if (Native.TryGetVisibleWindowBounds(landHwnd, out wr))
                {
                    float wMin, wMax;
                    WindowAnchorTracker.ComputeHorizontalBounds(wr, workArea, _scale, out wMin, out wMax);
                    if (wMax > wMin + 12f)
                    {
                        zoneMin = wMin;
                        zoneMax = wMax;
                        _selfPlayHomeX = Clamp(landX, zoneMin, zoneMax);
                        _windowAnchor.Attach(landHwnd, wr, _selfPlayHomeX, _scale, workArea);
                    }
                    else
                    {
                        _windowAnchor.Detach();
                        _selfPlayHomeY = workArea.Bottom - 34f * _scale;
                    }
                }
                else
                {
                    _windowAnchor.Detach();
                    _selfPlayHomeY = workArea.Bottom - 34f * _scale;
                }
            }
            else
            {
                _windowAnchor.Detach();
            }
            float halfSpan = 175f * _scale;
            _selfPlayMinX = Clamp(_selfPlayHomeX - halfSpan, zoneMin, Math.Max(zoneMin, zoneMax));
            _selfPlayMaxX = Clamp(_selfPlayHomeX + halfSpan, _selfPlayMinX, Math.Max(_selfPlayMinX, zoneMax));
            _selfPlayWalkX = _selfPlayHomeX;
            _selfPlayAct = 0; // Start by loafing & quietly glancing at what you're doing, then curl up to sleep
            _selfPlayActTimer = 7.0f + (float)_rng.NextDouble() * 4.0f;
            _selfPlayActElapsed = 0f;
            _selfPlayYawDeg = (_targetX >= _selfPlayHomeX) ? 34f : -34f;
            _selfPlayWakeAccum = 0f;
            _perchPhase = 0;
            _perchDropStickyTimer = 0f;
            _shooPhase = 0;
            _isChasing = false;
            _settlingCircle = false;
            _pouncePhase = 0;
            _overrideDuration = 0f;
            _imeAvoidActive = false;
            _imeAvoidHoldTimer = 0f;
            _sustainedTypingTimer = 0f;
            _state = CatState.WindowPeek;
            _stateTime = 0f;
            _forceRender = true;
        }

        private void PickNextSelfPlayAct()
        {
            // Real-cat standby rhythm: ~82% sleeping or lazily cracking an eye open to watch what you're doing;
            // only rarely stretching, shifting spots, or chasing a stray butterfly!
            int prev = _selfPlayAct;
            int next;
            double r = _rng.NextDouble();
            if (prev == 1)
            {
                // Just finished a long nap -> usually just cracks eyes open to see what you're up to
                if (r < 0.68) next = 0;      // Loaf & quietly glance at you
                else if (r < 0.82) next = 5; // Post-nap lazy stretch
                else if (r < 0.90) next = 2; // Shift to a comfier spot nearby
                else if (r < 0.97) next = 4; // Rare golden butterfly distraction
                else next = 3;               // Very rare silly spin
            }
            else
            {
                // After glancing / stretching / strolling -> mostly curls right back up to nap!
                if (r < 0.78) next = 1;      // Deep cozy sleep (28~48s)
                else if (r < 0.90 && prev != 0) next = 0; // Loaf & glance at you
                else if (r < 0.95 && prev != 5) next = 5; // Lazy stretch
                else if (r < 0.98 && prev != 2) next = 2; // Short stroll
                else next = 4;               // Rare butterfly
            }
            if (next == 2 && (_selfPlayMaxX - _selfPlayMinX) < 42f * _scale) next = 1;

            _selfPlayAct = next;
            _selfPlayActElapsed = 0f;
            switch (next)
            {
                case 0: // Crack eyes open & loaf quietly watching what you're doing
                    _selfPlayActTimer = 8.5f + (float)_rng.NextDouble() * 6.5f;
                    _selfPlayYawDeg = (_targetX >= _catX) ? 34f : -34f;
                    _state = CatState.WindowPeek;
                    _stateTime = 0f;
                    break;
                case 1: // Long peaceful nap (LieDown -> Sleep Zzz)
                    _selfPlayActTimer = 28.0f + (float)_rng.NextDouble() * 20.0f;
                    _selfPlayYawDeg = (_catX >= _selfPlayHomeX) ? -34f : 34f;
                    _state = CatState.LieDown;
                    _stateTime = 0f;
                    break;
                case 2: // Short leisurely shift to another spot nearby
                {
                    float candidate = _selfPlayMinX + (float)_rng.NextDouble() * Math.Max(1f, _selfPlayMaxX - _selfPlayMinX);
                    if (Math.Abs(candidate - _catX) < 36f * _scale)
                        candidate = (Math.Abs(_catX - _selfPlayMinX) > Math.Abs(_selfPlayMaxX - _catX)) ? _selfPlayMinX : _selfPlayMaxX;
                    _selfPlayWalkX = candidate;
                    _selfPlayActTimer = 5.5f + (float)_rng.NextDouble() * 2.5f;
                    _selfPlayYawDeg = (candidate >= _catX) ? 34f : -34f;
                    break;
                }
                case 3: // Rare silly 360 spin
                    _selfPlayActTimer = 2.6f + (float)_rng.NextDouble() * 0.8f;
                    _state = CatState.Purr;
                    _stateTime = 0f;
                    break;
                case 4: // Rare butterfly catch
                    _selfPlayActTimer = 5.5f + (float)_rng.NextDouble() * 2.0f;
                    _selfPlayYawDeg = (_targetX >= _catX) ? 14f : -14f;
                    _state = CatState.Butterfly;
                    _stateTime = 0f;
                    break;
                case 5: // Lazy post-nap stretch
                    _selfPlayActTimer = 2.5f + (float)_rng.NextDouble() * 0.8f;
                    _state = CatState.Drag;
                    _stateTime = 0f;
                    break;
            }
            _forceRender = true;
        }

        private void ExitSelfPlayMode(bool withMeow)
        {
            if (!_selfPlayMode) return;
            _selfPlayMode = false;
            _selfPlayWakeAccum = 0f;
            _perchPhase = 0;
            _windowAnchor.Detach();
            _perchDropStickyTimer = 0f;
            _awakeSessionTimer = 0f;
            _idleSeconds = 0f;
            _moodIgnoreTimer = 0f;
            _isChasing = true;
            _didSettleCircle = false;
            _settlingCircle = false;
            TriggerState(CatState.WakeUp, 0.52f);
            if (withMeow && _soundEnabled && _petSoundCooldown <= 0f)
            {
                CatSound.PlayMeow(0.55f, GetActiveMeowWav());
                _petSoundCooldown = 1.2f;
            }
            _forceRender = true;
        }

        private void ShooToCorner()
        {
            _selfPlayMode = false;
            _windowAnchor.Detach();
            _selfPlayWakeAccum = 0f;
            Native.POINT catPt = new Native.POINT { x = (int)Math.Round(_catX), y = (int)Math.Round(_catY) };
            Rectangle workArea = GetWorkAreaFast(catPt);
            LockWorkArea(workArea);
            _shooX = workArea.Right - 48f * _scale;
            _shooY = workArea.Bottom - 40f * _scale;
            _shooPhase = 1;
            _shooSitTimer = 0f;
            _shooCooldown = 0.65f;
            _pouncePhase = 0;
            _pounceArcLift = 0f;
            _pounceTeaseAccum = 0f;
            _perchPhase = 0;
            _settlingCircle = false;
            _didSettleCircle = false;
            _isChasing = false;
            _imeAvoidActive = false;
            _imeAvoidHoldTimer = 0f;
            _sustainedTypingTimer = 0f;
            _typingGazeTimer = 0f;
            _isExhausted = false;
            _zoomiesActiveTimer = 0f;
            _moodIgnoreTimer = 0f;
            _petRubAccum = 0f;
            TriggerState(CatState.WakeUp, 0.22f);
            _forceRender = true;
        }

        private void BeginPounceCrouch(bool forcedDemo)
        {
            _shooPhase = 0;
            _perchPhase = 0;
            _windowAnchor.Detach();
            _settlingCircle = false;
            _didSettleCircle = false;
            _isChasing = false;
            _chasePendingTime = 0f;
            _isExhausted = false;
            _overrideDuration = 0f;
            _pouncePhase = 1;
            _pounceTimer = 0f;
            _pounceDuration = 0.85f;
            _pounceTeaseAccum = 0f;
            _pounceArcLift = 0f;
            _pounceForcedDemo = forcedDemo;
            _catVx = 0f;
            _catVy = 0f;
            _state = CatState.PounceCrouch;
            _stateTime = 0f;
            _forceRender = true;
        }

        private void RecallFromCorner(bool withPurr)
        {
            if (_shooPhase == 0) return;
            _shooPhase = 0;
            _shooSitTimer = 0f;
            _shooCooldown = 0.65f;
            _idleSeconds = 0f;
            _moodIgnoreTimer = 0f;
            _petRubAccum = 0f;
            if (withPurr)
            {
                TriggerState(CatState.Purr, 1.6f);
                if (_soundEnabled && _petSoundCooldown <= 0f) { CatSound.PlayPurr(); _petSoundCooldown = 1.6f; }
            }
            else
            {
                TriggerState(CatState.WakeUp, 0.55f);
            }
            _forceRender = true;
        }

        private void StartVsyncLoop()
        {
            _vsyncRunning = true;
            _vsyncThread = new Thread(VsyncLoopProc);
            _vsyncThread.IsBackground = true;
            _vsyncThread.Priority = ThreadPriority.AboveNormal;
            _vsyncThread.Name = "CatCursor-DwmVsync";
            _vsyncThread.Start();
        }

        private void VsyncLoopProc()
        {
            Stopwatch sw = Stopwatch.StartNew();
            int fastFlushStreak = 0;
            while (_vsyncRunning)
            {
                double t0 = sw.Elapsed.TotalMilliseconds;
                int hr = 0;
                try { hr = Native.DwmFlush(); }
                catch { hr = -1; }
                double waitedMs = sw.Elapsed.TotalMilliseconds - t0;

                if (_hiddenForFullscreen)
                {
                    fastFlushStreak = 0;
                    Thread.Sleep(180);
                }
                else if (hr != 0)
                {
                    fastFlushStreak = 0;
                    Thread.Sleep(_isCalmIdle ? 10 : 6);
                }
                else if (waitedMs < 0.5)
                {
                    // Guard ONLY against virtual display adapters (e.g. ToDesk) where DwmFlush returns immediately (<0.5ms) repeatedly,
                    // without throttling real 144Hz / 165Hz / 240Hz / 360Hz high-refresh displays!
                    fastFlushStreak++;
                    if (fastFlushStreak >= 4)
                    {
                        Thread.Sleep(_isCalmIdle ? 8 : 4);
                    }
                }
                else
                {
                    fastFlushStreak = 0;
                }

                if (!_vsyncRunning) break;
                IntPtr hwnd = _cachedHwnd;
                if (hwnd != IntPtr.Zero && Interlocked.CompareExchange(ref _vsyncPosted, 1, 0) == 0)
                {
                    if (!Native.PostMessage(hwnd, Native.WM_APP_VSYNC, IntPtr.Zero, IntPtr.Zero))
                    {
                        Interlocked.Exchange(ref _vsyncPosted, 0);
                    }
                }
            }
        }

        private Rectangle GetWorkAreaFast(Native.POINT pt)
        {
            IntPtr hMon = Native.MonitorFromPoint(pt, Native.MONITOR_DEFAULTTONEAREST);
            if (hMon != _cachedHMon || (_tickCount % 60) == 0)
            {
                Native.MONITORINFO mi = new Native.MONITORINFO();
                mi.cbSize = Marshal.SizeOf(typeof(Native.MONITORINFO));
                if (Native.GetMonitorInfo(hMon, ref mi))
                {
                    _cachedHMon = hMon;
                    _cachedWorkArea = Rectangle.FromLTRB(mi.rcWork.Left, mi.rcWork.Top, mi.rcWork.Right, mi.rcWork.Bottom);
                }
            }
            return _cachedWorkArea;
        }

        protected override CreateParams CreateParams
        {
            get
            {
                CreateParams cp = base.CreateParams;
                cp.ExStyle |= Native.WS_EX_LAYERED | Native.WS_EX_TRANSPARENT | Native.WS_EX_TOPMOST | Native.WS_EX_TOOLWINDOW | Native.WS_EX_NOACTIVATE;
                return cp;
            }
        }

        protected override bool ShowWithoutActivation
        {
            get { return true; }
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            _cachedHwnd = Handle;
            RegisterRawInputDevices();
        }

        private void RegisterRawInputDevices()
        {
            if (_rawInputRegistered) return;
            try
            {
                Native.RAWINPUTDEVICE[] rid = new Native.RAWINPUTDEVICE[2];
                // 0: Mouse (100% async non-blocking clicks & wheel; never dropped by LowLevelHooksTimeout!)
                rid[0].usUsagePage = 0x01;
                rid[0].usUsage = 0x02;
                rid[0].dwFlags = Native.RIDEV_INPUTSINK;
                rid[0].hwndTarget = Handle;
                // 1: Keyboard (passive async observer; never intercepts IME)
                rid[1].usUsagePage = 0x01;
                rid[1].usUsage = 0x06;
                rid[1].dwFlags = Native.RIDEV_INPUTSINK;
                rid[1].hwndTarget = Handle;
                _rawInputRegistered = Native.RegisterRawInputDevices(rid, 2, (uint)Marshal.SizeOf(typeof(Native.RAWINPUTDEVICE)));
            }
            catch { }
        }

        private void SetClickThrough(bool clickThrough)
        {
            if (_isClickThrough == clickThrough || !IsHandleCreated) return;
            _isClickThrough = clickThrough;
            int ex = Native.GetWindowLong(Handle, Native.GWL_EXSTYLE);
            if (clickThrough) ex |= Native.WS_EX_TRANSPARENT;
            else ex &= ~Native.WS_EX_TRANSPARENT;
            Native.SetWindowLong(Handle, Native.GWL_EXSTYLE, ex);
        }

        protected override void WndProc(ref Message m)
        {
            if (WM_SHOW_SETTINGS != 0 && m.Msg == WM_SHOW_SETTINGS)
            {
                OpenSettingsWindow();
                return;
            }
            if (m.Msg == Native.WM_APP_VSYNC)
            {
                try
                {
                    OnFrame();
                }
                finally
                {
                    Interlocked.Exchange(ref _vsyncPosted, 0);
                }
                return;
            }
            if (m.Msg == Native.WM_MOUSEACTIVATE)
            {
                // Never steal keyboard focus from the user's editor/chat when clicking or dragging the cat!
                m.Result = (IntPtr)Native.MA_NOACTIVATE;
                return;
            }
            if (m.Msg == Native.WM_LBUTTONDOWN && !_isClickThrough && !_fullClickThrough && !_paused && !_hiddenForFullscreen && _crushPhase == 0 && !IsSqueezedPassThrough() && _flingPhase == 0 && !_flingPostPassThrough && _perchTravelMode == 0 && !_carrySnapSettling && _carryPhase != 2)
            {
                Native.POINT pt;
                Native.GetCursorPos(out pt);
                _catPressX = pt.x;
                _catPressY = pt.y;
                _pressOwnedByCat = true;
                Interlocked.Increment(ref _pendingCatPress);
                Native.SetCapture(Handle);
                return;
            }
            if (m.Msg == Native.WM_LBUTTONUP)
            {
                Native.ReleaseCapture();
                return;
            }
            if (m.Msg == Native.WM_INPUT && !_paused && !_hiddenForFullscreen && _rawBuf != IntPtr.Zero)
            {
                ProcessRawInput(m.LParam);
            }
            base.WndProc(ref m);
        }

        private void ProcessRawInput(IntPtr hRawInput)
        {
            uint headerSize = (uint)Marshal.SizeOf(typeof(Native.RAWINPUTHEADER));
            uint dwSize = RawBufSize;
            uint res = Native.GetRawInputData(hRawInput, Native.RID_INPUT, _rawBuf, ref dwSize, headerSize);
            if (res == uint.MaxValue || res < headerSize) return;

            try
            {
                uint dwType = (uint)Marshal.ReadInt32(_rawBuf, 0);
                if (dwType == Native.RIM_TYPEMOUSE)
                {
                    Native.RAWINPUT_MOUSE raw = (Native.RAWINPUT_MOUSE)Marshal.PtrToStructure(_rawBuf, typeof(Native.RAWINPUT_MOUSE));
                    ushort bf = raw.mouse.usButtonFlags;
                    if (bf == 0) return;

                    if ((bf & Native.RI_MOUSE_LEFT_BUTTON_DOWN) != 0)
                    {
                        _leftDown = true;
                        _dragAccumDist = 0;
                        Interlocked.Increment(ref _pendingLeftClick);
                    }
                    if ((bf & Native.RI_MOUSE_LEFT_BUTTON_UP) != 0)
                    {
                        _leftDown = false;
                        _dragAccumDist = 0;
                        Interlocked.Increment(ref _pendingLeftUp);
                    }
                    if ((bf & Native.RI_MOUSE_RIGHT_BUTTON_DOWN) != 0)
                    {
                        Interlocked.Increment(ref _pendingRightClick);
                    }
                    if ((bf & Native.RI_MOUSE_MIDDLE_BUTTON_DOWN) != 0)
                    {
                        Interlocked.Increment(ref _pendingMiddleClick);
                    }
                    if ((bf & Native.RI_MOUSE_WHEEL) != 0)
                    {
                        short delta = (short)raw.mouse.usButtonData;
                        Interlocked.Add(ref _pendingWheelDelta, delta);
                    }
                }
                else if (dwType == Native.RIM_TYPEKEYBOARD && _keyboardEnabled)
                {
                    Native.RAWINPUT_KEYBOARD raw = (Native.RAWINPUT_KEYBOARD)Marshal.PtrToStructure(_rawBuf, typeof(Native.RAWINPUT_KEYBOARD));
                    bool isKeyDown = (raw.keyboard.Flags & Native.RI_KEY_BREAK) == 0
                                     && (raw.keyboard.Message == Native.WM_KEYDOWN || raw.keyboard.Message == Native.WM_SYSKEYDOWN);
                    if (isKeyDown)
                    {
                        ushort vk = raw.keyboard.VKey;
                        // Ignore pure modifiers, Win/F-keys, PrintScreen, and media/volume keys so shortcuts & screenshots don't trigger typing
                        bool isIgnoredKey =
                            (vk >= 0x10 && vk <= 0x14) || // Shift, Ctrl, Alt, Pause, CapsLock
                            vk == 0x1B ||                 // Esc
                            vk == 0x2C ||                 // PrintScreen
                            (vk >= 0x5B && vk <= 0x5D) || // Win / Apps
                            (vk >= 0x70 && vk <= 0x87) || // F1-F24
                            (vk >= 0xA0 && vk <= 0xB7);   // L/R Modifiers & Media/Volume keys
                        bool shortcutChordHeld =
                            (Native.GetAsyncKeyState(0x11) < 0) || // Ctrl
                            (Native.GetAsyncKeyState(0x12) < 0) || // Alt
                            (Native.GetAsyncKeyState(0x5B) < 0) || // LWin
                            (Native.GetAsyncKeyState(0x5C) < 0);   // RWin
                        if (!isIgnoredKey && !shortcutChordHeld)
                        {
                            if (vk == Native.VK_RETURN)
                            {
                                Interlocked.Increment(ref _pendingKeyEnter);
                            }
                            else if (vk == Native.VK_BACK || vk == Native.VK_DELETE)
                            {
                                Interlocked.Increment(ref _pendingKeyBackspace);
                            }
                            else
                            {
                                Interlocked.Increment(ref _pendingKeyNormal);
                            }
                        }
                    }
                }
            }
            catch { }
        }

        private void OnSystemVolumeChanged(float vol, bool muted)
        {
            if (_paused || _hiddenForFullscreen) return;
            _pendingVolumeMilli = (int)(vol * 1000f);
            Interlocked.Increment(ref _pendingVolumeEvent);
        }

        private static float Clamp(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }

        private bool TryStartOvershootSkid(float cursorVisX, float cursorVisY, float catVisY, float minSafeDist)
        {
            if (_skidPhase != 0 || _mouseSpeedSmooth >= 160f) return false;
            if (_carryPhase != 0 || _shooPhase != 0 || _perchPhase != 0 || _selfPlayMode
                || _state == CatState.SpinAndFall || _state == CatState.Sleep || _state == CatState.LieDown) return false;

            float distFactor = Clamp((_chaseRunDist / _scale - 140f) / 480f, 0f, 1f);
            float timeFactor = Clamp((_chaseRunTime - 0.16f) / 0.50f, 0f, 1f);
            float speedFactor = Clamp((_chasePeakSpeed - 240f) / 680f, 0f, 1f);
            float momentum = distFactor * 0.55f + speedFactor * 0.30f + timeFactor * 0.15f;
            if (_chaseRunDist <= 135f * _scale || _chasePeakSpeed <= 240f || momentum < 0.14f) return false;

            float vLen = (float)Math.Sqrt(_catVx * _catVx + _catVy * _catVy);
            float sx, sy;
            if (vLen >= 40f)
            {
                sx = _catVx / vLen;
                sy = _catVy / vLen;
            }
            else
            {
                float tx = cursorVisX - _catX;
                float ty = cursorVisY - catVisY;
                float tLen = (float)Math.Sqrt(tx * tx + ty * ty);
                if (tLen > 1f) { sx = tx / tLen; sy = ty / tLen; }
                else { sx = -_approachDirX; sy = -_approachDirY; }
            }

            // Pure straight-line Newtonian momentum skid: preserve exact incoming direction & speed (no bounce/deflection!)
            float incomingSpeed = Clamp(Math.Max(vLen, _catSpeedSmooth * 0.88f), 160f * _scale, 1250f * _scale);
            _skidIntensity = Clamp(0.42f + momentum * 0.58f, 0.42f, 1.0f);
            float targetSkidDist = (28f + momentum * 48f + momentum * momentum * 120f) * _scale;
            _skidDirX = sx;
            _skidDirY = sy;
            _skidSpeed = incomingSpeed;
            _skidFriction = Clamp(_skidSpeed / Math.Max(targetSkidDist, 22f * _scale), 3.6f, 12.0f);
            _skidAnchorMouseX = cursorVisX;
            _skidAnchorMouseY = cursorVisY;
            _chaseRunDist = 0f;
            _chaseRunTime = 0f;
            _chasePeakSpeed = 0f;
            _brakeAmount = Math.Max(_brakeAmount, _skidIntensity);
            _isChasing = false;
            _chasePendingTime = 0f;
            _catVx = _skidDirX * _skidSpeed;
            _catVy = _skidDirY * _skidSpeed;
            _skidPhase = 1;
            _skidTimer = 0f;
            return true;
        }

        private void StartPlayfulBatLunge(float amount)
        {
            float dx = _targetX - _catX;
            float dy = _targetY - _catY;
            float d = (float)Math.Sqrt(dx * dx + dy * dy);
            if (d > 6f)
            {
                _lungeDirX = dx / d;
                _lungeDirY = dy / d;
                _lungeAmount = Math.Min(amount, Math.Max(0f, d - 18f * _scale));
                _targetYawDeg = (float)(Math.Atan2(dx, dy) * 180.0 / Math.PI);
            }
        }

        private bool IsCursorInPetZone(float mx, float my)
        {
            // Tight body+head silhouette ellipse with strictly +14px margin (within 10-20px around the cat)
            float dx = mx - _catX;
            float dy = my - (_catY - 4f * _scale);
            float rx = 24f * _scale + 14f;
            float ry = 26f * _scale + 14f;
            float nx = dx / rx;
            float ny = dy / ry;
            return (nx * nx + ny * ny) <= 1.0f;
        }

        private void TriggerState(CatState next, float duration)
        {
            _state = next;
            _stateTime = 0f;
            _overrideDuration = duration;
            _forceRender = true;
        }

        private void OnFrame()
        {
            if (_paused) return;
            double nowSec = _clock.Elapsed.TotalSeconds;

            // Fullscreen game / video auto-hide check (~every 0.40s, zero CPU/GPU while hidden)
            if (_autoHideFullscreen && (nowSec - _lastFullscreenCheckSec >= 0.40 || _lastFullscreenCheckSec < 0.0))
            {
                _lastFullscreenCheckSec = nowSec;
                IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
                bool isFs = Native.IsForegroundFullscreen(Handle, partnerHwnd);
                if (isFs != _hiddenForFullscreen)
                {
                    _hiddenForFullscreen = isFs;
                    ClearPendingInteractionQueues();
                    Visible = !isFs && !_paused;
                    SyncPartnerVisibility();
                    if (!isFs)
                    {
                        _forceRender = true;
                        _lastClockSec = nowSec;
                    }
                }
            }
            else if (!_autoHideFullscreen && _hiddenForFullscreen)
            {
                _hiddenForFullscreen = false;
                ClearPendingInteractionQueues();
                Visible = !_paused;
                SyncPartnerVisibility();
                _forceRender = true;
            }
            if (_hiddenForFullscreen) return;

            float dt = (float)(nowSec - _lastClockSec);
            _lastClockSec = nowSec;
            if (dt < 0.001f) dt = 0.001f;
            if (dt > 0.05f) dt = 0.05f;

            _globalTime += dt;
            _stateTime += dt;
            _tickCount++;

            if (_meowBubbleTimer > 0f) _meowBubbleTimer -= dt;
            if (_overrideDuration > 0f) _overrideDuration -= dt;
            if (_demoSleepPending)
            {
                if (_state != CatState.LieDown)
                {
                    _demoSleepPending = false;
                }
                else if (_overrideDuration <= 0f)
                {
                    _demoSleepPending = false;
                    TriggerState(CatState.Sleep, 6.5f);
                }
            }
            if (_petSoundCooldown > 0f) _petSoundCooldown -= dt;
            if (_moodIgnoreTimer > 0f) _moodIgnoreTimer = Math.Max(0f, _moodIgnoreTimer - dt);
            if (_aloofDodgeCooldown > 0f) _aloofDodgeCooldown = Math.Max(0f, _aloofDodgeCooldown - dt);
            if (_zoomiesActiveTimer > 0f) _zoomiesActiveTimer = Math.Max(0f, _zoomiesActiveTimer - dt);
            if (_typingComboDecay > 0f)
            {
                _typingComboDecay -= dt;
                if (_typingComboDecay <= 0f) _typingCombo = 0;
            }
            if (_shooCooldown > 0f) _shooCooldown = Math.Max(0f, _shooCooldown - dt);
            if (_pounceCooldown > 0f) _pounceCooldown = Math.Max(0f, _pounceCooldown - dt);
            if (_perchDropStickyTimer > 0f) _perchDropStickyTimer = Math.Max(0f, _perchDropStickyTimer - dt);
            if (_landSquash > 0f) _landSquash = Math.Max(0f, _landSquash - dt * 2.4f);
            if (_brakeAmount > 0f)
            {
                float brakeDecay = _isChasing ? 7.5f : 2.6f;
                _brakeAmount = Math.Max(0f, _brakeAmount - dt * brakeDecay);
            }
            bool wasChasing = _isChasing;
            if (_landPauseTimer > 0f) _landPauseTimer = Math.Max(0f, _landPauseTimer - dt);
            if (_scrollPassTimer > 0f) _scrollPassTimer = Math.Max(0f, _scrollPassTimer - dt);
            if (_flingCooldown > 0f) _flingCooldown = Math.Max(0f, _flingCooldown - dt);
            if (_crushCooldown > 0f) _crushCooldown = Math.Max(0f, _crushCooldown - dt);
            if (_haloTimer > 0f) _haloTimer = Math.Max(0f, _haloTimer - dt);
            _timeSinceLastKey += dt;
            if (_imeAvoidHoldTimer > 0f)
            {
                _imeAvoidHoldTimer -= dt;
                if (_imeAvoidHoldTimer <= 0f)
                {
                    _imeAvoidHoldTimer = 0f;
                    _imeAvoidActive = false;
                }
            }
            if (_typingGazeTimer > 0f)
            {
                _typingGazeTimer -= dt;
            }
            if (_runHeadingHoldTimer > 0f) _runHeadingHoldTimer = Math.Max(0f, _runHeadingHoldTimer - dt);

            // Periodic volume poll fallback every ~160ms
            if ((_tickCount % 16) == 0) _volumeWatcher.PollFallback();

            // 1. Read cursor pos & instantaneous velocity
            Native.POINT cur;
            Native.GetCursorPos(out cur);

            // Dynamically disable click-through ONLY when hovering directly on the cat's tight body (or carrying it),
            // so dragging the cat by the scruff NEVER selects text or drags elements in the window underneath!
            // If user starts a text drag OUTSIDE the cat (!_pressOwnedByCat), stays 100% click-through!
            float catInteractRadius = 42f * _scale;
            float hitDist = (float)Math.Sqrt((cur.x - _catX) * (cur.x - _catX) + (cur.y - (_catY - 6f * _scale)) * (cur.y - (_catY - 6f * _scale)));
            if (_flingPostPassThrough && hitDist > catInteractRadius + 16f * _scale)
            {
                _flingPostPassThrough = false;
            }
            bool squeezePassThrough = IsSqueezedPassThrough();
            bool wantInteractive = !_fullClickThrough && !_paused && !_hiddenForFullscreen
                && _scrollPassTimer <= 0f
                && _crushPhase == 0
                && !squeezePassThrough
                && _flingPhase == 0
                && !_flingPostPassThrough
                && _perchTravelMode == 0
                && !_carrySnapSettling
                && _carryPhase != 2
                && (_carryPhase == 1 || _scruffPending || (_leftDown && _pressOwnedByCat) || (!_leftDown && _shooPhase != 1 && hitDist <= catInteractRadius));
            SetClickThrough(!wantInteractive);
            int dxMove = cur.x - _lastMouseX;
            float frameDx = cur.x - _targetX;
            float frameDy = cur.y - _targetY;
            float moveDelta = (float)Math.Sqrt(frameDx * frameDx + frameDy * frameDy);
            float instantSpeed = moveDelta / dt;
            float speedBlend = 1f - (float)Math.Exp(-14.0 * dt);
            _mouseSpeedSmooth = _mouseSpeedSmooth * (1f - speedBlend) + instantSpeed * speedBlend;

            if (moveDelta > 0.8f)
            {
                _lastUserActivityTime = _globalTime;
                if (hitDist <= 220f * _scale)
                {
                    _lastCursorNearTime = _globalTime;
                }
                bool nearCatForWake = (hitDist <= Math.Max(220f, 240f * _scale));
                bool eagerMode = (_personality == CatPersonality.Clingy);
                // Distant mouse movement (or dragging a window titlebar with _leftDown) NEVER startles a resting/sleeping/self-play cat!
                if (!_leftDown && _flingPhase == 0 && !_selfPlayMode && _shooPhase == 0 && _perchPhase == 0 && (_state == CatState.Sleep || _state == CatState.LieDown)
                    && (nearCatForWake || eagerMode))
                {
                    TriggerState(CatState.WakeUp, 0.55f);
                }
                // Only reset idleSeconds if awake OR mouse came nearby (so distant motion doesn't pull a sleeping cat out of Sleep!)
                if (_flingPhase == 0 && !_selfPlayMode && ((_perchPhase == 0 && _state != CatState.Sleep && _state != CatState.LieDown) || nearCatForWake || eagerMode))
                {
                    if (_idleSeconds > 1.0f)
                    {
                        _perchIdleBudget = RollPerchIdleBudget();
                        _floorNapBudget = RollFloorNapBudget();
                    }
                    _idleSeconds = 0f;
                    _settlingCircle = false;
                    _didSettleCircle = false;
                }
                // Real-cat taskbar resting behavior:
                // Only wake off perch in Snappy/InstantLock/Clingy, OR when the user actually strolls around NEAR the cat!
                // Never treat holding left button to drag a window titlebar as teasing/waking the perched cat.
                if (moveDelta > 4.0f && _carryPhase == 0 && _perchTravelMode == 0)
                {
                    if (!_leftDown && _perchPhase != 0 && _perchDropStickyTimer <= 0f)
                    {
                        if (eagerMode)
                        {
                            bool wasPerched = (_perchPhase == 2);
                            _perchPhase = 0;
                            _windowAnchor.Detach();
                            _anchorHopY = 0f;
                            _anchorHopVy = 0f;
                            _prevAnchorWinUpSpeed = 0f;
                            _awakeSessionTimer = 0f;
                            _awakePlayBudget = RollAwakePlayBudget();
                            _perchIdleBudget = RollPerchIdleBudget();
                            if (wasPerched && _overrideDuration <= 0f) TriggerState(CatState.WakeUp, 0.35f);
                        }
                        else if (_perchPhase == 2 && nearCatForWake && hitDist > 56f * _scale)
                        {
                            // Strolling/teasing right near the resting cat wakes it up to come follow you!
                            _perchTeaseWake += Math.Min(0.16f, moveDelta * 0.0042f);
                            if (_perchTeaseWake >= 0.55f)
                            {
                                _perchPhase = 0;
                                _windowAnchor.Detach();
                                _anchorHopY = 0f;
                                _anchorHopVy = 0f;
                                _prevAnchorWinUpSpeed = 0f;
                                _perchTeaseWake = 0f;
                                _awakeSessionTimer = 0f;
                                _awakePlayBudget = RollAwakePlayBudget();
                                _perchIdleBudget = RollPerchIdleBudget();
                                _isChasing = true;
                                _moodIgnoreTimer = 0f;
                                if (_overrideDuration <= 0f) TriggerState(CatState.WakeUp, 0.42f);
                            }
                        }
                    }
                    if (moveDelta > 14.0f)
                    {
                        _sustainedTypingTimer = 0f;
                    }
                    if (moveDelta > 16.0f)
                    {
                        _imeAvoidActive = false;
                        _imeAvoidHoldTimer = 0f;
                    }
                    _typingGazeTimer = 0f;
                    if (_caretTracker != null) _caretTracker.ClearCaret();
                    if (_state == CatState.Typing)
                    {
                        _overrideDuration = 0f;
                    }
                }
                if (_leftDown) _dragAccumDist += (int)moveDelta;
                if (Math.Abs(frameDx) > 0.5f && Math.Abs(frameDx) > Math.Abs(frameDy) * 0.8f)
                {
                    if ((frameDx > 0f && _facingAccumX < 0f) || (frameDx < 0f && _facingAccumX > 0f))
                    {
                        _facingAccumX = 0f;
                    }
                    _facingAccumX += frameDx;
                    if (_facingAccumX >= 18f) { _facingX = 1f; _facingAccumX = 18f; }
                    else if (_facingAccumX <= -18f) { _facingX = -1f; _facingAccumX = -18f; }
                }
                if (moveDelta > 1.5f)
                {
                    _facingY = Math.Max(-1f, Math.Min(1f, frameDy / moveDelta));
                }
            }
            else
            {
                _idleSeconds += dt;
            }

            // Shake & rapid-circle dizzy detection (decoupled from Purr & FollowMode!)
            long nowTick = Environment.TickCount;
            int dyMove = cur.y - _lastMouseY;
            if (Math.Abs(dxMove) > 14)
            {
                int dir = dxMove > 0 ? 1 : -1;
                if (_lastMoveDir != 0 && dir != _lastMoveDir)
                {
                    ShakeFlip sf = new ShakeFlip();
                    sf.Tick = nowTick;
                    sf.Dist = Math.Abs(dxMove);
                    _shakeFlips.Enqueue(sf);
                }
                _lastMoveDir = dir;
                _lastMouseX = cur.x;
            }
            if (Math.Abs(dyMove) > 14)
            {
                int dirY = dyMove > 0 ? 1 : -1;
                if (_lastMoveDirY != 0 && dirY != _lastMoveDirY)
                {
                    ShakeFlip sf = new ShakeFlip();
                    sf.Tick = nowTick;
                    sf.Dist = Math.Abs(dyMove);
                    _shakeFlips.Enqueue(sf);
                }
                _lastMoveDirY = dirY;
                _lastMouseY = cur.y;
            }
            while (_shakeFlips.Count > 0 && Math.Abs(nowTick - _shakeFlips.Peek().Tick) > 700)
            {
                _shakeFlips.Dequeue();
            }

            if (moveDelta > 3.5f && _mouseSpeedSmooth > 220f)
            {
                float ux = frameDx / moveDelta;
                float uy = frameDy / moveDelta;
                if (_lastSpinDirX != 0f || _lastSpinDirY != 0f)
                {
                    float dAng = (float)Math.Atan2(_lastSpinDirX * uy - _lastSpinDirY * ux, _lastSpinDirX * ux + _lastSpinDirY * uy);
                    dAng = Clamp(dAng, -1.2f, 1.2f);
                    if (Math.Abs(dAng) > 0.02f)
                    {
                        if (_circleSpinAccum == 0f || (dAng > 0f) == (_circleSpinAccum > 0f))
                        {
                            _circleSpinAccum += dAng;
                        }
                        else if (Math.Abs(dAng) > 0.12f)
                        {
                            _circleSpinAccum = dAng;
                        }
                    }
                }
                _lastSpinDirX = ux;
                _lastSpinDirY = uy;
            }
            else
            {
                if (_circleSpinAccum > 0f) _circleSpinAccum = Math.Max(0f, _circleSpinAccum - dt * 4.5f);
                else if (_circleSpinAccum < 0f) _circleSpinAccum = Math.Min(0f, _circleSpinAccum + dt * 4.5f);
                if (_mouseSpeedSmooth < 100f) { _lastSpinDirX = 0f; _lastSpinDirY = 0f; }
            }

            float preDistToMouse = (float)Math.Sqrt((cur.x - _catX) * (cur.x - _catX) + (cur.y - (_catY - 6f * _scale)) * (cur.y - (_catY - 6f * _scale)));
            bool catBusyMoving = _isChasing || (_catSpeedSmooth > 45f) || _settlingCircle || (_perchPhase == 1) || (_shooPhase == 1) || (_pouncePhase != 0) || (_skidPhase != 0);
            bool catBusyAction = (_overrideDuration > 0f) && (
                _state == CatState.Roll || _state == CatState.Purr || _state == CatState.SpinAndFall
                || _state == CatState.Butterfly || _state == CatState.Stretch || _state == CatState.Meow
                || _state == CatState.Typing || _state == CatState.LeftPaw || _state == CatState.RightPaw
                || _state == CatState.BothPaws || _state == CatState.WakeUp
                || _state == CatState.Sleep || _state == CatState.LieDown || _state == CatState.Tired);

            bool allowDizzy = !_leftDown && (_crushPhase == 0) && (_perchTravelMode == 0) && !_carrySnapSettling && (_flingPhase == 0) && (_shooPhase == 0) && (_carryPhase == 0) && !_selfPlayMode
                && _state != CatState.SpinAndFall && _state != CatState.Sleep && _state != CatState.LieDown
                && (preDistToMouse <= 480f * _scale || _isChasing);
            if (allowDizzy && Math.Abs(nowTick - _lastShakeTriggerTick) > 1500)
            {
                int totalDist = 0;
                foreach (ShakeFlip f in _shakeFlips) totalDist += f.Dist;
                bool vigorousShake = (_shakeFlips.Count >= 6 && totalDist > 850f * _scale);
                bool dizzyCircle = (Math.Abs(_circleSpinAccum) >= (float)(2.15 * 2.0 * Math.PI));
                if (vigorousShake || dizzyCircle)
                {
                    _lastShakeTriggerTick = nowTick;
                    _shakeFlips.Clear();
                    _circleSpinAccum = 0f;
                    _skidPhase = 0;
                    _pouncePhase = 0;
                    _pounceArcLift = 0f;
                    _pounceTeaseAccum = 0f;
                    _perchPhase = 0;
                    _windowAnchor.Detach();
                    _isChasing = false;
                    _catVx = 0f; _catVy = 0f;
                    TriggerState(CatState.SpinAndFall, 2.8f);
                    if (_partnerCat != null && _partnerCat.Visible) _partnerCat.TriggerReaction(CatState.SpinAndFall, 2.6f, 0f);
                }
            }

            _targetX = cur.x;
            _targetY = cur.y;

            // 2. Process Volume change event (skipped while shooed napping in corner, solo self-play, or busy tumbling/carried)
            if (Interlocked.Exchange(ref _pendingVolumeEvent, 0) > 0 && _crushPhase == 0 && _perchTravelMode == 0 && !_carrySnapSettling && _flingPhase == 0 && _shooPhase == 0 && !_selfPlayMode && _carryPhase == 0 && _state != CatState.SpinAndFall)
            {
                _lastVolumeScalar = _pendingVolumeMilli / 1000f;
                _idleSeconds = 0f;
                _isChasing = false; // Stop & focus to meow rather than sliding mid-run
                TriggerState(CatState.Meow, 1.15f);
                _meowBubbleTimer = 1.25f;
                if (_partnerCat != null && _partnerCat.Visible) _partnerCat.TriggerReaction(CatState.Meow, 1.05f, 0f);
                if (_soundEnabled) CatSound.PlayMeow(_lastVolumeScalar, GetActiveMeowWav());
            }

            // 3. Process Scroll wheel
            int wheel = Interlocked.Exchange(ref _pendingWheelDelta, 0);
            if (wheel != 0)
            {
                _scrollPassTimer = 0.65f;
                SetClickThrough(true);
            }
            // Real-cat single-focus rule: only roll on wheel when the cat has ALREADY arrived beside the cursor
            // and is calmly hanging out (never rolls mid-chase or from across the screen!)
            bool nearCursorForPlay = (preDistToMouse <= 155f * _scale);
            if (wheel != 0 && nearCursorForPlay && !catBusyMoving
                && (!catBusyAction || _state == CatState.Roll)
                && _crushPhase == 0 && _perchTravelMode == 0 && !_carrySnapSettling && _flingPhase == 0 && _shooPhase == 0 && _carryPhase == 0 && _perchPhase == 0 && !_selfPlayMode
                && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.Tired
                && _state != CatState.SpinAndFall)
            {
                _idleSeconds = 0f;
                _isChasing = false;
                _rollVel = (wheel > 0 ? 540f : -540f);
                TriggerState(CatState.Roll, 0.55f);
                if (_partnerCat != null && _partnerCat.Visible && _partnerCat.IsCalmOrStationary)
                    _partnerCat.TriggerReaction(CatState.Roll, 0.55f, -_rollVel * 0.85f);
            }

            // 4. Process Mouse Clicks & Scruff-Grab Carry!
            //    - Hold & drag on cat (>=12px or >=0.22s): Pick up by the scruff & dangle/drop onto any window ledge!
            //    - Quick short click on cat: Click-to-Shoo to bottom-right corner nap (or recall back from corner)!
            int midClick = Interlocked.Exchange(ref _pendingMiddleClick, 0);
            int rightClick = Interlocked.Exchange(ref _pendingRightClick, 0);
            int leftClick = Interlocked.Exchange(ref _pendingLeftClick, 0);
            int leftUp = Interlocked.Exchange(ref _pendingLeftUp, 0);
            int catPress = Interlocked.Exchange(ref _pendingCatPress, 0);
            if (leftClick > 0 || rightClick > 0 || midClick > 0)
            {
                _sustainedTypingTimer = 0f;
            }
            bool nearCursorForBat = (preDistToMouse <= 165f * _scale);

            if (_fullClickThrough)
            {
                _pressOwnedByCat = false;
                _scruffPending = false;
            }
            else if (catPress > 0 && _crushPhase == 0 && _carryPhase == 0 && _flingPhase == 0 && !_flingPostPassThrough && _perchTravelMode == 0 && !_carrySnapSettling)
            {
                _pressOwnedByCat = true;
                _scruffPending = true;
                _scruffPressX = _catPressX;
                _scruffPressY = _catPressY;
                _scruffHoldTime = 0f;
            }

            if (catPress == 0 && leftUp == 0 && !_leftDown)
            {
                _pressOwnedByCat = false;
            }

            bool clickedOnCat = (catPress > 0) || _pressOwnedByCat;
            if (!clickedOnCat
                     && nearCursorForBat && !catBusyMoving && !catBusyAction
                     && _crushPhase == 0 && !IsSqueezedPassThrough()
                     && _perchTravelMode == 0 && !_carrySnapSettling && _flingPhase == 0 && _carryPhase == 0 && _shooPhase == 0 && _perchPhase == 0 && !_selfPlayMode
                     && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.Tired
                     && _state != CatState.SpinAndFall)
            {
                if (midClick > 0)
                {
                    _idleSeconds = 0f;
                    _isChasing = false;
                    _perchPhase = 0;
                    _perchDropStickyTimer = 0f;
                    StartPlayfulBatLunge(12f * _scale);
                    TriggerState(CatState.BothPaws, 0.72f);
                }
                else if (rightClick > 0)
                {
                    _idleSeconds = 0f;
                    _isChasing = false;
                    _perchPhase = 0;
                    _perchDropStickyTimer = 0f;
                    StartPlayfulBatLunge(9.5f * _scale);
                    TriggerState(CatState.RightPaw, 0.58f);
                }
                else if (leftClick > 0 && _pouncePhase == 0 && _perchDropStickyTimer <= 0f)
                {
                    _idleSeconds = 0f;
                    _isChasing = false;
                    _perchPhase = 0;
                    _perchDropStickyTimer = 0f;
                    StartPlayfulBatLunge(9.5f * _scale);
                    TriggerState(CatState.LeftPaw, 0.55f);
                }
            }

            if (_scruffPending)
            {
                float dragFromPress = (float)Math.Sqrt((cur.x - _scruffPressX) * (cur.x - _scruffPressX) + (cur.y - _scruffPressY) * (cur.y - _scruffPressY));
                if (_leftDown && leftUp == 0)
                {
                    _scruffHoldTime += dt;
                    if (dragFromPress >= 12f || _scruffHoldTime >= 0.22f)
                    {
                        // Transition into scruff-grab carry!
                        _scruffPending = false;
                        _carryPhase = 1;
                        _fallReturnToPerch = false;
                        _fallExcludeHwnd = IntPtr.Zero;
                        _carrySwing = 0f;
                        _carrySwingVel = 0f;
                        _selfPlayMode = false;
                        _selfPlayWakeAccum = 0f;
                        _shooPhase = 0;
                        _perchPhase = 0;
                        _perchDropStickyTimer = 0f;
                        _windowAnchor.Detach();
                        _pouncePhase = 0;
                        _pounceArcLift = 0f;
                        _settlingCircle = false;
                        _isChasing = false;
                        _isExhausted = false;
                        _overrideDuration = 0f;
                        _imeAvoidActive = false;
                        _imeAvoidHoldTimer = 0f;
                        _sustainedTypingTimer = 0f;
                        _state = CatState.Carried;
                        _stateTime = 0f;
                        if (_soundEnabled && _petSoundCooldown <= 0f)
                        {
                            CatSound.PlayMeow(0.42f, GetActiveMeowWav());
                            _petSoundCooldown = 1.2f;
                        }
                        _forceRender = true;
                    }
                }
                else
                {
                    // Quick short click released:
                    // - If resting on taskbar/ledge -> wake up to come play!
                    // - If napping in corner -> recall!
                    // - Otherwise -> Click-to-Shoo away to bottom-right corner!
                    _scruffPending = false;
                    if (_selfPlayMode)
                    {
                        ExitSelfPlayMode(true);
                    }
                    else if (_perchPhase == 2)
                    {
                        _perchPhase = 0;
                        _perchDropStickyTimer = 0f;
                        _windowAnchor.Detach();
                        _perchTeaseWake = 0f;
                        _sustainedTypingTimer = 0f;
                        _awakeSessionTimer = 0f;
                        _moodIgnoreTimer = 0f;
                        _isChasing = true;
                        TriggerState(CatState.WakeUp, 0.48f);
                        if (_soundEnabled && _petSoundCooldown <= 0f)
                        {
                            CatSound.PlayMeow(0.55f, GetActiveMeowWav());
                            _petSoundCooldown = 1.2f;
                        }
                    }
                    else if (_shooEnabled && _shooCooldown <= 0f)
                    {
                        if (_shooPhase == 0) ShooToCorner();
                        else if (_shooPhase == 2) RecallFromCorner(false);
                    }
                }
            }
            if (leftUp > 0 || !_leftDown)
            {
                _pressOwnedByCat = false;
            }

            // 4b. Process Keyboard Bongo Paws:
            // Single-focus rule: only tap paws when awake & stationary (never interrupts active running/rolling/butterfly!)
            int keyEnter = Interlocked.Exchange(ref _pendingKeyEnter, 0);
            int keyBack = Interlocked.Exchange(ref _pendingKeyBackspace, 0);
            int keyNorm = Interlocked.Exchange(ref _pendingKeyNormal, 0);
            bool catPerchedStationary = (_perchPhase == 2) || (_selfPlayMode && _selfPlayAct != 2);
            bool catSleepOrBusy = (_crushPhase != 0 || _perchTravelMode != 0 || _carrySnapSettling || _flingPhase != 0 || _shooPhase != 0 || _carryPhase != 0 || _perchPhase == 1 || _perchPhase == 3
                                   || _state == CatState.Sleep || _state == CatState.LieDown || _state == CatState.Tired
                                   || _state == CatState.SpinAndFall || _state == CatState.Meow);
            bool allowTypingInterrupt = !catSleepOrBusy && (!catBusyMoving || catPerchedStationary) && (!catBusyAction || _state == CatState.Typing);
            if ((keyEnter > 0 || keyBack > 0 || keyNorm > 0)
                && _shooPhase == 0
                && _state != CatState.Sleep && _state != CatState.LieDown)
            {
                // Always refresh last-key timestamp (even while carried/popped/falling) so high-drop typing protection never forgets active typing!
                _timeSinceLastKey = 0f;
                if (_imeAvoidActive && !catSleepOrBusy) _imeAvoidHoldTimer = 3.0f;
            }
            if (allowTypingInterrupt && (keyEnter > 0 || keyBack > 0 || keyNorm > 0))
            {
                _idleSeconds = 0f;
                _typingStrokeCount++;
                _typingCombo = Math.Min(99, _typingCombo + keyEnter + keyBack + keyNorm);
                _typingComboDecay = 1.2f;
                _typingGazeTimer = 6.0f;
                if (_caretTracker != null) _caretTracker.NotifyKeystroke();

                if (catPerchedStationary)
                {
                    // Stay firmly anchored on the window rim / taskbar — never float or detach while typing!
                    _perchSitTimer = Math.Min(_perchSitTimer, Math.Max(0f, _perchNapBudget - 2.0f));
                }
                if (keyEnter > 0)
                {
                    _typingHand = 2; // Both paws slam!
                    _state = CatState.Typing;
                    _stateTime = 0f;
                    _overrideDuration = 0.44f;
                    if (_partnerCat != null && _partnerCat.Visible && _partnerCat.IsCalmOrStationary) _partnerCat.TriggerReaction(CatState.Typing, 0.40f, 0f);
                }
                else if (keyBack > 0)
                {
                    _typingHand = 3; // Rapid scratch!
                    _state = CatState.Typing;
                    _stateTime = 0f;
                    _overrideDuration = 0.40f;
                    if (_partnerCat != null && _partnerCat.Visible && _partnerCat.IsCalmOrStationary) _partnerCat.TriggerReaction(CatState.Typing, 0.36f, 0f);
                }
                else
                {
                    _typingHand = (_typingHand == 0) ? 1 : 0; // Alternate left/right bongo paw!
                    _state = CatState.Typing;
                    _stateTime = 0f;
                    _overrideDuration = 0.40f;
                    if (_partnerCat != null && _partnerCat.Visible && _partnerCat.IsCalmOrStationary) _partnerCat.TriggerReaction(CatState.Typing, 0.36f, 0f);
                }
                _forceRender = true;
            }

            // 5. Living Kitten Yarn-Ball Play Physics vs Instant Lock (zero-alloc cached monitor rect)
            // Lock target monitor while shooed / in solo self-play / perched so multi-monitor cursor moves don't pull the cat away!
            Rectangle workArea;
            if (_crushPhase != 0 || _perchTravelMode != 0 || _carrySnapSettling || _flingPhase != 0 || _carryPhase == 2 || _shooPhase != 0 || _selfPlayMode || _perchPhase != 0)
            {
                if (_hasLockedWorkArea)
                {
                    if ((_tickCount % 30) == 0)
                    {
                        Point lockedCenter = new Point(_lockedWorkArea.Left + _lockedWorkArea.Width / 2, _lockedWorkArea.Top + _lockedWorkArea.Height / 2);
                        bool validScreen = false;
                        Screen[] allScreens = Screen.AllScreens;
                        for (int i = 0; i < allScreens.Length; i++)
                        {
                            if (allScreens[i].WorkingArea.Contains(lockedCenter)) { validScreen = true; break; }
                        }
                        if (!validScreen)
                        {
                            _lockedWorkArea = GetWorkAreaFast(cur);
                            ReclampActiveTargets(_lockedWorkArea, true);
                        }
                    }
                    workArea = _lockedWorkArea;
                }
                else
                {
                    workArea = GetWorkAreaFast(cur);
                    LockWorkArea(workArea);
                }
                ReclampActiveTargets(workArea, false);
            }
            else
            {
                _hasLockedWorkArea = false;
                workArea = GetWorkAreaFast(cur);
            }
            float catHalfW = 38f * _scale;
            float catTop = 42f * _scale;
            float catBottom = 36f * _scale;

            // Unified per-frame window anchor update (replaces legacy 25-frame polling for both perch and solo standby).
            // Runs before prevCatX/prevCatY capture so dragging a window carries the cat instantaneously without faking run speed.
            if (_windowAnchor.HasAnchor && _crushPhase == 0 && (_perchPhase != 0 || _selfPlayMode))
            {
                IntPtr anchorPartnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
                IntPtr anchorSettingsHwnd = GetSettingsHwnd();
                IntPtr anchorHwnd = _windowAnchor.WindowHandle;
                AnchorUpdateResult aRes = _windowAnchor.Update(dt, _catX, _scale, Handle, anchorPartnerHwnd, anchorSettingsHwnd, GetWorkAreaFast);
                if (aRes.Status == AnchorUpdateStatus.Valid)
                {
                    if ((_perchPhase == 1 || _perchPhase == 3) && aRes.SqueezeRatio > 0.15f)
                    {
                        _squeezeTarget = 0f;
                        if (_perchTravelMode == 3)
                        {
                            IntPtr badHwnd = _windowAnchor.WindowHandle;
                            bool returnToPerch = !_perchTravelToSelfPlay;
                            _perchTravelMode = 0;
                            _perchTravelTargetWindow = false;
                            _windowAnchor.Detach();
                            _skipHighDropAngry = true;
                            TriggerAnchorStepOffFall(returnToPerch, badHwnd);
                            workArea = _lockedWorkArea;
                        }
                        else
                        {
                            _windowAnchor.Detach();
                            _perchTravelTargetWindow = false;
                            float tbMinX = workArea.Left + catHalfW + 40f * _scale;
                            float tbMaxX = workArea.Right - catHalfW - 40f * _scale;
                            _perchX = PickOrganicPerchX(tbMinX, tbMaxX);
                            _perchY = workArea.Bottom - 34f * _scale;
                        }
                    }
                    else
                    {
                        LockWorkArea(aRes.WorkArea);
                        workArea = aRes.WorkArea;
                        bool winMoved = (Math.Abs(aRes.DeltaX) > 0.01f || Math.Abs(aRes.DeltaY) > 0.01f);
                        if (_perchPhase == 2 || _selfPlayMode)
                        {
                            float baseTargetY = aRes.TargetY;
                            float safeAnchorDt = (dt > 0.001f) ? dt : 0.001f;
                            float winUpSpeed = Math.Max(0f, Math.Max(-aRes.WinVy, -aRes.DeltaY / safeAnchorDt));
                            if (aRes.SqueezeRatio > 0.05f)
                            {
                                _anchorHopY = 0f;
                                _anchorHopVy = 0f;
                                _prevAnchorWinUpSpeed = 0f;
                            }
                            else
                            {
                                if (_anchorHopY < 0f || _anchorHopVy < 0f)
                                {
                                    // Window moving upward chases the airborne cat so it can NEVER pass through!
                                    _anchorHopY -= aRes.DeltaY;
                                    if (_anchorHopY >= 0f)
                                    {
                                        _anchorHopY = 0f;
                                        if (_anchorHopVy > 0f && aRes.DeltaY < -0.5f) _anchorHopVy = 0f;
                                    }
                                    _anchorHopVy += 2150f * _scale * safeAnchorDt;
                                    _anchorHopY += _anchorHopVy * safeAnchorDt;
                                    float minHop = (workArea.Top + 42f * _scale) - baseTargetY;
                                    if (_anchorHopY < minHop)
                                    {
                                        _anchorHopY = minHop;
                                        if (_anchorHopVy < 0f) _anchorHopVy = 0f;
                                    }
                                    if (_anchorHopY >= 0f)
                                    {
                                        _anchorHopY = 0f;
                                        _anchorHopVy = 0f;
                                        _squeezeVisual = Math.Max(_squeezeVisual, 0.16f);
                                    }
                                }
                                else if (_prevAnchorWinUpSpeed >= 380f * _scale
                                         && (winUpSpeed < _prevAnchorWinUpSpeed * 0.45f || Math.Abs(aRes.DeltaY) < 1f))
                                {
                                    float hopSpd = Clamp(_prevAnchorWinUpSpeed * 0.45f, 160f * _scale, 440f * _scale);
                                    float availRise = Math.Max(0f, baseTargetY - (workArea.Top + 44f * _scale));
                                    hopSpd = Math.Min(hopSpd, (float)Math.Sqrt(2f * 2150f * _scale * availRise));
                                    if (hopSpd > 20f)
                                    {
                                        _anchorHopVy = -hopSpd;
                                    }
                                }
                                _prevAnchorWinUpSpeed = Math.Max(winUpSpeed, _prevAnchorWinUpSpeed * (float)Math.Exp(-14.0 * safeAnchorDt));
                            }

                            if (_perchPhase == 2)
                            {
                                _squeezeTarget = aRes.SqueezeRatio;
                                _perchX = aRes.TargetX;
                                _perchY = baseTargetY;
                                if (winMoved || _anchorHopY < -0.1f || _anchorHopVy < 0f)
                                {
                                    _catX = _perchX;
                                    _catY = baseTargetY + _anchorHopY;
                                }
                            }
                            else
                            {
                                _squeezeTarget = aRes.SqueezeRatio;
                                _selfPlayMinX = aRes.MinX;
                                _selfPlayMaxX = aRes.MaxX;
                                _selfPlayHomeY = baseTargetY;
                                if (winMoved || _anchorHopY < -0.1f || _anchorHopVy < 0f)
                                {
                                    _catX = Clamp(_catX + aRes.DeltaX, aRes.MinX, aRes.MaxX);
                                    _catY = baseTargetY + _anchorHopY;
                                    _selfPlayHomeX = Clamp(_selfPlayHomeX + aRes.DeltaX, aRes.MinX, aRes.MaxX);
                                    _selfPlayWalkX = Clamp(_selfPlayWalkX + aRes.DeltaX, aRes.MinX, aRes.MaxX);
                                }
                                else
                                {
                                    _catX = Clamp(_catX, aRes.MinX, aRes.MaxX);
                                    _selfPlayHomeX = Clamp(_selfPlayHomeX, aRes.MinX, aRes.MaxX);
                                    _selfPlayWalkX = Clamp(_selfPlayWalkX, aRes.MinX, aRes.MaxX);
                                }
                            }
                        }
                        else if (_perchPhase == 1 || _perchPhase == 3)
                        {
                            _squeezeTarget = 0f;
                            _perchX = aRes.TargetX;
                            _perchY = aRes.TargetY;
                        }
                    }
                }
                else if (aRes.Status == AnchorUpdateStatus.CrushedFlat)
                {
                    if (_perchPhase == 1 || _perchPhase == 3)
                    {
                        _squeezeTarget = 0f;
                        if (_perchTravelMode == 3)
                        {
                            IntPtr badHwnd = _windowAnchor.WindowHandle;
                            bool returnToPerch = !_perchTravelToSelfPlay;
                            _perchTravelMode = 0;
                            _perchTravelTargetWindow = false;
                            _windowAnchor.Detach();
                            _skipHighDropAngry = true;
                            TriggerAnchorStepOffFall(returnToPerch, badHwnd);
                            workArea = _lockedWorkArea;
                        }
                        else
                        {
                            _windowAnchor.Detach();
                            _perchTravelTargetWindow = false;
                            float tbMinX = workArea.Left + catHalfW + 40f * _scale;
                            float tbMaxX = workArea.Right - catHalfW - 40f * _scale;
                            _perchX = PickOrganicPerchX(tbMinX, tbMaxX);
                            _perchY = workArea.Bottom - 34f * _scale;
                        }
                    }
                    else if (_perchPhase == 2 || _selfPlayMode)
                    {
                        TriggerCrushFlat(anchorHwnd, aRes.WorkArea);
                        workArea = _lockedWorkArea;
                    }
                }
                else if (aRes.Status == AnchorUpdateStatus.PoppedUp)
                {
                    _squeezeTarget = 0f;
                    if (_perchPhase == 1 || _perchPhase == 3)
                    {
                        if (_perchTravelMode == 3)
                        {
                            _perchTravelMode = 0;
                            _perchTravelTargetWindow = false;
                            TriggerAnchorStepOffFall(false, IntPtr.Zero);
                            workArea = _lockedWorkArea;
                        }
                        else
                        {
                            _windowAnchor.Detach();
                            _perchTravelTargetWindow = false;
                            float tbMinX = workArea.Left + catHalfW + 40f * _scale;
                            float tbMaxX = workArea.Right - catHalfW - 40f * _scale;
                            _perchX = PickOrganicPerchX(tbMinX, tbMaxX);
                            _perchY = workArea.Bottom - 34f * _scale;
                        }
                    }
                    else if (_perchPhase == 2)
                    {
                        TriggerAnchorPopUp(true, Math.Abs(aRes.FlingVy), aRes.WorkArea);
                        workArea = _lockedWorkArea;
                    }
                    else if (_selfPlayMode)
                    {
                        TriggerAnchorPopUp(false, Math.Abs(aRes.FlingVy), aRes.WorkArea);
                        workArea = _lockedWorkArea;
                    }
                }
                else if (aRes.Status == AnchorUpdateStatus.LostFlung)
                {
                    _squeezeTarget = 0f;
                    if (_perchPhase == 1 || _perchPhase == 3)
                    {
                        if (_perchTravelMode == 3)
                        {
                            _perchTravelMode = 0;
                            _perchTravelTargetWindow = false;
                            TriggerAnchorStepOffFall(false, IntPtr.Zero);
                            workArea = _lockedWorkArea;
                        }
                        else
                        {
                            _windowAnchor.Detach();
                            _perchTravelTargetWindow = false;
                            float tbMinX = workArea.Left + catHalfW + 40f * _scale;
                            float tbMaxX = workArea.Right - catHalfW - 40f * _scale;
                            _perchX = PickOrganicPerchX(tbMinX, tbMaxX);
                            _perchY = workArea.Bottom - 34f * _scale;
                        }
                    }
                    else if ((_perchPhase == 2 || _selfPlayMode) && _flingCooldown <= 0f)
                    {
                        TriggerWindowFling(aRes.FlingVx, aRes.FlingVy, aRes.WorkArea);
                        workArea = _flingWorkArea;
                    }
                    else if (_perchPhase == 2)
                    {
                        // Cooldown fallback drop: do NOT exclude the original window so moving it downward can catch the cat again.
                        TriggerAnchorStepOffFall(true, IntPtr.Zero);
                        workArea = _lockedWorkArea;
                    }
                    else if (_selfPlayMode)
                    {
                        TriggerAnchorStepOffFall(false, IntPtr.Zero);
                        workArea = _lockedWorkArea;
                    }
                }
                else if (aRes.Status == AnchorUpdateStatus.LostInvalid
                         || aRes.Status == AnchorUpdateStatus.LostOccluded
                         || aRes.Status == AnchorUpdateStatus.LostDetached)
                {
                    _squeezeTarget = 0f;
                    IntPtr fallExclude = (aRes.Status == AnchorUpdateStatus.LostDetached) ? IntPtr.Zero : anchorHwnd;
                    if (_perchPhase == 1 || _perchPhase == 3)
                    {
                        if (_perchTravelMode == 3)
                        {
                            _perchTravelMode = 0;
                            _perchTravelTargetWindow = false;
                            TriggerAnchorStepOffFall(false, fallExclude);
                            workArea = _lockedWorkArea;
                        }
                        else
                        {
                            // Still en route or in pre-leave telegraph: smoothly reroute to the bottom taskbar shelf!
                            _windowAnchor.Detach();
                            _perchTravelTargetWindow = false;
                            float tbMinX = workArea.Left + catHalfW + 40f * _scale;
                            float tbMaxX = workArea.Right - catHalfW - 40f * _scale;
                            _perchX = PickOrganicPerchX(tbMinX, tbMaxX);
                            _perchY = workArea.Bottom - 34f * _scale;
                        }
                    }
                    else if (_perchPhase == 2)
                    {
                        TriggerAnchorStepOffFall(true, fallExclude);
                        workArea = _lockedWorkArea;
                    }
                    else if (_selfPlayMode)
                    {
                        TriggerAnchorStepOffFall(false, fallExclude);
                        workArea = _lockedWorkArea;
                    }
                }
            }

            else
            {
                _squeezeTarget = 0f;
                _anchorHopY = 0f;
                _anchorHopVy = 0f;
                _prevAnchorWinUpSpeed = 0f;
            }

            // Advance 2nd-order overshoot spring for "Cats are Liquid" pancake squeeze!
            if (_crushPhase == 0)
            {
                float sAccel = 210f * (_squeezeTarget - _squeezeVisual) - 16.5f * _squeezeVel;
                _squeezeVel += sAccel * dt;
                _squeezeVisual = Clamp(_squeezeVisual + _squeezeVel * dt, -0.22f, 1.0f);
                if (_squeezeTarget <= 0.001f && Math.Abs(_squeezeVisual) < 0.002f && Math.Abs(_squeezeVel) < 0.01f)
                {
                    _squeezeVisual = 0f;
                    _squeezeVel = 0f;
                }
                if (IsSqueezedPassThrough())
                {
                    // Immediately drop hit-testing on the very first squeezed frame so top tabs/buttons are never swallowed.
                    SetClickThrough(true);
                    Interlocked.Exchange(ref _pendingCatPress, 0);
                    _pressOwnedByCat = false;
                    _scruffPending = false;
                    if (IsHandleCreated) { try { Native.ReleaseCapture(); } catch { } }
                }
            }

            // Sustained focused typing (~5.5s): politely hop/portal to the top window rim or taskbar shelf (no yawn telegraph).
            if (_crushPhase == 0 && _perchTravelMode == 0 && !_carrySnapSettling && _flingPhase == 0 && _perchPhase == 0 && !_selfPlayMode && _shooPhase == 0 && _carryPhase == 0
                && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.SpinAndFall)
            {
                if (_timeSinceLastKey < 2.2f)
                {
                    _sustainedTypingTimer += dt;
                }
                else
                {
                    _sustainedTypingTimer = 0f;
                }

                if (_sustainedTypingTimer >= SustainedTypingPerchThreshold && _perchEnabled && !_isExhausted)
                {
                    _sustainedTypingTimer = 0f;
                    _imeAvoidActive = false;
                    _imeAvoidHoldTimer = 0f;
                    _isChasing = false;
                    _settlingCircle = false;
                    _pouncePhase = 0;
                    _pounceArcLift = 0f;
                    _skidPhase = 0;
                    _overrideDuration = 0f;
                    IntPtr perchHwnd;
                    Native.RECT perchRect;
                    if (FindWindowPerchTarget(workArea, out _perchX, out _perchY, out perchHwnd, out perchRect))
                    {
                        LockWorkArea(workArea);
                        if (perchHwnd != IntPtr.Zero)
                            _windowAnchor.Attach(perchHwnd, perchRect, _perchX, _scale, workArea);
                        else
                            _windowAnchor.Detach();
                        _perchRestBudget = RollPerchRestBudget();
                        _perchNapBudget = RollPerchNapBudget();
                        _perchWalkSpeed = RollRange(135f, 185f);
                        _perchTeaseWake = 0f;
                        _perchYawDeg = (_targetX >= _perchX) ? 38f : -38f;
                        BeginPerchTravel(false);
                    }
                }
            }
            else
            {
                _sustainedTypingTimer = 0f;
            }

            // Dynamic IME Safe-Box avoidance: strictly disabled while perched / solo-standby / resting / flung / traveling / crushed.
            if (_crushPhase == 0 && _perchTravelMode == 0 && !_carrySnapSettling && _flingPhase == 0 && _perchPhase == 0 && !_selfPlayMode && _shooPhase == 0 && _carryPhase == 0
                && !_isChasing && _skidPhase == 0 && _pouncePhase == 0
                && _typingGazeTimer > 0f
                && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.SpinAndFall)
            {
                EvaluateImeAvoidance(workArea, catHalfW, catTop, catBottom);
            }
            else if (_crushPhase != 0 || _perchTravelMode != 0 || _carrySnapSettling || _flingPhase != 0 || _perchPhase != 0 || _selfPlayMode || _shooPhase != 0 || _carryPhase != 0
                     || _isChasing || _state == CatState.Sleep || _state == CatState.LieDown || _state == CatState.SpinAndFall)
            {
                _imeAvoidActive = false;
                _imeAvoidHoldTimer = 0f;
            }

            float prevCatX = _catX, prevCatY = _catY;

            // Decay playful click-bat lunge
            if (_lungeAmount > 0.05f)
            {
                _lungeAmount *= (float)Math.Exp(-14.0 * dt);
                if (_lungeAmount < 0.05f) _lungeAmount = 0f;
            }

            if (_crushPhase != 0)
            {
                // === "CATS ARE LIQUID" EXTREME CRUSH -> 2D PAPER FLUTTER -> CREAM BOOM -> ANGEL HALO REVIVE ===
                Rectangle cw = _crushWorkArea.IsEmpty ? workArea : _crushWorkArea;
                _catVx = 0f;
                _catVy = 0f;
                _crushTimer += dt;
                if (_crushPhase == 1)
                {
                    // Beat 1 (0 ~ 0.25s): Tom & Jerry splayed paper cat freeze with brief impact pop
                    _catX = _crushStartX;
                    _catY = _crushStartY;
                    if (_crushTimer >= 0.25f)
                    {
                        _crushPhase = 2;
                        _crushTimer = 0f;
                        _crushStartX = _catX;
                        _crushStartY = _catY;
                        _forceRender = true;
                    }
                }
                else if (_crushPhase == 2)
                {
                    // Beat 2 (0 ~ 0.62s): wide drifting leaf-flutter paper fall with side-edge flipping
                    float u = Clamp(_crushTimer / 0.62f, 0f, 1f);
                    float maxFallY = cw.Bottom - 36f * _scale;
                    _catX = Clamp(_crushStartX + (float)Math.Sin(u * Math.PI * 2.5) * 34f * _scale, cw.Left + catHalfW, cw.Right - catHalfW);
                    _catY = Math.Min(maxFallY, _crushStartY + u * 125f * _scale);
                    if (_crushTimer >= 0.62f)
                    {
                        _crushBoomX = _catX;
                        _crushBoomY = _catY;
                        _crushPhase = 3;
                        _crushTimer = 0f;
                        _forceRender = true;
                    }
                }
                else if (_crushPhase == 3)
                {
                    // Beat 3 (0 ~ 0.45s): cream puff cloud + tiny stars + soft cream GAME OVER capsule
                    _catX = _crushBoomX;
                    _catY = _crushBoomY;
                    if (_crushTimer >= 0.45f)
                    {
                        _crushPhase = 4;
                        _crushTimer = 0f;
                        _catX = Clamp(cw.Right - 95f * _scale, cw.Left + catHalfW, cw.Right - catHalfW);
                        _catY = cw.Bottom - 34f * _scale;
                        _state = CatState.Idle;
                        _stateTime = 0f;
                        _forceRender = true;
                    }
                }
                else
                {
                    // Beat 4 (0 ~ 1.10s): 0.45s dramatic blank beat + 0.65s bottom-right angel halo pop-in
                    _catX = Clamp(cw.Right - 95f * _scale, cw.Left + catHalfW, cw.Right - catHalfW);
                    _catY = cw.Bottom - 34f * _scale;
                    if (_crushTimer >= 0.45f && _haloTimer <= 0f && _crushTimer - dt < 0.45f)
                    {
                        _haloTimer = 1.65f;
                    }
                    if (_crushTimer >= 1.10f)
                    {
                        _crushPhase = 0;
                        _crushTimer = 0f;
                        _crushWorkArea = Rectangle.Empty;
                        _hasLockedWorkArea = false;
                        _isChasing = false;
                        _state = CatState.Idle;
                        _stateTime = 0f;
                        _landSquash = 0.34f;
                        _forceRender = true;
                    }
                }
            }
            else if (_flingPhase != 0)
            {
                // === WINDOW-FLING EASTER EGG (purely visual, never hijacks mouse or input!) ===
                Rectangle fw = _flingWorkArea.IsEmpty ? workArea : _flingWorkArea;
                float fwMinX = fw.Left + catHalfW;
                float fwMaxX = Math.Max(fwMinX, fw.Right - catHalfW);
                float fwMinY = fw.Top + catTop;
                float fwFloorY = Math.Max(fwMinY, fw.Bottom - 34f * _scale);
                float cursorVisX = _targetX + 10f;
                float cursorVisY = _targetY + 12f;
                float minSafeDist = 35f * _scale + 19f + 10f;
                bool mouseInFlingWork = fw.Contains((int)Math.Round(_targetX), (int)Math.Round(_targetY));

                if (_flingPhase == 1)
                {
                    // Stage 1: Parabolic airborne flail straight to screen floor (ignores intermediate windows!)
                    _catVy += 2100f * _scale * dt;
                    _catVx *= (float)Math.Exp(-0.55 * dt);
                    _catX += _catVx * dt;
                    _catY += _catVy * dt;
                    if (_catX < fwMinX) { _catX = fwMinX; _catVx = Math.Abs(_catVx) * 0.45f; }
                    else if (_catX > fwMaxX) { _catX = fwMaxX; _catVx = -Math.Abs(_catVx) * 0.45f; }
                    if (_catY < fwMinY) { _catY = fwMinY; _catVy = Math.Abs(_catVy) * 0.35f; }
                    _targetYawDeg = Clamp(_catVx * 0.055f, -45f, 45f);
                    _state = CatState.FlingAirborne;

                    if (_catY >= fwFloorY && _catVy >= 0f)
                    {
                        _catY = fwFloorY;
                        _catVx = 0f;
                        _catVy = 0f;
                        _landSquash = 0.95f;
                        _flingPhase = 2;
                        _flingTimer = 0.22f;
                        _state = CatState.FlingLandCrouch;
                        _stateTime = 0f;
                        _forceRender = true;
                    }
                }
                else if (_flingPhase == 2)
                {
                    // Stage 2: Land crouch, bristled airplane ears glaring right at the cursor
                    _catVx = 0f;
                    _catVy = 0f;
                    _targetYawDeg = Clamp((cursorVisX - _catX) / Math.Max(140f * _scale, 1f) * 32f, -32f, 32f);
                    if (Math.Abs(cursorVisX - _catX) > 10f) _facingX = (cursorVisX >= _catX) ? 1f : -1f;
                    _state = CatState.FlingLandCrouch;
                    _flingTimer -= dt;
                    if (_flingTimer <= 0f)
                    {
                        if (!mouseInFlingWork)
                        {
                            _flingPhase = 6;
                            _flingTimer = 0.26f;
                            _state = CatState.FlingLandCrouch;
                        }
                        else
                        {
                            _flingPhase = 3;
                            _flingTimer = 2.0f;
                            _state = CatState.FlingAngryDash;
                        }
                        _stateTime = 0f;
                    }
                }
                else if (_flingPhase == 3)
                {
                    // Stage 3: High-burst airplane-ear sprint straight toward the culprit cursor
                    _flingTimer -= dt;
                    float dx = cursorVisX - _catX;
                    float dy = cursorVisY - (_catY - 2f * _scale);
                    float dist = (float)Math.Sqrt(dx * dx + dy * dy);
                    if (!mouseInFlingWork || _flingTimer <= 0f)
                    {
                        _flingPhase = 6;
                        _flingTimer = 0.26f;
                        _catVx = 0f;
                        _catVy = 0f;
                        _state = CatState.FlingLandCrouch;
                        _stateTime = 0f;
                    }
                    else if (dist <= minSafeDist + 6f * _scale)
                    {
                        _catVx = 0f;
                        _catVy = 0f;
                        _flingBiteYawDeg = Clamp((float)(Math.Atan2(dx, dy) * 180.0 / Math.PI), -160f, 160f);
                        _targetYawDeg = _flingBiteYawDeg;
                        if (Math.Abs(dx) > 6f) _facingX = (dx >= 0f) ? 1f : -1f;
                        _flingPhase = 4;
                        _flingTimer = 0.42f;
                        _state = CatState.FlingBite;
                        _stateTime = 0f;
                        if (_soundEnabled)
                        {
                            CatSound.PlayMeow(0.78f, GetActiveMeowWav());
                        }
                        _forceRender = true;
                    }
                    else
                    {
                        float dashSpeed = Clamp(680f + dist * 2.4f, 680f, 1180f) * _scale;
                        float nx = dx / Math.Max(dist, 0.001f);
                        float ny = dy / Math.Max(dist, 0.001f);
                        float vBlend = 1f - (float)Math.Exp(-18.0 * dt);
                        _catVx += (nx * dashSpeed - _catVx) * vBlend;
                        _catVy += (ny * dashSpeed - _catVy) * vBlend;
                        _catX = Clamp(_catX + _catVx * dt, fwMinX, fwMaxX);
                        _catY = Clamp(_catY + _catVy * dt, fwMinY, fwFloorY);
                        _targetYawDeg = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                        if (Math.Abs(_catVx) > 20f) _facingX = (_catVx >= 0f) ? 1f : -1f;
                        _state = CatState.FlingAngryDash;
                    }
                }
                else if (_flingPhase == 4)
                {
                    // Stage 4: Chomp & shake right outside the cursor (zero pointer manipulation!)
                    _catVx = 0f;
                    _catVy = 0f;
                    _targetYawDeg = _flingBiteYawDeg;
                    _state = CatState.FlingBite;
                    _flingTimer -= dt;
                    if (_flingTimer <= 0f)
                    {
                        ComputeFlingRetreatTarget(cursorVisX, cursorVisY, minSafeDist, fwMinX, fwMaxX, fwMinY, fwFloorY);
                        _flingRetreatRetries = 0;
                        _flingPhase = 5;
                        _flingTimer = 0.44f;
                        _state = CatState.Walk;
                        _stateTime = 0f;
                    }
                }
                else if (_flingPhase == 5)
                {
                    // Stage 5: Haughty trot/hop back to safe margin while glancing sideways at the cursor
                    _flingTimer -= dt;
                    float dx = _flingRetreatX - _catX;
                    float dy = _flingRetreatY - _catY;
                    float dist = (float)Math.Sqrt(dx * dx + dy * dy);
                    if (dist <= 6f * _scale || _flingTimer <= 0f)
                    {
                        float ldx = _catX - cursorVisX;
                        float ldy = (_catY - 2f * _scale) - cursorVisY;
                        float liveDist = (float)Math.Sqrt(ldx * ldx + ldy * ldy);
                        if (liveDist < minSafeDist + 16f * _scale && _flingRetreatRetries < 2)
                        {
                            _flingRetreatRetries++;
                            ComputeFlingRetreatTarget(cursorVisX, cursorVisY, minSafeDist, fwMinX, fwMaxX, fwMinY, fwFloorY);
                            _flingTimer = 0.28f;
                            _state = CatState.Walk;
                        }
                        else
                        {
                            if (liveDist < minSafeDist + 16f * _scale)
                            {
                                _flingPostPassThrough = true;
                                SetClickThrough(true);
                            }
                            _flingPhase = 0;
                            _flingTimer = 0f;
                            _flingRetreatRetries = 0;
                            _flingWorkArea = Rectangle.Empty;
                            _hasLockedWorkArea = false;
                            _catVx = 0f;
                            _catVy = 0f;
                            _isChasing = false;
                            _state = CatState.Idle;
                            _stateTime = 0f;
                        }
                    }
                    else
                    {
                        float retSpd = Clamp(260f + dist * 2.5f, 220f, 520f) * _scale;
                        float blendR = 1f - (float)Math.Exp(-14.0 * dt);
                        _catVx += ((dx / dist) * retSpd - _catVx) * blendR;
                        _catVy += ((dy / dist) * retSpd - _catVy) * blendR;
                        _catX = Clamp(_catX + _catVx * dt, fwMinX, fwMaxX);
                        _catY = Clamp(_catY + _catVy * dt, fwMinY, fwFloorY);
                        _targetYawDeg = Clamp((cursorVisX - _catX) / Math.Max(140f * _scale, 1f) * 32f, -32f, 32f);
                        _state = CatState.Walk;
                    }
                }
                else
                {
                    // Stage 6: Brief huff before relinquishing control cleanly
                    _catVx = 0f;
                    _catVy = 0f;
                    _state = CatState.FlingLandCrouch;
                    _flingTimer -= dt;
                    if (_flingTimer <= 0f)
                    {
                        _flingPhase = 0;
                        _flingTimer = 0f;
                        _flingWorkArea = Rectangle.Empty;
                        _hasLockedWorkArea = false;
                        _isChasing = false;
                        _state = CatState.Idle;
                        _stateTime = 0f;
                    }
                }
            }
            else if (_perchTravelMode != 0)
            {
                // === PERCH TRAVEL: SHORT AGILE HOP vs PORTAL DIVE-IN / POP-OUT ===
                _perchTravelTimer += dt;
                float u = Clamp(_perchTravelTimer / Math.Max(0.01f, _perchTravelDuration), 0f, 1f);
                _catVx = 0f;
                _catVy = 0f;

                if (_perchTravelMode == 1)
                {
                    float s = u * u * (3f - 2f * u);
                    float arc = -4f * u * (1f - u) * _perchHopArcH;
                    _catX = _perchStartX + (_perchX - _perchStartX) * s;
                    _catY = Math.Max(workArea.Top + catTop, _perchStartY + (_perchY - _perchStartY) * s + arc);
                    _state = CatState.PounceLeap;

                    if (u >= 1f)
                    {
                        _catX = _perchX;
                        _catY = _perchY;
                        _perchTravelMode = 0;
                        _landSquash = 0.42f;
                        if (_perchTravelToSelfPlay)
                        {
                            EnterSelfPlayMode(_perchX, _perchY, _windowAnchor.HasAnchor ? _windowAnchor.WindowHandle : IntPtr.Zero, workArea);
                        }
                        else
                        {
                            _perchPhase = 2;
                            _perchSitTimer = 0f;
                            _perchRestBudget = RollPerchRestBudget();
                            _perchNapBudget = RollPerchNapBudget();
                            _perchTeaseWake = 0f;
                            _perchYawDeg = (_targetX >= _perchX) ? 38f : -38f;
                            _targetYawDeg = _perchYawDeg;
                            _state = CatState.WindowPeek;
                            _stateTime = 0f;
                        }
                        _forceRender = true;
                    }
                }
                else if (_perchTravelMode == 2)
                {
                    _catX = _perchStartX;
                    _catY = _perchStartY;
                    _state = CatState.PounceCrouch;
                    if (u >= 1f)
                    {
                        // Real-time exit validation before opening the destination portal (zero floating!).
                        if (_perchTravelTargetWindow)
                        {
                            bool validExit = false;
                            if (_windowAnchor.HasAnchor)
                            {
                                IntPtr chkPartner = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
                                AnchorUpdateResult chk = _windowAnchor.Update(dt, _perchX, _scale, Handle, chkPartner, GetSettingsHwnd(), GetWorkAreaFast);
                                if (chk.Status == AnchorUpdateStatus.Valid && chk.SqueezeRatio <= 0.15f)
                                {
                                    _perchX = chk.TargetX;
                                    _perchY = chk.TargetY;
                                    LockWorkArea(chk.WorkArea);
                                    workArea = chk.WorkArea;
                                    validExit = true;
                                }
                            }
                            if (!validExit)
                            {
                                _windowAnchor.Detach();
                                _perchTravelTargetWindow = false;
                                float tbMinX = workArea.Left + catHalfW + 40f * _scale;
                                float tbMaxX = workArea.Right - catHalfW - 40f * _scale;
                                _perchX = PickOrganicPerchX(tbMinX, tbMaxX);
                                _perchY = workArea.Bottom - 34f * _scale;
                            }
                        }

                        _catX = _perchX;
                        _catY = _perchY;
                        _perchTravelMode = 3;
                        _perchTravelTimer = 0f;
                        _perchTravelDuration = 0.42f;
                        _perchPopLandedSquash = false;
                        _state = CatState.PounceLeap;
                        _stateTime = 0f;
                        _forceRender = true;
                    }
                }
                else
                {
                    _catX = _perchX;
                    _catY = _perchY;
                    _state = (u < 0.72f) ? CatState.PounceLeap : CatState.WakeUp;
                    if (u >= 0.78f && !_perchPopLandedSquash)
                    {
                        _perchPopLandedSquash = true;
                        _landSquash = 0.45f;
                    }
                    if (u >= 1f)
                    {
                        _perchTravelMode = 0;
                        if (_perchTravelToSelfPlay)
                        {
                            EnterSelfPlayMode(_perchX, _perchY, _windowAnchor.HasAnchor ? _windowAnchor.WindowHandle : IntPtr.Zero, workArea);
                        }
                        else
                        {
                            _perchPhase = 2;
                            _perchSitTimer = 0f;
                            _perchRestBudget = RollPerchRestBudget();
                            _perchNapBudget = RollPerchNapBudget();
                            _perchTeaseWake = 0f;
                            _perchYawDeg = (_targetX >= _perchX) ? 38f : -38f;
                            _targetYawDeg = _perchYawDeg;
                            _state = CatState.WindowPeek;
                            _stateTime = 0f;
                        }
                        _forceRender = true;
                    }
                }
            }
            else if (_carrySnapSettling)
            {
                // === MAGNETIC CARRY SNAP SETTLE (0.12s EaseOutCubic onto window top rim) ===
                _carrySnapSettleTimer += dt;
                float u = Clamp(_carrySnapSettleTimer / 0.12f, 0f, 1f);
                float inv = 1f - u;
                float ease = 1f - inv * inv * inv;
                _catX = _carrySnapStartX + (_carrySnapX - _carrySnapStartX) * ease;
                _catY = _carrySnapStartY + (_carrySnapY - _carrySnapStartY) * ease;
                _catVx = 0f;
                _catVy = 0f;
                _state = CatState.WindowPeek;

                IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
                Native.RECT liveRect;
                bool stillValid = false;
                float liveTargetX = _carrySnapX;
                float liveLedgeY = _carrySnapY;
                Rectangle liveWork = _carrySnapWorkArea;
                if (_carrySnapHwnd != IntPtr.Zero && Native.TryGetVisibleWindowBounds(_carrySnapHwnd, out liveRect))
                {
                    int lw = liveRect.Right - liveRect.Left;
                    int lh = liveRect.Bottom - liveRect.Top;
                    Native.POINT lpt = new Native.POINT { x = (int)Math.Round(_carrySnapX), y = liveRect.Top };
                    liveWork = GetWorkAreaFast(lpt);
                    int minTop = liveWork.Top + (int)(58f * _scale + 6f);
                    int maxTop = liveWork.Bottom - (int)(54f * _scale);
                    if (lw >= 220 && lh >= 120 && liveRect.Top >= minTop && liveRect.Top <= maxTop)
                    {
                        float minX, maxX;
                        WindowAnchorTracker.ComputeHorizontalBounds(liveRect, liveWork, _scale, out minX, out maxX);
                        if (maxX > minX + 12f)
                        {
                            liveTargetX = Clamp(_carrySnapX, minX, maxX);
                            liveLedgeY = liveRect.Top - 16f * _scale;
                            if (!Native.IsTopEdgeStripOccluded(_carrySnapHwnd, liveTargetX, liveRect.Top, 24f * _scale, Handle, partnerHwnd, GetSettingsHwnd()))
                            {
                                stillValid = true;
                            }
                        }
                    }
                }
                if (!stillValid)
                {
                    _carrySnapSettling = false;
                    TriggerAnchorStepOffFall(false, _carrySnapHwnd);
                }
                else
                {
                    _carrySnapX = liveTargetX;
                    _carrySnapY = liveLedgeY;
                    _carrySnapWorkArea = liveWork;
                    if (u >= 1f)
                    {
                        _carrySnapSettling = false;
                        _catX = liveTargetX;
                        _catY = liveLedgeY;
                        _landSquash = 0.38f;
                        EnterSelfPlayMode(liveTargetX, liveLedgeY, _carrySnapHwnd, liveWork);
                        _landPauseTimer = 0.25f;
                        _moodIgnoreTimer = 0.25f;
                    }
                }
            }
            else if (_carryPhase != 0)
            {
                _headSquash *= (float)Math.Exp(-18.0 * dt);
                if (_carryPhase == 1)
                {
                    // === PICKED UP BY THE SCRUFF (Dangling pendulum under mouse cursor!) ===
                    Rectangle vScreen = SystemInformation.VirtualScreen;
                    float holdGoalX = Clamp(_targetX, vScreen.Left + catHalfW, vScreen.Right - catHalfW);
                    float holdGoalY = Clamp(_targetY + 30f * _scale, workArea.Top + catTop, workArea.Bottom - catBottom);
                    float snapC = 1f - (float)Math.Exp(-30.0 * dt);
                    _catX += (holdGoalX - _catX) * snapC;
                    _catY += (holdGoalY - _catY) * snapC;

                    // Pendulum spring-damper driven by mouse horizontal sway!
                    _carrySwingVel += Clamp(-frameDx * 0.14f, -15f, 15f);
                    _carrySwingVel += (-34f * _carrySwing - 5.2f * _carrySwingVel) * dt;
                    _carrySwing = Clamp(_carrySwing + _carrySwingVel * dt, -1.0f, 1.0f);

                    _catVx = Clamp(frameDx / dt * 0.28f, -380f, 380f);
                    _catVy = Clamp(frameDy / dt * 0.18f, -220f, 120f);
                    _targetYawDeg = Clamp(_carrySwing * -18f, -24f, 24f);
                    _state = CatState.Carried;

                    // Keep cat floating above every window while dragged around
                    Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0,
                        Native.SWP_NOMOVE | Native.SWP_NOSIZE | Native.SWP_NOACTIVATE);

                    // Probe magnetic window top-rim snap zone while carrying the cat
                    IntPtr snapPartnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
                    IntPtr sHwnd; Native.RECT sRect; float sX, sY; Rectangle sWork;
                    if (WindowAnchorTracker.TryFindMagneticCarryLedge(
                        _catX, _catY, _scale, workArea, Handle, snapPartnerHwnd, GetSettingsHwnd(), GetWorkAreaFast,
                        out sHwnd, out sRect, out sX, out sY, out sWork))
                    {
                        _carrySnapActive = true;
                        _carrySnapHwnd = sHwnd;
                        _carrySnapRect = sRect;
                        _carrySnapX = sX;
                        _carrySnapY = sY;
                        _carrySnapWorkArea = sWork;
                    }
                    else
                    {
                        _carrySnapActive = false;
                        _carrySnapHwnd = IntPtr.Zero;
                    }

                    if (!_leftDown)
                    {
                        if (_carrySnapActive)
                        {
                            // Inside magnetic band: gentle 0.12s EaseOutCubic placement right onto the window rim!
                            _carrySnapActive = false;
                            _carrySnapSettling = true;
                            _carrySnapSettleTimer = 0f;
                            _carrySnapStartX = _catX;
                            _carrySnapStartY = _catY;
                            _carryPhase = 0;
                            _catVx = 0f;
                            _catVy = 0f;
                            _carrySwing = 0f;
                            _carrySwingVel = 0f;
                            LockWorkArea(_carrySnapWorkArea);
                            SetClickThrough(true);
                            if (IsHandleCreated)
                            {
                                try { Native.ReleaseCapture(); } catch { }
                            }
                            _state = CatState.WindowPeek;
                            _stateTime = 0f;
                            _forceRender = true;
                        }
                        else
                        {
                            // Let go outside magnetic band: real gravity free-fall onto nearest ledge/floor!
                            _carryPhase = 2;
                            _fallReturnToPerch = false;
                            _fallExcludeHwnd = IntPtr.Zero;
                            _fallBounceCount = 0;
                            _fallPeakY = _catY;
                            _fallSurfaceY = _catY;
                            _fallMaxDropHeight = 0f;
                            _skipHighDropAngry = false;
                            _state = CatState.Falling;
                            _stateTime = 0f;
                            SetClickThrough(true);
                            if (IsHandleCreated)
                            {
                                try { Native.ReleaseCapture(); } catch { }
                            }
                            Native.POINT catDropPt = new Native.POINT { x = (int)Math.Round(_catX), y = (int)Math.Round(_catY) };
                            Rectangle dropWork = GetWorkAreaFast(catDropPt);
                            LockWorkArea(dropWork);
                            IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
                            Native.FindDropLedgeBelow(_catX, _catY, dropWork, Handle, partnerHwnd, GetSettingsHwnd(), IntPtr.Zero, _scale, out _fallLandY, out _fallLandHwnd);
                            _forceRender = true;
                        }
                    }
                }
                else
                {
                    // === GRAVITY FREE-FALL -> HEIGHT-DRIVEN DYNAMIC BOUNCE + SQUASH TOUCHDOWN! ===
                    float fallPrevY = _catY;
                    _catVy += 2150f * _scale * dt;
                    _catVx *= (float)Math.Exp(-1.6 * dt);
                    _catX = Clamp(_catX + _catVx * dt, workArea.Left + catHalfW, workArea.Right - catHalfW);
                    _catY += _catVy * dt;
                    if (_catY < workArea.Top + catTop)
                    {
                        _catY = workArea.Top + catTop;
                        if (_catVy < 0f) _catVy = 0f;
                    }
                    _fallPeakY = Math.Min(_fallPeakY, _catY);
                    _carrySwing *= (float)Math.Exp(-8.0 * dt);
                    _targetYawDeg = Clamp(_catVx * 0.04f, -20f, 20f);
                    _state = CatState.Falling;

                    // Swept ledge re-check using fallPrevY so fast falling never tunnels through a moving window top rim!
                    {
                        IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
                        Native.FindDropLedgeBelow(_catX, fallPrevY, workArea, Handle, partnerHwnd, GetSettingsHwnd(), _fallExcludeHwnd, _scale, out _fallLandY, out _fallLandHwnd);
                        if (_fallBounceCount >= 1)
                        {
                            if (_fallLandY > _fallSurfaceY + 18f * _scale)
                            {
                                _fallBounceCount = 0;
                                _fallPeakY = _catY;
                                _fallMaxDropHeight = 0f;
                            }
                            else
                            {
                                _fallSurfaceY = _fallLandY;
                            }
                        }
                    }

                    if (_catY >= _fallLandY && _catVy >= 0f)
                    {
                        _catY = _fallLandY;
                        float dropHeight = Math.Max(0f, _fallLandY - _fallPeakY);
                        if (_fallBounceCount == 0) _fallMaxDropHeight = dropHeight;
                        else _fallMaxDropHeight = Math.Max(_fallMaxDropHeight, dropHeight);
                        float effDropHeight = _fallMaxDropHeight;
                        float impactSpeed = _catVy;

                        // High-drop mood rule (> half screen height): angry reaction reusing _flingPhase!
                        // Quiet huff (Stage 6) while user is actively typing; otherwise full dash-and-bite retaliation (Stage 2).
                        if (_fallBounceCount == 0 && !_skipHighDropAngry && dropHeight > workArea.Height * 0.5f && _flingCooldown <= 0f)
                        {
                            _catVx = 0f;
                            _catVy = 0f;
                            _landSquash = 1.0f;
                            _carryPhase = 0;
                            _fallBounceCount = 0;
                            _carrySwing = 0f;
                            _carrySwingVel = 0f;
                            _windowAnchor.Detach();
                            _perchPhase = 0;
                            _selfPlayMode = false;
                            _isChasing = false;
                            _settlingCircle = false;
                            _imeAvoidActive = false;
                            _imeAvoidHoldTimer = 0f;
                            _sustainedTypingTimer = 0f;
                            _overrideDuration = 0f;
                            _scruffPending = false;
                            _pressOwnedByCat = false;
                            _fallReturnToPerch = false;
                            _fallExcludeHwnd = IntPtr.Zero;

                            _flingCooldown = WindowAnchorTracker.FlingCooldownSeconds;
                            _flingWorkArea = workArea;
                            LockWorkArea(workArea);
                            SetClickThrough(true);
                            if (IsHandleCreated)
                            {
                                try { Native.ReleaseCapture(); } catch { }
                            }

                            if (_timeSinceLastKey < 1.2f && _mouseSpeedSmooth < 60f)
                            {
                                _flingPhase = 6;
                                _flingTimer = 0.60f;
                            }
                            else
                            {
                                _flingPhase = 2;
                                _flingTimer = 0.24f;
                            }
                            _state = CatState.FlingLandCrouch;
                            _stateTime = 0f;
                            if (_soundEnabled)
                            {
                                CatSound.PlayMeow(0.68f, GetActiveMeowWav());
                            }
                            _forceRender = true;
                        }
                        else
                        {
                        bool didSettle = false;
                        float settleSquash = 0.68f;

                        if (effDropHeight < 50f * _scale || impactSpeed < 240f * _scale)
                        {
                            // Tiny drop: soft mochi cushion settle without bouncing skyward
                            didSettle = true;
                            settleSquash = Clamp(0.22f + (effDropHeight / Math.Max(1f, 50f * _scale)) * 0.23f, 0.22f, 0.45f);
                        }
                        else if (effDropHeight <= 200f * _scale)
                        {
                            // Medium drop: 1 playful elastic hop scaled smoothly by drop height
                            float tMed = Clamp((effDropHeight - 50f * _scale) / Math.Max(1f, 150f * _scale), 0f, 1f);
                            if (_fallBounceCount == 0)
                            {
                                _catVy = -(135f + tMed * 165f) * _scale;
                                _catVx *= 0.62f;
                                _landSquash = 0.45f + tMed * 0.33f;
                                _fallBounceCount = 2;
                                _fallPeakY = _catY;
                                _fallSurfaceY = _fallLandY;
                                _forceRender = true;
                            }
                            else
                            {
                                didSettle = true;
                                settleSquash = 0.36f + tMed * 0.20f;
                            }
                        }
                        else
                        {
                            // Big drop: juicy 2-hop bounce scaled smoothly by height & impact speed
                            float tBig = Clamp((effDropHeight - 200f * _scale) / Math.Max(1f, 260f * _scale), 0f, 1f);
                            if (_fallBounceCount == 0)
                            {
                                _landSquash = 0.78f + tBig * 0.22f;
                                _catVy = -Clamp(impactSpeed * 0.40f, 240f * _scale, 500f * _scale);
                                _catVx *= 0.62f;
                                _fallBounceCount = 1;
                                _fallPeakY = _catY;
                                _fallSurfaceY = _fallLandY;
                                _forceRender = true;
                            }
                            else if (_fallBounceCount == 1 && impactSpeed > 150f * _scale)
                            {
                                _catVy = -Clamp(impactSpeed * 0.32f, 120f * _scale, 220f * _scale);
                                _catVx *= 0.50f;
                                _landSquash = 0.56f;
                                _fallBounceCount = 2;
                                _fallPeakY = _catY;
                                _fallSurfaceY = _fallLandY;
                                _forceRender = true;
                            }
                            else
                            {
                                didSettle = true;
                                settleSquash = 0.68f;
                            }
                        }

                        if (didSettle)
                        {
                            bool landedOnWindow = (_fallLandHwnd != IntPtr.Zero);
                            _skipHighDropAngry = false;
                            _catVx = 0f;
                            _catVy = 0f;
                            _carryPhase = 0;
                            _fallBounceCount = 0;
                            _carrySwing = 0f;
                            _carrySwingVel = 0f;
                            _landSquash = settleSquash;
                            _landPauseTimer = landedOnWindow ? 0.32f : 2.2f;
                            _idleSeconds = 0f;
                            _isChasing = false;
                            _chasePendingTime = 0f;
                            _moodIgnoreTimer = landedOnWindow ? 0.35f : 2.4f;

                            if (_fallReturnToPerch)
                            {
                                _fallReturnToPerch = false;
                                _fallExcludeHwnd = IntPtr.Zero;
                                _perchPhase = 2;
                                _perchX = _catX;
                                _perchY = _fallLandY;
                                _perchSitTimer = 0f;
                                _perchRestBudget = RollPerchRestBudget();
                                _perchNapBudget = RollPerchNapBudget();
                                _perchTeaseWake = 0f;
                                _perchYawDeg = (_targetX >= _catX) ? 38f : -38f;
                                _state = CatState.WindowPeek;
                                _stateTime = 0f;
                                if (_fallLandHwnd != IntPtr.Zero)
                                {
                                    Native.RECT landRect;
                                    if (Native.TryGetVisibleWindowBounds(_fallLandHwnd, out landRect))
                                    {
                                        _windowAnchor.Attach(_fallLandHwnd, landRect, _catX, _scale, workArea);
                                    }
                                    else
                                    {
                                        _windowAnchor.Detach();
                                        _fallLandY = workArea.Bottom - 34f * _scale;
                                        _perchY = _fallLandY;
                                        _catY = _fallLandY;
                                        _landPauseTimer = 2.2f;
                                        _moodIgnoreTimer = 2.4f;
                                    }
                                }
                                else
                                {
                                    _windowAnchor.Detach();
                                }
                                _forceRender = true;
                            }
                            else
                            {
                                _fallExcludeHwnd = IntPtr.Zero;
                                // User deliberately dragged & dropped the cat here -> enter Focus Self-Play Standby Mode!
                                // It will entertain itself in a bounded area (loaf, nap, stroll, spin, catch butterfly, stretch)
                                // and NEVER auto-chase back until user clicks it or strolls around nearby!
                                EnterSelfPlayMode(_catX, _fallLandY, _fallLandHwnd, workArea);
                            }
                        }
                        }
                    }
                }
            }
            else if (_shooPhase != 0)
            {
                // === CLICK-TO-SHOO CORNER NAP ===
                if (_shooPhase == 1)
                {
                    float sdx = _shooX - _catX;
                    float sdy = _shooY - _catY;
                    float sDist = (float)Math.Sqrt(sdx * sdx + sdy * sdy);
                    if (sDist <= 8f * _scale)
                    {
                        _catX = _shooX;
                        _catY = _shooY;
                        _catVx = 0f; _catVy = 0f;
                        _shooPhase = 2;
                        _shooSitTimer = 0f;
                        _targetYawDeg = -22f;
                    }
                    else
                    {
                        float spd = Math.Min(580f, 240f + sDist * 2.2f);
                        float blendS = 1f - (float)Math.Exp(-11.0 * dt);
                        _catVx += ((sdx / sDist) * spd - _catVx) * blendS;
                        _catVy += ((sdy / sDist) * spd - _catVy) * blendS;
                        _catX = Clamp(_catX + _catVx * dt, workArea.Left + catHalfW, workArea.Right - catHalfW);
                        _catY = Clamp(_catY + _catVy * dt, workArea.Top + catTop, workArea.Bottom - catBottom);
                        _targetYawDeg = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                        if (Math.Abs(_catVx) > 20f) _facingX = (_catVx >= 0f) ? 1f : -1f;
                    }
                }
                else
                {
                    // Curled up peacefully in the bottom-right corner — gently petting it wakes it back up!
                    _shooSitTimer += dt;
                    float snap = 1f - (float)Math.Exp(-14.0 * dt);
                    _catX += (_shooX - _catX) * snap;
                    _catY += (_shooY - _catY) * snap;
                    _catVx = 0f; _catVy = 0f;
                    _targetYawDeg = -22f;

                    if (IsCursorInPetZone(_targetX, _targetY) && moveDelta > 1.1f && moveDelta < 75f * _scale && _shooCooldown <= 0f)
                    {
                        _petRubAccum += moveDelta;
                        if (_petRubAccum >= 46f * _scale)
                        {
                            RecallFromCorner(true);
                        }
                    }
                    else
                    {
                        _petRubAccum = Math.Max(0f, _petRubAccum - dt * 110f * _scale);
                    }
                }
            }
            else if (_selfPlayMode)
            {
                // === DRAG-TO-DROP SOLO SELF-PLAY STANDBY MODE ===
                // Deliberate drag-to-drop Solo Standby wakes ONLY on explicit click, sustained on-cat petting, or tray/settings recall!
                bool onSelfCat = IsCursorInPetZone(_targetX, _targetY);
                if (!_leftDown && onSelfCat && moveDelta > 1.1f && moveDelta < 75f * _scale)
                {
                    _headSquash = Math.Min(1.0f, _headSquash + dt * 3.8f);
                    _selfPlayWakeAccum += Math.Min(0.14f, moveDelta * 0.0045f);
                    if (_selfPlayWakeAccum >= 0.90f)
                    {
                        ExitSelfPlayMode(true);
                    }
                }
                else
                {
                    _headSquash = Math.Max(0f, _headSquash - dt * 2.8f);
                    _selfPlayWakeAccum = Math.Max(0f, _selfPlayWakeAccum - dt * 0.35f);
                }

                if (_selfPlayMode)
                {
                    // Smoothly keep Y anchored to the drop ledge/taskbar (plus any anchored hop lift when anchored to a window)
                    float ySnap = 1f - (float)Math.Exp(-10.0 * dt);
                    float activeHopY = _windowAnchor.HasAnchor ? _anchorHopY : 0f;
                    _catY += ((_selfPlayHomeY + activeHopY) - _catY) * ySnap;

                    if (!onSelfCat)
                    {
                        _selfPlayActElapsed += dt;
                        _selfPlayActTimer -= dt;
                    }

                    if (_selfPlayAct == 2)
                    {
                        // Stroll leisurely to _selfPlayWalkX inside bounded play strip
                        float dxW = _selfPlayWalkX - _catX;
                        if (Math.Abs(dxW) > 6f * _scale)
                        {
                            float spd = Math.Min(155f * _scale, 65f * _scale + Math.Abs(dxW) * 1.1f);
                            float desiredVx = (dxW >= 0f ? 1f : -1f) * spd;
                            _catVx += (desiredVx - _catVx) * (1f - (float)Math.Exp(-10.0 * dt));
                            _catVy = 0f;
                            _catX = Clamp(_catX + _catVx * dt, _selfPlayMinX, _selfPlayMaxX);
                            _windowAnchor.SyncOffsetFromCatX(_catX);
                            _targetYawDeg = (_catVx >= 0f) ? 88f : -88f;
                            _facingX = (_catVx >= 0f) ? 1f : -1f;
                        }
                        else
                        {
                            _catVx *= (float)Math.Exp(-16.0 * dt);
                            if (Math.Abs(_catVx) < 4f) _catVx = 0f;
                            _catVy = 0f;
                            _targetYawDeg = _selfPlayYawDeg;
                        }
                    }
                    else
                    {
                        _catVx *= (float)Math.Exp(-14.0 * dt);
                        if (Math.Abs(_catVx) < 4f) _catVx = 0f;
                        _catVy = 0f;
                        _targetYawDeg = _selfPlayYawDeg;
                    }

                    if (_selfPlayActTimer <= 0f)
                    {
                        PickNextSelfPlayAct();
                    }
                }
            }
            else if (_pouncePhase != 0)
            {
                // === PLAYFUL TEASE-TO-POUNCE (Crouch + Butt-Wiggle -> Parabolic Mid-Air Leap!) ===
                _pounceTimer += dt;
                float pdx = _targetX - _catX;
                float pdy = _targetY - _catY;
                float pDist = (float)Math.Sqrt(pdx * pdx + pdy * pdy);

                if (_pouncePhase == 1)
                {
                    // Phase 1: Plant paws, crouch low, wiggle butt & swish tail while locking onto moving cursor
                    _catVx = 0f; _catVy = 0f;
                    _pounceArcLift = 0f;
                    if (pDist > 6f)
                    {
                        _targetYawDeg = (float)(Math.Atan2(pdx, pdy) * 180.0 / Math.PI);
                        if (Math.Abs(pdx) > 8f) _facingX = (pdx >= 0f) ? 1f : -1f;
                    }
                    if (!_pounceForcedDemo && pDist > 760f * _scale)
                    {
                        // Prey bolted way across the screen — abort crouch cleanly
                        _pouncePhase = 0;
                        _pounceCooldown = 0.8f;
                    }
                    else if (_pounceTimer >= _pounceDuration)
                    {
                        // Launch! Snapshot ballistic landing target right at the yarn ball
                        float dirX = (pDist > 6f) ? (pdx / pDist) : _facingX;
                        float dirY = (pDist > 6f) ? (pdy / pDist) : 0.12f;
                        float leapDist = (_pounceForcedDemo && pDist < 95f * _scale)
                            ? (260f * _scale)
                            : Clamp(pDist - 22f * _scale, 75f * _scale, 560f * _scale);
                        _pounceStartX = _catX;
                        _pounceStartY = _catY;
                        _pounceEndX = Clamp(_catX + dirX * leapDist, workArea.Left + catHalfW, workArea.Right - catHalfW);
                        _pounceEndY = Clamp(_catY + dirY * leapDist, workArea.Top + catTop, workArea.Bottom - catBottom);
                        float actualDist = (float)Math.Sqrt((_pounceEndX - _pounceStartX) * (_pounceEndX - _pounceStartX) + (_pounceEndY - _pounceStartY) * (_pounceEndY - _pounceStartY));
                        _pounceDuration = Clamp(0.34f + actualDist / (920f * _scale), 0.36f, 0.58f);
                        _pounceArcHeight = Clamp(actualDist * 0.16f, 20f * _scale, 58f * _scale);
                        _pouncePhase = 2;
                        _pounceTimer = 0f;
                        _state = CatState.PounceLeap;
                        _stateTime = 0f;
                        if (actualDist > 4f)
                        {
                            _targetYawDeg = (float)(Math.Atan2(_pounceEndX - _pounceStartX, _pounceEndY - _pounceStartY) * 180.0 / Math.PI);
                            if (Math.Abs(_pounceEndX - _pounceStartX) > 6f) _facingX = (_pounceEndX >= _pounceStartX) ? 1f : -1f;
                        }
                    }
                }
                else
                {
                    // Phase 2: Explosive ballistic leap through the air!
                    float u = Clamp(_pounceTimer / Math.Max(0.1f, _pounceDuration), 0f, 1f);
                    float ease = 1f - (1f - u) * (1f - u) * (1f - 0.30f * u);
                    _catX = _pounceStartX + (_pounceEndX - _pounceStartX) * ease;
                    _catY = _pounceStartY + (_pounceEndY - _pounceStartY) * ease;
                    _pounceArcLift = (float)Math.Sin(u * (float)Math.PI) * _pounceArcHeight;
                    _catVx = 0f; _catVy = 0f;
                    _state = CatState.PounceLeap;
                    _stateTime = u * 0.42f; // sync 3D rig takeoff/apex/touchdown sparks with exact landing frame!

                    if (u >= 1f)
                    {
                        _catX = _pounceEndX;
                        _catY = _pounceEndY;
                        _pouncePhase = 0;
                        _pounceArcLift = 0f;
                        _pounceCooldown = 3.2f;
                        _isChasing = false;
                        _chasePendingTime = 0f;
                        _idleSeconds = 0f;
                        if (_fatigueEnabled) _stamina = Math.Max(0.08f, _stamina - 0.14f);
                        StartPlayfulBatLunge(8f * _scale);
                        TriggerState(CatState.BothPaws, 0.34f);
                    }
                }
            }
            else if (_imeAvoidActive && _perchPhase == 0 && !_selfPlayMode && _shooPhase == 0 && _carryPhase == 0 && !_isChasing && _landPauseTimer <= 0f)
            {
                // Smoothly slide aside to the locked IME safe point (zero chase skid, zero per-keystroke jitter!)
                float idx = _imeAvoidTargetX - _catX;
                float idy = _imeAvoidTargetY - _catY;
                float iDist = (float)Math.Sqrt(idx * idx + idy * idy);
                if (iDist > 2.0f)
                {
                    float aIme = 1f - (float)Math.Exp(-11.0 * dt);
                    _catX += idx * aIme;
                    _catY += idy * aIme;
                }
                else
                {
                    _catX = _imeAvoidTargetX;
                    _catY = _imeAvoidTargetY;
                }
                _catVx *= 0.7f;
                _catVy *= 0.7f;
                _chaseRunDist = 0f;
                _chaseRunTime = 0f;
                _brakeAmount = 0f;
                float cxTmp, cyTmp; long ageTmp;
                if (_caretTracker != null && _caretTracker.TryGetCaret(out cxTmp, out cyTmp, out ageTmp))
                {
                    _targetYawDeg = Clamp((cxTmp - _catX) / Math.Max(150f * _scale, 1f) * 26f, -26f, 26f);
                }
                else
                {
                    _targetYawDeg = 0f;
                }
            }
            else
            {
                // === YARN-BALL PLAY PHYSICS (Treat mouse pointer as a yarn ball!) ===
                // Use cursor visual center (OS pointer tip is top-left; arrow body extends right+down by ~20x24px)
                // so approaching from bottom-right never slips underneath the arrow body!
                float cursorVisX = _targetX + 10f;
                float cursorVisY = _targetY + 12f;
                float catVisY = _catY - 2f * _scale;
                float fromMouseX = _catX - cursorVisX;
                float fromMouseY = catVisY - cursorVisY;
                float distToMouse = (float)Math.Sqrt(fromMouseX * fromMouseX + fromMouseY * fromMouseY);

                // Visual-edge safe clearance: cat half-width (with white sticker outline) + cursor visual radius + margin
                float minSafeDist = 35f * _scale + 19f + 10f;

                // Only update approach angle outside inner deadzone (prevents 180-deg flip jitter when cursor pokes cat)
                if (distToMouse > 16f * _scale)
                {
                    _approachDirX = fromMouseX / distToMouse;
                    _approachDirY = fromMouseY / distToMouse;
                }

                // Personality-tuned play ring & chase boundaries
                float basePlayRadius = 84f;
                float chaseBuffer = 48f;
                if (_personality == CatPersonality.Clingy) { basePlayRadius = 64f; chaseBuffer = 24f; }
                else if (_personality == CatPersonality.Aloof) { basePlayRadius = 96f; chaseBuffer = 60f; }
                else if (_personality == CatPersonality.Lazy) { basePlayRadius = 108f; chaseBuffer = 86f; }
                else if (_personality == CatPersonality.Chaotic) { basePlayRadius = 72f; chaseBuffer = 28f; }

                float playRadius = (_followMode == FollowMode.InstantLock)
                    ? (minSafeDist + 4f)
                    : Math.Max(minSafeDist, (_leftDown && _dragAccumDist > 12) ? (56f * _scale) : (basePlayRadius * _scale));
                float startChaseDist = (_followMode == FollowMode.InstantLock)
                    ? (minSafeDist + 14f)
                    : ((_followMode == FollowMode.Snappy) ? (playRadius + 28f * _scale) : (playRadius + chaseBuffer * _scale));
                float stopChaseDist = (_followMode == FollowMode.InstantLock)
                    ? (minSafeDist + 6f)
                    : (playRadius + 10f * _scale);
                float petZone = 24f * _scale + 14f;
                float pounceMin = 95f * _scale;
                float pounceMax = 580f * _scale;

                // Tease-to-Pounce Range Detector! Wiggling cursor inside the pounce ring sparks the butt-wiggle crouch -> leap!
                bool inPounceRing = !_isExhausted && (!_isChasing || (_followMode == FollowMode.InstantLock && _chaseRunTime < 0.55f)) && _skidPhase == 0 && _perchPhase == 0 && _pounceCooldown <= 0f
                    && _moodIgnoreTimer <= 0f && !(_leftDown && _dragAccumDist > 12) && _overrideDuration <= 0f
                    && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.SpinAndFall
                    && distToMouse >= pounceMin && distToMouse <= pounceMax;
                bool activePounceTease = false;
                if (inPounceRing && moveDelta > 1.2f && _mouseSpeedSmooth < 1250f)
                {
                    _pounceTeaseAccum += dt;
                    float revDot = frameDx * _lastTeaseDx + frameDy * _lastTeaseDy;
                    if (revDot < -2.0f) _pounceTeaseAccum += 0.24f; // playful wiggle reversal excites the hunter!
                    _lastTeaseDx = frameDx;
                    _lastTeaseDy = frameDy;
                    activePounceTease = (_pounceTeaseAccum > 0.16f);

                    float pounceNeed = (_personality == CatPersonality.Chaotic) ? 0.42f
                                     : (_personality == CatPersonality.Curious) ? 0.62f
                                     : (_personality == CatPersonality.Clingy) ? 0.78f
                                     : (_personality == CatPersonality.Aloof) ? 1.25f : 1.65f;
                    if (_pounceTeaseAccum >= pounceNeed)
                    {
                        BeginPounceCrouch(false);
                    }
                }
                else if (inPounceRing && _pounceTeaseAccum > 0f)
                {
                    _pounceTeaseAccum = Math.Max(0f, _pounceTeaseAccum - dt * 0.65f);
                }
                else
                {
                    _pounceTeaseAccum = Math.Max(0f, _pounceTeaseAccum - dt * 1.6f);
                }

                // Track fast mouse flicks vs settled calm cursor so rapid screen-crossing flicks don't flash the cat across your eyes!
                if (_mouseSpeedSmooth > 760f)
                {
                    _fastFlickCooldown = (_personality == CatPersonality.Clingy || _personality == CatPersonality.Chaotic) ? 0.08f : 0.42f;
                    _mouseCalmTime = 0f;
                }
                else
                {
                    if (_fastFlickCooldown > 0f) _fastFlickCooldown = Math.Max(0f, _fastFlickCooldown - dt);
                    if (_mouseSpeedSmooth < 340f) _mouseCalmTime = Math.Min(3.0f, _mouseCalmTime + dt);
                    else _mouseCalmTime = 0f;
                }

                bool restingOrSleeping = (_perchPhase != 0 || _state == CatState.Sleep || _state == CatState.LieDown);
                if (restingOrSleeping || _skidPhase != 0)
                {
                    _isChasing = false;
                    _chasePendingTime = 0f;
                }
                else if (_followMode == FollowMode.InstantLock && !activePounceTease && _mouseSpeedSmooth > 18f && distToMouse > minSafeDist + 2f)
                {
                    // Keep smoothly tracking while cursor is still moving (no sawtooth stop/start)
                    _isChasing = true;
                    _chasePendingTime = 0f;
                    _moodIgnoreTimer = 0f;
                }
                else if (_pouncePhase == 0 && !activePounceTease && distToMouse > startChaseDist)
                {
                    if (_followMode == FollowMode.InstantLock)
                    {
                        // Zero start-up latency: immediately pursue cursor trajectory whenever outside safe stop radius
                        _isChasing = true;
                        _chasePendingTime = 0f;
                        _moodIgnoreTimer = 0f;
                    }
                    else if (_followMode == FollowMode.Snappy || _personality == CatPersonality.Clingy)
                    {
                        _chasePendingTime += dt;
                        if (_followMode == FollowMode.Snappy || _chasePendingTime >= 0.08f)
                        {
                            _isChasing = true;
                        }
                    }
                    else if (!_isChasing)
                    {
                        // Aloof / Lazy / Curious mood ignore window: "I'm the boss, I'll decide if I feel like following!"
                        bool isDraggingNow = (_leftDown && _dragAccumDist > 12);
                        bool curiousFarOverride = (_personality == CatPersonality.Curious && distToMouse > 380f * _scale);
                        if (_moodIgnoreTimer <= 0f || isDraggingNow || curiousFarOverride)
                        {
                            _chasePendingTime += dt;
                            float calmNeeded = (_personality == CatPersonality.Aloof) ? 0.42f
                                             : (_personality == CatPersonality.Lazy) ? 0.55f
                                             : (_personality == CatPersonality.Chaotic) ? 0.08f
                                             : ((_followMode == FollowMode.Chase) ? 0.42f : 0.28f);
                            float gentleLureWait = (_personality == CatPersonality.Aloof) ? 0.65f
                                                 : (_personality == CatPersonality.Lazy) ? 0.85f
                                                 : (_personality == CatPersonality.Chaotic) ? 0.12f
                                                 : ((_followMode == FollowMode.Chase) ? 0.55f : 0.34f);

                            bool readyToDecide = (isDraggingNow && _chasePendingTime >= 0.12f)
                                || (_fastFlickCooldown <= 0f && _mouseCalmTime >= calmNeeded && _chasePendingTime >= calmNeeded)
                                || (_fastFlickCooldown <= 0f && _mouseSpeedSmooth < 620f && _chasePendingTime >= gentleLureWait)
                                || (_chasePendingTime >= 0.95f);

                            if (readyToDecide)
                            {
                                _chasePendingTime = 0f;
                                if (_personality == CatPersonality.Aloof && !isDraggingNow)
                                {
                                    // 72% chance the Aloof Boss flatly ignores you for 10-18s ("管你这那的，我是主子")!
                                    if (_rng.NextDouble() < 0.72)
                                    {
                                        _moodIgnoreTimer = 10.0f + (float)_rng.NextDouble() * 8.0f;
                                    }
                                    else
                                    {
                                        _isChasing = true;
                                    }
                                }
                                else if (_personality == CatPersonality.Lazy && !isDraggingNow)
                                {
                                    // 75% chance the Lazy Loaf pretends not to notice and stays put / naps (12-22s)
                                    if (_rng.NextDouble() < 0.75)
                                    {
                                        _moodIgnoreTimer = 12.0f + (float)_rng.NextDouble() * 10.0f;
                                    }
                                    else
                                    {
                                        _isChasing = true;
                                    }
                                }
                                else if (_personality == CatPersonality.Curious && !isDraggingNow && !curiousFarOverride)
                                {
                                    // 80% curious follow, 20% brief head-tilt watch before deciding again
                                    if (_rng.NextDouble() < 0.20)
                                    {
                                        _moodIgnoreTimer = 2.0f + (float)_rng.NextDouble() * 1.6f;
                                    }
                                    else
                                    {
                                        _isChasing = true;
                                    }
                                }
                                else
                                {
                                    _isChasing = true;
                                }
                            }
                        }
                    }
                }
                else if (distToMouse <= stopChaseDist)
                {
                    if (_followMode != FollowMode.InstantLock || _mouseSpeedSmooth <= 35f)
                    {
                        _isChasing = false;
                        _chasePendingTime = 0f;
                    }
                }
                else if (!_isChasing)
                {
                    _chasePendingTime = Math.Max(0f, _chasePendingTime - dt * 2.5f);
                }

                bool cursorOnCat = !_isChasing && IsCursorInPetZone(_targetX, _targetY);
                if (cursorOnCat && !_wasCursorOnCat)
                {
                    // Fresh touch: Aloof boss rolls whether it allows petting right now (mostly "don't touch me!")
                    if (_personality == CatPersonality.Aloof)
                    {
                        double rejectProb = (_moodIgnoreTimer > 0f) ? 0.85 : 0.65;
                        _aloofRejectPet = (_rng.NextDouble() < rejectProb);
                    }
                    else
                    {
                        _aloofRejectPet = false;
                    }
                }
                _wasCursorOnCat = cursorOnCat;

                // Direct on-cat petting with soft mochi forehead squish & sustained hover+rub gate for Purr!
                float targetHeadSquash = 0f;
                if (cursorOnCat && !catBusyMoving && _state != CatState.SpinAndFall && _state != CatState.Meow)
                {
                    if (moveDelta > 0.8f) _sustainedTypingTimer = 0f;
                    _petHoverTime += dt;
                    if (!(_personality == CatPersonality.Aloof && _aloofRejectPet))
                    {
                        float rubPulse = (moveDelta > 1.0f && moveDelta < 45f * _scale) ? 0.95f : 0.48f;
                        targetHeadSquash = rubPulse;
                    }
                    if (moveDelta > 1.1f && moveDelta < 45f * _scale)
                    {
                        _petRubAccum += moveDelta;
                        if (_personality == CatPersonality.Aloof && _aloofRejectPet && _aloofDodgeCooldown <= 0f)
                        {
                            if (_petRubAccum >= 22f * _scale)
                            {
                                _petRubAccum = 0f;
                                _petHoverTime = 0f;
                                _aloofDodgeCooldown = 1.1f;
                                _moodIgnoreTimer = Math.Max(_moodIgnoreTimer, 4.5f);
                                // Annoyed royal swat + haughty step away ("别碰本喵!")
                                float awayX = _catX - _targetX;
                                float awayY = _catY - _targetY;
                                float awayD = (float)Math.Sqrt(awayX * awayX + awayY * awayY);
                                if (awayD < 1f) { awayX = (_facingX >= 0f ? 1f : -1f); awayY = -0.35f; awayD = 1.06f; }
                                _catVx = (awayX / awayD) * 440f * _scale;
                                _catVy = (awayY / awayD) * 440f * _scale;
                                TriggerState((_targetX >= _catX) ? CatState.LeftPaw : CatState.RightPaw, 0.50f);
                            }
                        }
                        else
                        {
                            float petTimeNeeded = (_personality == CatPersonality.Clingy) ? 0.90f
                                                : (_personality == CatPersonality.Lazy) ? 1.15f
                                                : (_personality == CatPersonality.Aloof) ? 1.65f : 1.30f;
                            float rubNeeded = (_personality == CatPersonality.Clingy) ? 140f
                                            : (_personality == CatPersonality.Lazy) ? 175f
                                            : (_personality == CatPersonality.Aloof) ? 270f : 220f;
                            float mult = (_state == CatState.Purr) ? 0.5f : 1.0f;
                            if (_petHoverTime >= petTimeNeeded * mult && _petRubAccum >= rubNeeded * mult * _scale)
                            {
                                _petRubAccum = 0f;
                                _stamina = Math.Min(1.0f, _stamina + 0.30f);
                                if (_isExhausted && _stamina >= 0.70f) _isExhausted = false;
                                if (_state == CatState.Purr)
                                {
                                    _overrideDuration = Math.Max(_overrideDuration, 1.45f);
                                }
                                else
                                {
                                    TriggerState(CatState.Purr, 1.9f);
                                }
                                if (_soundEnabled && _petSoundCooldown <= 0f)
                                {
                                    CatSound.PlayPurr();
                                    _petSoundCooldown = 1.8f;
                                }
                            }
                        }
                    }
                    else
                    {
                        _petRubAccum = Math.Max(0f, _petRubAccum - dt * 80f * _scale);
                    }
                }
                else
                {
                    _petHoverTime = Math.Max(0f, _petHoverTime - dt * 2.5f);
                    _petRubAccum = Math.Max(0f, _petRubAccum - dt * 140f * _scale);
                }
                float sqBlend = 1f - (float)Math.Exp(-(targetHeadSquash > _headSquash ? 18.0 : 12.0) * dt);
                _headSquash += (targetHeadSquash - _headSquash) * sqBlend;
                if (_headSquash < 0.005f) _headSquash = 0f;

                // Close-range playful paw swat (between petZone and停靠边沿, or while pounce is on cooldown)
                float teaseThreshold = (_personality == CatPersonality.Chaotic) ? 0.35f
                                     : (_personality == CatPersonality.Curious) ? 0.48f
                                     : (_personality == CatPersonality.Clingy) ? 0.55f : 99f;
                bool inCloseBatZone = (distToMouse > petZone) && (distToMouse <= Math.Max(pounceMin, startChaseDist + 16f * _scale));
                if (_pouncePhase == 0 && _skidPhase == 0 && !_isExhausted && !_isChasing && !cursorOnCat && moveDelta > 1.2f && inCloseBatZone && _overrideDuration <= 0f
                    && _state != CatState.Sleep && _state != CatState.LieDown)
                {
                    _teaseTimer += dt;
                    if (frameDx * _lastTeaseDx + frameDy * _lastTeaseDy < -2.0f) _teaseTimer += 0.22f;
                    if (!inPounceRing) { _lastTeaseDx = frameDx; _lastTeaseDy = frameDy; }
                    if (_teaseTimer > teaseThreshold)
                    {
                        _teaseTimer = 0f;
                        StartPlayfulBatLunge(8.5f * _scale);
                        TriggerState((_targetX >= _catX) ? CatState.LeftPaw : CatState.RightPaw, 0.52f);
                    }
                }
                else
                {
                    _teaseTimer = Math.Max(0f, _teaseTimer - dt * 1.5f);
                }

                // Chaotic Zoomies! Spontaneous 3 AM random roll / hop / dash burst when hanging around!
                if (_personality == CatPersonality.Chaotic && !_isExhausted && !_isChasing && !cursorOnCat && _perchPhase == 0
                    && !_imeAvoidActive && _timeSinceLastKey >= 2.2f && _overrideDuration <= 0f && _idleSeconds >= 4.5f)
                {
                    _zoomiesCooldown -= dt;
                    if (_zoomiesCooldown <= 0f)
                    {
                        _zoomiesCooldown = 7.0f + (float)_rng.NextDouble() * 6.0f;
                        int pick = _rng.Next(3);
                        if (pick == 0)
                        {
                            double ang = _rng.NextDouble() * Math.PI * 2.0;
                            _zoomiesVx = (float)Math.Cos(ang) * 420f * _scale;
                            _zoomiesVy = (float)Math.Sin(ang) * 320f * _scale;
                            _zoomiesActiveTimer = 0.72f;
                            _rollVel = (_zoomiesVx >= 0f) ? 620f : -620f;
                            TriggerState(CatState.Roll, 0.75f);
                        }
                        else if (pick == 1)
                        {
                            TriggerState(CatState.BothPaws, 0.72f);
                            if (_soundEnabled) CatSound.PlayMeow(0.65f, GetActiveMeowWav());
                        }
                        else
                        {
                            TriggerState(CatState.Purr, 1.5f);
                        }
                    }
                }

                // Track natural awake playtime so the cat doesn't stay hyper forever — real cats rest most of the day!
                if (_perchPhase == 0 && _shooPhase == 0)
                {
                    _awakeSessionTimer += dt;
                }
                if (_perchTeaseWake > 0f && moveDelta <= 2.0f)
                {
                    _perchTeaseWake = Math.Max(0f, _perchTeaseWake - dt * 0.45f);
                }

                // Taskbar / Window-Edge Perch trigger (organic randomized rhythm + clear pre-leave telegraph!):
                // Never abruptly cuts off active play: if user was playing nearby within ~3.5s, extend play appetite
                // (except Aloof boss, who may haughtily decide to leave anyway after giving a swat telegraph).
                bool idleReadyForRest = (_idleSeconds >= _perchIdleBudget);
                bool playBudgetDone = (_awakeSessionTimer >= _awakePlayBudget && !_isChasing && _pouncePhase == 0 && distToMouse > 95f * _scale);
                if (playBudgetDone && (_globalTime - _lastCursorNearTime) < 3.5f && _personality != CatPersonality.Aloof)
                {
                    _awakePlayBudget += RollRange(8f, 16f);
                    playBudgetDone = false;
                }

                bool readyForRest = idleReadyForRest || playBudgetDone;
                if (_perchEnabled && _perchPhase == 0 && _skidPhase == 0 && !_isExhausted && !cursorOnCat && !_isChasing
                    && readyForRest && !_imeAvoidActive && _timeSinceLastKey >= 2.2f && _overrideDuration <= 0f
                    && _state != CatState.SpinAndFall)
                {
                    IntPtr targetHwnd;
                    Native.RECT targetRect;
                    if (FindWindowPerchTarget(workArea, out _perchX, out _perchY, out targetHwnd, out targetRect))
                    {
                        LockWorkArea(workArea);
                        if (targetHwnd != IntPtr.Zero)
                            _windowAnchor.Attach(targetHwnd, targetRect, _perchX, _scale, workArea);
                        else
                            _windowAnchor.Detach();
                        float dPerch = (float)Math.Sqrt((_perchX - _catX) * (_perchX - _catX) + (_perchY - _catY) * (_perchY - _catY));
                        _perchSitTimer = 0f;
                        _perchRestBudget = RollPerchRestBudget();
                        _perchNapBudget = RollPerchNapBudget();
                        _perchWalkSpeed = RollRange(125f, 185f);
                        _perchTeaseWake = 0f;
                        _perchYawDeg = (_targetX >= _perchX) ? 38f : -38f;
                        _settlingCircle = false;

                        if (dPerch > 18f * _scale)
                        {
                            // Phase 3: Expressive pre-leave telegraph so the user immediately understands WHY the cat walks off!
                            _perchPhase = 3;
                            _catVx = 0f; _catVy = 0f;
                            if (_personality == CatPersonality.Aloof && !idleReadyForRest)
                            {
                                // Aloof boss dismissive paw flick ("本喵玩够了，告辞")
                                _perchPrepTimer = RollRange(0.72f, 0.92f);
                                TriggerState((_targetX >= _catX) ? CatState.LeftPaw : CatState.RightPaw, _perchPrepTimer);
                            }
                            else
                            {
                                // Cozy yawn + bow-stretch ("打个哈欠伸懒腰，下去歇会儿")
                                _perchPrepTimer = RollRange(1.35f, 1.65f);
                                TriggerState(CatState.Stretch, _perchPrepTimer);
                            }
                        }
                        else
                        {
                            _perchPhase = 2;
                        }
                    }
                }

                // Natural short step-in around the cursor before sitting down — ONLY if the cat is ALREADY right beside the cursor!
                // (Never teleport across the screen when Aloof/Lazy/Curious chose to ignore the mouse, and never orbit in InstantLock!)
                if (_perchPhase == 0 && _skidPhase == 0 && !_isExhausted && !cursorOnCat && !_settlingCircle && !_didSettleCircle && !_isChasing
                    && _moodIgnoreTimer <= 0f && distToMouse <= (stopChaseDist + 24f * _scale)
                    && _idleSeconds >= 1.5f && _overrideDuration <= 0f
                    && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.SpinAndFall)
                {
                    _settlingCircle = true;
                    _settleTime = 0f;
                    _settleRadius = Math.Max(78f * _scale, Math.Min(102f * _scale, distToMouse));
                    _settleStartAng = (float)Math.Atan2(_catY - _targetY, _catX - _targetX);
                    // Stay naturally on the cat's own hemisphere (below/beside cursor so cat looks up/sideways at cursor cleanly!)
                    float preferredSide = (_catX >= _targetX) ? 0.42f : 2.72f; // right-below (~24°) or left-below (~156°)
                    if (_targetY + _settleRadius + catBottom > workArea.Bottom) preferredSide = -preferredSide;
                    float delta = (float)Math.Atan2(Math.Sin(preferredSide - _settleStartAng), Math.Cos(preferredSide - _settleStartAng));
                    // Always a short, brisk ~55°..110° step-in curve (never a giant marathon circle)
                    if (Math.Abs(delta) < 0.45f)
                    {
                        _settleSweepAng = (_catX >= _targetX ? 1f : -1f) * 0.72f;
                    }
                    else
                    {
                        _settleSweepAng = Clamp(delta, -1.75f, 1.75f);
                    }
                    _catVx = 0f; _catVy = 0f;
                }

                if (_perchPhase != 0)
                {
                    if (_perchPhase == 3)
                    {
                        // Pre-leave telegraph: hold still and finish yawn-stretch / aloof farewell.
                        // Petting directly on the cat's head coaxes it to stay and keep playing!
                        _catVx *= (float)Math.Exp(-14.0 * dt);
                        _catVy *= (float)Math.Exp(-14.0 * dt);
                        if (cursorOnCat && moveDelta > 1.2f)
                        {
                            _perchPhase = 0;
                            _windowAnchor.Detach();
                            _perchPrepTimer = 0f;
                            _awakeSessionTimer = 0f;
                            _awakePlayBudget = RollAwakePlayBudget();
                            _perchIdleBudget = RollPerchIdleBudget();
                        }
                        else
                        {
                            _perchPrepTimer -= dt;
                            if (_perchPrepTimer <= 0f)
                            {
                                BeginPerchTravel(false);
                            }
                        }
                    }
                    else if (_perchPhase == 1)
                    {
                        float pdx = _perchX - _catX;
                        float pdy = _perchY - _catY;
                        float pDist = (float)Math.Sqrt(pdx * pdx + pdy * pdy);
                        if (pDist <= 10f * _scale)
                        {
                            _catX = _perchX;
                            _catY = _perchY;
                            _catVx = 0f; _catVy = 0f;
                            _perchPhase = 2;
                            _perchSitTimer = 0f;
                            _perchRestBudget = RollPerchRestBudget();
                            _perchNapBudget = RollPerchNapBudget();
                            _perchTeaseWake = 0f;
                            _perchYawDeg = (_targetX >= _perchX) ? 38f : -38f;
                            _targetYawDeg = _perchYawDeg;
                            _stateTime = 0f;
                        }
                        else
                        {
                            // Leisurely unhurried catwalk stroll (125..185 px/s) instead of urgent dive
                            float spd = Math.Min(_perchWalkSpeed, 95f + pDist * 0.9f);
                            float blendP = 1f - (float)Math.Exp(-8.0 * dt);
                            _catVx += ((pdx / pDist) * spd - _catVx) * blendP;
                            _catVy += ((pdy / pDist) * spd - _catVy) * blendP;
                            float minPerchY = Math.Min(workArea.Top + catTop, _perchY);
                            float maxPerchY = Math.Max(workArea.Bottom - catBottom, _perchY);
                            _catX = Clamp(_catX + _catVx * dt, workArea.Left + catHalfW, workArea.Right - catHalfW);
                            _catY = Clamp(_catY + _catVy * dt, minPerchY, maxPerchY);
                            _targetYawDeg = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                            if (Math.Abs(_catVx) > 20f) _facingX = (_catVx >= 0f) ? 1f : -1f;
                        }
                    }
                    else if (_perchPhase == 2)
                    {
                        if (!cursorOnCat) _perchSitTimer += dt;
                        float snap = 1f - (float)Math.Exp(-14.0 * dt);
                        float activeHopY = _windowAnchor.HasAnchor ? _anchorHopY : 0f;
                        _catX += (_perchX - _catX) * snap;
                        _catY += ((_perchY + activeHopY) - _catY) * snap;
                        _catVx = 0f; _catVy = 0f;
                        _targetYawDeg = _perchYawDeg;

                        // Spontaneous real-cat boredom timer: after resting/loafing for a while,
                        // if the human is still active at the computer, stretch and saunter over to visit!
                        if (_perchDropStickyTimer <= 0f && _perchSitTimer >= _perchRestBudget && _timeSinceLastKey >= 2.2f && (_globalTime - _lastUserActivityTime) < 45f)
                        {
                            _perchPhase = 0;
                            _windowAnchor.Detach();
                            _perchTeaseWake = 0f;
                            _awakeSessionTimer = 0f;
                            _awakePlayBudget = RollAwakePlayBudget();
                            _perchIdleBudget = RollPerchIdleBudget();
                            _moodIgnoreTimer = 0f;
                            _isChasing = (distToMouse > stopChaseDist * 1.1f);
                            _didSettleCircle = false;
                            TriggerState(CatState.WakeUp, 0.48f);
                        }
                    }
                }
                else if (_settlingCircle)
                {
                    float settleDuration = Clamp(0.42f + Math.Abs(_settleSweepAng) * 0.24f, 0.50f, 0.85f);
                    _settleTime += dt;
                    float u = Clamp(_settleTime / settleDuration, 0f, 1f);
                    float ease = u * u * (3f - 2f * u);
                    float ang = _settleStartAng + _settleSweepAng * ease;
                    float orbitX = Clamp(_targetX + (float)Math.Cos(ang) * _settleRadius, workArea.Left + catHalfW, workArea.Right - catHalfW);
                    float orbitY = Clamp(_targetY + (float)Math.Sin(ang) * _settleRadius, workArea.Top + catTop, workArea.Bottom - catBottom);
                    _catVx = (orbitX - _catX) / dt;
                    _catVy = (orbitY - _catY) / dt;
                    _catX = orbitX;
                    _catY = orbitY;

                    // Turn naturally along the step-in arc, then settle comfortably facing front-3/4 toward user (with eyes still tracking cursor!)
                    float tangYaw = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                    float restYaw = Clamp((_targetX - _catX) * 0.25f, -22f, 22f);
                    if (u > 0.62f)
                    {
                        float k = (u - 0.62f) / 0.38f;
                        k = k * k * (3f - 2f * k);
                        float diffR = ((restYaw - tangYaw + 540f) % 360f) - 180f;
                        _targetYawDeg = tangYaw + diffR * k;
                    }
                    else
                    {
                        _targetYawDeg = tangYaw;
                    }
                    if (Math.Abs(_catVx) > 20f) _facingX = (_catVx >= 0f) ? 1f : -1f;

                    if (u >= 1f)
                    {
                        _settlingCircle = false;
                        _didSettleCircle = true;
                        _catVx = 0f; _catVy = 0f;
                        _targetYawDeg = restYaw;
                    }
                }
                else
                {
                    // Single-focus biological rule: never drift/walk across the screen while performing a stationary action
                    // (Roll, Purr, Butterfly, Stretch, Meow, Typing, Paw swat, WakeUp, SpinAndFall, Sleep/LieDown)!
                    bool busyStationaryAction = (_overrideDuration > 0f) && (
                        _state == CatState.Roll || _state == CatState.Purr || _state == CatState.SpinAndFall
                        || _state == CatState.Butterfly || _state == CatState.Stretch || _state == CatState.Meow
                        || _state == CatState.Typing || _state == CatState.LeftPaw || _state == CatState.RightPaw
                        || _state == CatState.BothPaws || _state == CatState.WakeUp
                        || _state == CatState.Sleep || _state == CatState.LieDown || _state == CatState.Tired);
                    bool canMove = (_landPauseTimer <= 0f) && !_isExhausted && !busyStationaryAction
                                   && !((_state == CatState.Sleep || _state == CatState.LieDown) && distToMouse < startChaseDist * 1.4f);
                    if (_landPauseTimer > 0f || busyStationaryAction) { _isChasing = false; _chasePendingTime = 0f; }

                    if (_skidPhase != 0)
                    {
                        float anchorDx = cursorVisX - _skidAnchorMouseX;
                        float anchorDy = cursorVisY - _skidAnchorMouseY;
                        if (anchorDx * anchorDx + anchorDy * anchorDy > (48f * _scale) * (48f * _scale)
                            || _carryPhase != 0 || _shooPhase != 0 || _perchPhase != 0 || _selfPlayMode
                            || _state == CatState.SpinAndFall || _state == CatState.Sleep || _state == CatState.LieDown)
                        {
                            _skidPhase = 0;
                        }
                    }

                    if (_skidPhase == 1)
                    {
                        _skidSpeed *= (float)Math.Exp(-_skidFriction * dt);
                        _catVx = _skidDirX * _skidSpeed;
                        _catVy = _skidDirY * _skidSpeed;
                        float sNextX = _catX + _catVx * dt;
                        float sNextY = _catY + _catVy * dt;
                        float clampedX = Clamp(sNextX, workArea.Left + catHalfW, workArea.Right - catHalfW);
                        float clampedY = Clamp(sNextY, workArea.Top + catTop, workArea.Bottom - catBottom);
                        bool hitWall = (Math.Abs(clampedX - sNextX) > 0.5f || Math.Abs(clampedY - sNextY) > 0.5f);

                        _catX = clampedX;
                        _catY = clampedY;
                        _targetYawDeg = (float)(Math.Atan2(_skidDirX, _skidDirY) * 180.0 / Math.PI);
                        if (Math.Abs(_skidDirX) > 0.15f) _facingX = (_skidDirX >= 0f) ? 1f : -1f;
                        float brakeTarget = Clamp(_skidIntensity * (0.45f + 0.55f * Clamp(_skidSpeed / (260f * _scale), 0f, 1f)), 0.35f, 1.0f);
                        _brakeAmount = Math.Max(_brakeAmount, brakeTarget);
                        _isChasing = false;
                        _chasePendingTime = 0f;

                        if (hitWall || _skidSpeed <= 28f * _scale)
                        {
                            _skidPhase = 2;
                            _skidTimer = 0.09f + _skidIntensity * 0.08f;
                            _catVx = 0f; _catVy = 0f;
                        }
                    }
                    else if (_skidPhase == 2)
                    {
                        _catVx = 0f; _catVy = 0f;
                        _isChasing = false;
                        _skidTimer -= dt;
                        float toMX = cursorVisX - _catX;
                        _targetYawDeg = Clamp(toMX / Math.Max(55f * _scale, 1f) * 26f, -28f, 28f);
                        if (Math.Abs(toMX) > 22f * _scale) _facingX = (toMX >= 0f) ? 1f : -1f;
                        if (_skidTimer <= 0f)
                        {
                            if (distToMouse <= stopChaseDist + 8f * _scale)
                            {
                                _skidPhase = 0;
                            }
                            else
                            {
                                _skidPhase = 3;
                            }
                        }
                    }
                    else if (_skidPhase == 3)
                    {
                        float ux = (distToMouse > 1.0f) ? (fromMouseX / distToMouse) : _approachDirX;
                        float uy = (distToMouse > 1.0f) ? (fromMouseY / distToMouse) : _approachDirY;
                        float retGoalX = Clamp(cursorVisX + ux * (minSafeDist + 6f), workArea.Left + catHalfW, workArea.Right - catHalfW);
                        float retGoalY = Clamp(cursorVisY + uy * (minSafeDist + 6f) + 2f * _scale, workArea.Top + catTop, workArea.Bottom - catBottom);
                        float rx = retGoalX - _catX;
                        float ry = retGoalY - _catY;
                        float rDist = (float)Math.Sqrt(rx * rx + ry * ry);
                        _brakeAmount = Math.Max(0f, _brakeAmount - dt * 7.5f);
                        _isChasing = false;

                        if (rDist <= 8f * _scale || distToMouse <= stopChaseDist)
                        {
                            _catVx = 0f; _catVy = 0f;
                            _skidPhase = 0;
                        }
                        else
                        {
                            float retSpeed = Clamp(165f + rDist * 1.9f, 165f, 340f) * _scale;
                            float desiredVx = (rx / rDist) * retSpeed;
                            float desiredVy = (ry / rDist) * retSpeed;
                            float vBlend = 1f - (float)Math.Exp(-12.0 * dt);
                            _catVx += (desiredVx - _catVx) * vBlend;
                            _catVy += (desiredVy - _catVy) * vBlend;
                            _catX = Clamp(_catX + _catVx * dt, workArea.Left + catHalfW, workArea.Right - catHalfW);
                            _catY = Clamp(_catY + _catVy * dt, workArea.Top + catTop, workArea.Bottom - catBottom);
                            _targetYawDeg = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                            if (Math.Abs(_catVx) > 25f) _facingX = (_catVx >= 0f) ? 1f : -1f;
                        }
                    }
                    else
                    {
                    if (canMove && _isChasing)
                    {
                        float goalX = Clamp(cursorVisX + _approachDirX * playRadius, workArea.Left + catHalfW, workArea.Right - catHalfW);
                        float goalY = Clamp(cursorVisY + _approachDirY * playRadius + 2f * _scale, workArea.Top + catTop, workArea.Bottom - catBottom);
                        float gx = goalX - _catX;
                        float gy = goalY - _catY;
                        float gDist = (float)Math.Sqrt(gx * gx + gy * gy);

                        if (gDist > 1.2f)
                        {
                            // Feline biomechanics speed curve:
                            // - InstantLock: ultra-responsive damped pursuit hugging the cursor trajectory (zero start lag, natural stop)
                            // - Others: agile burst at short-to-medium range + smooth natural feline speed cap at long range
                            float nearBoost = (gDist < 220f * _scale) ? 1.22f : 1.0f;
                            float maxSpeed, accel, dragRate;
                            if (_followMode == FollowMode.InstantLock)
                            {
                                // Continuous gDist->0 curve: steady drag tracks smoothly at cursor speed with zero sawtooth braking
                                maxSpeed = Math.Min(2800f, gDist * 16.0f + Math.Min(360f, gDist * 10.0f));
                                accel = 28.0f;
                                dragRate = 22.0f;
                            }
                            else if (_followMode == FollowMode.Snappy)
                            {
                                maxSpeed = Math.Min(980f, 320f + gDist * 3.8f);
                                accel = 16.5f;
                                dragRate = 14.0f;
                            }
                            else if (_followMode == FollowMode.Chase)
                            {
                                maxSpeed = Math.Min(390f, 155f + gDist * 1.25f);
                                accel = 6.5f;
                                dragRate = 8.5f;
                            }
                            else if (_personality == CatPersonality.Clingy)
                            {
                                maxSpeed = Math.Min(720f, 255f + gDist * 2.55f);
                                accel = 13.0f;
                                dragRate = 11.5f;
                            }
                            else if (_personality == CatPersonality.Chaotic)
                            {
                                maxSpeed = Math.Min(820f, 285f + gDist * 2.85f);
                                accel = 14.5f;
                                dragRate = 12.5f;
                            }
                            else if (_personality == CatPersonality.Aloof)
                            {
                                maxSpeed = Math.Min(420f, 170f + gDist * 1.35f);
                                accel = 7.0f;
                                dragRate = 9.0f;
                            }
                            else if (_personality == CatPersonality.Lazy)
                            {
                                maxSpeed = Math.Min(295f, 125f + gDist * 0.90f);
                                accel = 4.6f;
                                dragRate = 7.8f;
                            }
                            else
                            {
                                // Curious default: nimble short-range burst, smooth natural feline trot/gallop cap at long range
                                maxSpeed = Math.Min(560f, 215f + gDist * 1.85f);
                                accel = 10.5f;
                                dragRate = 10.5f;
                            }
                            accel *= nearBoost;

                            // Subtle winded slowdown right before flopping down to rest
                            if (_fatigueEnabled && _stamina < 0.28f)
                            {
                                maxSpeed *= (0.74f + (_stamina / 0.28f) * 0.26f);
                            }

                            float desiredVx = (gx / gDist) * maxSpeed;
                            float desiredVy = (gy / gDist) * maxSpeed;
                            float vBlend = 1f - (float)Math.Exp(-accel * dt);
                            _catVx += (desiredVx - _catVx) * vBlend;
                            _catVy += (desiredVy - _catVy) * vBlend;
                            if (gDist < 12f && !(_followMode == FollowMode.InstantLock && _mouseSpeedSmooth > 35f))
                            {
                                float damp = (float)Math.Exp(-dragRate * dt);
                                _catVx *= damp;
                                _catVy *= damp;
                            }
                        }
                    }
                    else if (_zoomiesActiveTimer > 0f)
                    {
                        _catVx = _zoomiesVx;
                        _catVy = _zoomiesVy;
                        _zoomiesVx *= (float)Math.Exp(-2.2 * dt);
                        _zoomiesVy *= (float)Math.Exp(-2.2 * dt);
                    }
                    else
                    {
                        float brakeRate = (_followMode == FollowMode.InstantLock) ? 16.5f : 9.5f;
                        float brake = (float)Math.Exp(-brakeRate * dt);
                        _catVx *= brake;
                        _catVy *= brake;
                        if (_catVx * _catVx + _catVy * _catVy < 16f) { _catVx = 0f; _catVy = 0f; }
                    }

                    float nextX = Clamp(_catX + _catVx * dt, workArea.Left + catHalfW, workArea.Right - catHalfW);
                    float nextY = Clamp(_catY + _catVy * dt, workArea.Top + catTop, workArea.Bottom - catBottom);

                    // Prevent inertia overshoot into minSafeDist when chasing/braking toward the cursor
                    float ndx = nextX - cursorVisX;
                    float ndy = (nextY - 2f * _scale) - cursorVisY;
                    float nd = (float)Math.Sqrt(ndx * ndx + ndy * ndy);

                    if (_isChasing && distToMouse >= minSafeDist && nd < minSafeDist)
                    {
                        // Stop cleanly at minSafeDist OR launch Tom & Jerry overshoot skid if sprinting hard!
                        if (!TryStartOvershootSkid(cursorVisX, cursorVisY, catVisY, minSafeDist))
                        {
                            float ux = (distToMouse > 1.0f) ? (fromMouseX / distToMouse) : _approachDirX;
                            float uy = (distToMouse > 1.0f) ? (fromMouseY / distToMouse) : _approachDirY;
                            nextX = Clamp(cursorVisX + ux * minSafeDist, workArea.Left + catHalfW, workArea.Right - catHalfW);
                            nextY = Clamp(cursorVisY + uy * minSafeDist + 2f * _scale, workArea.Top + catTop, workArea.Bottom - catBottom);
                            _brakeAmount = Math.Max(_brakeAmount, Clamp((_catSpeedSmooth - 140f) / 520f, 0f, 0.30f));
                            _catVx = 0f; _catVy = 0f;
                            _isChasing = false;
                        }
                        else
                        {
                            nextX = _catX;
                            nextY = _catY;
                        }
                    }

                    _catX = nextX;
                    _catY = nextY;

                    float toMouseX = cursorVisX - _catX;
                    float toMouseY = cursorVisY - (_catY - 2f * _scale);
                    float catSpeed = (float)Math.Sqrt(_catVx * _catVx + _catVy * _catVy);
                    bool holdRunHeading = (_runHeadingHoldTimer > 0f) || (_followMode == FollowMode.InstantLock && _mouseSpeedSmooth > 45f);
                    if (catSpeed > 55f)
                    {
                        _runHeadingHoldTimer = 0.30f;
                        _targetYawDeg = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                        if (Math.Abs(_catVx) > 45f) _facingX = (_catVx >= 0f) ? 1f : -1f;
                    }
                    else if (_typingGazeTimer > 0f && _state != CatState.Sleep && _state != CatState.LieDown)
                    {
                        float cxTmp, cyTmp; long ageTmp;
                        if (_caretTracker != null && _caretTracker.TryGetCaret(out cxTmp, out cyTmp, out ageTmp))
                        {
                            _targetYawDeg = Clamp((cxTmp - _catX) / Math.Max(150f * _scale, 1f) * 26f, -26f, 26f);
                        }
                    }
                    else if (cursorOnCat)
                    {
                        // Relaxed front-facing posture while user hovers/pets right on top of the cat (no twitchy flips!)
                        _targetYawDeg = Clamp(toMouseX / Math.Max(50f * _scale, 1f) * 12f, -12f, 12f);
                    }
                    else if (_didSettleCircle && _overrideDuration <= 0f)
                    {
                        if (!holdRunHeading)
                        {
                            // Body sits comfortably facing forward toward user while head & eyes smoothly follow cursor
                            _targetYawDeg = (_idleSeconds > 4.5f) ? 0f : Clamp(toMouseX / Math.Max(45f * _scale, 1f) * 20f, -22f, 22f);
                        }
                    }
                    else if (distToMouse > 12f && _state != CatState.Sleep && _state != CatState.LieDown)
                    {
                        if (!holdRunHeading)
                        {
                            // Keep body gently front-facing (+-28 deg) so head + eyes visibly swivel to track cursor in all 360 deg!
                            _targetYawDeg = Clamp(toMouseX / Math.Max(55f * _scale, 1f) * 26f, -28f, 28f);
                            if (Math.Abs(toMouseX) > 22f * _scale) _facingX = (toMouseX >= 0f) ? 1f : -1f;
                        }
                    }
                    }
                }
            }

            if (wasChasing && !_isChasing && _skidPhase == 0)
            {
                float curVisX = _targetX + 10f;
                float curVisY = _targetY + 12f;
                float cVisY = _catY - 2f * _scale;
                float mSafe = 35f * _scale + 19f + 10f;
                if (!TryStartOvershootSkid(curVisX, curVisY, cVisY, mSafe))
                {
                    _brakeAmount = Math.Max(_brakeAmount, Clamp((_catSpeedSmooth - 140f) / 520f, 0f, 0.30f));
                }
            }

            // Real physical travel distance -> stride-coupled paws (ZERO foot sliding!)
            float catStep = (float)Math.Sqrt((_catX - prevCatX) * (_catX - prevCatX) + (_catY - prevCatY) * (_catY - prevCatY));
            float catInstSpeed = catStep / dt;
            _prevCatSpeed = _catSpeedSmooth;
            _catSpeedSmooth += (catInstSpeed - _catSpeedSmooth) * (1f - (float)Math.Exp(-14.0 * dt));
            float instAccelNorm = Clamp(((_catSpeedSmooth - _prevCatSpeed) / Math.Max(0.001f, dt)) / 900f, -1f, 1f);
            _accelSmooth += (instAccelNorm - _accelSmooth) * (1f - (float)Math.Exp(-12.0 * dt));
            if (_isChasing && _skidPhase == 0)
            {
                _chaseRunDist += catStep;
                _chaseRunTime += dt;
                if (_catSpeedSmooth > _chasePeakSpeed) _chasePeakSpeed = _catSpeedSmooth;
            }
            else if (!_isChasing && _skidPhase == 0 && _catSpeedSmooth < 35f)
            {
                _chaseRunDist = 0f;
                _chaseRunTime = 0f;
                _chasePeakSpeed = 0f;
            }
            if (catStep > 0.001f && _catSpeedSmooth > 12f && _skidPhase != 1)
            {
                // Slightly shorter angular step at higher sprint speeds matches larger gallop stride length
                float strideScale = 0.098f - Clamp(_catSpeedSmooth / 900f, 0f, 1f) * 0.018f;
                _walkPhase += catStep * strideScale;
            }

            // Stamina & Fatigue System (running too long -> flops down panting to catch breath!)
            if (!_fatigueEnabled)
            {
                _stamina = 1.0f;
                _isExhausted = false;
            }
            else if (_flingPhase != 0)
            {
                _isExhausted = false;
            }
            else if (_shooPhase != 0)
            {
                _isExhausted = false;
                if (_shooPhase == 2) _stamina = Math.Min(1.0f, _stamina + dt * 0.45f);
            }
            else if (_isExhausted)
            {
                _isChasing = false;
                _settlingCircle = false;
                _stamina = Math.Min(1.0f, _stamina + dt * 0.21f); // ~4.8s cozy breather
                if (_stamina >= 0.96f)
                {
                    _isExhausted = false;
                    TriggerState(CatState.WakeUp, 0.48f);
                }
            }
            else
            {
                float drainMult = (_personality == CatPersonality.Lazy) ? 1.85f
                                : (_personality == CatPersonality.Clingy) ? 0.55f
                                : (_personality == CatPersonality.Chaotic) ? 0.65f : 1.0f;
                if (_catSpeedSmooth > 295f)
                {
                    // Sustained trotting/sprinting drains stamina (~8-10s continuous run -> cozy panting rest)
                    _stamina -= (dt * 0.105f + catStep / 28000f) * drainMult;
                }
                else if (_catSpeedSmooth > 65f)
                {
                    // Steady walking drains gently (Lazy loaf still gets winded!)
                    _stamina -= dt * 0.030f * drainMult;
                }
                else if (_state == CatState.Sleep || _state == CatState.LieDown)
                {
                    _stamina += dt * 0.42f;
                }
                else
                {
                    _stamina += dt * 0.24f;
                }
                _stamina = Clamp(_stamina, 0f, 1f);
                if (_stamina <= 0f)
                {
                    _isExhausted = true;
                    _isChasing = false;
                    _settlingCircle = false;
                    _state = CatState.Tired;
                    _stateTime = 0f;
                    _forceRender = true;
                }
            }

            // Smooth shortest-angle yaw interpolation + turn-rate banking signal
            float yawDiff = ((_targetYawDeg - _yawDeg + 540f) % 360f) - 180f;
            float yawBlend = 1f - (float)Math.Exp(-14.5 * dt);
            float yawStep = yawDiff * yawBlend;
            _yawDeg += yawStep;
            if (_yawDeg > 180f) _yawDeg -= 360f;
            if (_yawDeg < -180f) _yawDeg += 360f;
            float instTurnNorm = Clamp((yawStep / Math.Max(0.001f, dt)) / 240f, -1f, 1f);
            _turnRateSmooth += (instTurnNorm - _turnRateSmooth) * (1f - (float)Math.Exp(-14.0 * dt));

            // Direct screen-space 3D Head & Eye gaze:
            // - While typing in an app that exposes a REAL OS caret (Win32/MSAA/UIA): watch the exact '|' caret!
            // - While typing in a pure GPU terminal with no OS caret (e.g. Rex): focus straight down on own Bongo paws (never hallucinate!)
            // - Otherwise: watch the mouse pointer!
            float desiredLookX = 0f, desiredLookY = 0f;
            float caretX = 0f, caretY = 0f; long caretAge = 0;
            bool hasRealCaret = (_typingGazeTimer > 0f) && (_caretTracker != null) && _caretTracker.TryGetCaret(out caretX, out caretY, out caretAge);
            if (hasRealCaret)
            {
                float headScreenY = _catY - 14f * _scale;
                float lookVecX = caretX - _catX;
                float lookVecY = caretY - headScreenY;
                float range = 110f * _scale;
                float bodyYawComp = (Math.Abs(_yawDeg) < 70f) ? (_yawDeg / 65f) * 0.32f : 0f;
                desiredLookX = Clamp(lookVecX / range - bodyYawComp, -1f, 1f);
                desiredLookY = Clamp(lookVecY / range, -1f, 1f);
            }
            else if (_carryPhase == 1 && _carrySnapActive)
            {
                desiredLookX = Clamp((_carrySnapX - _catX) / Math.Max(90f * _scale, 1f), -0.6f, 0.6f);
                desiredLookY = 0.55f;
            }
            else if (_typingGazeTimer > 0f && (_state == CatState.Typing || _imeAvoidActive))
            {
                // App (such as Rex GPU terminal) exposes no OS caret: focus neatly straight down on tapping paws
                desiredLookX = 0f;
                desiredLookY = 0.55f;
            }
            else if (_state == CatState.Sleep || _state == CatState.LieDown)
            {
                desiredLookX = 0f;
                desiredLookY = 0f;
            }
            else if (_idleSeconds < 4.5f || _overrideDuration > 0f || (_selfPlayMode && _selfPlayAct == 0) || (_perchPhase == 2 && _state == CatState.WindowPeek))
            {
                float headScreenY = _catY - 14f * _scale;
                float lookVecX = _targetX - _catX;
                float lookVecY = _targetY - headScreenY;
                float range = (_selfPlayMode && _selfPlayAct == 0) ? (140f * _scale) : (68f * _scale);
                float bodyYawComp = (Math.Abs(_yawDeg) < 70f) ? (_yawDeg / 65f) * 0.32f : 0f;
                desiredLookX = Clamp(lookVecX / range - bodyYawComp, -1f, 1f);
                desiredLookY = Clamp(lookVecY / range, -1f, 1f);
            }
            float lookBlend = 1f - (float)Math.Exp(-22.0 * dt);
            _lookTargetX += (desiredLookX - _lookTargetX) * lookBlend;
            _lookTargetY += (desiredLookY - _lookTargetY) * lookBlend;

            // 6. Roll rotation integration
            if (_state == CatState.Roll)
            {
                _rollAngle = (_rollAngle + _rollVel * dt) % 360f;
                _rollVel *= (float)Math.Pow(0.06, dt);
            }

            // 7. Automatic state transitions (unified real cat speed across all follow modes)
            if (_overrideDuration <= 0f)
            {
                bool systemBusy = false;
                if ((_tickCount % 16) == 0 || _state == CatState.Loading)
                {
                    Native.CURSORINFO ci = new Native.CURSORINFO();
                    ci.cbSize = Marshal.SizeOf(typeof(Native.CURSORINFO));
                    if (Native.GetCursorInfo(out ci))
                    {
                        systemBusy = (ci.hCursor == _waitCursor || ci.hCursor == _appStartingCursor);
                    }
                }

                float motionMetric = _catSpeedSmooth;

                if (_flingPhase == 1)
                {
                    _state = CatState.FlingAirborne;
                }
                else if (_flingPhase == 2 || _flingPhase == 6)
                {
                    _state = CatState.FlingLandCrouch;
                }
                else if (_flingPhase == 3)
                {
                    _state = CatState.FlingAngryDash;
                }
                else if (_flingPhase == 4)
                {
                    _state = CatState.FlingBite;
                }
                else if (_flingPhase == 5)
                {
                    _state = CatState.Walk;
                }
                else if (_perchTravelMode == 1)
                {
                    _state = CatState.PounceLeap;
                }
                else if (_perchTravelMode == 2)
                {
                    _state = CatState.PounceCrouch;
                }
                else if (_perchTravelMode == 3)
                {
                    float pu = Clamp(_perchTravelTimer / Math.Max(0.01f, _perchTravelDuration), 0f, 1f);
                    _state = (pu < 0.72f) ? CatState.PounceLeap : CatState.WakeUp;
                }
                else if (_carrySnapSettling)
                {
                    _state = CatState.WindowPeek;
                }
                else if (_carryPhase == 1)
                {
                    _state = CatState.Carried;
                }
                else if (_carryPhase == 2)
                {
                    _state = CatState.Falling;
                }
                else if (_pouncePhase == 1)
                {
                    _state = CatState.PounceCrouch;
                }
                else if (_pouncePhase == 2)
                {
                    _state = CatState.PounceLeap;
                }
                else if (_shooPhase == 1)
                {
                    _state = (motionMetric > 340f) ? CatState.Run : CatState.Walk;
                }
                else if (_shooPhase == 2)
                {
                    if (_shooSitTimer > 1.15f) _state = CatState.Sleep;
                    else
                    {
                        if (_state != CatState.LieDown) { _state = CatState.LieDown; _stateTime = 0f; }
                    }
                }
                else if (_selfPlayMode)
                {
                    if (_windowAnchor.HasAnchor && _anchorHopY < -5f * _scale)
                    {
                        _state = CatState.PounceLeap;
                    }
                    else if (_selfPlayAct == 2)
                    {
                        if (motionMetric > 22f) _state = CatState.Walk;
                        else _state = CatState.Sit;
                    }
                    else if (_selfPlayAct == 1)
                    {
                        if (_selfPlayActElapsed > 1.8f) _state = CatState.Sleep;
                        else
                        {
                            if (_state != CatState.LieDown) { _state = CatState.LieDown; _stateTime = 0f; }
                        }
                    }
                    else if (_selfPlayAct == 3)
                    {
                        _state = CatState.Purr;
                    }
                    else if (_selfPlayAct == 4)
                    {
                        _state = CatState.Butterfly;
                    }
                    else if (_selfPlayAct == 5)
                    {
                        _state = CatState.Drag;
                    }
                    else
                    {
                        if (_state != CatState.WindowPeek) { _state = CatState.WindowPeek; _stateTime = 0f; }
                    }
                }
                else if (_perchPhase == 2)
                {
                    if (_windowAnchor.HasAnchor && _anchorHopY < -5f * _scale)
                    {
                        _state = CatState.PounceLeap;
                    }
                    else if (_perchSitTimer > _perchNapBudget + 2.0f) _state = CatState.Sleep;
                    else if (_perchSitTimer > _perchNapBudget)
                    {
                        if (_state != CatState.LieDown) { _state = CatState.LieDown; _stateTime = 0f; }
                    }
                    else
                    {
                        if (_state != CatState.WindowPeek) { _state = CatState.WindowPeek; _stateTime = 0f; }
                    }
                }
                else if (_perchPhase == 1)
                {
                    _state = CatState.Walk;
                }
                else if (_perchPhase == 3)
                {
                    _state = CatState.Sit;
                }
                else if (systemBusy)
                {
                    _state = CatState.Loading;
                }
                else if (_leftDown && _dragAccumDist > 12 && !_isChasing && _catSpeedSmooth < 40f && preDistToMouse <= 165f * _scale)
                {
                    _state = CatState.Drag;
                }
                else if (_isExhausted)
                {
                    _state = CatState.Tired;
                }
                else if (_skidPhase == 1 || _skidPhase == 2)
                {
                    _state = CatState.Idle;
                }
                else if (motionMetric > 295f)
                {
                    _state = CatState.Run;
                }
                else if (_settlingCircle || motionMetric > 28f)
                {
                    _state = CatState.Walk;
                }
                else if (_idleSeconds > _floorNapBudget + 1.8f && (!_perchEnabled || _personality == CatPersonality.Lazy))
                {
                    _state = CatState.Sleep;
                }
                else if (_idleSeconds > _floorNapBudget && (!_perchEnabled || _personality == CatPersonality.Lazy))
                {
                    if (_state != CatState.LieDown) { _state = CatState.LieDown; _stateTime = 0f; }
                }
                else if (_didSettleCircle || _idleSeconds > 3.3f)
                {
                    _state = CatState.Sit;
                }
                else
                {
                    _state = CatState.Idle;
                }
            }

            // Smooth pose cross-fading for built-in 3D SDF cat (melts between all 17 clips!)
            if (_customSkin == null)
            {
                float locSpeedMetric = _catSpeedSmooth;
                float moveSpeedNorm = Clamp((locSpeedMetric - 25f) / 340f, 0f, 1f);
                float effSqueezeRig = (_squeezeTarget > _squeezeVisual) ? Math.Max(_squeezeVisual, _squeezeTarget * 0.92f) : _squeezeVisual;
                Pose3D targetPose = CatRig3D.EvaluateClip(
                    _state, _stateTime, _globalTime, _walkPhase, _rollAngle,
                    _lookTargetX, _lookTargetY,
                    _meowBubbleTimer > 0f, _lastVolumeScalar,
                    _typingHand, _typingCombo,
                    _headSquash, _carrySwing, _landSquash,
                    moveSpeedNorm, _turnRateSmooth, _accelSmooth, _brakeAmount,
                    Clamp(effSqueezeRig, -0.22f, 1.0f));
                float poseAlpha = (_state == CatState.Roll || _state == CatState.Purr || _state == CatState.SpinAndFall || _state == CatState.PounceCrouch || _state == CatState.PounceLeap || _state == CatState.Carried || _state == CatState.Falling
                                   || _state == CatState.FlingAirborne || _state == CatState.FlingLandCrouch || _state == CatState.FlingAngryDash || _state == CatState.FlingBite)
                    ? 1f - (float)Math.Exp(-28.0 * dt)
                    : ((_brakeAmount > 0.05f)
                        ? 1f - (float)Math.Exp(-26.0 * dt)
                        : 1f - (float)Math.Exp(-19.0 * dt));
                _blendedPose = Pose3D.Lerp(_blendedPose, targetPose, poseAlpha);
            }

            // Adaptive timer & render throttle (apply playful click-bat lunge & parabolic pounce arc!)
            int winX = (int)Math.Round(_catX + _lungeDirX * _lungeAmount - CanvasPx * 0.5f);
            int winY = (int)Math.Round(_catY + _lungeDirY * _lungeAmount - _pounceArcLift - CanvasPx * 0.58f);
            bool moved = (winX != _lastWinX || winY != _lastWinY);
            // Never throttle during active pose cross-fades, yaw turns, gaze turns, or LieDown transitions!
            bool settledTransition = (_stateTime > 1.6f)
                                     && (Math.Abs(yawDiff) < 0.8f)
                                     && (Math.Abs(desiredLookX - _lookTargetX) < 0.025f)
                                     && (Math.Abs(desiredLookY - _lookTargetY) < 0.025f)
                                     && (_catSpeedSmooth < 2.0f);
            bool calmSelfPlay = (_selfPlayMode && (_state == CatState.Sleep || (_state == CatState.WindowPeek && _selfPlayActElapsed > 2.5f)));
            bool calmPerched = calmSelfPlay || (_perchPhase == 2 && (_state == CatState.Sleep || (_state == CatState.WindowPeek && _perchSitTimer > 2.5f)));
            bool calmState = (_state == CatState.Idle || _state == CatState.Sit || _state == CatState.Sleep || calmPerched)
                             && _state != CatState.LieDown
                             && settledTransition
                             && !_settlingCircle
                             && _perchPhase != 1
                             && _shooPhase != 1
                             && _pouncePhase == 0
                             && _carryPhase == 0
                             && !_carrySnapSettling
                             && !(_carryPhase == 1 && _carrySnapActive)
                             && _perchTravelMode == 0
                             && _flingPhase == 0
                             && _crushPhase == 0
                             && _haloTimer <= 0f
                             && Math.Abs(_anchorHopY) < 0.2f
                             && _anchorHopVy >= 0f
                             && Math.Abs(_squeezeVisual) < 0.004f
                             && _squeezeTarget <= 0.004f
                             && _headSquash <= 0.01f
                             && _landSquash <= 0.01f
                             && _brakeAmount <= 0.01f
                             && _skidPhase == 0
                             && _meowBubbleTimer <= 0f
                             && _overrideDuration <= 0f
                             && !_imeAvoidActive
                             && !moved
                             && (_idleSeconds > 3.6f || calmPerched);

            _isCalmIdle = calmState && (!_dualCatEnabled || _partnerCat == null || !_partnerCat.Visible || _partnerCat.IsCalm);

            // Only lift Z-order during active mouse dragging so we NEVER fight with IME candidate windows while typing
            if (_leftDown && _dragAccumDist > 12)
            {
                Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0,
                    Native.SWP_NOMOVE | Native.SWP_NOSIZE | Native.SWP_NOACTIVATE);
                if (_partnerCat != null && _partnerCat.Visible) _partnerCat.RaiseTopMost();
            }

            // 8. Render & present main cat:
            //    - Hardware D3D11 GPU active: full native monitor VSync (60/120/144/240Hz) always buttery smooth!
            //    - CPU fallback: gentle throttle only when calmly resting (60fps awake / 40fps sleep)
            bool gpuAccelerated = (_customSkin == null && _gpuSdf != null && _gpuSdf.IsAvailable);
            double calmInterval = (_customSkin != null && _customSkin.Resolve(_state) != null && _customSkin.Resolve(_state).IsAnimated)
                ? 0.033
                : ((_state == CatState.Sleep) ? 0.025 : 0.016);
            bool needRender = gpuAccelerated || _forceRender || moved || (_state != _lastRenderedState) || !calmState || (nowSec - _lastRenderSec >= calmInterval);
            if (needRender)
            {
                _forceRender = false;
                _lastRenderSec = nowSec;
                _lastRenderedState = _state;
                _lastWinX = winX;
                _lastWinY = winY;
                RenderAndPresent(winX, winY);
            }

            // 9. Update & render Dual-Cat Companion (shares our D3D11 GpuSdfRenderer with zero extra GPU devices!)
            if (_dualCatEnabled && _partnerCat != null && _partnerCat.Visible)
            {
                CatSkin partnerSkin = PartnerCatForm.ResolvePartnerSkin(_skin, _partnerSkinOverride);
                _partnerCat.UpdateAndRender(
                    dt, nowSec, _globalTime, workArea,
                    _catX, _catY, _catVx, _catVy, _catSpeedSmooth,
                    _state, (_perchPhase == 1 || _perchPhase == 2) || _selfPlayMode, false,
                    _targetX, _targetY, moveDelta, _idleSeconds,
                    _scale, partnerSkin, _fatigueEnabled, _soundEnabled, _showBones,
                    _typingHand, _typingCombo, _lastVolumeScalar, _gpuSdf, _accessory);
            }
        }

        private static float EaseOutBack(float t)
        {
            float x = Clamp(t, 0f, 1f) - 1f;
            const float c1 = 1.70158f;
            const float c3 = c1 + 1f;
            return 1f + c3 * x * x * x + c1 * x * x;
        }

        private unsafe void ApplyPortalCompositeAndClip(
            IntPtr bitsPtr, int size,
            float cx, float cy, float rx, float ry,
            bool catVisible, float portalOpen)
        {
            if (bitsPtr == IntPtr.Zero || rx < 1f || ry < 1f) return;
            uint* px = (uint*)bitsPtr.ToPointer();

            int pad = (int)Math.Ceiling(rx * 0.40f) + 6;
            int x0 = Math.Max(0, (int)Math.Floor(cx - rx) - pad);
            int x1 = Math.Min(size - 1, (int)Math.Ceiling(cx + rx) + pad);
            int y0 = Math.Max(0, (int)Math.Floor(cy - ry) - pad);
            int y1 = catVisible ? (size - 1) : Math.Min(size - 1, (int)Math.Ceiling(cy + ry) + pad);
            int clipX0 = catVisible ? 0 : x0;
            int clipX1 = catVisible ? (size - 1) : x1;

            float invRx = 1f / rx;
            float invRy = 1f / ry;

            // Core color #181726 & soft warm-gold outer halo #FFF0CD
            const float coreR = 24f, coreG = 23f, coreB = 38f;
            const float glowR = 255f, glowG = 240f, glowB = 205f;

            for (int y = y0; y <= y1; y++)
            {
                uint* row = px + y * size;
                float dy = y - cy;
                float ny = dy * invRy;
                float ny2 = ny * ny;

                for (int x = clipX0; x <= clipX1; x++)
                {
                    uint p = row[x];
                    float srcA = ((p >> 24) & 0xFF) / 255f;
                    float srcR = (p >> 16) & 0xFF;
                    float srcG = (p >> 8) & 0xFF;
                    float srcB = p & 0xFF;

                    float dx = x - cx;
                    float nx = dx * invRx;
                    float nx2 = nx * nx;

                    // Clip cat pixels below the portal front lower arc with 2px AA feathering
                    if (catVisible && y >= cy && srcA > 0f)
                    {
                        float clipY = (nx2 <= 1f) ? (cy + ry * (float)Math.Sqrt(1f - nx2)) : cy;
                        if (y > clipY - 1f)
                        {
                            float keep = Clamp((clipY + 1f - y) * 0.5f, 0f, 1f);
                            srcA *= keep;
                            srcR *= keep;
                            srcG *= keep;
                            srcB *= keep;
                        }
                    }

                    // Composite deep night-blue portal interior + soft outer halo BEHIND the cat (DestinationOver)
                    if (x >= x0 && x <= x1 && y <= (int)Math.Ceiling(cy + ry) + pad)
                    {
                        float d2 = nx2 + ny2;
                        float dstA = 0f, dstR = 0f, dstG = 0f, dstB = 0f;
                        if (d2 <= 1f)
                        {
                            float d = (float)Math.Sqrt(d2);
                            float edge = Clamp((1f - d) * 6.5f, 0f, 1f);
                            dstA = edge * 0.90f * portalOpen;
                            float shade = 0.72f + 0.28f * (1f - d);
                            dstR = coreR * shade;
                            dstG = coreG * shade;
                            dstB = coreB * shade;
                        }
                        else if (d2 <= 1.74f)
                        {
                            float d = (float)Math.Sqrt(d2);
                            float t = Clamp((d - 1f) / 0.32f, 0f, 1f);
                            float falloff = (1f - t) * (1f - t);
                            dstA = falloff * 0.30f * portalOpen;
                            dstR = glowR;
                            dstG = glowG;
                            dstB = glowB;
                        }

                        if (dstA > 0.001f)
                        {
                            float invSrc = 1f - srcA;
                            srcR = srcR + (dstR * dstA) * invSrc;
                            srcG = srcG + (dstG * dstA) * invSrc;
                            srcB = srcB + (dstB * dstA) * invSrc;
                            srcA = srcA + dstA * invSrc;
                        }
                    }

                    uint oa = (uint)Clamp(srcA * 255f + 0.5f, 0f, 255f);
                    uint or = (uint)Clamp(srcR + 0.5f, 0f, 255f);
                    uint og = (uint)Clamp(srcG + 0.5f, 0f, 255f);
                    uint ob = (uint)Clamp(srcB + 0.5f, 0f, 255f);
                    row[x] = (oa << 24) | (or << 16) | (og << 8) | ob;
                }
            }
        }

        private unsafe void ApplyFootAnchoredSquash(float scaleX, float scaleY, float anchorX, float anchorY, float offsetY = 0f)
        {
            if (_squashScratchBmp == null || _squashScratchBmp.Width != CanvasPx || _squashScratchBmp.Height != CanvasPx)
            {
                if (_squashScratchBmp != null) _squashScratchBmp.Dispose();
                _squashScratchBmp = new Bitmap(CanvasPx, CanvasPx, PixelFormat.Format32bppPArgb);
            }

            Rectangle rect = new Rectangle(0, 0, CanvasPx, CanvasPx);
            BitmapData dstData = _squashScratchBmp.LockBits(rect, ImageLockMode.WriteOnly, PixelFormat.Format32bppPArgb);
            try
            {
                int bytes = CanvasPx * CanvasPx * 4;
                uint* src = (uint*)_dibBitsPtr.ToPointer();
                uint* dst = (uint*)dstData.Scan0.ToPointer();
                int count = bytes >> 2;
                for (int i = 0; i < count; i++) dst[i] = src[i];
            }
            finally
            {
                _squashScratchBmp.UnlockBits(dstData);
            }

            _frameGraphics.Clear(Color.Transparent);
            var oldInterp = _frameGraphics.InterpolationMode;
            var oldMode = _frameGraphics.SmoothingMode;
            _frameGraphics.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;
            _frameGraphics.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            _frameGraphics.TranslateTransform(anchorX, anchorY + offsetY);
            _frameGraphics.ScaleTransform(scaleX, scaleY);
            _frameGraphics.TranslateTransform(-anchorX, -anchorY);
            _frameGraphics.DrawImage(_squashScratchBmp, 0, 0, CanvasPx, CanvasPx);
            _frameGraphics.ResetTransform();
            _frameGraphics.InterpolationMode = oldInterp;
            _frameGraphics.SmoothingMode = oldMode;
            _frameGraphics.Flush();
        }

        private unsafe void EnsurePaperCatSnapshot()
        {
            bool needRebuild = (_paperCatBmp == null)
                || _paperCatDirty
                || (_paperCatBmp.Width != CanvasPx || _paperCatBmp.Height != CanvasPx)
                || (Math.Abs(_paperCatScale - _scale) > 0.001f)
                || (_paperCatSkin != _skin)
                || (_paperCatCustomName != _savedCustomSkinName);
            if (!needRebuild) return;

            if (_paperCatBmp == null || _paperCatBmp.Width != CanvasPx || _paperCatBmp.Height != CanvasPx)
            {
                if (_paperCatBmp != null) _paperCatBmp.Dispose();
                _paperCatBmp = new Bitmap(CanvasPx, CanvasPx, PixelFormat.Format32bppPArgb);
            }

            float snapCx = CanvasPx * 0.5f;
            float snapCy = CanvasPx * 0.58f;
            if (_customSkin != null)
            {
                _frameGraphics.Clear(Color.Transparent);
                _customSkin.Render(
                    _frameGraphics, snapCx, snapCy, _scale,
                    CatState.SpinAndFall, 0.2f, 0f,
                    1f, 0f, false, 0f, 0, 0, 0, 0f);
                _frameGraphics.Flush();
            }
            else
            {
                Pose3D flatPose = CatRig3D.EvaluateClip(
                    CatState.Idle, 0f, 0f, 0f, 0f,
                    0f, 0f, false, 0f, 0, 0,
                    0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f, true);
                bool gpuOk = (_gpuSdf != null && _gpuSdf.IsAvailable) && _gpuSdf.RenderToBuffer(
                    _dibBitsPtr, CanvasPx * 4, _frameGraphics,
                    snapCx, snapCy, _scale, _skin, flatPose, 0f, false, _accessory);
                if (!gpuOk)
                {
                    CatSdfRenderer.RenderToBuffer(
                        _dibBitsPtr, CanvasPx, CanvasPx, CanvasPx * 4,
                        _frameGraphics, snapCx, snapCy, _scale, _skin, flatPose, 0f, false, _accessory);
                }
                _frameGraphics.Flush();
            }

            Rectangle rect = new Rectangle(0, 0, CanvasPx, CanvasPx);
            BitmapData dstData = _paperCatBmp.LockBits(rect, ImageLockMode.WriteOnly, PixelFormat.Format32bppPArgb);
            try
            {
                int count = CanvasPx * CanvasPx;
                uint* src = (uint*)_dibBitsPtr.ToPointer();
                uint* dst = (uint*)dstData.Scan0.ToPointer();
                // Gently flatten 3D shading contrast by 22% toward soft warm paper tone (premultiplied-alpha safe!)
                const float blend = 0.22f;
                const float keep = 1f - blend;
                const float toneR = 246f * blend, toneG = 241f * blend, toneB = 233f * blend;
                for (int i = 0; i < count; i++)
                {
                    uint p = src[i];
                    uint a = (p >> 24) & 0xFF;
                    if (a == 0)
                    {
                        dst[i] = 0;
                        continue;
                    }
                    float fa = a / 255f;
                    float r = ((p >> 16) & 0xFF) / fa;
                    float g = ((p >> 8) & 0xFF) / fa;
                    float b = (p & 0xFF) / fa;
                    r = r * keep + toneR;
                    g = g * keep + toneG;
                    b = b * keep + toneB;
                    uint or = (uint)Clamp(r * fa + 0.5f, 0f, (float)a);
                    uint og = (uint)Clamp(g * fa + 0.5f, 0f, (float)a);
                    uint ob = (uint)Clamp(b * fa + 0.5f, 0f, (float)a);
                    dst[i] = (a << 24) | (or << 16) | (og << 8) | ob;
                }
            }
            finally
            {
                _paperCatBmp.UnlockBits(dstData);
            }

            _paperCatDirty = false;
            _paperCatScale = _scale;
            _paperCatSkin = _skin;
            _paperCatCustomName = _savedCustomSkinName;
        }

        private void DrawPaperCatSticker(Graphics g, float cx, float cy, float rotDeg, float scaleX, float scaleY, float sheenAlpha = 0f, float sheenShift = 0f)
        {
            if (_paperCatBmp == null) return;
            var oldInterp = g.InterpolationMode;
            var oldMode = g.SmoothingMode;
            g.InterpolationMode = System.Drawing.Drawing2D.InterpolationMode.HighQualityBicubic;
            g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            var state = g.Save();
            g.TranslateTransform(cx, cy);
            g.RotateTransform(rotDeg);
            g.ScaleTransform(scaleX, scaleY);
            g.TranslateTransform(-cx, -cy);
            g.DrawImage(_paperCatBmp, 0, 0, CanvasPx, CanvasPx);
            if (sheenAlpha > 1f)
            {
                float sx = sheenShift * 40f * _scale;
                using (SolidBrush sheen = new SolidBrush(Color.FromArgb((int)Clamp(sheenAlpha, 0f, 64f), 255, 252, 240)))
                {
                    PointF[] strip = {
                        new PointF(cx - 18f * _scale + sx, cy - 48f * _scale),
                        new PointF(cx + 4f * _scale + sx, cy - 48f * _scale),
                        new PointF(cx - 22f * _scale + sx, cy + 46f * _scale),
                        new PointF(cx - 44f * _scale + sx, cy + 46f * _scale)
                    };
                    g.FillPolygon(sheen, strip);
                }
            }
            g.Restore(state);
            g.InterpolationMode = oldInterp;
            g.SmoothingMode = oldMode;
        }

        private void DrawCreamBoom(Graphics g, float cx, float cy, float u, float scale)
        {
            g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            float fade = (u < 0.65f) ? 1f : Clamp((1f - u) / 0.35f, 0f, 1f);
            float puffScale = EaseOutBack(Clamp(u / 0.42f, 0f, 1f));
            int cloudA = (int)(242f * fade);
            int edgeA = (int)(120f * fade);

            // 6 soft cream comic puffs
            float[] angs = { 0f, 1.05f, 2.08f, 3.14f, 4.22f, 5.25f };
            float[] dists = { 18f, 22f, 19f, 21f, 20f, 18f };
            float[] rads = { 17f, 15f, 16f, 15f, 16f, 14f };
            using (SolidBrush brCloud = new SolidBrush(Color.FromArgb(cloudA, 255, 253, 249)))
            using (Pen penEdge = new Pen(Color.FromArgb(edgeA, 212, 204, 192), Math.Max(1.0f, 1.3f * scale)))
            {
                for (int i = 0; i < angs.Length; i++)
                {
                    float d = dists[i] * scale * puffScale * (0.65f + 0.50f * u);
                    float r = rads[i] * scale * puffScale;
                    float px = cx + (float)Math.Cos(angs[i]) * d;
                    float py = cy + (float)Math.Sin(angs[i]) * d * 0.72f;
                    g.FillEllipse(brCloud, px - r, py - r, r * 2f, r * 2f);
                    g.DrawEllipse(penEdge, px - r, py - r, r * 2f, r * 2f);
                }
            }

            // 5 cream-gold & soft-white 4-point sparkles
            float[] sAngs = { -0.45f, 0.75f, 1.95f, 2.85f, 4.85f };
            for (int i = 0; i < sAngs.Length; i++)
            {
                float sd = (26f + u * 34f) * scale;
                float sr = (4.2f + (i % 2) * 1.4f) * scale * (1f - u * 0.35f);
                float sx = cx + (float)Math.Cos(sAngs[i]) * sd;
                float sy = cy + (float)Math.Sin(sAngs[i]) * sd * 0.78f;
                Color sc = (i % 2 == 0) ? Color.FromArgb((int)(235f * fade), 245, 202, 110) : Color.FromArgb((int)(235f * fade), 255, 252, 244);
                DrawMiniSparkle(g, sx, sy, sr, sc);
            }

            // Soft minimal cream-style GAME OVER pill (no harsh red/black arcade font!)
            float pillAlpha = fade * Clamp(u / 0.16f, 0f, 1f);
            float pillY = cy - 10f * scale - u * 22f * scale;
            int bgA = (int)(228f * pillAlpha);
            int txtA = (int)(242f * pillAlpha);
            using (Font f = new Font("Segoe UI", Math.Max(7.5f, 10.5f * scale), FontStyle.Bold, GraphicsUnit.Point))
            {
                SizeF sz = g.MeasureString("GAME OVER", f);
                float pw = sz.Width + 18f * scale;
                float ph = sz.Height + 6f * scale;
                float px = cx - pw * 0.5f;
                float py = pillY - ph * 0.5f;
                using (System.Drawing.Drawing2D.GraphicsPath gp = new System.Drawing.Drawing2D.GraphicsPath())
                using (SolidBrush brBg = new SolidBrush(Color.FromArgb(bgA, 255, 251, 244)))
                using (Pen penBorder = new Pen(Color.FromArgb((int)(140f * pillAlpha), 220, 210, 196), Math.Max(1.0f, 1.2f * scale)))
                using (SolidBrush brTxt = new SolidBrush(Color.FromArgb(txtA, 82, 75, 68)))
                {
                    float d = Math.Min(ph, pw);
                    gp.AddArc(px, py, d, d, 90, 180);
                    gp.AddArc(px + pw - d, py, d, d, 270, 180);
                    gp.CloseFigure();
                    g.FillPath(brBg, gp);
                    g.DrawPath(penBorder, gp);
                    using (StringFormat sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center })
                    {
                        g.DrawString("GAME OVER", f, brTxt, new RectangleF(px, py + 0.5f, pw, ph), sf);
                    }
                }
            }
        }

        private static void DrawMiniSparkle(Graphics g, float x, float y, float r, Color col)
        {
            float ri = r * 0.34f;
            PointF[] pts = new PointF[8];
            for (int i = 0; i < 8; i++)
            {
                float ang = i * (float)(Math.PI / 4.0);
                float rad = (i % 2 == 0) ? r : ri;
                pts[i] = new PointF(x + (float)Math.Cos(ang) * rad, y + (float)Math.Sin(ang) * rad);
            }
            using (SolidBrush br = new SolidBrush(col)) g.FillPolygon(br, pts);
        }

        private void DrawAngelHalo(Graphics g, float cx, float topY, float scale, float alpha)
        {
            if (alpha <= 0.02f) return;
            float bob = (float)Math.Sin(_globalTime * 4.2f) * 2.5f * scale;
            float hy = topY + bob;
            float rx = 18f * scale;
            float ry = 5.4f * scale;
            g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            using (Pen glowPen = new Pen(Color.FromArgb((int)(115f * alpha), 245, 185, 66), Math.Max(3.6f, 5.2f * scale)))
            using (Pen corePen = new Pen(Color.FromArgb((int)(242f * alpha), 255, 230, 128), Math.Max(1.6f, 2.2f * scale)))
            {
                g.DrawEllipse(glowPen, cx - rx, hy - ry, rx * 2f, ry * 2f);
                g.DrawEllipse(corePen, cx - rx, hy - ry, rx * 2f, ry * 2f);
            }
        }

        private void DrawReviveRing(Graphics g, float cx, float footY, float p, float scale)
        {
            float open = (p < 0.35f) ? EaseOutBack(p / 0.35f) : (1f - Clamp((p - 0.55f) / 0.45f, 0f, 1f));
            if (open <= 0.02f) return;
            float rx = 38f * scale * Math.Max(0.15f, open);
            float ry = 10f * scale * Math.Max(0.15f, open);
            float alpha = Clamp(open, 0f, 1f);
            g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            using (SolidBrush br = new SolidBrush(Color.FromArgb((int)(68f * alpha), 255, 236, 178)))
            using (Pen pen = new Pen(Color.FromArgb((int)(170f * alpha), 255, 240, 190), Math.Max(1.4f, 2.0f * scale)))
            {
                g.FillEllipse(br, cx - rx, footY - ry, rx * 2f, ry * 2f);
                g.DrawEllipse(pen, cx - rx, footY - ry, rx * 2f, ry * 2f);
            }
        }

        private void RenderAndPresent(int winX, int winY)
        {
            if (_crushPhase == 1 || _crushPhase == 2 || _crushPhase == 3)
            {
                if (_crushPhase == 1 || _crushPhase == 2)
                {
                    EnsurePaperCatSnapshot();
                }
                _frameGraphics.Clear(Color.Transparent);
                float cx = CanvasPx * 0.5f;
                float cy = CanvasPx * 0.58f;
                if (_crushPhase == 1)
                {
                    // Brief impact pop 1.16 -> 1.08 in the first 0.05s, then crisp spread-eagle freeze!
                    float imp = (_crushTimer < 0.05f) ? (1f - _crushTimer / 0.05f) : 0f;
                    float shiver = (_crushTimer < 0.05f) ? (float)Math.Sin(_crushTimer * 240f) * 2.4f * _scale : 0f;
                    DrawPaperCatSticker(_frameGraphics, cx + shiver, cy, 0f, 1.08f + imp * 0.08f, 1.02f + imp * 0.02f, 18f, 0f);
                }
                else if (_crushPhase == 2)
                {
                    // Leaf-flutter sideways paper flip: X narrows down to razor-thin 0.28f while height stays full!
                    float u = Clamp(_crushTimer / 0.62f, 0f, 1f);
                    float rot = (float)Math.Cos(u * Math.PI * 2.5) * 26f;
                    float paperWidth = 0.28f + 0.72f * (float)Math.Abs(Math.Cos(u * Math.PI * 2.2));
                    float paperHeight = 0.94f + 0.08f * (float)Math.Abs(Math.Sin(u * Math.PI * 2.2));
                    float edgeFactor = 1f - paperWidth;
                    float sheenA = 14f + edgeFactor * 30f; // peaks around ~36 when edge-on!
                    float sheenShift = (float)Math.Sin(u * Math.PI * 2.2);
                    DrawPaperCatSticker(_frameGraphics, cx, cy, rot, paperWidth * 1.06f, paperHeight, sheenA, sheenShift);
                }
                else
                {
                    float u = Clamp(_crushTimer / 0.45f, 0f, 1f);
                    DrawCreamBoom(_frameGraphics, cx, cy, u, _scale);
                }
                _frameGraphics.Flush();
                Native.SIZE cSize = new Native.SIZE { cx = CanvasPx, cy = CanvasPx };
                Native.POINT cSrc = new Native.POINT { x = 0, y = 0 };
                Native.POINT cPos = new Native.POINT { x = winX, y = winY };
                Native.BLENDFUNCTION cBlend = new Native.BLENDFUNCTION { BlendOp = Native.AC_SRC_OVER, BlendFlags = 0, SourceConstantAlpha = 255, AlphaFormat = Native.AC_SRC_ALPHA };
                Native.UpdateLayeredWindow(Handle, _screenDc, ref cPos, ref cSize, _memDc, ref cSrc, 0, ref cBlend, Native.ULW_ALPHA);
                return;
            }

            if (_crushPhase == 4 && _crushTimer < 0.45f)
            {
                _frameGraphics.Clear(Color.Transparent);
                _frameGraphics.Flush();
                Native.SIZE bSize = new Native.SIZE { cx = CanvasPx, cy = CanvasPx };
                Native.POINT bSrc = new Native.POINT { x = 0, y = 0 };
                Native.POINT bPos = new Native.POINT { x = winX, y = winY };
                Native.BLENDFUNCTION bBlend = new Native.BLENDFUNCTION { BlendOp = Native.AC_SRC_OVER, BlendFlags = 0, SourceConstantAlpha = 255, AlphaFormat = Native.AC_SRC_ALPHA };
                Native.UpdateLayeredWindow(Handle, _screenDc, ref bPos, ref bSize, _memDc, ref bSrc, 0, ref bBlend, Native.ULW_ALPHA);
                return;
            }

            float portalOpen = 0f;
            float catSinkY = 0f;
            bool portalActive = (_perchTravelMode == 2 || _perchTravelMode == 3);
            bool catVisible = true;
            if (portalActive)
            {
                float u = Clamp(_perchTravelTimer / Math.Max(0.01f, _perchTravelDuration), 0f, 1f);
                if (_perchTravelMode == 2)
                {
                    if (u < 0.22f) portalOpen = Math.Max(0f, EaseOutBack(u / 0.22f));
                    else if (u <= 0.80f) portalOpen = 1f;
                    else portalOpen = Clamp((1f - u) / 0.20f, 0f, 1f);
                    catVisible = (u < 0.80f);
                    float sinkP = (u <= 0.22f) ? 0f : Clamp((u - 0.22f) / 0.58f, 0f, 1f);
                    catSinkY = sinkP * sinkP * 92f * _scale;
                }
                else
                {
                    if (u < 0.20f) portalOpen = Math.Max(0f, EaseOutBack(u / 0.20f));
                    else if (u <= 0.78f) portalOpen = 1f;
                    else portalOpen = Clamp((1f - u) / 0.22f, 0f, 1f);
                    catVisible = (u >= 0.20f);
                    float riseP = (u <= 0.20f) ? 0f : Clamp((u - 0.20f) / 0.58f, 0f, 1f);
                    float easeOut = 1f - (1f - riseP) * (1f - riseP);
                    catSinkY = (1f - easeOut) * 92f * _scale;
                }
            }

            float drawCx = CanvasPx * 0.5f;
            float drawCy = CanvasPx * 0.58f + catSinkY;

            if (!catVisible)
            {
                _frameGraphics.Clear(Color.Transparent);
                _frameGraphics.Flush();
            }
            else if (_customSkin != null)
            {
                _frameGraphics.Clear(Color.Transparent);
                _customSkin.Render(
                    _frameGraphics,
                    drawCx, drawCy,
                    _scale,
                    _state, _stateTime, _globalTime,
                    _facingX, _rollAngle,
                    _meowBubbleTimer > 0f,
                    _lastVolumeScalar,
                    _typingHand,
                    _typingCombo,
                    _typingStrokeCount,
                    _yawDeg);
                _frameGraphics.Flush();
            }
            else
            {
                bool gpuOk = (_gpuSdf != null && _gpuSdf.IsAvailable) && _gpuSdf.RenderToBuffer(
                    _dibBitsPtr, CanvasPx * 4, _frameGraphics,
                    drawCx, drawCy,
                    _scale, _skin, _blendedPose, _yawDeg, _showBones, _accessory);
                if (!gpuOk)
                {
                    CatSdfRenderer.RenderToBuffer(
                        _dibBitsPtr,
                        CanvasPx, CanvasPx, CanvasPx * 4,
                        _frameGraphics,
                        drawCx, drawCy,
                        _scale,
                        _skin,
                        _blendedPose,
                        _yawDeg,
                        _showBones,
                        _accessory);
                }
                _frameGraphics.Flush();
            }

            if (portalActive && portalOpen > 0.02f)
            {
                float portalCx = CanvasPx * 0.5f;
                float portalCy = CanvasPx * 0.58f + 22f * _scale;
                float rx = 34f * _scale * portalOpen;
                float ry = 12f * _scale * portalOpen;
                ApplyPortalCompositeAndClip(_dibBitsPtr, CanvasPx, portalCx, portalCy, rx, ry, catVisible, portalOpen);
                _frameGraphics.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
                int rimAlpha = (int)Clamp(205f * portalOpen, 0f, 255f);
                using (Pen rimPen = new Pen(Color.FromArgb(rimAlpha, 255, 240, 205), Math.Max(1.6f, 2.2f * _scale)))
                {
                    rimPen.StartCap = System.Drawing.Drawing2D.LineCap.Round;
                    rimPen.EndCap = System.Drawing.Drawing2D.LineCap.Round;
                    _frameGraphics.DrawArc(rimPen, portalCx - rx, portalCy - ry, rx * 2f, ry * 2f, 8f, 164f);
                }
                _frameGraphics.Flush();
            }

            if (_carryPhase == 1 && _carrySnapActive)
            {
                float snapPx = CanvasPx * 0.5f + (_carrySnapX - _catX);
                float snapPy = CanvasPx * 0.58f + (_carrySnapY - _catY) + 34f * _scale;
                float pulse = 0.85f + 0.15f * (float)Math.Sin(_globalTime * 8.0f);
                int glowA = (int)(72f * pulse);
                int rimA = (int)(120f * pulse);
                float gx = 28f * _scale;
                float gy = 7f * _scale;
                _frameGraphics.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
                using (SolidBrush br = new SolidBrush(Color.FromArgb(glowA, 255, 236, 185)))
                using (Pen p = new Pen(Color.FromArgb(rimA, 255, 248, 225), Math.Max(1.5f, 2.0f * _scale)))
                {
                    p.StartCap = System.Drawing.Drawing2D.LineCap.Round;
                    p.EndCap = System.Drawing.Drawing2D.LineCap.Round;
                    _frameGraphics.FillEllipse(br, snapPx - gx, snapPy - gy, gx * 2f, gy * 2f);
                    _frameGraphics.DrawArc(p, snapPx - gx, snapPy - gy, gx * 2f, gy * 2f, 12f, 156f);
                }
                _frameGraphics.Flush();
            }

            // Foot-anchored liquid pancake squash / overshoot bounce (0 shader risk; works on GPU/CPU/2D skins!)
            if (_crushPhase == 4 && _crushTimer >= 0.45f)
            {
                float p = Clamp((_crushTimer - 0.45f) / 0.65f, 0f, 1f);
                float popS = Math.Max(0.05f, EaseOutBack(p));
                float hopY = -4f * p * (1f - p) * 28f * _scale;
                float footX = CanvasPx * 0.5f;
                float footY = CanvasPx * 0.58f + 32f * _scale;
                ApplyFootAnchoredSquash(popS, popS, footX, footY, hopY);
                DrawReviveRing(_frameGraphics, footX, footY, p, _scale);
                _frameGraphics.Flush();
            }
            else if (!portalActive && _crushPhase == 0 && _customSkin != null)
            {
                // 3D mode melts natively in GPU/CPU SDF; keep 2D foot-anchored scale fallback only for 2D custom skins!
                float effSqueeze = (_squeezeTarget > _squeezeVisual) ? Math.Max(_squeezeVisual, _squeezeTarget * 0.92f) : _squeezeVisual;
                if (Math.Abs(effSqueeze) > 0.004f)
                {
                    float s = Clamp(effSqueeze, -0.22f, 1.0f);
                    float scaleY = 1.0f - 0.62f * s;
                    float scaleX = 1.0f + 0.42f * s;
                    ApplyFootAnchoredSquash(scaleX, scaleY, CanvasPx * 0.5f, CanvasPx * 0.58f + 32f * _scale);
                }
            }

            if (_haloTimer > 0f && (_crushPhase == 0 || (_crushPhase == 4 && _crushTimer >= 0.45f)))
            {
                float hAlpha = Clamp(_haloTimer / 0.35f, 0f, 1f);
                float hopOffset = (_crushPhase == 4 && _crushTimer >= 0.45f)
                    ? (-4f * Clamp((_crushTimer - 0.45f) / 0.65f, 0f, 1f) * (1f - Clamp((_crushTimer - 0.45f) / 0.65f, 0f, 1f)) * 28f * _scale)
                    : 0f;
                DrawAngelHalo(_frameGraphics, CanvasPx * 0.5f, CanvasPx * 0.58f - 48f * _scale + hopOffset, _scale, hAlpha);
                _frameGraphics.Flush();
            }

            Native.SIZE size = new Native.SIZE { cx = CanvasPx, cy = CanvasPx };
            Native.POINT pointSource = new Native.POINT { x = 0, y = 0 };
            Native.POINT topPos = new Native.POINT { x = winX, y = winY };
            Native.BLENDFUNCTION blend = new Native.BLENDFUNCTION
            {
                BlendOp = Native.AC_SRC_OVER,
                BlendFlags = 0,
                SourceConstantAlpha = 255,
                AlphaFormat = Native.AC_SRC_ALPHA
            };

            Native.UpdateLayeredWindow(Handle, _screenDc, ref topPos, ref size, _memDc, ref pointSource, 0, ref blend, Native.ULW_ALPHA);
        }

        protected override void OnFormClosing(FormClosingEventArgs e)
        {
            _vsyncRunning = false;
            _cachedHwnd = IntPtr.Zero;
            SettingsForm sf = _settingsForm;
            _settingsForm = null;
            if (sf != null && !sf.IsDisposed) { sf.Close(); }
            if (_partnerCat != null) { _partnerCat.Close(); _partnerCat.Dispose(); _partnerCat = null; }
            if (_caretTracker != null) { _caretTracker.Dispose(); _caretTracker = null; }
            if (_gpuSdf != null) { _gpuSdf.Dispose(); _gpuSdf = null; }
            if (_rawBuf != IntPtr.Zero)
            {
                Marshal.FreeHGlobal(_rawBuf);
                _rawBuf = IntPtr.Zero;
            }
            _volumeWatcher.Dispose();
            _tray.Visible = false;
            _tray.Dispose();
            if (_customSkin != null) { _customSkin.Dispose(); _customSkin = null; }
            if (_frameGraphics != null) { _frameGraphics.Dispose(); _frameGraphics = null; }
            if (_squashScratchBmp != null) { _squashScratchBmp.Dispose(); _squashScratchBmp = null; }
            if (_paperCatBmp != null) { _paperCatBmp.Dispose(); _paperCatBmp = null; }
            if (_frameBmp != null) { _frameBmp.Dispose(); _frameBmp = null; }
            if (_memDc != IntPtr.Zero)
            {
                if (_hOldObj != IntPtr.Zero) Native.SelectObject(_memDc, _hOldObj);
                if (_hDib != IntPtr.Zero) Native.DeleteObject(_hDib);
                Native.DeleteDC(_memDc);
                _memDc = IntPtr.Zero;
            }
            if (_screenDc != IntPtr.Zero)
            {
                Native.ReleaseDC(IntPtr.Zero, _screenDc);
                _screenDc = IntPtr.Zero;
            }
            Native.timeEndPeriod(1);
            base.OnFormClosing(e);
        }

        [STAThread]
        public static void Main(string[] args)
        {
            Native.SetProcessDPIAware();

            if (args.Length >= 2 && args[0] == "--export-preview")
            {
                CatRenderer.ExportPreviewSheet(args[1]);
                return;
            }
            if (args.Length >= 2 && args[0] == "--bench")
            {
                string summary = CatRenderer.RunBenchmark(40);
                File.WriteAllText(args[1], summary);
                return;
            }
            if (args.Length >= 2 && args[0] == "--test-caret")
            {
                File.WriteAllText(args[1], CaretTracker.ProbeOnceDiagnostic());
                return;
            }
            if (args.Length >= 2 && args[0] == "--export-ico")
            {
                CatIconGenerator.ExportMultiSizeIco(args[1]);
                return;
            }
            if (args.Length >= 2 && args[0] == "--export-icon-qa")
            {
                CatIconGenerator.ExportIconQaSheet(args[1]);
                return;
            }

            bool createdNew;
            using (Mutex mutex = new Mutex(true, "Global\\CatCursorCompanionSingleInstance", out createdNew))
            {
                if (!createdNew)
                {
                    if (WM_SHOW_SETTINGS != 0)
                    {
                        Native.PostMessage(Native.HWND_BROADCAST, WM_SHOW_SETTINGS, IntPtr.Zero, IntPtr.Zero);
                    }
                    return;
                }
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                Application.Run(new CatOverlayForm());
            }
        }
    }
}
