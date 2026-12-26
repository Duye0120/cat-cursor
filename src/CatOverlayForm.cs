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
        private bool _soundEnabled = true;
        private bool _keyboardEnabled = true;
        private bool _fatigueEnabled = true;
        private bool _dualCatEnabled = false;
        private int _partnerSkinOverride = -1; // -1 = Smart Auto-Pair (Siamese <-> DarkTabby, Black <-> Orange)
        private bool _perchEnabled = true;
        private bool _shooEnabled = true;
        private bool _autoHideFullscreen = true;
        private bool _paused = false;
        private float _stamina = 1.0f;
        private bool _isExhausted = false;
        private double _lastFullscreenCheckSec = -1.0;

        // Window-Edge Perch choreography (0 = None, 1 = WalkingToPerch, 2 = Perched on top border / taskbar shelf)
        private int _perchPhase = 0;
        private float _perchX = 0f, _perchY = 0f;
        private float _perchYawDeg = 38f; // cozy 3/4 angle on taskbar / window rim (like Cindy Pet!)
        private float _perchSitTimer = 0f;
        private float _perchRestBudget = 28f; // real cat rest-then-visit cycle while loafing on taskbar
        private float _perchTeaseWake = 0f;   // accumulates when user teases the resting cat nearby
        private float _awakeSessionTimer = 0f; // natural awake play duration before strolling back to loaf
        private float _lastUserActivityTime = 0f; // tracks desktop activity without disturbing resting cat
        private float _perchDropStickyTimer = 0f; // keeps dropped cat perched even while user moves mouse away to work!
        private IntPtr _perchHwnd = IntPtr.Zero;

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
        private IntPtr _selfPlayHwnd = IntPtr.Zero;

        // Scruff-Grab Carry & Gravity Drop choreography (0 = None, 1 = Carried by scruff, 2 = Free-falling to ledge/floor)
        private bool _scruffPending = false;
        private float _scruffPressX = 0f, _scruffPressY = 0f;
        private float _scruffHoldTime = 0f;
        private int _carryPhase = 0;
        private float _carrySwing = 0f;
        private float _carrySwingVel = 0f;
        private float _fallLandY = 0f;
        private IntPtr _fallLandHwnd = IntPtr.Zero;
        private int _fallBounceCount = 0;
        private float _landSquash = 0f;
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
        private bool _anchorOnLeft = false;
        private bool _anchorAbove = false;
        private float _anchorOffsetX = 36f;
        private float _anchorOffsetY = 58f;
        private float _mouseSpeedSmooth = 0f;
        private float _catSpeedSmooth = 0f;
        private float _walkPhase = 0f;
        private float _rollAngle = 0f;
        private float _rollVel = 0f;
        private float _stateTime = 0f;
        private float _globalTime = 0f;
        private float _idleSeconds = 0f;
        private float _overrideDuration = 0f;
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
        private float _typingLiftTimer = 0f;
        private float _typingGazeTimer = 0f;
        private CaretTracker _caretTracker;
        private string _savedCustomSkinName = null;

        // Shake detection sliding window
        private readonly Queue<ShakeFlip> _shakeFlips = new Queue<ShakeFlip>();
        private int _lastMouseX = 0;
        private int _lastMoveDir = 0;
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
        private ToolStripMenuItem _miSiamese, _miDarkTabby;
        private ToolStripMenuItem _miAccNone, _miAccBell, _miAccScarf, _miAccShades, _miAccBow;
        private ToolStripMenuItem _miSound, _miKeyboard, _miFatigue, _miDualCat, _miPerch, _miShoo, _miShooAction, _miAutoHideFs, _miShowBones, _miPause, _miStartup, _miUpdate;
        private ToolStripMenuItem _miPartnerSkinRoot;
        private ToolStripMenuItem _miCompact, _miSmall, _miMedium, _miLarge;
        private ToolStripMenuItem _miFollowYarn, _miFollowSnappy, _miFollowLock, _miFollowChase;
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
            _anchorOffsetX = 36f * _scale;
            _anchorOffsetY = 58f * _scale;
            _catX = pt.x + _anchorOffsetX;
            _catY = pt.y + _anchorOffsetY;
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
            LoadSettings();

            // Tray icon & menu
            _tray = new NotifyIcon();
            _tray.Text = T("桌面小猫光标（左键切猫｜右键菜单）", "Cat Cursor (Left-click: switch | Right-click: menu)");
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

        private float RollPerchRestBudget()
        {
            double u = _rng.NextDouble();
            switch (_personality)
            {
                case CatPersonality.Aloof:   return 95f + (float)(u * 55.0);  // 95..150s sovereign taskbar loaf
                case CatPersonality.Lazy:    return 120f + (float)(u * 60.0); // 120..180s ultimate couch potato
                case CatPersonality.Clingy:  return 15f + (float)(u * 10.0);  // 15..25s eager to come visit
                case CatPersonality.Chaotic: return 35f + (float)(u * 25.0);  // 35..60s ambush burst
                default:                     return 60f + (float)(u * 35.0);  // 60..95s Curious: mostly rests until you visit near it!
            }
        }

        private float GetAwakeSessionLimit()
        {
            switch (_personality)
            {
                case CatPersonality.Aloof:   return 16f;
                case CatPersonality.Lazy:    return 14f;
                case CatPersonality.Clingy:  return 58f;
                case CatPersonality.Chaotic: return 32f;
                default:                     return 28f; // Curious: play ~28s then wander back to taskbar to loaf
            }
        }

        private bool FindWindowPerchTarget(Rectangle workArea, out float px, out float py, out IntPtr targetHwnd)
        {
            px = _catX;
            py = workArea.Bottom - 26f * _scale;
            targetHwnd = IntPtr.Zero;

            float catHalfW = 38f * _scale;
            float catTop = 42f * _scale;
            IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
            IntPtr fg = Native.GetForegroundWindow();

            if (fg != IntPtr.Zero && fg != Handle && fg != partnerHwnd && !Native.IsShellDesktopClass(fg))
            {
                Native.RECT r;
                if (Native.TryGetVisibleWindowBounds(fg, out r))
                {
                    int w = r.Right - r.Left;
                    int h = r.Bottom - r.Top;
                    // Floating window with enough headroom above its top border to perch cleanly on the frame!
                    if (w >= 300 && h >= 160 && r.Top >= workArea.Top + (int)(catTop + 6f) && r.Top <= workArea.Bottom - (int)(85f * _scale))
                    {
                        float minX = Math.Max(workArea.Left + catHalfW + 10f, r.Left + 70f * _scale);
                        float maxX = Math.Min(workArea.Right - catHalfW - 10f, r.Right - 175f * _scale); // keep clear of min/max/close buttons
                        if (maxX > minX + 20f)
                        {
                            px = Clamp(_catX, minX, maxX);
                            py = r.Top - 16f * _scale;
                            targetHwnd = fg;
                            return true;
                        }
                    }
                }
            }

            // Maximized or desktop foreground -> cozy perch flush on top of the bottom taskbar shelf!
            // Feet sit right on workArea.Bottom (groundCy = cy + 32*scale) so belly & paws rest on the bar
            // while the dangling tail gently curls over the taskbar rim!
            px = Clamp(_catX, workArea.Left + catHalfW + 40f * _scale, workArea.Right - catHalfW - 40f * _scale);
            py = workArea.Bottom - 34f * _scale;
            targetHwnd = IntPtr.Zero;
            return true;
        }

        private void StartPerchNow()
        {
            if (_followMode == FollowMode.InstantLock) return;
            _shooPhase = 0;
            Native.POINT cur;
            Native.GetCursorPos(out cur);
            Rectangle workArea = GetWorkAreaFast(cur);
            if (FindWindowPerchTarget(workArea, out _perchX, out _perchY, out _perchHwnd))
            {
                _perchPhase = 1;
                _perchSitTimer = 0f;
                _settlingCircle = false;
                _isChasing = false;
                _overrideDuration = 0f;
                _forceRender = true;
            }
        }

        private void EnterSelfPlayMode(float landX, float landY, IntPtr landHwnd, Rectangle workArea)
        {
            float catHalfW = 38f * _scale;
            _selfPlayMode = true;
            _selfPlayHomeX = landX;
            _selfPlayHomeY = landY;
            _selfPlayHwnd = landHwnd;
            float zoneMin = workArea.Left + catHalfW + 18f * _scale;
            float zoneMax = workArea.Right - catHalfW - 18f * _scale;
            if (landHwnd != IntPtr.Zero)
            {
                Native.RECT wr;
                if (Native.TryGetVisibleWindowBounds(landHwnd, out wr))
                {
                    zoneMin = Math.Max(zoneMin, wr.Left + 56f * _scale);
                    zoneMax = Math.Min(zoneMax, wr.Right - 160f * _scale);
                }
            }
            float halfSpan = 175f * _scale;
            _selfPlayMinX = Clamp(landX - halfSpan, zoneMin, Math.Max(zoneMin, zoneMax));
            _selfPlayMaxX = Clamp(landX + halfSpan, _selfPlayMinX, Math.Max(_selfPlayMinX, zoneMax));
            _selfPlayWalkX = landX;
            _selfPlayAct = 0; // Start by loafing & quietly glancing at what you're doing, then curl up to sleep
            _selfPlayActTimer = 7.0f + (float)_rng.NextDouble() * 4.0f;
            _selfPlayActElapsed = 0f;
            _selfPlayYawDeg = (_targetX >= landX) ? 34f : -34f;
            _selfPlayWakeAccum = 0f;
            _perchPhase = 0;
            _perchHwnd = IntPtr.Zero;
            _perchDropStickyTimer = 0f;
            _shooPhase = 0;
            _isChasing = false;
            _settlingCircle = false;
            _pouncePhase = 0;
            _overrideDuration = 0f;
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
            _selfPlayHwnd = IntPtr.Zero;
            _selfPlayWakeAccum = 0f;
            _perchPhase = 0;
            _perchHwnd = IntPtr.Zero;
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
            if (_followMode == FollowMode.InstantLock) return;
            _selfPlayMode = false;
            _selfPlayHwnd = IntPtr.Zero;
            _selfPlayWakeAccum = 0f;
            Native.POINT catPt = new Native.POINT { x = (int)Math.Round(_catX), y = (int)Math.Round(_catY) };
            Rectangle workArea = GetWorkAreaFast(catPt);
            _shooX = workArea.Right - 48f * _scale;
            _shooY = workArea.Bottom - 40f * _scale;
            _shooPhase = 1;
            _shooSitTimer = 0f;
            _shooCooldown = 0.65f;
            _pouncePhase = 0;
            _pounceArcLift = 0f;
            _pounceTeaseAccum = 0f;
            _perchPhase = 0;
            _perchHwnd = IntPtr.Zero;
            _settlingCircle = false;
            _didSettleCircle = false;
            _isChasing = false;
            _typingLiftTimer = 0f;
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
            if (_followMode == FollowMode.InstantLock) return;
            _shooPhase = 0;
            _perchPhase = 0;
            _perchHwnd = IntPtr.Zero;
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
            while (_vsyncRunning)
            {
                double t0 = sw.Elapsed.TotalMilliseconds;
                int hr = 0;
                try { hr = Native.DwmFlush(); }
                catch { hr = -1; }
                double waitedMs = sw.Elapsed.TotalMilliseconds - t0;

                if (_hiddenForFullscreen)
                {
                    Thread.Sleep(180);
                }
                else if (hr != 0 || waitedMs < 3.0)
                {
                    // Guard against virtual display adapters (e.g. ToDesk) where DwmFlush returns immediately without blocking!
                    Thread.Sleep(_isCalmIdle ? 16 : 8);
                }

                if (!_vsyncRunning) break;
                IntPtr hwnd = _cachedHwnd;
                if (hwnd != IntPtr.Zero && Interlocked.CompareExchange(ref _vsyncPosted, 1, 0) == 0)
                {
                    Native.PostMessage(hwnd, Native.WM_APP_VSYNC, IntPtr.Zero, IntPtr.Zero);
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
            if (m.Msg == Native.WM_APP_VSYNC)
            {
                Interlocked.Exchange(ref _vsyncPosted, 0);
                OnFrame();
                return;
            }
            if (m.Msg == Native.WM_MOUSEACTIVATE)
            {
                // Never steal keyboard focus from the user's editor/chat when clicking or dragging the cat!
                m.Result = (IntPtr)Native.MA_NOACTIVATE;
                return;
            }
            if (m.Msg == Native.WM_LBUTTONDOWN && !_isClickThrough)
            {
                Native.SetCapture(Handle);
                return;
            }
            if (m.Msg == Native.WM_LBUTTONUP)
            {
                Native.ReleaseCapture();
                return;
            }
            if (m.Msg == Native.WM_INPUT && !_paused && _rawBuf != IntPtr.Zero)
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
            _pendingVolumeMilli = (int)(vol * 1000f);
            Interlocked.Increment(ref _pendingVolumeEvent);
        }

        private static float Clamp(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }

        private void StartPlayfulBatLunge(float amount)
        {
            if (_followMode == FollowMode.InstantLock) return;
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
            if (_landPauseTimer > 0f) _landPauseTimer = Math.Max(0f, _landPauseTimer - dt);
            if (_scrollPassTimer > 0f) _scrollPassTimer = Math.Max(0f, _scrollPassTimer - dt);
            if (_typingLiftTimer > 0f)
            {
                _typingLiftTimer -= dt;
            }
            if (_typingGazeTimer > 0f)
            {
                _typingGazeTimer -= dt;
            }

            // Periodic volume poll fallback every ~160ms
            if ((_tickCount % 16) == 0) _volumeWatcher.PollFallback();

            // 1. Read cursor pos & instantaneous velocity
            Native.POINT cur;
            Native.GetCursorPos(out cur);

            // Dynamically disable click-through ONLY when hovering directly on the cat's tight body (or carrying it),
            // so dragging the cat by the scruff NEVER selects text or drags elements in the window underneath!
            // If user starts a text drag OUTSIDE the cat (_leftDown already true), stays 100% click-through!
            float hitDist = (float)Math.Sqrt((cur.x - _catX) * (cur.x - _catX) + (cur.y - (_catY - 6f * _scale)) * (cur.y - (_catY - 6f * _scale)));
            bool wantInteractive = !_paused && !_hiddenForFullscreen && _followMode != FollowMode.InstantLock
                && _scrollPassTimer <= 0f
                && (_carryPhase == 1 || _scruffPending || (!_leftDown && _shooPhase != 1 && hitDist <= 38f * _scale));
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
                if (_followMode == FollowMode.InstantLock)
                {
                    _walkPhase += moveDelta * 0.085f;
                }
                bool nearCatForWake = (hitDist <= 180f * _scale);
                bool eagerMode = (_followMode == FollowMode.InstantLock || _followMode == FollowMode.Snappy || _personality == CatPersonality.Clingy);
                // Distant mouse movement NEVER startles a resting/sleeping/self-play cat! Only wake when user strolls nearby (or eagerMode).
                if (!_selfPlayMode && _shooPhase == 0 && _perchPhase == 0 && (_state == CatState.Sleep || _state == CatState.LieDown)
                    && (nearCatForWake || eagerMode))
                {
                    TriggerState(CatState.WakeUp, 0.55f);
                }
                // Only reset idleSeconds if awake OR mouse came nearby (so distant motion doesn't pull a sleeping cat out of Sleep!)
                if (!_selfPlayMode && ((_perchPhase == 0 && _state != CatState.Sleep && _state != CatState.LieDown) || nearCatForWake || eagerMode))
                {
                    _idleSeconds = 0f;
                    _settlingCircle = false;
                    _didSettleCircle = false;
                }
                // Real-cat taskbar resting behavior:
                // Only wake off perch in Snappy/InstantLock/Clingy, OR when the user actually strolls around NEAR the cat!
                if (moveDelta > 4.0f && _carryPhase == 0)
                {
                    if (_perchPhase != 0 && _perchDropStickyTimer <= 0f)
                    {
                        if (eagerMode)
                        {
                            bool wasPerched = (_perchPhase == 2);
                            _perchPhase = 0;
                            _perchHwnd = IntPtr.Zero;
                            _awakeSessionTimer = 0f;
                            if (wasPerched && _overrideDuration <= 0f) TriggerState(CatState.WakeUp, 0.35f);
                        }
                        else if (_perchPhase == 2 && nearCatForWake && hitDist > 56f * _scale)
                        {
                            // Strolling/teasing right near the resting cat wakes it up to come follow you!
                            _perchTeaseWake += Math.Min(0.16f, moveDelta * 0.0042f);
                            if (_perchTeaseWake >= 0.55f)
                            {
                                _perchPhase = 0;
                                _perchHwnd = IntPtr.Zero;
                                _perchTeaseWake = 0f;
                                _awakeSessionTimer = 0f;
                                _isChasing = true;
                                _moodIgnoreTimer = 0f;
                                if (_overrideDuration <= 0f) TriggerState(CatState.WakeUp, 0.42f);
                            }
                        }
                    }
                    _typingLiftTimer = 0f;
                    _typingGazeTimer = 0f;
                    if (_caretTracker != null) _caretTracker.ClearCaret();
                    if (_state == CatState.Typing)
                    {
                        _overrideDuration = 0f;
                    }
                }
                if (_leftDown) _dragAccumDist += (int)moveDelta;
                if (Math.Abs(frameDx) > 0.5f)
                {
                    if ((frameDx > 0f && _facingAccumX < 0f) || (frameDx < 0f && _facingAccumX > 0f))
                    {
                        _facingAccumX = 0f;
                    }
                    _facingAccumX += frameDx;
                    if (_facingAccumX >= 8f) { _facingX = 1f; _facingAccumX = 8f; }
                    else if (_facingAccumX <= -8f) { _facingX = -1f; _facingAccumX = -8f; }
                }
                if (moveDelta > 1.5f)
                {
                    _facingY = Math.Max(-1f, Math.Min(1f, frameDy / moveDelta));
                }
                if (_followMode == FollowMode.InstantLock && moveDelta > 2.2f)
                {
                    _targetYawDeg = (float)(Math.Atan2(frameDx, frameDy) * 180.0 / Math.PI);
                }
            }
            else
            {
                _idleSeconds += dt;
            }

            // Shake detection (gentle vs hard)
            long nowTick = Environment.TickCount;
            if (Math.Abs(dxMove) > 10)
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
            while (_shakeFlips.Count > 0 && Math.Abs(nowTick - _shakeFlips.Peek().Tick) > 580)
            {
                _shakeFlips.Dequeue();
            }

            float preDistToCat = (float)Math.Sqrt((cur.x - _catX) * (cur.x - _catX) + (cur.y - _catY) * (cur.y - _catY));
            bool preOnCat = (preDistToCat <= 62f * _scale);
            // When resting/sleeping, self-playing, or walking to taskbar, ignore distant mouse shaking; only react when user rubs right on the cat!
            bool allowShake = (_shooPhase == 0) && ((!_selfPlayMode && _perchPhase == 0 && _state != CatState.Sleep && _state != CatState.LieDown) || preOnCat);
            if (allowShake && _shakeFlips.Count >= 4 && Math.Abs(nowTick - _lastShakeTriggerTick) > 1100)
            {
                int totalDist = 0;
                foreach (ShakeFlip f in _shakeFlips) totalDist += f.Dist;
                if ((!preOnCat && (_shakeFlips.Count >= 6 || totalDist > 520)) || totalDist > 820)
                {
                    // Shake hard -> 360-degree dizzy Spin and fall!
                    _lastShakeTriggerTick = nowTick;
                    _shakeFlips.Clear();
                    _perchPhase = 0;
                    TriggerState(CatState.SpinAndFall, 2.8f);
                    if (_partnerCat != null && _partnerCat.Visible) _partnerCat.TriggerReaction(CatState.SpinAndFall, 2.6f, 0f);
                }
                else if (_shakeFlips.Count >= 4 && totalDist > 110)
                {
                    // Shake gently -> 360-degree happy Purr and turn (pets also restore energy!)
                    _lastShakeTriggerTick = nowTick;
                    _shakeFlips.Clear();
                    _stamina = Math.Min(1.0f, _stamina + 0.35f);
                    if (_isExhausted && _stamina >= 0.70f) _isExhausted = false;
                    TriggerState(CatState.Purr, 2.2f);
                    if (_soundEnabled && _petSoundCooldown <= 0f) { CatSound.PlayPurr(); _petSoundCooldown = 1.8f; }
                }
            }

            _targetX = cur.x;
            _targetY = cur.y;

            // 2. Process Volume change event (skipped while shooed napping in corner or in solo self-play standby)
            if (Interlocked.Exchange(ref _pendingVolumeEvent, 0) > 0 && _shooPhase == 0 && !_selfPlayMode)
            {
                _lastVolumeScalar = _pendingVolumeMilli / 1000f;
                _idleSeconds = 0f;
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
            // Scrolling only rolls the cat when it's awake & hanging out — never drags a resting/sleeping/self-play cat off the taskbar!
            if (wheel != 0 && _shooPhase == 0 && _carryPhase == 0 && _perchPhase == 0 && !_selfPlayMode
                && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.Tired
                && _state != CatState.SpinAndFall)
            {
                _idleSeconds = 0f;
                _rollVel = (wheel > 0 ? 540f : -540f);
                TriggerState(CatState.Roll, 0.55f);
                if (_partnerCat != null && _partnerCat.Visible) _partnerCat.TriggerReaction(CatState.Roll, 0.55f, -_rollVel * 0.85f);
            }

            // 4. Process Mouse Clicks & Scruff-Grab Carry!
            //    - Hold & drag on cat (>=12px or >=0.22s): Pick up by the scruff & dangle/drop onto any window ledge!
            //    - Quick short click on cat: Click-to-Shoo to bottom-right corner nap (or recall back from corner)!
            int midClick = Interlocked.Exchange(ref _pendingMiddleClick, 0);
            int rightClick = Interlocked.Exchange(ref _pendingRightClick, 0);
            int leftClick = Interlocked.Exchange(ref _pendingLeftClick, 0);
            int leftUp = Interlocked.Exchange(ref _pendingLeftUp, 0);
            float clickDistToCat = (float)Math.Sqrt((cur.x - _catX) * (cur.x - _catX) + (cur.y - (_catY - 6f * _scale)) * (cur.y - (_catY - 6f * _scale)));
            bool clickedOnCat = (clickDistToCat <= 48f * _scale);

            if (leftClick > 0 && _followMode != FollowMode.InstantLock && clickedOnCat && _carryPhase == 0)
            {
                _scruffPending = true;
                _scruffPressX = cur.x;
                _scruffPressY = cur.y;
                _scruffHoldTime = 0f;
            }
            else if (_carryPhase == 0 && _shooPhase == 0 && _perchPhase == 0 && !_selfPlayMode
                     && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.Tired
                     && _state != CatState.SpinAndFall)
            {
                if (midClick > 0)
                {
                    _idleSeconds = 0f;
                    _perchPhase = 0;
                    _perchDropStickyTimer = 0f;
                    StartPlayfulBatLunge(12f * _scale);
                    TriggerState(CatState.BothPaws, 0.72f);
                }
                else if (rightClick > 0)
                {
                    _idleSeconds = 0f;
                    _perchPhase = 0;
                    _perchDropStickyTimer = 0f;
                    StartPlayfulBatLunge(9.5f * _scale);
                    TriggerState(CatState.RightPaw, 0.58f);
                }
                else if (leftClick > 0 && _pouncePhase == 0 && _perchDropStickyTimer <= 0f)
                {
                    _idleSeconds = 0f;
                    _perchPhase = 0;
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
                        _carrySwing = 0f;
                        _carrySwingVel = 0f;
                        _selfPlayMode = false;
                        _selfPlayHwnd = IntPtr.Zero;
                        _selfPlayWakeAccum = 0f;
                        _shooPhase = 0;
                        _perchPhase = 0;
                        _perchDropStickyTimer = 0f;
                        _perchHwnd = IntPtr.Zero;
                        _pouncePhase = 0;
                        _pounceArcLift = 0f;
                        _settlingCircle = false;
                        _isChasing = false;
                        _isExhausted = false;
                        _overrideDuration = 0f;
                        _typingLiftTimer = 0f;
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
                        _perchHwnd = IntPtr.Zero;
                        _perchTeaseWake = 0f;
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

            // 4b. Process Keyboard Bongo Paws:
            // Only fires when the cat is AWAKE & hanging out — never causes Sleep <-> Typing flicker while napping/loafing!
            int keyEnter = Interlocked.Exchange(ref _pendingKeyEnter, 0);
            int keyBack = Interlocked.Exchange(ref _pendingKeyBackspace, 0);
            int keyNorm = Interlocked.Exchange(ref _pendingKeyNormal, 0);
            bool catRestingOrSleeping = (_selfPlayMode || _perchPhase != 0 || _shooPhase != 0 || _carryPhase != 0
                                         || _state == CatState.Sleep || _state == CatState.LieDown || _state == CatState.Tired);
            if (!catRestingOrSleeping && (keyEnter > 0 || keyBack > 0 || keyNorm > 0) && _state != CatState.SpinAndFall && _state != CatState.Meow)
            {
                _idleSeconds = 0f;
                _typingStrokeCount++;
                _typingCombo = Math.Min(99, _typingCombo + keyEnter + keyBack + keyNorm);
                _typingComboDecay = 1.2f;
                _typingGazeTimer = 6.0f;
                if (_caretTracker != null) _caretTracker.NotifyKeystroke();

                // Only hop above the IME candidate pill if the cat is ACTUALLY near the cursor (and not freshly thrown/dropped!).
                // If it's far away or freshly tossed, let it happily Bongo-tap right where it sits — ZERO teleporting!
                float typeDist = (float)Math.Sqrt((_catX - _targetX) * (_catX - _targetX) + (_catY - _targetY) * (_catY - _targetY));
                bool nearCursorForIme = (_followMode == FollowMode.InstantLock)
                    || (typeDist <= 170f * _scale && _landPauseTimer <= 0f && _perchDropStickyTimer <= 0f);
                if (nearCursorForIme)
                {
                    _typingLiftTimer = 2.5f;
                }
                if (keyEnter > 0)
                {
                    _typingHand = 2; // Both paws slam!
                    _state = CatState.Typing;
                    _stateTime = 0f;
                    _overrideDuration = 0.44f;
                    if (_partnerCat != null && _partnerCat.Visible) _partnerCat.TriggerReaction(CatState.Typing, 0.40f, 0f);
                }
                else if (keyBack > 0)
                {
                    _typingHand = 3; // Rapid scratch!
                    _state = CatState.Typing;
                    _stateTime = 0f;
                    _overrideDuration = 0.40f;
                    if (_partnerCat != null && _partnerCat.Visible) _partnerCat.TriggerReaction(CatState.Typing, 0.36f, 0f);
                }
                else
                {
                    _typingHand = (_typingHand == 0) ? 1 : 0; // Alternate left/right bongo paw!
                    _state = CatState.Typing;
                    _stateTime = 0f;
                    _overrideDuration = 0.40f;
                    if (_partnerCat != null && _partnerCat.Visible) _partnerCat.TriggerReaction(CatState.Typing, 0.36f, 0f);
                }
                _forceRender = true;
            }

            // 5. Living Kitten Yarn-Ball Play Physics vs Instant Lock (zero-alloc cached monitor rect)
            Rectangle workArea = GetWorkAreaFast(cur);
            float catHalfW = 38f * _scale;
            float catTop = 42f * _scale;
            float catBottom = 36f * _scale;
            float prevCatX = _catX, prevCatY = _catY;

            // Decay playful click-bat lunge
            if (_lungeAmount > 0.05f)
            {
                _lungeAmount *= (float)Math.Exp(-14.0 * dt);
                if (_lungeAmount < 0.05f) _lungeAmount = 0f;
            }

            float imeLiftOffsetY = -88f * _scale;
            bool liftForIme = (_typingLiftTimer > 0f) && (_targetY + imeLiftOffsetY - catTop >= workArea.Top);

            if (_carryPhase != 0)
            {
                _headSquash *= (float)Math.Exp(-18.0 * dt);
                if (_carryPhase == 1)
                {
                    // === PICKED UP BY THE SCRUFF (Dangling pendulum under mouse cursor!) ===
                    float holdGoalX = Clamp(_targetX, workArea.Left + catHalfW, workArea.Right - catHalfW);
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

                    if (!_leftDown)
                    {
                        // Let go! Free-fall onto the nearest window top edge below (or taskbar shelf)!
                        _carryPhase = 2;
                        _fallBounceCount = 0;
                        _state = CatState.Falling;
                        _stateTime = 0f;
                        IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
                        Native.FindDropLedgeBelow(_catX, _catY, workArea, Handle, partnerHwnd, _scale, out _fallLandY, out _fallLandHwnd);
                        _forceRender = true;
                    }
                }
                else
                {
                    // === GRAVITY FREE-FALL -> REAL 2-HOP BOUNCE + SQUASH TOUCHDOWN! ===
                    _catVy += 2150f * _scale * dt;
                    _catVx *= (float)Math.Exp(-1.6 * dt);
                    _catX = Clamp(_catX + _catVx * dt, workArea.Left + catHalfW, workArea.Right - catHalfW);
                    _catY += _catVy * dt;
                    _carrySwing *= (float)Math.Exp(-8.0 * dt);
                    _targetYawDeg = Clamp(_catVx * 0.04f, -20f, 20f);
                    _state = CatState.Falling;

                    // Only re-check ledge on initial descent before bouncing
                    if (_fallBounceCount == 0 && (_tickCount % 4) == 0)
                    {
                        IntPtr partnerHwnd = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.IsHandleCreated) ? _partnerCat.Handle : IntPtr.Zero;
                        Native.FindDropLedgeBelow(_catX, _catY, workArea, Handle, partnerHwnd, _scale, out _fallLandY, out _fallLandHwnd);
                    }

                    if (_catY >= _fallLandY && _catVy >= 0f)
                    {
                        _catY = _fallLandY;
                        if (_fallBounceCount == 0 && _catVy > 220f * _scale)
                        {
                            // Bounce #1: crisp elastic rebound hop!
                            _fallBounceCount = 1;
                            _landSquash = 1.0f;
                            _catVy = -Clamp(_catVy * 0.42f, 240f * _scale, 520f * _scale);
                            _catVx *= 0.62f;
                            _forceRender = true;
                        }
                        else if (_fallBounceCount == 1 && _catVy > 150f * _scale)
                        {
                            // Bounce #2: cute tiny follow-up hop!
                            _fallBounceCount = 2;
                            _landSquash = 0.72f;
                            _catVy = -Clamp(_catVy * 0.34f, 130f * _scale, 230f * _scale);
                            _catVx *= 0.50f;
                            _forceRender = true;
                        }
                        else
                        {
                            // Final settle right where it landed — stay put & look up at you for ~2.2s instead of sprinting back!
                            _catVx = 0f;
                            _catVy = 0f;
                            _carryPhase = 0;
                            _fallBounceCount = 0;
                            _carrySwing = 0f;
                            _carrySwingVel = 0f;
                            _landSquash = 0.85f;
                            _landPauseTimer = 2.2f;
                            _idleSeconds = 0f;
                            _isChasing = false;
                            _chasePendingTime = 0f;
                            _moodIgnoreTimer = 2.4f;

                            // User deliberately dragged & dropped the cat here -> enter Focus Self-Play Standby Mode!
                            // It will entertain itself in a bounded area (loaf, nap, stroll, spin, catch butterfly, stretch)
                            // and NEVER auto-chase back until user clicks it or strolls around nearby!
                            EnterSelfPlayMode(_catX, _fallLandY, _fallLandHwnd, workArea);
                        }
                    }
                }
            }
            else if (_followMode == FollowMode.InstantLock)
            {
                float baseOffsetX = 48f * _scale;
                float belowOffsetY = 66f * _scale;
                float aboveOffsetY = -48f * _scale;
                if (!_anchorOnLeft && (_targetX + baseOffsetX + catHalfW > workArea.Right)) _anchorOnLeft = true;
                else if (_anchorOnLeft && (_targetX + baseOffsetX + catHalfW + 28f * _scale < workArea.Right)) _anchorOnLeft = false;
                if (!_anchorAbove && (_targetY + belowOffsetY + catBottom > workArea.Bottom)) _anchorAbove = true;
                else if (_anchorAbove && (_targetY + belowOffsetY + catBottom + 28f * _scale < workArea.Bottom)) _anchorAbove = false;

                float desiredOffsetX = _anchorOnLeft ? -baseOffsetX : baseOffsetX;
                float desiredOffsetY = liftForIme ? imeLiftOffsetY : (_anchorAbove ? aboveOffsetY : belowOffsetY);
                float flipBlend = 1f - (float)Math.Exp(-28.0 * dt);
                _anchorOffsetX += (desiredOffsetX - _anchorOffsetX) * flipBlend;
                _anchorOffsetY += (desiredOffsetY - _anchorOffsetY) * flipBlend;
                _catX = Clamp(_targetX + _anchorOffsetX, workArea.Left + catHalfW, workArea.Right - catHalfW);
                _catY = Clamp(_targetY + _anchorOffsetY, workArea.Top + catTop, workArea.Bottom - catBottom);
                _catVx = 0f; _catVy = 0f;
                if (_idleSeconds >= 2.2f && _overrideDuration <= 0f)
                {
                    _targetYawDeg = 0f;
                }
                else if (_idleSeconds > 1.1f && _overrideDuration <= 0f)
                {
                    _targetYawDeg = (_facingX >= 0f) ? 16f : -16f;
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

                    float cornerDist = (float)Math.Sqrt((_targetX - _catX) * (_targetX - _catX) + (_targetY - _catY) * (_targetY - _catY));
                    if (cornerDist <= 56f * _scale && moveDelta > 1.1f && moveDelta < 75f * _scale && _shooCooldown <= 0f)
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
                // Keep anchored on the floating window edge if dropped onto one; fallback to taskbar if closed/maximized
                if (_selfPlayHwnd != IntPtr.Zero && (_tickCount % 25) == 0)
                {
                    Native.RECT wr;
                    if (Native.TryGetVisibleWindowBounds(_selfPlayHwnd, out wr)
                        && wr.Top >= workArea.Top + (int)(catTop + 6f) && wr.Top <= workArea.Bottom - (int)(85f * _scale))
                    {
                        _selfPlayHomeY = wr.Top - 16f * _scale;
                        float zMin = Math.Max(workArea.Left + catHalfW + 10f, wr.Left + 56f * _scale);
                        float zMax = Math.Min(workArea.Right - catHalfW - 10f, wr.Right - 160f * _scale);
                        if (zMax > zMin + 10f)
                        {
                            _selfPlayMinX = Clamp(_selfPlayMinX, zMin, zMax);
                            _selfPlayMaxX = Clamp(_selfPlayMaxX, _selfPlayMinX, zMax);
                            _selfPlayWalkX = Clamp(_selfPlayWalkX, _selfPlayMinX, _selfPlayMaxX);
                        }
                    }
                    else
                    {
                        _selfPlayHwnd = IntPtr.Zero;
                        _selfPlayHomeY = workArea.Bottom - 34f * _scale;
                        float zMin = workArea.Left + catHalfW + 18f * _scale;
                        float zMax = workArea.Right - catHalfW - 18f * _scale;
                        _selfPlayMinX = Clamp(_catX - 175f * _scale, zMin, zMax);
                        _selfPlayMaxX = Clamp(_catX + 175f * _scale, _selfPlayMinX, zMax);
                    }
                }

                // Exit Standby when user deliberately strolls/waves mouse around right near the cat!
                float selfDist = (float)Math.Sqrt((_targetX - _catX) * (_targetX - _catX) + (_targetY - _catY) * (_targetY - _catY));
                bool onSelfCat = (selfDist <= 56f * _scale);
                if (onSelfCat && moveDelta > 0.6f)
                {
                    _headSquash = Math.Min(1.0f, _headSquash + dt * 3.8f);
                }
                else
                {
                    _headSquash = Math.Max(0f, _headSquash - dt * 2.8f);
                }

                if (_landPauseTimer <= 0f && selfDist <= 175f * _scale && moveDelta > 2.5f)
                {
                    _selfPlayWakeAccum += Math.Min(0.14f, moveDelta * 0.0038f);
                    if (_selfPlayWakeAccum >= 0.78f)
                    {
                        ExitSelfPlayMode(true);
                    }
                }
                else
                {
                    _selfPlayWakeAccum = Math.Max(0f, _selfPlayWakeAccum - dt * 0.35f);
                }

                if (_selfPlayMode)
                {
                    // Smoothly keep Y anchored to the drop ledge/taskbar
                    float ySnap = 1f - (float)Math.Exp(-10.0 * dt);
                    _catY += (_selfPlayHomeY - _catY) * ySnap;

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
            else if (liftForIme && _landPauseTimer <= 0f)
            {
                // While typing near the cursor, smoothly hop above the IME candidate pill (speed-capped — never teleports!)
                float imeGoalX = Clamp(_targetX + 34f * _scale, workArea.Left + catHalfW, workArea.Right - catHalfW);
                float imeGoalY = Clamp(_targetY + imeLiftOffsetY, workArea.Top + catTop, workArea.Bottom - catBottom);
                float idx = imeGoalX - _catX;
                float idy = imeGoalY - _catY;
                float iDist = (float)Math.Sqrt(idx * idx + idy * idy);
                if (iDist > 0.5f)
                {
                    float aIme = 1f - (float)Math.Exp(-14.0 * dt);
                    float step = Math.Min(iDist * aIme, 540f * _scale * dt);
                    _catX += (idx / iDist) * step;
                    _catY += (idy / iDist) * step;
                }
                _catVx *= 0.7f; _catVy *= 0.7f;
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
                float fromMouseX = _catX - _targetX;
                float fromMouseY = _catY - _targetY;
                float distToMouse = (float)Math.Sqrt(fromMouseX * fromMouseX + fromMouseY * fromMouseY);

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

                float playRadius = (_leftDown && _dragAccumDist > 12) ? (56f * _scale) : (basePlayRadius * _scale);
                float startChaseDist = (_followMode == FollowMode.Snappy) ? (playRadius + 28f * _scale) : (playRadius + chaseBuffer * _scale);
                float stopChaseDist = playRadius + 10f * _scale;
                float petZone = 56f * _scale;
                float pounceMin = 95f * _scale;
                float pounceMax = 580f * _scale;

                // Tease-to-Pounce Range Detector! Wiggling cursor inside the pounce ring sparks the butt-wiggle crouch -> leap!
                bool inPounceRing = !_isExhausted && !_isChasing && _perchPhase == 0 && _pounceCooldown <= 0f
                    && _moodIgnoreTimer <= 0f && !(_leftDown && _dragAccumDist > 12) && _overrideDuration <= 0f
                    && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.SpinAndFall
                    && distToMouse >= pounceMin && distToMouse <= pounceMax;
                bool activePounceTease = false;
                if (inPounceRing && moveDelta > 1.2f && _mouseSpeedSmooth < 1250f)
                {
                    _pounceTeaseAccum += dt;
                    float revDot = frameDx * _lastTeaseDx + frameDy * _lastTeaseDy;
                    if (revDot < -2.0f) _pounceTeaseAccum += 0.16f; // playful wiggle reversal excites the hunter!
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
                if (restingOrSleeping)
                {
                    _isChasing = false;
                    _chasePendingTime = 0f;
                }
                else if (_pouncePhase == 0 && !activePounceTease && distToMouse > startChaseDist)
                {
                    if (_followMode == FollowMode.Snappy || _personality == CatPersonality.Clingy)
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
                    _isChasing = false;
                    _chasePendingTime = 0f;
                }
                else if (!_isChasing)
                {
                    _chasePendingTime = Math.Max(0f, _chasePendingTime - dt * 2.5f);
                }

                bool cursorOnCat = !_isChasing && (distToMouse <= petZone);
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

                // Direct on-cat petting with soft mochi forehead squish & nuzzle!
                float targetHeadSquash = 0f;
                if (cursorOnCat && _state != CatState.SpinAndFall && _state != CatState.Meow)
                {
                    if (!(_personality == CatPersonality.Aloof && _aloofRejectPet))
                    {
                        // Even resting your cursor gently on its head softly squishes it; rubbing pulses deeper!
                        float rubPulse = (moveDelta > 1.0f && moveDelta < 75f * _scale) ? 0.95f : 0.48f;
                        targetHeadSquash = rubPulse;
                    }
                    if (moveDelta > 1.1f && moveDelta < 75f * _scale)
                    {
                        _petRubAccum += moveDelta;
                        if (_personality == CatPersonality.Aloof && _aloofRejectPet && _aloofDodgeCooldown <= 0f)
                        {
                            if (_petRubAccum >= 22f * _scale)
                            {
                                _petRubAccum = 0f;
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
                            float rubNeeded = (_personality == CatPersonality.Clingy) ? 26f
                                            : (_personality == CatPersonality.Lazy) ? 36f
                                            : (_personality == CatPersonality.Aloof) ? 72f : 56f;
                            if (_petRubAccum >= rubNeeded * _scale)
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
                    _petRubAccum = Math.Max(0f, _petRubAccum - dt * 140f * _scale);
                }
                float sqBlend = 1f - (float)Math.Exp(-(targetHeadSquash > _headSquash ? 18.0 : 12.0) * dt);
                _headSquash += (targetHeadSquash - _headSquash) * sqBlend;
                if (_headSquash < 0.005f) _headSquash = 0f;

                // Close-range playful paw swat (between petZone and pounceMin, or while pounce is on cooldown)
                float teaseThreshold = (_personality == CatPersonality.Chaotic) ? 0.65f
                                     : (_personality == CatPersonality.Curious) ? 0.95f
                                     : (_personality == CatPersonality.Clingy) ? 1.10f : 99f;
                bool inCloseBatZone = (distToMouse > petZone) && (distToMouse < pounceMin || (_pounceCooldown > 0f && distToMouse < startChaseDist));
                if (_pouncePhase == 0 && !_isExhausted && !_isChasing && !cursorOnCat && moveDelta > 1.2f && inCloseBatZone && _overrideDuration <= 0f
                    && _state != CatState.Sleep && _state != CatState.LieDown)
                {
                    _teaseTimer += dt;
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
                    && _typingLiftTimer <= 0f && _overrideDuration <= 0f && _idleSeconds >= 4.5f)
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
                if (_perchPhase == 0 && _shooPhase == 0 && _followMode != FollowMode.Snappy && _followMode != FollowMode.InstantLock)
                {
                    _awakeSessionTimer += dt;
                }
                if (_perchTeaseWake > 0f && moveDelta <= 2.0f)
                {
                    _perchTeaseWake = Math.Max(0f, _perchTeaseWake - dt * 0.45f);
                }

                // Taskbar / Window-Edge Perch trigger:
                // Go loaf on the taskbar either when user stops moving for perchDelay, OR after an awake play burst finishes!
                float perchDelay = (_personality == CatPersonality.Aloof) ? 6.5f
                                 : (_personality == CatPersonality.Lazy) ? 7.5f
                                 : (_personality == CatPersonality.Clingy) ? 24.0f
                                 : (_personality == CatPersonality.Chaotic) ? 16.0f : 10.5f;
                bool readyForRest = (_idleSeconds >= perchDelay)
                                 || (_awakeSessionTimer >= GetAwakeSessionLimit() && !_isChasing && _pouncePhase == 0 && distToMouse > 95f * _scale);
                if (_perchEnabled && _perchPhase == 0 && !_isExhausted && !cursorOnCat && !_isChasing
                    && readyForRest && _typingLiftTimer <= 0f && _overrideDuration <= 0f
                    && _state != CatState.SpinAndFall)
                {
                    if (FindWindowPerchTarget(workArea, out _perchX, out _perchY, out _perchHwnd))
                    {
                        float dPerch = (float)Math.Sqrt((_perchX - _catX) * (_perchX - _catX) + (_perchY - _catY) * (_perchY - _catY));
                        _perchPhase = (dPerch > 18f * _scale) ? 1 : 2;
                        _perchSitTimer = 0f;
                        _perchRestBudget = RollPerchRestBudget();
                        _perchTeaseWake = 0f;
                        _perchYawDeg = (_targetX >= _perchX) ? 38f : -38f;
                        _settlingCircle = false;
                    }
                }

                // Natural short step-in around the cursor before sitting down — ONLY if the cat is ALREADY right beside the cursor!
                // (Never teleport across the screen when Aloof/Lazy/Curious chose to ignore the mouse!)
                if (_perchPhase == 0 && !_isExhausted && !cursorOnCat && !_settlingCircle && !_didSettleCircle && !_isChasing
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
                    // Periodically keep perched position anchored if the floating window moves/closes
                    if (_perchHwnd != IntPtr.Zero && (_tickCount % 25) == 0)
                    {
                        Native.RECT wr;
                        if (Native.TryGetVisibleWindowBounds(_perchHwnd, out wr)
                            && wr.Top >= workArea.Top + (int)(catTop + 6f) && wr.Top <= workArea.Bottom - (int)(85f * _scale))
                        {
                            _perchY = wr.Top - 16f * _scale;
                            _perchX = Clamp(_perchX, Math.Max(workArea.Left + catHalfW + 10f, wr.Left + 70f * _scale),
                                                     Math.Min(workArea.Right - catHalfW - 10f, wr.Right - 175f * _scale));
                        }
                        else
                        {
                            // Floating window moved/closed -> stroll smoothly down to bottom taskbar instead of jumping onto cursor!
                            _perchHwnd = IntPtr.Zero;
                            if (FindWindowPerchTarget(workArea, out _perchX, out _perchY, out _perchHwnd))
                            {
                                _perchPhase = 1;
                                _perchSitTimer = 0f;
                            }
                            else
                            {
                                _perchPhase = 0;
                            }
                        }
                    }

                    if (_perchPhase == 1)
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
                            _perchTeaseWake = 0f;
                            _perchYawDeg = (_targetX >= _perchX) ? 38f : -38f;
                            _targetYawDeg = _perchYawDeg;
                            _stateTime = 0f;
                        }
                        else
                        {
                            float spd = Math.Min(360f, 150f + pDist * 1.4f);
                            float blendP = 1f - (float)Math.Exp(-10.0 * dt);
                            _catVx += ((pdx / pDist) * spd - _catVx) * blendP;
                            _catVy += ((pdy / pDist) * spd - _catVy) * blendP;
                            float maxPerchY = Math.Max(workArea.Bottom - catBottom, _perchY);
                            _catX = Clamp(_catX + _catVx * dt, workArea.Left + catHalfW, workArea.Right - catHalfW);
                            _catY = Clamp(_catY + _catVy * dt, workArea.Top + catTop, maxPerchY);
                            _targetYawDeg = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                            if (Math.Abs(_catVx) > 20f) _facingX = (_catVx >= 0f) ? 1f : -1f;
                        }
                    }
                    else if (_perchPhase == 2)
                    {
                        if (!cursorOnCat) _perchSitTimer += dt;
                        float snap = 1f - (float)Math.Exp(-14.0 * dt);
                        _catX += (_perchX - _catX) * snap;
                        _catY += (_perchY - _catY) * snap;
                        _catVx = 0f; _catVy = 0f;
                        _targetYawDeg = _perchYawDeg;

                        // Spontaneous real-cat boredom timer: after resting/loafing for a while,
                        // if the human is still active at the computer, stretch and saunter over to visit!
                        if (_perchDropStickyTimer <= 0f && _perchSitTimer >= _perchRestBudget && (_globalTime - _lastUserActivityTime) < 45f)
                        {
                            _perchPhase = 0;
                            _perchHwnd = IntPtr.Zero;
                            _perchTeaseWake = 0f;
                            _awakeSessionTimer = 0f;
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
                    // Can still chase unless settling after a bounce-drop, exhausted catching breath, dizzy, or fast asleep nearby.
                    // Never back away when cursor comes onto the cat — let the user pet it!
                    bool canMove = (_landPauseTimer <= 0f) && !_isExhausted && (_state != CatState.SpinAndFall) && !((_state == CatState.Sleep || _state == CatState.LieDown) && distToMouse < startChaseDist * 1.4f);
                    if (_landPauseTimer > 0f) { _isChasing = false; _chasePendingTime = 0f; }

                    if (canMove && _isChasing)
                    {
                        float goalX = Clamp(_targetX + _approachDirX * playRadius, workArea.Left + catHalfW, workArea.Right - catHalfW);
                        float goalY = Clamp(_targetY + _approachDirY * playRadius, workArea.Top + catTop, workArea.Bottom - catBottom);
                        float gx = goalX - _catX;
                        float gy = goalY - _catY;
                        float gDist = (float)Math.Sqrt(gx * gx + gy * gy);

                        if (gDist > 1.2f)
                        {
                            float maxSpeed, accel, dragRate;
                            if (_followMode == FollowMode.Snappy)
                            {
                                maxSpeed = Math.Min(1450f, 300f + gDist * 5.2f);
                                accel = 16.0f;
                                dragRate = 14.0f;
                            }
                            else if (_followMode == FollowMode.Chase)
                            {
                                maxSpeed = Math.Min(360f, 125f + gDist * 0.85f);
                                accel = 4.8f;
                                dragRate = 8.0f;
                            }
                            else if (_personality == CatPersonality.Clingy)
                            {
                                maxSpeed = Math.Min(780f, 220f + gDist * 2.4f);
                                accel = 11.5f;
                                dragRate = 11.0f;
                            }
                            else if (_personality == CatPersonality.Chaotic)
                            {
                                maxSpeed = Math.Min(940f, 260f + gDist * 3.0f);
                                accel = 13.5f;
                                dragRate = 12.0f;
                            }
                            else if (_personality == CatPersonality.Aloof)
                            {
                                maxSpeed = Math.Min(390f, 130f + gDist * 0.90f);
                                accel = 5.0f;
                                dragRate = 8.5f;
                            }
                            else if (_personality == CatPersonality.Lazy)
                            {
                                maxSpeed = Math.Min(275f, 105f + gDist * 0.65f);
                                accel = 3.8f;
                                dragRate = 7.5f;
                            }
                            else
                            {
                                // Curious default: calm real-cat trot cap (no eye-straining high-speed white blur!)
                                maxSpeed = Math.Min(490f, 155f + gDist * 1.15f);
                                accel = 6.2f;
                                dragRate = 9.0f;
                            }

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
                            if (gDist < 12f)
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
                        float brake = (float)Math.Exp(-9.5 * dt);
                        _catVx *= brake;
                        _catVy *= brake;
                        if (_catVx * _catVx + _catVy * _catVy < 16f) { _catVx = 0f; _catVy = 0f; }
                    }

                    _catX = Clamp(_catX + _catVx * dt, workArea.Left + catHalfW, workArea.Right - catHalfW);
                    _catY = Clamp(_catY + _catVy * dt, workArea.Top + catTop, workArea.Bottom - catBottom);

                    float toMouseX = _targetX - _catX;
                    float toMouseY = _targetY - _catY;
                    float catSpeed = (float)Math.Sqrt(_catVx * _catVx + _catVy * _catVy);
                    if (catSpeed > 55f)
                    {
                        _targetYawDeg = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                        if (Math.Abs(_catVx) > 25f) _facingX = (_catVx >= 0f) ? 1f : -1f;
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
                        // Body sits comfortably facing forward toward user while head & eyes smoothly follow cursor
                        _targetYawDeg = (_idleSeconds > 4.5f) ? 0f : Clamp(toMouseX / Math.Max(45f * _scale, 1f) * 20f, -22f, 22f);
                    }
                    else if (distToMouse > 12f && _state != CatState.Sleep && _state != CatState.LieDown)
                    {
                        // Keep body gently front-facing (+-28 deg) so head + eyes visibly swivel to track cursor in all 360 deg!
                        _targetYawDeg = Clamp(toMouseX / Math.Max(55f * _scale, 1f) * 26f, -28f, 28f);
                        if (Math.Abs(toMouseX) > 10f) _facingX = (toMouseX >= 0f) ? 1f : -1f;
                    }
                }
            }

            // Real physical travel distance -> stride-coupled paws (ZERO foot sliding!)
            float catStep = (float)Math.Sqrt((_catX - prevCatX) * (_catX - prevCatX) + (_catY - prevCatY) * (_catY - prevCatY));
            float catInstSpeed = catStep / dt;
            _catSpeedSmooth += (catInstSpeed - _catSpeedSmooth) * (1f - (float)Math.Exp(-14.0 * dt));
            if (_followMode != FollowMode.InstantLock && catStep > 0.25f)
            {
                _walkPhase += catStep * 0.095f;
            }

            // Stamina & Fatigue System (running too long -> flops down panting to catch breath!)
            if (!_fatigueEnabled || _followMode == FollowMode.InstantLock)
            {
                _stamina = 1.0f;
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
                    _stamina -= (dt * 0.105f + catStep / 14000f) * drainMult;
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

            // Smooth shortest-angle yaw interpolation
            float yawDiff = ((_targetYawDeg - _yawDeg + 540f) % 360f) - 180f;
            float yawBlend = 1f - (float)Math.Exp(-13.5 * dt);
            _yawDeg += yawDiff * yawBlend;
            if (_yawDeg > 180f) _yawDeg -= 360f;
            if (_yawDeg < -180f) _yawDeg += 360f;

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
            else if (_typingLiftTimer > 0f)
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

            // 7. Automatic state transitions (driven by real cat speed in YarnChase, mouse speed in InstantLock!)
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

                float motionMetric = (_followMode == FollowMode.InstantLock) ? _mouseSpeedSmooth : _catSpeedSmooth;

                if (_carryPhase == 1)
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
                    if (_selfPlayAct == 2)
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
                    if (_perchSitTimer > 20.0f) _state = CatState.Sleep;
                    else if (_perchSitTimer > 18.0f)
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
                else if (systemBusy)
                {
                    _state = CatState.Loading;
                }
                else if (_leftDown && _dragAccumDist > 12)
                {
                    _state = CatState.Drag;
                }
                else if (_isExhausted)
                {
                    _state = CatState.Tired;
                }
                else if (motionMetric > 295f)
                {
                    _state = CatState.Run;
                }
                else if (_settlingCircle || motionMetric > 28f)
                {
                    _state = CatState.Walk;
                }
                else if (_idleSeconds > ((_personality == CatPersonality.Lazy) ? 6.8f : 12.2f) && (!_perchEnabled || _personality == CatPersonality.Lazy))
                {
                    _state = CatState.Sleep;
                }
                else if (_idleSeconds > ((_personality == CatPersonality.Lazy) ? 5.0f : 10.4f) && (!_perchEnabled || _personality == CatPersonality.Lazy))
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
                Pose3D targetPose = CatRig3D.EvaluateClip(
                    _state, _stateTime, _globalTime, _walkPhase, _rollAngle,
                    _lookTargetX, _lookTargetY,
                    _meowBubbleTimer > 0f, _lastVolumeScalar,
                    _typingHand, _typingCombo,
                    _headSquash, _carrySwing, _landSquash);
                float poseAlpha = (_state == CatState.Roll || _state == CatState.Purr || _state == CatState.SpinAndFall || _state == CatState.PounceCrouch || _state == CatState.PounceLeap || _state == CatState.Carried || _state == CatState.Falling)
                    ? 1f - (float)Math.Exp(-28.0 * dt)
                    : 1f - (float)Math.Exp(-17.0 * dt);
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
                             && _headSquash <= 0.01f
                             && _landSquash <= 0.01f
                             && _meowBubbleTimer <= 0f
                             && _overrideDuration <= 0f
                             && _typingLiftTimer <= 0f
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
            //    - Active transitions (LieDown, pose cross-fades, turning, glancing): full native VSync!
            //    - Calm awake loafing / sitting: silky 50 FPS (0.020s)
            //    - Deep sleep breathing: smooth 25 FPS (0.040s, zero choppy stutter)
            double calmInterval = (_customSkin != null && _customSkin.Resolve(_state) != null && _customSkin.Resolve(_state).IsAnimated)
                ? 0.045
                : ((_state == CatState.Sleep) ? 0.040 : 0.020);
            bool needRender = _forceRender || moved || (_state != _lastRenderedState) || !calmState || (nowSec - _lastRenderSec >= calmInterval);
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
                    _state, _perchPhase != 0 || _selfPlayMode, liftForIme,
                    _targetX, _targetY, moveDelta, _idleSeconds,
                    _scale, partnerSkin, _fatigueEnabled, _soundEnabled, _showBones,
                    _typingHand, _typingCombo, _lastVolumeScalar, _gpuSdf, _accessory);
            }
        }

        private void RenderAndPresent(int winX, int winY)
        {
            if (_customSkin != null)
            {
                _frameGraphics.Clear(Color.Transparent);
                _customSkin.Render(
                    _frameGraphics,
                    CanvasPx * 0.5f, CanvasPx * 0.58f,
                    _scale,
                    _state, _stateTime, _globalTime,
                    _facingX, _rollAngle,
                    _meowBubbleTimer > 0f,
                    _lastVolumeScalar,
                    _typingHand,
                    _typingCombo,
                    _typingStrokeCount,
                    _yawDeg);
            }
            else
            {
                bool gpuOk = (_gpuSdf != null && _gpuSdf.IsAvailable) && _gpuSdf.RenderToBuffer(
                    _dibBitsPtr, CanvasPx * 4, _frameGraphics,
                    CanvasPx * 0.5f, CanvasPx * 0.58f,
                    _scale, _skin, _blendedPose, _yawDeg, _showBones, _accessory);
                if (!gpuOk)
                {
                    CatSdfRenderer.RenderToBuffer(
                        _dibBitsPtr,
                        CanvasPx, CanvasPx, CanvasPx * 4,
                        _frameGraphics,
                        CanvasPx * 0.5f, CanvasPx * 0.58f,
                        _scale,
                        _skin,
                        _blendedPose,
                        _yawDeg,
                        _showBones,
                        _accessory);
                }
            }
            if (_customSkin != null) _frameGraphics.Flush();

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

            bool createdNew;
            using (Mutex mutex = new Mutex(true, "Global\\CatCursorCompanionSingleInstance", out createdNew))
            {
                if (!createdNew)
                {
                    return;
                }
                Application.EnableVisualStyles();
                Application.SetCompatibleTextRenderingDefault(false);
                Application.Run(new CatOverlayForm());
            }
        }
    }
}
