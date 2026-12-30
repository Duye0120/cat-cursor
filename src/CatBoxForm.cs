using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace CatCursorApp
{
    // Two-layer 3D SDF Cat Bed system powered by CatBedSdfBaker (offline 2x2 SSAA raymarch, zero external images):
    // - CatBoxForm (Back + interactive layer): magnetic glow halo + cached 3D SDF BackLayer
    //   (contact shadow, full sculpt, deep AO recess, 3.65px die-cut white sticker border).
    //   Uses UpdateLayeredWindow alpha hit-testing so Alpha=0 pixels are 100% click-through!
    // - CatBoxFrontForm (Front visual layer): permanently WS_EX_TRANSPARENT (100% click-through),
    //   renders cached 3D SDF FrontLayer (front rim/lip ONLY; CatTree strictly clips below 2F perch),
    //   plus lightning pink paw-swipe and restrained night-lamp glow.
    // Daytime idle uses strictly 0 CPU / 0 GPU redraws.
    internal sealed class CatBoxForm : Form
    {
        private const float ElevRad = 24f * (float)Math.PI / 180f;
        private static readonly float SinElev = (float)Math.Sin(ElevRad);
        private static readonly float CosElev = (float)Math.Cos(ElevRad);

        private readonly CatBoxFrontForm _frontForm;

        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _bmp;
        private Graphics _g;

        private int _canvasW = 204;
        private int _canvasH = 132;
        private float _scale = 0.78f;
        private float _xRatio = 0.80f;
        private CatBedSkin _skin = CatBedSkin.CloudCushion;
        private bool _isDouble = false;
        private int _occupiedCount = 0;

        private int _lastWinX = int.MinValue;
        private int _lastWinY = int.MinValue;
        private float _lastDrawnScale = -1f;
        private CatBedSkin _lastDrawnSkin = (CatBedSkin)(-1);
        private bool _lastDrawnDouble = false;
        private bool _lastDrawnNightOn = false;
        private bool _dirty = true;
        private bool _clickThrough = false;

        // Cozy night-lamp state (throttled to ~12 FPS when glowing; 0 redraws during daytime)
        private float _nightWarmth = 0f;
        private float _lastDrawnNightWarmth = -1f;
        private float _nightTimeSec = 0f;
        private float _nightRedrawAccum = 0f;
        private const float NightFrameInterval = 0.085f;

        // Magnetic drop highlight & plush sink animations
        private float _magnetTarget = 0f;
        private float _magnetHighlight = 0f;
        private float _sinkAmount = 0f;

        // Wobble (~0.45s), cozy squeeze bulge (~0.75s), and paw swipe (~0.28s)
        private float _wobbleTimer = 0f;
        private float _wobbleDur = 0.45f;
        private float _wobbleAmp = 0f;
        private float _bulgeTimer = 0f;
        private float _bulgeDur = 0.75f;
        private float _pawTimer = 0f;
        private float _pawDur = 0.28f;
        private float _pawDirX = 0f;
        private float _pawDirY = -1f;
        private float _pawSide = 0f;
        private bool _pawIsDarkTabby = false;
        private bool _pawFromUpperPerch = false;

        // Drag / Click / Double-click discrimination (6px horizontal threshold, 360ms double-click)
        private bool _mouseDown = false;
        private bool _isDragging = false;
        private int _dragStartMouseX = 0;
        private int _dragStartMouseY = 0;
        private float _dragStartRatio = 0.80f;
        private Rectangle _dragWorkArea = Rectangle.Empty;
        private int _lastClickTick = 0;

        private const int WM_LBUTTONDBLCLK = 0x0203;
        private const int WM_RBUTTONUP = 0x0205;

        public Action<float> BoxDragged;
        public Action<float> BoxDragFinished;
        public Action<int, int> BoxClicked;
        public Action BoxDoubleClicked;
        public Action<int, int> BoxRightClicked;

        public CatBoxFrontForm FrontForm { get { return _frontForm; } }
        public float XRatio { get { return _xRatio; } set { _xRatio = Clamp(value, 0.04f, 0.96f); } }
        public CatBedSkin Skin { get { return _skin; } }
        public bool IsDoubleRoom { get { return _isDouble; } }
        public bool IsDragging { get { return _isDragging; } }
        public float MagnetHighlight { get { return _magnetHighlight; } }
        public bool IsAnimating
        {
            get
            {
                return _wobbleTimer > 0f || _bulgeTimer > 0f || _pawTimer > 0f
                    || Math.Abs(_magnetHighlight - _magnetTarget) > 0.005f;
            }
        }

        public int CanvasWidth { get { return _canvasW; } }
        public int CanvasHeight { get { return _canvasH; } }

        public CatBoxForm()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            ComputeCanvasSize(_skin, _isDouble, _scale, out _canvasW, out _canvasH);
            Width = _canvasW;
            Height = _canvasH;

            _frontForm = new CatBoxFrontForm(_canvasW, _canvasH);
            InitSurface(_canvasW, _canvasH);
        }

        protected override CreateParams CreateParams
        {
            get
            {
                CreateParams cp = base.CreateParams;
                cp.ExStyle |= Native.WS_EX_LAYERED | Native.WS_EX_TOPMOST | Native.WS_EX_TOOLWINDOW | Native.WS_EX_NOACTIVATE;
                if (_clickThrough) cp.ExStyle |= Native.WS_EX_TRANSPARENT;
                return cp;
            }
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            int ex = Native.GetWindowLong(Handle, Native.GWL_EXSTYLE);
            if (_clickThrough) ex |= Native.WS_EX_TRANSPARENT;
            else ex &= ~Native.WS_EX_TRANSPARENT;
            Native.SetWindowLong(Handle, Native.GWL_EXSTYLE, ex);
        }

        protected override bool ShowWithoutActivation
        {
            get { return true; }
        }

        internal static float Clamp(float v, float lo, float hi)
        {
            if (v < lo) return lo;
            if (v > hi) return hi;
            return v;
        }

        public static bool ResolveIsDouble(CatBedLayout layout, bool dualCatEnabled)
        {
            return (layout == CatBedLayout.Double) || (layout == CatBedLayout.Auto && dualCatEnabled);
        }

        public static float GetBedWidth(CatBedSkin skin, bool isDouble, float scale)
        {
            float s = Clamp(scale, 0.50f, 1.50f);
            switch (skin)
            {
                case CatBedSkin.WoodTent: return (isDouble ? 186f : 124f) * s;
                case CatBedSkin.FruitJelly: return (isDouble ? 182f : 120f) * s;
                case CatBedSkin.CatTree: return (isDouble ? 180f : 124f) * s;
                default: return (isDouble ? 196f : 126f) * s;
            }
        }

        public static float GetBedBodyHeight(CatBedSkin skin, bool isDouble, float scale)
        {
            float s = Clamp(scale, 0.50f, 1.50f);
            switch (skin)
            {
                case CatBedSkin.WoodTent: return (isDouble ? 132f : 124f) * s;
                case CatBedSkin.FruitJelly: return (isDouble ? 116f : 106f) * s;
                case CatBedSkin.CatTree: return 150f * s;
                default: return (isDouble ? 68f : 62f) * s;
            }
        }

        private static void ComputeCanvasSize(CatBedSkin skin, bool isDouble, float scale, out int cw, out int ch)
        {
            float s = Clamp(scale, 0.50f, 1.50f);
            float bs = (float)Math.Round(s * 20f) / 20f;
            switch (skin)
            {
                case CatBedSkin.WoodTent:
                    cw = Math.Max(184, (int)Math.Ceiling((isDouble ? 304f : 232f) * bs));
                    ch = Math.Max(188, (int)Math.Ceiling((isDouble ? 234f : 224f) * bs));
                    break;
                case CatBedSkin.FruitJelly:
                    cw = Math.Max(180, (int)Math.Ceiling((isDouble ? 298f : 224f) * bs));
                    ch = Math.Max(164, (int)Math.Ceiling((isDouble ? 206f : 194f) * bs));
                    break;
                case CatBedSkin.CatTree:
                    cw = Math.Max(184, (int)Math.Ceiling((isDouble ? 292f : 228f) * bs));
                    ch = Math.Max(204, (int)Math.Ceiling((isDouble ? 234f : 230f) * bs));
                    break;
                default:
                    cw = Math.Max(176, (int)Math.Ceiling((isDouble ? 308f : 224f) * bs));
                    ch = Math.Max(136, (int)Math.Ceiling((isDouble ? 168f : 158f) * bs));
                    break;
            }
        }

        public static void ComputeBoxGeometry(Rectangle workArea, float xRatio, float scale, out float centerX, out float bottomY)
        {
            float r = Clamp(xRatio, 0.04f, 0.96f);
            if (workArea.IsEmpty)
            {
                workArea = Screen.PrimaryScreen != null ? Screen.PrimaryScreen.WorkingArea : new Rectangle(0, 0, 1920, 1080);
            }
            float s = Clamp(scale, 0.50f, 1.50f);
            centerX = workArea.Left + workArea.Width * r;
            bottomY = workArea.Bottom - 2f * s;
        }

        public static void GetSlotSeat(
            int slotIndex, Rectangle workArea, float xRatio, float scale,
            CatBedSkin skin, bool isDouble, out float seatX, out float seatY)
        {
            float cx, bottomY;
            ComputeBoxGeometry(workArea, xRatio, scale, out cx, out bottomY);
            float s = Clamp(scale, 0.50f, 1.50f);
            float sBaked = s * 0.95f;

            float wx, wy, wz;
            CatBedSdfBaker.GetWorldSeat(skin, isDouble, slotIndex, out wx, out wy, out wz);
            float projY = (wy * CosElev - wz * SinElev) * sBaked;
            seatX = cx + wx * sBaked;
            // CatOverlayForm's cat foot plane is located at _catY + 32f * scale
            seatY = bottomY - projY - 32f * s;
        }

        public void GetSlotSeat(int slotIndex, out float seatX, out float seatY)
        {
            Rectangle wa = Screen.PrimaryScreen != null ? Screen.PrimaryScreen.WorkingArea : new Rectangle(0, 0, 1920, 1080);
            GetSlotSeat(slotIndex, wa, _xRatio, _scale, _skin, _isDouble, out seatX, out seatY);
        }

        public static int PickDropSlot(
            float dropX, float dropY, Rectangle workArea, float xRatio, float scale,
            CatBedSkin skin, bool isDouble, int occupiedMask)
        {
            if (!isDouble)
            {
                if ((occupiedMask & 1) != 0) return -1;
                return 0;
            }

            bool f0 = (occupiedMask & 1) == 0;
            bool f1 = (occupiedMask & 2) == 0;
            if (!f0 && !f1) return -1;
            if (f0 && !f1) return 0;
            if (!f0 && f1) return 1;

            float x0, y0, x1, y1;
            GetSlotSeat(0, workArea, xRatio, scale, skin, true, out x0, out y0);
            GetSlotSeat(1, workArea, xRatio, scale, skin, true, out x1, out y1);

            if (skin == CatBedSkin.CatTree)
            {
                float midY = (y0 + y1) * 0.5f;
                return (dropY <= midY) ? 0 : 1;
            }
            float midX = (x0 + x1) * 0.5f;
            return (dropX <= midX) ? 0 : 1;
        }

        public int PickDropSlot(float dropX, float dropY, int occupiedMask)
        {
            Rectangle wa = Screen.PrimaryScreen != null ? Screen.PrimaryScreen.WorkingArea : new Rectangle(0, 0, 1920, 1080);
            return PickDropSlot(dropX, dropY, wa, _xRatio, _scale, _skin, _isDouble, occupiedMask);
        }

        public static float GetBaseDragGuardY(Rectangle workArea, float xRatio, float scale)
        {
            float cx, bottomY;
            ComputeBoxGeometry(workArea, xRatio, scale, out cx, out bottomY);
            float s = Clamp(scale, 0.50f, 1.50f);
            return bottomY - 20f * s;
        }

        public void SetAppearance(CatBedSkin skin, bool isDouble)
        {
            if (_skin == skin && _isDouble == isDouble) return;
            _skin = skin;
            _isDouble = isDouble;
            _dirty = true;
            int targetW, targetH;
            ComputeCanvasSize(_skin, _isDouble, _scale, out targetW, out targetH);
            if (targetW != _canvasW || targetH != _canvasH)
            {
                InitSurface(targetW, targetH);
                _frontForm.ResizeSurface(targetW, targetH);
            }
        }

        public void SetMagnetHighlight(bool active)
        {
            float next = active ? 1f : 0f;
            if (Math.Abs(_magnetTarget - next) > 0.001f)
            {
                _magnetTarget = next;
            }
        }

        public void SetOccupiedCount(int count)
        {
            int c = Math.Max(0, Math.Min(2, count));
            if (_occupiedCount != c)
            {
                _occupiedCount = c;
                _dirty = true;
            }
        }

        private void ReleaseSurface()
        {
            if (_g != null) { _g.Dispose(); _g = null; }
            if (_bmp != null) { _bmp.Dispose(); _bmp = null; }
            if (_memDc != IntPtr.Zero)
            {
                if (_hOldObj != IntPtr.Zero) { Native.SelectObject(_memDc, _hOldObj); _hOldObj = IntPtr.Zero; }
                if (_hDib != IntPtr.Zero) { Native.DeleteObject(_hDib); _hDib = IntPtr.Zero; }
                Native.DeleteDC(_memDc);
                _memDc = IntPtr.Zero;
            }
            if (_screenDc != IntPtr.Zero)
            {
                Native.ReleaseDC(IntPtr.Zero, _screenDc);
                _screenDc = IntPtr.Zero;
            }
        }

        private void InitSurface(int w, int h)
        {
            ReleaseSurface();
            _canvasW = w;
            _canvasH = h;
            Width = w;
            Height = h;

            _screenDc = Native.GetDC(IntPtr.Zero);
            _memDc = Native.CreateCompatibleDC(_screenDc);

            Native.BITMAPINFO bmi = new Native.BITMAPINFO();
            bmi.bmiHeader.biSize = (uint)Marshal.SizeOf(typeof(Native.BITMAPINFOHEADER));
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;

            _hDib = Native.CreateDIBSection(_memDc, ref bmi, 0, out _dibBitsPtr, IntPtr.Zero, 0);
            _hOldObj = Native.SelectObject(_memDc, _hDib);

            _bmp = new Bitmap(w, h, w * 4, PixelFormat.Format32bppPArgb, _dibBitsPtr);
            _g = Graphics.FromImage(_bmp);
            _g.SmoothingMode = SmoothingMode.HighQuality;
            _g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            _g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            _dirty = true;
        }

        public void SetClickThrough(bool passThrough)
        {
            if (_clickThrough == passThrough || IsDisposed) return;
            _clickThrough = passThrough;
            if (passThrough)
            {
                if (Capture) Capture = false;
                _mouseDown = false;
                _isDragging = false;
                _lastClickTick = 0;
            }
            if (!IsHandleCreated) return;
            int ex = Native.GetWindowLong(Handle, Native.GWL_EXSTYLE);
            if (passThrough) ex |= Native.WS_EX_TRANSPARENT;
            else ex &= ~Native.WS_EX_TRANSPARENT;
            Native.SetWindowLong(Handle, Native.GWL_EXSTYLE, ex);
        }

        public void TriggerWobble(float strength = 1.0f, float duration = 0.45f)
        {
            _wobbleDur = Math.Max(0.18f, duration);
            _wobbleTimer = _wobbleDur;
            _wobbleAmp = Math.Max(0.2f, Math.Min(2.0f, strength));
            _dirty = true;
        }

        public void TriggerBulge(float duration = 0.72f)
        {
            _bulgeDur = Math.Max(0.28f, duration);
            _bulgeTimer = _bulgeDur;
            _wobbleDur = _bulgeDur;
            _wobbleTimer = _bulgeDur;
            _wobbleAmp = 0.75f;
            _dirty = true;
        }

        public void TriggerPawSwipe(float towardMouseX, float towardMouseY, Rectangle workArea, bool darkTabby = false, bool upperPerch = false)
        {
            float cx, bottomY;
            ComputeBoxGeometry(workArea, _xRatio, _scale, out cx, out bottomY);
            bool useUpper = (_skin == CatBedSkin.CatTree) && (!_isDouble || upperPerch);
            float sBaked = _scale * 0.95f;
            float originX = cx;
            if (_skin == CatBedSkin.CatTree && _isDouble)
            {
                originX = useUpper ? (cx + 28f * sBaked) : (cx - 28f * sBaked);
            }
            float rimY = bottomY - (useUpper ? 92f : ((_skin == CatBedSkin.CatTree) ? 46f : 32f)) * sBaked;
            float dx = towardMouseX - originX;
            float dy = towardMouseY - rimY;
            float len = (float)Math.Sqrt(dx * dx + dy * dy);
            if (len < 1f) { dx = 0f; dy = -1f; }
            else { dx /= len; dy /= len; }
            if (dy > -0.25f)
            {
                dy = -0.38f;
                len = (float)Math.Sqrt(dx * dx + dy * dy);
                if (len > 0.001f) { dx /= len; dy /= len; }
            }
            _pawDirX = dx;
            _pawDirY = dy;
            _pawSide = Clamp(dx * 0.72f, -0.72f, 0.72f);
            _pawDur = 0.28f;
            _pawTimer = _pawDur;
            _pawIsDarkTabby = darkTabby;
            _pawFromUpperPerch = useUpper;
            _dirty = true;
        }

        public void HideBoth()
        {
            if (Capture) Capture = false;
            _mouseDown = false;
            _isDragging = false;
            _lastClickTick = 0;
            _magnetTarget = 0f;
            _magnetHighlight = 0f;
            if (!IsDisposed && Visible) Hide();
            if (_frontForm != null && !_frontForm.IsDisposed && _frontForm.Visible) _frontForm.Hide();
            _lastWinX = int.MinValue;
            _lastWinY = int.MinValue;
        }

        public void AdvanceAndSync(float dt, Rectangle workArea, float xRatio, float scale, bool show, float nightWarmth = 0f)
        {
            if (IsDisposed) return;
            if (!show)
            {
                HideBoth();
                return;
            }

            if (dt < 0f) dt = 0f;
            if (dt > 0.1f) dt = 0.1f;

            _nightWarmth = Clamp(nightWarmth, 0f, 1f);
            bool nightOn = _nightWarmth > 0.35f;
            bool nightDirty = false;
            if (_nightWarmth > 0.05f)
            {
                _nightTimeSec += dt;
                _nightRedrawAccum += dt;
                if (_nightRedrawAccum >= NightFrameInterval || Math.Abs(_nightWarmth - _lastDrawnNightWarmth) > 0.02f || nightOn != _lastDrawnNightOn)
                {
                    nightDirty = true;
                    _nightRedrawAccum = 0f;
                }
            }
            else if (_lastDrawnNightWarmth > 0.01f || nightOn != _lastDrawnNightOn)
            {
                nightDirty = true;
                _nightRedrawAccum = 0f;
            }

            bool animDirty = false;
            if (_wobbleTimer > 0f)
            {
                _wobbleTimer = Math.Max(0f, _wobbleTimer - dt);
                animDirty = true;
            }
            if (_bulgeTimer > 0f)
            {
                _bulgeTimer = Math.Max(0f, _bulgeTimer - dt);
                animDirty = true;
            }
            if (_pawTimer > 0f)
            {
                _pawTimer = Math.Max(0f, _pawTimer - dt);
                animDirty = true;
            }

            float magDiff = _magnetTarget - _magnetHighlight;
            if (Math.Abs(magDiff) > 0.004f)
            {
                float step = Math.Min(1f, dt * 10.5f);
                _magnetHighlight = Clamp(_magnetHighlight + magDiff * step, 0f, 1f);
                if (Math.Abs(_magnetTarget - _magnetHighlight) <= 0.004f) _magnetHighlight = _magnetTarget;
                animDirty = true;
            }

            float sinkTarget = (_occupiedCount > 0) ? Math.Min(1f, 0.72f + 0.28f * (_occupiedCount - 1)) : 0f;
            float sinkDiff = sinkTarget - _sinkAmount;
            if (Math.Abs(sinkDiff) > 0.005f)
            {
                _sinkAmount = Clamp(_sinkAmount + sinkDiff * Math.Min(1f, dt * 9f), 0f, 1f);
                if (Math.Abs(sinkTarget - _sinkAmount) <= 0.005f) _sinkAmount = sinkTarget;
                animDirty = true;
            }

            float nextScale = Clamp(scale, 0.50f, 1.50f);
            int targetW, targetH;
            ComputeCanvasSize(_skin, _isDouble, nextScale, out targetW, out targetH);
            bool sizeChanged = (targetW != _canvasW || targetH != _canvasH);
            if (Math.Abs(nextScale - _scale) > 0.005f || sizeChanged)
            {
                _scale = nextScale;
                if (sizeChanged)
                {
                    InitSurface(targetW, targetH);
                    _frontForm.ResizeSurface(targetW, targetH);
                }
                _dirty = true;
            }

            _xRatio = Clamp(xRatio, 0.04f, 0.96f);
            float centerX, bottomY;
            ComputeBoxGeometry(workArea, _xRatio, _scale, out centerX, out bottomY);

            int winX = (int)Math.Round(centerX - _canvasW * 0.5f);
            int winY = (int)Math.Round(bottomY - _canvasH + 28f * _scale);

            bool lookChanged = (_lastDrawnSkin != _skin || _lastDrawnDouble != _isDouble || Math.Abs(_lastDrawnScale - _scale) > 0.005f);
            bool needRedraw = _dirty || animDirty || nightDirty || lookChanged || !Visible || !_frontForm.Visible;
            bool needMove = (winX != _lastWinX || winY != _lastWinY);

            // Strictly 0 redraws when stationary in daytime!
            if (!needRedraw && !needMove) return;

            float wobbleX, bulgeX, bulgeY, pawExtend;
            EvaluateAnimOffsets(out wobbleX, out bulgeX, out bulgeY, out pawExtend);

            float magScale = 1f + 0.05f * _magnetHighlight;
            float sinkSquashY = 1f - _sinkAmount * 0.032f;
            float sinkSpreadX = 1f + _sinkAmount * 0.018f;
            float effSx = (1f + bulgeX) * magScale * sinkSpreadX;
            float effSy = (1f + bulgeY) * magScale * sinkSquashY;

            if (needRedraw)
            {
                BakedCatBed baked = CatBedSdfBaker.GetOrBake(_skin, _isDouble, _canvasW, _canvasH, _scale, _nightWarmth);
                DrawBackFrame(baked, wobbleX, effSx, effSy);
                _frontForm.DrawFrontFrame(
                    baked, _skin, _isDouble, _scale, wobbleX, effSx, effSy,
                    pawExtend, _pawDirX, _pawDirY, _pawSide, _pawIsDarkTabby, _pawFromUpperPerch,
                    _nightWarmth, _nightTimeSec);
                _lastDrawnScale = _scale;
                _lastDrawnSkin = _skin;
                _lastDrawnDouble = _isDouble;
                _lastDrawnNightWarmth = _nightWarmth;
                _lastDrawnNightOn = nightOn;
                _dirty = false;
                PresentLayered(winX, winY);
                _frontForm.PresentAt(winX, winY);
            }
            else if (needMove)
            {
                MoveOnly(Handle, winX, winY);
                if (_frontForm.IsHandleCreated) MoveOnly(_frontForm.Handle, winX, winY);
            }

            _lastWinX = winX;
            _lastWinY = winY;
        }

        // Headless test helper: renders both layers offscreen using the baked 3D SDF sculpts.
        internal void RenderOffscreenForProbe(float dt, float nightWarmth = 0f, float magnetHighlight = 0f)
        {
            if (IsDisposed) return;
            if (_wobbleTimer > 0f) _wobbleTimer = Math.Max(0f, _wobbleTimer - dt);
            if (_bulgeTimer > 0f) _bulgeTimer = Math.Max(0f, _bulgeTimer - dt);
            if (_pawTimer > 0f) _pawTimer = Math.Max(0f, _pawTimer - dt);
            _nightWarmth = Clamp(nightWarmth, 0f, 1f);
            _magnetHighlight = Clamp(magnetHighlight, 0f, 1f);
            _magnetTarget = _magnetHighlight;
            _nightTimeSec += Math.Max(0f, dt);
            float wobbleX, bulgeX, bulgeY, pawExtend;
            EvaluateAnimOffsets(out wobbleX, out bulgeX, out bulgeY, out pawExtend);
            float magScale = 1f + 0.05f * _magnetHighlight;
            BakedCatBed baked = CatBedSdfBaker.GetOrBake(_skin, _isDouble, _canvasW, _canvasH, _scale, _nightWarmth);
            DrawBackFrame(baked, wobbleX, (1f + bulgeX) * magScale, (1f + bulgeY) * magScale);
            _frontForm.DrawFrontFrame(
                baked, _skin, _isDouble, _scale, wobbleX, (1f + bulgeX) * magScale, (1f + bulgeY) * magScale,
                pawExtend, _pawDirX, _pawDirY, _pawSide, _pawIsDarkTabby, _pawFromUpperPerch,
                _nightWarmth, _nightTimeSec);
        }

        // Shared 3D SDF baked thumbnail preview used by SettingsForm skin cards.
        public static void DrawBedPreview(Graphics g, RectangleF bounds, CatBedSkin skin, bool isDouble, float nightWarmth = 0f)
        {
            if (g == null || bounds.Width < 12f || bounds.Height < 12f) return;
            int pw = Math.Max(36, (int)Math.Ceiling(bounds.Width));
            int ph = Math.Max(32, (int)Math.Ceiling(bounds.Height));
            Bitmap thumb = CatBedSdfBaker.GetOrBakePreview(skin, isDouble, pw, ph, nightWarmth);
            if (thumb != null)
            {
                GraphicsState st = g.Save();
                try
                {
                    g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                    g.DrawImage(thumb, bounds);
                }
                finally
                {
                    g.Restore(st);
                }
            }
        }

        private void EvaluateAnimOffsets(out float wobbleX, out float bulgeX, out float bulgeY, out float pawExtend)
        {
            wobbleX = 0f;
            bulgeX = 0f;
            bulgeY = 0f;
            pawExtend = 0f;

            if (_wobbleTimer > 0f && _wobbleDur > 0f)
            {
                float p = 1f - (_wobbleTimer / _wobbleDur);
                float env = (1f - p) * (1f - p);
                wobbleX = (float)Math.Sin(p * Math.PI * 5.0) * 5.0f * _scale * _wobbleAmp * env;
            }
            if (_bulgeTimer > 0f && _bulgeDur > 0f)
            {
                float p = 1f - (_bulgeTimer / _bulgeDur);
                float env = (float)Math.Sin(p * Math.PI);
                float pulse = 0.55f + 0.45f * (float)Math.Sin(p * Math.PI * 6.0);
                bulgeX = 0.085f * env * pulse;
                bulgeY = -0.042f * env * pulse;
            }
            if (_pawTimer > 0f && _pawDur > 0f)
            {
                float u = 1f - (_pawTimer / _pawDur);
                if (u < 0.38f)
                {
                    float t = u / 0.38f;
                    pawExtend = 1f - (1f - t) * (1f - t);
                }
                else
                {
                    float t = (u - 0.38f) / 0.62f;
                    pawExtend = Math.Max(0f, 1f - t * t);
                }
            }
        }

        private void DrawBackFrame(BakedCatBed baked, float wobbleX, float sx, float sy)
        {
            if (_g == null || baked == null || baked.BackLayer == null) return;
            Graphics g = _g;
            g.Clear(Color.Transparent);

            float s = _scale;
            float baseCx = _canvasW * 0.5f + wobbleX;
            float baseBottom = _canvasH - 28f * s;

            GraphicsState st = g.Save();
            try
            {
                g.TranslateTransform(baseCx, baseBottom);
                g.ScaleTransform(sx, sy);

                if (_magnetHighlight > 0.01f)
                {
                    float bedW = GetBedWidth(_skin, _isDouble, 1f) * s;
                    float bedH = GetBedBodyHeight(_skin, _isDouble, 1f) * s;
                    DrawMagnetHalo(g, bedW, bedH, s, _magnetHighlight);
                }

                g.DrawImageUnscaled(baked.BackLayer, -(int)Math.Round(_canvasW * 0.5f), -(int)Math.Round(baked.BottomY));
            }
            finally
            {
                g.Restore(st);
            }
        }

        private static void DrawMagnetHalo(Graphics g, float bedW, float bedH, float s, float magnet)
        {
            if (magnet <= 0.01f) return;
            float m = Clamp(magnet, 0f, 1f);
            float haloW = bedW + 38f * s;
            float haloH = bedH + 30f * s;
            float topY = -bedH - 14f * s;

            using (GraphicsPath hp = new GraphicsPath())
            {
                hp.AddEllipse(-haloW * 0.5f, topY, haloW, haloH);
                using (PathGradientBrush pgb = new PathGradientBrush(hp))
                {
                    pgb.CenterPoint = new PointF(0f, topY + haloH * 0.58f);
                    pgb.CenterColor = Color.FromArgb((int)(108f * m), 255, 212, 134);
                    pgb.SurroundColors = new Color[] { Color.FromArgb(0, 255, 196, 108) };
                    g.FillPath(pgb, hp);
                }
            }
        }

        internal static void DrawMiniNightLamp(Graphics g, float s, float baseX, float baseY, float warmth, float timeSec)
        {
            float w = Clamp(warmth, 0f, 1f);
            float breath = 0.88f + 0.12f * (float)Math.Sin(timeSec * 1.9f);
            float bulbCx = baseX;
            float bulbCy = baseY - 11.5f * s;

            float haloR = 24f * s * (0.94f + 0.06f * breath);
            using (GraphicsPath haloP = new GraphicsPath())
            {
                haloP.AddEllipse(bulbCx - haloR, bulbCy - haloR, haloR * 2f, haloR * 2f);
                using (PathGradientBrush pgb = new PathGradientBrush(haloP))
                {
                    pgb.CenterPoint = new PointF(bulbCx, bulbCy);
                    pgb.CenterColor = Color.FromArgb((int)(92f * w * breath), 255, 208, 130);
                    pgb.SurroundColors = new Color[] { Color.FromArgb(0, 255, 186, 98) };
                    g.FillPath(pgb, haloP);
                }
            }

            using (SolidBrush floorGlow = new SolidBrush(Color.FromArgb((int)(46f * w * breath), 255, 208, 132)))
            {
                g.FillEllipse(floorGlow, baseX - 11f * s, baseY - 2.2f * s, 22f * s, 4.8f * s);
            }

            float baseW = 11.5f * s;
            float baseH = 5.2f * s;
            using (GraphicsPath bp = CatIconGenerator.CreateRoundedRect(baseX - baseW * 0.5f, baseY - baseH, baseW, baseH, 2.2f * s))
            using (SolidBrush baseB = new SolidBrush(Color.FromArgb((int)(242f * w), 146, 108, 76)))
            using (Pen basePen = new Pen(Color.FromArgb((int)(242f * w), 98, 70, 48), Math.Max(0.8f, 1.0f * s)))
            {
                g.FillPath(baseB, bp);
                g.DrawPath(basePen, bp);
            }

            float br = 5.2f * s;
            using (SolidBrush bulbGlow = new SolidBrush(Color.FromArgb((int)(248f * w), 255, 240, 206)))
            using (Pen bulbPen = new Pen(Color.FromArgb((int)(180f * w), 224, 174, 106), Math.Max(0.8f, 0.9f * s)))
            {
                g.FillEllipse(bulbGlow, bulbCx - br, bulbCy - br, br * 2f, br * 2f);
                g.DrawEllipse(bulbPen, bulbCx - br, bulbCy - br, br * 2f, br * 2f);
            }
            using (SolidBrush spec = new SolidBrush(Color.FromArgb((int)(235f * w), 255, 255, 244)))
            {
                g.FillEllipse(spec, bulbCx - br * 0.52f, bulbCy - br * 0.56f, br * 0.48f, br * 0.36f);
            }
        }

        private void PresentLayered(int winX, int winY)
        {
            if (IsDisposed) return;
            if (!IsHandleCreated) CreateHandle();
            if (!Visible) Show();
            Native.POINT dstPt = new Native.POINT { x = winX, y = winY };
            Native.POINT srcPt = new Native.POINT { x = 0, y = 0 };
            Native.SIZE sz = new Native.SIZE { cx = _canvasW, cy = _canvasH };
            Native.BLENDFUNCTION bf = new Native.BLENDFUNCTION
            {
                BlendOp = Native.AC_SRC_OVER,
                BlendFlags = 0,
                SourceConstantAlpha = 255,
                AlphaFormat = Native.AC_SRC_ALPHA
            };
            Native.UpdateLayeredWindow(Handle, _screenDc, ref dstPt, ref sz, _memDc, ref srcPt, 0, ref bf, Native.ULW_ALPHA);
        }

        private static void MoveOnly(IntPtr hwnd, int winX, int winY)
        {
            Native.SetWindowPos(hwnd, IntPtr.Zero, winX, winY, 0, 0,
                Native.SWP_NOSIZE | Native.SWP_NOZORDER | Native.SWP_NOACTIVATE);
        }

        protected override void WndProc(ref Message m)
        {
            if (m.Msg == Native.WM_MOUSEACTIVATE)
            {
                m.Result = (IntPtr)Native.MA_NOACTIVATE;
                return;
            }
            if (m.Msg == WM_LBUTTONDBLCLK && !_clickThrough)
            {
                _mouseDown = false;
                _isDragging = false;
                _lastClickTick = 0;
                if (Capture) Capture = false;
                Action dbl = BoxDoubleClicked;
                if (dbl != null) dbl();
                return;
            }
            if (m.Msg == WM_RBUTTONUP && !_clickThrough)
            {
                _mouseDown = false;
                _isDragging = false;
                if (Capture) Capture = false;
                Point rp = Cursor.Position;
                Action<int, int> rc = BoxRightClicked;
                if (rc != null) rc(rp.X, rp.Y);
                return;
            }
            base.WndProc(ref m);
        }

        protected override void OnMouseDown(MouseEventArgs e)
        {
            base.OnMouseDown(e);
            if (e.Button != MouseButtons.Left || _clickThrough) return;
            _mouseDown = true;
            _isDragging = false;
            _dragStartMouseX = Cursor.Position.X;
            _dragStartMouseY = Cursor.Position.Y;
            _dragStartRatio = _xRatio;
            _dragWorkArea = Screen.PrimaryScreen != null ? Screen.PrimaryScreen.WorkingArea : new Rectangle(0, 0, 1920, 1080);
            Capture = true;
        }

        protected override void OnMouseMove(MouseEventArgs e)
        {
            base.OnMouseMove(e);
            if (!_mouseDown) return;
            int dx = Cursor.Position.X - _dragStartMouseX;
            if (!_isDragging && Math.Abs(dx) > 6)
            {
                _isDragging = true;
            }
            if (_isDragging && _dragWorkArea.Width > 0)
            {
                float nextRatio = Clamp(_dragStartRatio + dx / (float)_dragWorkArea.Width, 0.04f, 0.96f);
                _xRatio = nextRatio;
                Action<float> cb = BoxDragged;
                if (cb != null) cb(nextRatio);
            }
        }

        protected override void OnMouseUp(MouseEventArgs e)
        {
            base.OnMouseUp(e);
            if (e.Button != MouseButtons.Left) return;
            bool wasDragging = _isDragging;
            bool wasDown = _mouseDown;
            _mouseDown = false;
            _isDragging = false;
            if (Capture) Capture = false;
            if (!wasDown) return;

            if (wasDragging)
            {
                _lastClickTick = 0;
                Action<float> cb = BoxDragFinished;
                if (cb != null) cb(_xRatio);
            }
            else
            {
                int now = Environment.TickCount;
                uint diff = unchecked((uint)(now - _lastClickTick));
                if (_lastClickTick != 0 && diff <= 360u)
                {
                    _lastClickTick = 0;
                    Action dbl = BoxDoubleClicked;
                    if (dbl != null) dbl();
                }
                else
                {
                    _lastClickTick = now;
                    Point p = Cursor.Position;
                    Action<int, int> clk = BoxClicked;
                    if (clk != null) clk(p.X, p.Y);
                }
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (_frontForm != null && !_frontForm.IsDisposed)
                {
                    _frontForm.Dispose();
                }
            }
            ReleaseSurface();
            base.Dispose(disposing);
        }
    }

    // Permanently click-through front rim / cave lip from 3D SDF bake + lightning pink paw-swipe + night lamp.
    internal sealed class CatBoxFrontForm : Form
    {
        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _bmp;
        private Graphics _g;
        private int _canvasW;
        private int _canvasH;

        public CatBoxFrontForm(int w, int h)
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            InitSurface(w, h);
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

        private void ReleaseSurface()
        {
            if (_g != null) { _g.Dispose(); _g = null; }
            if (_bmp != null) { _bmp.Dispose(); _bmp = null; }
            if (_memDc != IntPtr.Zero)
            {
                if (_hOldObj != IntPtr.Zero) { Native.SelectObject(_memDc, _hOldObj); _hOldObj = IntPtr.Zero; }
                if (_hDib != IntPtr.Zero) { Native.DeleteObject(_hDib); _hDib = IntPtr.Zero; }
                Native.DeleteDC(_memDc);
                _memDc = IntPtr.Zero;
            }
            if (_screenDc != IntPtr.Zero)
            {
                Native.ReleaseDC(IntPtr.Zero, _screenDc);
                _screenDc = IntPtr.Zero;
            }
        }

        private void InitSurface(int w, int h)
        {
            ReleaseSurface();
            _canvasW = w;
            _canvasH = h;
            Width = w;
            Height = h;

            _screenDc = Native.GetDC(IntPtr.Zero);
            _memDc = Native.CreateCompatibleDC(_screenDc);

            Native.BITMAPINFO bmi = new Native.BITMAPINFO();
            bmi.bmiHeader.biSize = (uint)Marshal.SizeOf(typeof(Native.BITMAPINFOHEADER));
            bmi.bmiHeader.biWidth = w;
            bmi.bmiHeader.biHeight = -h;
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;

            _hDib = Native.CreateDIBSection(_memDc, ref bmi, 0, out _dibBitsPtr, IntPtr.Zero, 0);
            _hOldObj = Native.SelectObject(_memDc, _hDib);

            _bmp = new Bitmap(w, h, w * 4, PixelFormat.Format32bppPArgb, _dibBitsPtr);
            _g = Graphics.FromImage(_bmp);
            _g.SmoothingMode = SmoothingMode.HighQuality;
            _g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            _g.InterpolationMode = InterpolationMode.HighQualityBicubic;
        }

        public void ResizeSurface(int w, int h)
        {
            if (IsDisposed) return;
            InitSurface(w, h);
        }

        public void PresentAt(int winX, int winY)
        {
            if (IsDisposed) return;
            if (!IsHandleCreated) CreateHandle();
            if (!Visible) Show();

            Native.POINT dstPt = new Native.POINT { x = winX, y = winY };
            Native.POINT srcPt = new Native.POINT { x = 0, y = 0 };
            Native.SIZE sz = new Native.SIZE { cx = _canvasW, cy = _canvasH };
            Native.BLENDFUNCTION bf = new Native.BLENDFUNCTION
            {
                BlendOp = Native.AC_SRC_OVER,
                BlendFlags = 0,
                SourceConstantAlpha = 255,
                AlphaFormat = Native.AC_SRC_ALPHA
            };
            Native.UpdateLayeredWindow(Handle, _screenDc, ref dstPt, ref sz, _memDc, ref srcPt, 0, ref bf, Native.ULW_ALPHA);
        }

        public void DrawFrontFrame(
            BakedCatBed baked, CatBedSkin skin, bool isDouble, float scale,
            float wobbleX, float sx, float sy,
            float pawExtend, float pawDirX, float pawDirY, float pawSide, bool darkTabby, bool upperPerch,
            float nightWarmth = 0f, float nightTimeSec = 0f)
        {
            if (_g == null) return;
            Graphics g = _g;
            g.Clear(Color.Transparent);

            float s = scale;
            float sBaked = s * 0.95f;
            float baseCx = _canvasW * 0.5f + wobbleX;
            float baseBottom = _canvasH - 28f * s;
            float bedW = CatBoxForm.GetBedWidth(skin, isDouble, s);

            GraphicsState st = g.Save();
            try
            {
                g.TranslateTransform(baseCx, baseBottom);
                g.ScaleTransform(sx, sy);

                // Quick pink paw-swipe peeking out from the 3D rim/cave
                if (pawExtend > 0.02f)
                {
                    float pawX, pawY;
                    if (skin == CatBedSkin.CatTree && (!isDouble || upperPerch))
                    {
                        pawX = (isDouble ? 28f * sBaked : 0f) + pawSide * 20f * sBaked;
                        pawY = -92f * sBaked;
                    }
                    else if (skin == CatBedSkin.CatTree)
                    {
                        pawX = (isDouble ? -28f * sBaked : 0f) + pawSide * 16f * sBaked;
                        pawY = -30f * sBaked;
                    }
                    else
                    {
                        pawX = pawSide * bedW * 0.22f;
                        pawY = -20f * sBaked;
                    }
                    DrawPawSwipe(g, s, pawX, pawY, pawDirX, pawDirY, pawExtend, darkTabby);
                }

                if (baked != null && baked.FrontLayer != null)
                {
                    g.DrawImageUnscaled(baked.FrontLayer, -(int)Math.Round(_canvasW * 0.5f), -(int)Math.Round(baked.BottomY));
                }
            }
            finally
            {
                g.Restore(st);
            }

            // Side mini night-lamp drawn in unscaled coordinates (WoodTent already radiates soft warm amber inside its 3D cave!)
            if (nightWarmth > 0.05f && skin != CatBedSkin.WoodTent)
            {
                CatBoxForm.DrawMiniNightLamp(g, s, _canvasW * 0.5f + bedW * 0.5f + 16f * s, baseBottom, nightWarmth, nightTimeSec);
            }
        }

        private static void DrawPawSwipe(Graphics g, float s, float baseX, float baseY, float dirX, float dirY, float extend, bool darkTabby)
        {
            float dist = 34f * s * extend;
            float tipX = baseX + dirX * dist;
            float tipY = baseY + dirY * dist;
            float angDeg = (float)(Math.Atan2(dirY, dirX) * 180.0 / Math.PI) + 90f;

            Color furMain = darkTabby ? Color.FromArgb(255, 86, 86, 94) : Color.FromArgb(255, 248, 238, 222);
            Color furTip = darkTabby ? Color.FromArgb(255, 62, 62, 68) : Color.FromArgb(255, 114, 86, 68);
            Color rimCol = darkTabby ? Color.FromArgb(255, 36, 36, 42) : Color.FromArgb(255, 82, 58, 44);

            GraphicsState st = g.Save();
            try
            {
                g.TranslateTransform(tipX, tipY);
                g.RotateTransform(angDeg);

                float pw = 16f * s;
                float ph = 24f * s * (0.65f + 0.35f * extend);
                using (GraphicsPath arm = CatIconGenerator.CreateRoundedRect(-pw * 0.5f, -pw * 0.45f, pw, ph + pw * 0.5f, pw * 0.48f))
                using (LinearGradientBrush furBr = new LinearGradientBrush(
                    new RectangleF(-pw * 0.5f, -pw * 0.45f, pw, ph + pw * 0.5f),
                    furTip, furMain, LinearGradientMode.Vertical))
                using (Pen outline = new Pen(rimCol, Math.Max(1.0f, 1.35f * s)))
                {
                    g.FillPath(furBr, arm);
                    g.DrawPath(outline, arm);
                }

                using (SolidBrush pad = new SolidBrush(Color.FromArgb(245, 244, 162, 174)))
                {
                    g.FillEllipse(pad, -4.0f * s, -2.5f * s, 8.0f * s, 5.6f * s);
                    g.FillEllipse(pad, -5.8f * s, -6.2f * s, 3.2f * s, 3.2f * s);
                    g.FillEllipse(pad, -1.6f * s, -7.2f * s, 3.2f * s, 3.2f * s);
                    g.FillEllipse(pad, 2.6f * s, -6.2f * s, 3.2f * s, 3.2f * s);
                }
            }
            finally
            {
                g.Restore(st);
            }
        }

        protected override void Dispose(bool disposing)
        {
            ReleaseSurface();
            base.Dispose(disposing);
        }
    }
}
