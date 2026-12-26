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
        private readonly System.Windows.Forms.Timer _tickTimer;
        private readonly VolumeWatcher _volumeWatcher;
        private readonly NotifyIcon _tray;
        private bool _rawInputRegistered = false;
        private IntPtr _rawBuf = IntPtr.Zero;
        private const int RawBufSize = 256;

        private readonly IntPtr _waitCursor;
        private readonly IntPtr _appStartingCursor;

        private CatSkin _skin = CatSkin.Black;
        private CustomSkinPack _customSkin = null;
        private List<CustomSkinEntry> _discoveredSkins = new List<CustomSkinEntry>();
        private ToolStripMenuItem _miCustomSkinsRoot;
        private CatState _state = CatState.Idle;
        private FollowMode _followMode = FollowMode.YarnChase;
        private float _scale = 0.78f;
        private bool _soundEnabled = true;
        private bool _keyboardEnabled = true;
        private bool _paused = false;

        // High-precision frame timing & physics
        private readonly Stopwatch _clock = new Stopwatch();
        private double _lastClockSec = 0.0;
        private float _catX, _catY;
        private float _catVx = 0f, _catVy = 0f;
        private float _approachDirX = 0.56f, _approachDirY = 0.83f; // persistent unit vector from cursor -> cat (prevents 0-dist flip jitter)
        private bool _isChasing = false;
        // Cozy "circle around the mouse cursor before sitting down facing user" choreography
        private bool _settlingCircle = false;
        private bool _didSettleCircle = false;
        private float _settleTime = 0f;
        private float _settleStartAng = 0f;
        private float _settleSweepAng = 0f;
        private float _settleRadius = 52f;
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
        private ToolStripMenuItem _miBlack, _miOrange, _miTuxedo, _miCalico, _miSiamese, _miSmoke;
        private ToolStripMenuItem _miSound, _miKeyboard, _miShowBones, _miPause, _miStartup, _miUpdate;
        private ToolStripMenuItem _miCompact, _miSmall, _miMedium, _miLarge;
        private ToolStripMenuItem _miFollowYarn, _miFollowSnappy, _miFollowLock, _miFollowChase;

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

            // Adaptive animation loop (120 FPS active, 12.5 FPS render throttle when idle)
            _clock.Start();
            _lastClockSec = 0.0;
            _tickTimer = new System.Windows.Forms.Timer();
            _tickTimer.Interval = 8;
            _tickTimer.Tick += OnTick;
            _tickTimer.Start();

            // Non-blocking silent update check a few seconds after launch
            StartDelayedUpdateCheck();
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

        protected override void WndProc(ref Message m)
        {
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

        private void OnTick(object sender, EventArgs e)
        {
            if (_paused) return;
            double nowSec = _clock.Elapsed.TotalSeconds;
            float dt = (float)(nowSec - _lastClockSec);
            _lastClockSec = nowSec;
            if (dt < 0.001f) dt = 0.001f;
            if (dt > 0.05f) dt = 0.05f;

            _globalTime += dt;
            _stateTime += dt;
            _tickCount++;

            if (_meowBubbleTimer > 0f) _meowBubbleTimer -= dt;
            if (_overrideDuration > 0f) _overrideDuration -= dt;
            if (_typingComboDecay > 0f)
            {
                _typingComboDecay -= dt;
                if (_typingComboDecay <= 0f) _typingCombo = 0;
            }
            if (_typingLiftTimer > 0f)
            {
                _typingLiftTimer -= dt;
            }

            // Periodic volume poll fallback every ~160ms
            if ((_tickCount % 16) == 0) _volumeWatcher.PollFallback();

            // 1. Read cursor pos & instantaneous velocity
            Native.POINT cur;
            Native.GetCursorPos(out cur);
            int dxMove = cur.x - _lastMouseX;
            float frameDx = cur.x - _targetX;
            float frameDy = cur.y - _targetY;
            float moveDelta = (float)Math.Sqrt(frameDx * frameDx + frameDy * frameDy);
            float instantSpeed = moveDelta / dt;
            float speedBlend = 1f - (float)Math.Exp(-14.0 * dt);
            _mouseSpeedSmooth = _mouseSpeedSmooth * (1f - speedBlend) + instantSpeed * speedBlend;

            if (moveDelta > 0.8f)
            {
                if (_followMode == FollowMode.InstantLock)
                {
                    _walkPhase += moveDelta * 0.085f;
                }
                if (_state == CatState.Sleep || _state == CatState.LieDown)
                {
                    TriggerState(CatState.WakeUp, 0.55f);
                }
                _idleSeconds = 0f;
                _settlingCircle = false;
                _didSettleCircle = false;
                // Moving the mouse immediately ends typing IME lift
                if (moveDelta > 4.0f)
                {
                    _typingLiftTimer = 0f;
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

            if (_shakeFlips.Count >= 4 && Math.Abs(nowTick - _lastShakeTriggerTick) > 1100)
            {
                int totalDist = 0;
                foreach (ShakeFlip f in _shakeFlips) totalDist += f.Dist;
                if (_shakeFlips.Count >= 6 || totalDist > 520)
                {
                    // Shake hard -> 360-degree dizzy Spin and fall!
                    _lastShakeTriggerTick = nowTick;
                    _shakeFlips.Clear();
                    TriggerState(CatState.SpinAndFall, 2.8f);
                }
                else if (_shakeFlips.Count >= 4 && totalDist > 110)
                {
                    // Shake gently -> 360-degree happy Purr and turn!
                    _lastShakeTriggerTick = nowTick;
                    _shakeFlips.Clear();
                    TriggerState(CatState.Purr, 2.2f);
                    if (_soundEnabled) CatSound.PlayPurr();
                }
            }

            _targetX = cur.x;
            _targetY = cur.y;

            // 2. Process Volume change event (highest priority!)
            if (Interlocked.Exchange(ref _pendingVolumeEvent, 0) > 0)
            {
                _lastVolumeScalar = _pendingVolumeMilli / 1000f;
                _idleSeconds = 0f;
                TriggerState(CatState.Meow, 1.15f);
                _meowBubbleTimer = 1.25f;
                if (_soundEnabled) CatSound.PlayMeow(_lastVolumeScalar, GetActiveMeowWav());
            }

            // 3. Process Scroll wheel
            int wheel = Interlocked.Exchange(ref _pendingWheelDelta, 0);
            if (wheel != 0 && _state != CatState.SpinAndFall)
            {
                _idleSeconds = 0f;
                _rollVel = (wheel > 0 ? 540f : -540f);
                TriggerState(CatState.Roll, 0.55f);
            }

            // 4. Process Mouse Clicks -> kitten turns toward cursor ("yarn ball") and lunges playfully to bat it!
            if (Interlocked.Exchange(ref _pendingMiddleClick, 0) > 0 && _state != CatState.SpinAndFall)
            {
                _idleSeconds = 0f;
                StartPlayfulBatLunge(12f * _scale);
                TriggerState(CatState.BothPaws, 0.72f);
            }
            else if (Interlocked.Exchange(ref _pendingRightClick, 0) > 0 && _state != CatState.SpinAndFall)
            {
                _idleSeconds = 0f;
                StartPlayfulBatLunge(9.5f * _scale);
                TriggerState(CatState.RightPaw, 0.58f);
            }
            else if (Interlocked.Exchange(ref _pendingLeftClick, 0) > 0 && _state != CatState.SpinAndFall)
            {
                _idleSeconds = 0f;
                StartPlayfulBatLunge(9.5f * _scale);
                TriggerState(CatState.LeftPaw, 0.55f);
            }

            // 4b. Process Keyboard Bongo Paws (never blocks Meow or Dizzy tumble)
            int keyEnter = Interlocked.Exchange(ref _pendingKeyEnter, 0);
            int keyBack = Interlocked.Exchange(ref _pendingKeyBackspace, 0);
            int keyNorm = Interlocked.Exchange(ref _pendingKeyNormal, 0);
            if ((keyEnter > 0 || keyBack > 0 || keyNorm > 0) && _state != CatState.SpinAndFall && _state != CatState.Meow)
            {
                _idleSeconds = 0f;
                _typingStrokeCount++;
                _typingCombo = Math.Min(99, _typingCombo + keyEnter + keyBack + keyNorm);
                _typingComboDecay = 1.2f;
                // Lift cat cleanly above cursor + IME candidate pill while typing (drops instantly on mouse move)
                _typingLiftTimer = 2.5f;
                if (keyEnter > 0)
                {
                    _typingHand = 2; // Both paws slam!
                    _state = CatState.Typing;
                    _stateTime = 0f;
                    _overrideDuration = 0.32f;
                }
                else if (keyBack > 0)
                {
                    _typingHand = 3; // Rapid scratch!
                    _state = CatState.Typing;
                    _stateTime = 0f;
                    _overrideDuration = 0.28f;
                }
                else
                {
                    _typingHand = (_typingHand == 0) ? 1 : 0; // Alternate left/right bongo paw!
                    _state = CatState.Typing;
                    _stateTime = 0f;
                    _overrideDuration = 0.24f;
                }
                _forceRender = true;
            }

            // 5. Living Kitten Yarn-Ball Play Physics vs Instant Lock
            Rectangle workArea = Screen.FromPoint(new Point(cur.x, cur.y)).WorkingArea;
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

            if (_followMode == FollowMode.InstantLock)
            {
                float baseOffsetX = 36f * _scale;
                float belowOffsetY = 58f * _scale;
                float aboveOffsetY = -36f * _scale;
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
            else if (liftForIme)
            {
                // While typing, hop cleanly above the IME candidate pill so keyboard Bongo Paws stay 100% visible
                float imeGoalX = Clamp(_targetX + 34f * _scale, workArea.Left + catHalfW, workArea.Right - catHalfW);
                float imeGoalY = Clamp(_targetY + imeLiftOffsetY, workArea.Top + catTop, workArea.Bottom - catBottom);
                float aIme = 1f - (float)Math.Exp(-22.0 * dt);
                _catX += (imeGoalX - _catX) * aIme;
                _catY += (imeGoalY - _catY) * aIme;
                _catVx *= 0.7f; _catVy *= 0.7f;
                _targetYawDeg = 12f;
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

                // Personal play ring around the "yarn ball" cursor (never covers click tip!)
                float playRadius = (_leftDown && _dragAccumDist > 12) ? (40f * _scale) : (52f * _scale);
                float startChaseDist = playRadius + 24f * _scale;
                float stopChaseDist = playRadius + 5f * _scale;
                float pokeBackDist = playRadius * 0.68f;

                if (distToMouse > startChaseDist) _isChasing = true;
                else if (distToMouse <= stopChaseDist) _isChasing = false;

                // Trigger cozy "circle around the mouse cursor once before sitting down" after 1.6s of calm!
                if (!_settlingCircle && !_didSettleCircle && !_isChasing
                    && _idleSeconds >= 1.6f && _overrideDuration <= 0f
                    && _state != CatState.Sleep && _state != CatState.LieDown && _state != CatState.SpinAndFall)
                {
                    _settlingCircle = true;
                    _settleTime = 0f;
                    _settleRadius = Math.Max(42f * _scale, Math.Min(64f * _scale, distToMouse));
                    _settleStartAng = (float)Math.Atan2(_catY - _targetY, _catX - _targetX);
                    // Pick a cozy resting seat beside cursor (prefer bottom-right, flip cleanly near edges)
                    float endAng = 0.92f; // ~+53 deg (bottom-right)
                    if (_targetX + _settleRadius + catHalfW > workArea.Right) endAng = 2.22f; // bottom-left
                    if (_targetY + _settleRadius + catBottom > workArea.Bottom) endAng = -endAng; // above taskbar
                    float delta = (float)Math.Atan2(Math.Sin(endAng - _settleStartAng), Math.Cos(endAng - _settleStartAng));
                    // Take the natural shortest arc to the cozy seat beside the cursor;
                    // if already nearly there, do only a tiny cute ~75-deg step-in instead of a huge full circle!
                    if (Math.Abs(delta) < 0.75f)
                    {
                        _settleSweepAng = (delta >= 0f ? 1f : -1f) * 1.15f;
                    }
                    else
                    {
                        _settleSweepAng = delta;
                    }
                    _catVx = 0f; _catVy = 0f;
                }

                if (_settlingCircle)
                {
                    // Brisk natural duration proportional to arc length (0.55s..1.05s)
                    float settleDuration = Clamp(0.45f + Math.Abs(_settleSweepAng) * 0.22f, 0.55f, 1.05f);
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

                    // Follow tangent while circling, then smoothly curve to front-facing (0 deg) in final 28% before sitting!
                    float tangYaw = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                    if (u > 0.72f)
                    {
                        float k = (u - 0.72f) / 0.28f;
                        k = k * k * (3f - 2f * k);
                        float diff0 = ((0f - tangYaw + 540f) % 360f) - 180f;
                        _targetYawDeg = tangYaw + diff0 * k;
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
                        _targetYawDeg = 0f;
                    }
                }
                else
                {
                    // Can still chase unless fast asleep & mouse hasn't pulled far away
                    bool canMove = (_state != CatState.SpinAndFall) && !((_state == CatState.Sleep || _state == CatState.LieDown) && distToMouse < startChaseDist * 1.4f);

                    if (canMove && (_isChasing || distToMouse < pokeBackDist))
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
                                maxSpeed = Math.Min(1850f, 340f + gDist * 7.2f);
                                accel = 20.0f;
                                dragRate = 16.0f;
                            }
                            else if (_followMode == FollowMode.Chase)
                            {
                                maxSpeed = Math.Min(920f, 165f + gDist * 3.0f);
                                accel = 9.0f;
                                dragRate = 10.0f;
                            }
                            else
                            {
                                maxSpeed = Math.Min(1550f, 250f + gDist * 5.4f);
                                accel = 15.0f;
                                dragRate = 13.0f;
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
                    else
                    {
                        float brake = (float)Math.Exp(-14.5 * dt);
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
                    else if (_didSettleCircle && _overrideDuration <= 0f)
                    {
                        _targetYawDeg = 0f;
                    }
                    else if (distToMouse > 12f && _state != CatState.Sleep && _state != CatState.LieDown)
                    {
                        float cursorYaw = (float)(Math.Atan2(toMouseX, toMouseY) * 180.0 / Math.PI);
                        if (cursorYaw > 125f) cursorYaw = 125f;
                        if (cursorYaw < -125f) cursorYaw = -125f;
                        _targetYawDeg = cursorYaw;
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

            // Smooth shortest-angle yaw interpolation
            float yawDiff = ((_targetYawDeg - _yawDeg + 540f) % 360f) - 180f;
            float yawBlend = 1f - (float)Math.Exp(-13.5 * dt);
            _yawDeg += yawDiff * yawBlend;
            if (_yawDeg > 180f) _yawDeg -= 360f;
            if (_yawDeg < -180f) _yawDeg += 360f;

            // Head & Eye tracking: track cursor when active/circling, look straight at the user once settled!
            float desiredLookX = 0f, desiredLookY = 0f;
            if (!_didSettleCircle || _overrideDuration > 0f)
            {
                float lookVecX = _targetX - _catX;
                float lookVecY = _targetY - _catY;
                float lookD = (float)Math.Sqrt(lookVecX * lookVecX + lookVecY * lookVecY) + 1e-4f;
                float worldCursorAngle = (float)Math.Atan2(lookVecX, lookVecY);
                float relAngle = (float)Math.Atan2(Math.Sin(worldCursorAngle - _yawDeg * Math.PI / 180.0), Math.Cos(worldCursorAngle - _yawDeg * Math.PI / 180.0));
                desiredLookX = Clamp(relAngle / 1.05f, -1f, 1f);
                desiredLookY = Clamp((lookVecY / Math.Max(45f, lookD)) * 0.85f, -1f, 1f);
            }
            float lookBlend = 1f - (float)Math.Exp(-12.0 * dt);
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

                if (systemBusy)
                {
                    _state = CatState.Loading;
                }
                else if (_leftDown && _dragAccumDist > 12)
                {
                    _state = CatState.Drag;
                }
                else if (motionMetric > 430f)
                {
                    _state = CatState.Run;
                }
                else if (_settlingCircle || motionMetric > 28f)
                {
                    _state = CatState.Walk;
                }
                else if (_idleSeconds > 12.2f)
                {
                    _state = CatState.Sleep;
                }
                else if (_idleSeconds > 10.4f)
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
                    _typingHand, _typingCombo);
                float poseAlpha = (_state == CatState.Roll || _state == CatState.Purr || _state == CatState.SpinAndFall)
                    ? 1f - (float)Math.Exp(-28.0 * dt)
                    : 1f - (float)Math.Exp(-17.0 * dt);
                _blendedPose = Pose3D.Lerp(_blendedPose, targetPose, poseAlpha);
            }

            // Adaptive timer & render throttle (apply playful click-bat lunge offset toward the cursor!)
            int winX = (int)Math.Round(_catX + _lungeDirX * _lungeAmount - CanvasPx * 0.5f);
            int winY = (int)Math.Round(_catY + _lungeDirY * _lungeAmount - CanvasPx * 0.58f);
            bool moved = (winX != _lastWinX || winY != _lastWinY);
            bool calmState = (_state == CatState.Idle || _state == CatState.Sit || _state == CatState.Sleep || _state == CatState.LieDown)
                             && !_settlingCircle
                             && _meowBubbleTimer <= 0f
                             && _overrideDuration <= 0f
                             && _typingLiftTimer <= 0f
                             && !moved
                             && _idleSeconds > 3.6f;

            int targetInterval = calmState ? 20 : 8;
            if (_tickTimer.Interval != targetInterval) _tickTimer.Interval = targetInterval;

            // Only lift Z-order during active mouse dragging so we NEVER fight with IME candidate windows while typing
            if (_leftDown && _dragAccumDist > 12)
            {
                Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0,
                    Native.SWP_NOMOVE | Native.SWP_NOSIZE | Native.SWP_NOACTIVATE);
            }

            // 8. Render & present (skip redundant frames during calm idle/sleep; keep animated custom GIFs smooth)
            double calmInterval = (_customSkin != null && _customSkin.Resolve(_state) != null && _customSkin.Resolve(_state).IsAnimated) ? 0.050 : 0.080;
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
                CatSdfRenderer.RenderToBuffer(
                    _dibBitsPtr,
                    CanvasPx, CanvasPx, CanvasPx * 4,
                    _frameGraphics,
                    CanvasPx * 0.5f, CanvasPx * 0.58f,
                    _scale,
                    _skin,
                    _blendedPose,
                    _yawDeg,
                    _showBones);
            }
            _frameGraphics.Flush();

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
            _tickTimer.Stop();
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
