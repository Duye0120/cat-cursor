using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace CatCursorApp
{
    // Ultra-light 100% click-through micro-weather particle overlay (Rain / Snow / Firefly).
    // Performance redlines:
    // - Covers primary monitor work area, strictly throttled to ~30fps (0.033s)
    // - Dirty-rectangle partial clearing directly on top-down 32bpp DIB bits (NEVER full-screen Graphics.Clear!)
    // - Rain streaks: 18 max; hits SharedSnapshot.CopyCollidableRects (zero IPC) with 0.25s mini splash arcs
    // - Snowflakes: 14 max; ring pool of 12 delicate plum-blossom paw prints fading over 3.0s
    // - Fireflies: 3 max warm-yellow breathing lanterns drifting gently in lower work-area corners
    // - Hidden/off/paused/fullscreen: 0% CPU / 0 redraws
    internal sealed class WeatherOverlayForm : Form
    {
        public const int MaxRainDrops = 18;
        public const int MaxSplashes = 16;
        public const int MaxSnowFlakes = 14;
        public const int MaxPawPrints = 12;
        public const int MaxFireflies = 3;
        private const float TargetFrameInterval = 0.033f;

        private struct RainDrop
        {
            public float X, Y;
            public float Vx, Vy;
            public float Len;
            public float Alpha;
        }

        private struct Splash
        {
            public bool Alive;
            public float X, Y;
            public float Life;
        }

        private struct SnowFlake
        {
            public float X, Y;
            public float Vy;
            public float Radius;
            public float DriftPhase;
            public float Alpha;
        }

        private struct PawPrint
        {
            public bool Alive;
            public float X, Y; // screen coordinates
            public float Scale;
            public float RotDeg;
            public float Life;
        }

        private struct Firefly
        {
            public float AnchorX, AnchorY;
            public float X, Y;
            public float Phase;
            public float Speed;
            public float Radius;
        }

        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _bmp;
        private Graphics _g;
        private int _w = 0;
        private int _h = 0;
        private Rectangle _workArea = Rectangle.Empty;

        private string _mode = "off";
        private bool _initializedParticles = false;
        private float _frameAccum = 0f;
        private float _clockSec = 0f;
        private uint _rngState = 0x5A3C91u;
        private int _pawWriteIdx = 0;

        private readonly RainDrop[] _rain = new RainDrop[MaxRainDrops];
        private readonly Splash[] _splashes = new Splash[MaxSplashes];
        private readonly SnowFlake[] _snow = new SnowFlakesArrayHelper().Alloc(MaxSnowFlakes);
        private readonly PawPrint[] _paws = new PawPrint[MaxPawPrints];
        private readonly Firefly[] _fireflies = new Firefly[MaxFireflies];
        private readonly List<Rectangle> _prevDirtyRects = new List<Rectangle>(96);
        private readonly List<Rectangle> _curDirtyRects = new List<Rectangle>(96);
        private readonly List<Native.RECT> _windowRectCache = new List<Native.RECT>(32);

        private struct SnowFlakesArrayHelper
        {
            public SnowFlake[] Alloc(int n) { return new SnowFlake[n]; }
        }

        public string ActiveMode { get { return _mode; } }
        public int LastDirtyRectCount { get { return _prevDirtyRects.Count; } }

        public WeatherOverlayForm()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Width = 100;
            Height = 100;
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

        private float Rand01()
        {
            _rngState = unchecked(_rngState * 1664525u + 1013904223u);
            return ((_rngState >> 8) & 0xFFFFFFu) / 16777216f;
        }

        private void EnsureSurface(Rectangle wa)
        {
            if (wa.Width < 16 || wa.Height < 16) return;
            if (_w == wa.Width && _h == wa.Height && _workArea == wa && _bmp != null && _g != null && _memDc != IntPtr.Zero) return;

            ReleaseSurface();

            _workArea = wa;
            _w = wa.Width;
            _h = wa.Height;
            Bounds = wa;

            _screenDc = Native.GetDC(IntPtr.Zero);
            _memDc = Native.CreateCompatibleDC(_screenDc);

            Native.BITMAPINFO bmi = new Native.BITMAPINFO();
            bmi.bmiHeader.biSize = (uint)Marshal.SizeOf(typeof(Native.BITMAPINFOHEADER));
            bmi.bmiHeader.biWidth = _w;
            bmi.bmiHeader.biHeight = -_h; // top-down DIB
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;

            _hDib = Native.CreateDIBSection(_memDc, ref bmi, 0, out _dibBitsPtr, IntPtr.Zero, 0);
            _hOldObj = Native.SelectObject(_memDc, _hDib);

            _bmp = new Bitmap(_w, _h, _w * 4, PixelFormat.Format32bppPArgb, _dibBitsPtr);
            _g = Graphics.FromImage(_bmp);
            _g.SmoothingMode = SmoothingMode.AntiAlias;
            _g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            _prevDirtyRects.Clear();
            _curDirtyRects.Clear();
            _initializedParticles = false;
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
            _dibBitsPtr = IntPtr.Zero;
            _w = 0;
            _h = 0;
            _prevDirtyRects.Clear();
            _curDirtyRects.Clear();
            _initializedParticles = false;
        }

        private void InitParticlesForMode(string mode)
        {
            _initializedParticles = true;
            for (int i = 0; i < MaxSplashes; i++) _splashes[i].Alive = false;
            for (int i = 0; i < MaxPawPrints; i++) _paws[i].Alive = false;
            _pawWriteIdx = 0;

            float fw = Math.Max(200f, _w);
            float fh = Math.Max(200f, _h);

            if (mode == "rain")
            {
                for (int i = 0; i < MaxRainDrops; i++)
                {
                    ResetRainDrop(i, Rand01() * fh);
                }
            }
            else if (mode == "snow")
            {
                for (int i = 0; i < MaxSnowFlakes; i++)
                {
                    _snow[i].X = Rand01() * fw;
                    _snow[i].Y = Rand01() * fh;
                    _snow[i].Vy = 28f + Rand01() * 24f;
                    _snow[i].Radius = 2.0f + Rand01() * 2.4f;
                    _snow[i].DriftPhase = Rand01() * 6.283f;
                    _snow[i].Alpha = 0.48f + Rand01() * 0.34f;
                }
            }
            else if (mode == "firefly")
            {
                // Keep 3 gentle fireflies tucked gracefully in lower left / center-right / right corners
                float[] ax = new float[] { fw * 0.16f, fw * 0.72f, fw * 0.87f };
                float[] ay = new float[] { fh * 0.76f, fh * 0.82f, fh * 0.68f };
                for (int i = 0; i < MaxFireflies; i++)
                {
                    _fireflies[i].AnchorX = ax[i];
                    _fireflies[i].AnchorY = ay[i];
                    _fireflies[i].X = ax[i];
                    _fireflies[i].Y = ay[i];
                    _fireflies[i].Phase = i * 2.15f + Rand01() * 0.8f;
                    _fireflies[i].Speed = 0.55f + Rand01() * 0.35f;
                    _fireflies[i].Radius = 3.0f + Rand01() * 1.4f;
                }
            }
        }

        private void ResetRainDrop(int idx, float startY)
        {
            _rain[idx].X = Rand01() * Math.Max(200f, _w);
            _rain[idx].Y = startY;
            _rain[idx].Vx = -42f - Rand01() * 22f;
            _rain[idx].Vy = 390f + Rand01() * 160f;
            _rain[idx].Len = 14f + Rand01() * 10f;
            _rain[idx].Alpha = 0.28f + Rand01() * 0.24f;
        }

        private void SpawnSplash(float localX, float localY)
        {
            for (int i = 0; i < MaxSplashes; i++)
            {
                if (!_splashes[i].Alive)
                {
                    _splashes[i].Alive = true;
                    _splashes[i].X = localX;
                    _splashes[i].Y = localY;
                    _splashes[i].Life = 0f;
                    return;
                }
            }
        }

        public void AddPawPrint(float screenX, float screenY, float scale)
        {
            if (_mode != "snow" || _w <= 0 || _h <= 0) return;
            float lx = screenX - _workArea.Left;
            float ly = screenY - _workArea.Top;
            if (lx < 4f || ly < 4f || lx > _w - 4f || ly > _h - 4f) return;

            PawPrint pp = new PawPrint();
            pp.Alive = true;
            pp.X = lx;
            pp.Y = ly;
            pp.Scale = Math.Max(0.55f, Math.Min(1.5f, scale));
            pp.RotDeg = (Rand01() - 0.5f) * 32f;
            pp.Life = 0f;
            _paws[_pawWriteIdx] = pp;
            _pawWriteIdx = (_pawWriteIdx + 1) % MaxPawPrints;
        }

        public bool TryGetNearestFirefly(float screenX, float screenY, float maxDist, out float outX, out float outY)
        {
            outX = 0f;
            outY = 0f;
            if (_mode != "firefly" || !_initializedParticles) return false;

            float bestD2 = maxDist * maxDist;
            bool found = false;
            for (int i = 0; i < MaxFireflies; i++)
            {
                float fx = _workArea.Left + _fireflies[i].X;
                float fy = _workArea.Top + _fireflies[i].Y;
                float dx = fx - screenX;
                float dy = fy - screenY;
                float d2 = dx * dx + dy * dy;
                if (d2 < bestD2)
                {
                    bestD2 = d2;
                    outX = fx;
                    outY = fy;
                    found = true;
                }
            }
            return found;
        }

        public void HideImmediate()
        {
            _mode = "off";
            _frameAccum = 0f;
            if (_dibBitsPtr != IntPtr.Zero && _prevDirtyRects.Count > 0)
            {
                ClearDirtyRectsOnly();
            }
            _prevDirtyRects.Clear();
            _curDirtyRects.Clear();
            if (!IsDisposed && Visible) Hide();
        }

        // Advances weather simulation and renders strictly at ~30fps using dirty-rect DIB clearing.
        public void Advance(float dt, string effectiveMode, Rectangle workArea, WindowZOrderSnapshot snapshot, IntPtr ignore1, IntPtr ignore2, IntPtr ignore3, bool present)
        {
            if (IsDisposed) return;
            if (string.IsNullOrEmpty(effectiveMode) || effectiveMode == "off")
            {
                if (_mode != "off" || Visible) HideImmediate();
                return;
            }

            if (workArea.IsEmpty || workArea.Width < 16 || workArea.Height < 16)
            {
                HideImmediate();
                return;
            }

            bool modeChanged = !string.Equals(_mode, effectiveMode, StringComparison.Ordinal);
            bool sizeChanged = (_workArea != workArea || _bmp == null);
            if (sizeChanged)
            {
                EnsureSurface(workArea);
            }
            if (modeChanged || !_initializedParticles)
            {
                if (_dibBitsPtr != IntPtr.Zero && _prevDirtyRects.Count > 0) ClearDirtyRectsOnly();
                _prevDirtyRects.Clear();
                _mode = effectiveMode;
                InitParticlesForMode(effectiveMode);
                _frameAccum = TargetFrameInterval; // draw immediately on switch
            }

            if (dt < 0f) dt = 0f;
            if (dt > 0.1f) dt = 0.1f;
            _frameAccum += dt;
            if (_frameAccum < TargetFrameInterval) return;

            float stepDt = Math.Min(0.08f, _frameAccum);
            _frameAccum = 0f;
            _clockSec += stepDt;

            StepParticles(stepDt, snapshot, ignore1, ignore2, ignore3);
            RenderDirtyFrame(present);
        }

        private void StepParticles(float dt, WindowZOrderSnapshot snapshot, IntPtr ignore1, IntPtr ignore2, IntPtr ignore3)
        {
            float fw = _w;
            float fh = _h;

            if (_mode == "rain")
            {
                _windowRectCache.Clear();
                if (snapshot != null)
                {
                    snapshot.CopyCollidableRects(_workArea, _windowRectCache, ignore1, ignore2, ignore3);
                }

                for (int i = 0; i < MaxRainDrops; i++)
                {
                    float prevY = _rain[i].Y;
                    _rain[i].X += _rain[i].Vx * dt;
                    _rain[i].Y += _rain[i].Vy * dt;

                    bool hit = false;
                    float hitY = _rain[i].Y;

                    if (_rain[i].Y >= fh - 2f)
                    {
                        hit = true;
                        hitY = fh - 2f;
                    }
                    else if (_windowRectCache.Count > 0)
                    {
                        float sx = _workArea.Left + _rain[i].X;
                        float sPrevY = _workArea.Top + prevY;
                        float sCurY = _workArea.Top + _rain[i].Y;
                        for (int r = 0; r < _windowRectCache.Count; r++)
                        {
                            Native.RECT rc = _windowRectCache[r];
                            if (sx >= rc.Left + 6 && sx <= rc.Right - 6 && sPrevY <= rc.Top + 2f && sCurY >= rc.Top)
                            {
                                hit = true;
                                hitY = rc.Top - _workArea.Top;
                                break;
                            }
                        }
                    }

                    if (hit)
                    {
                        SpawnSplash(_rain[i].X, hitY);
                        ResetRainDrop(i, -Rand01() * 60f - 16f);
                    }
                    else if (_rain[i].X < -24f)
                    {
                        _rain[i].X = fw + Rand01() * 18f;
                    }
                }

                for (int i = 0; i < MaxSplashes; i++)
                {
                    if (!_splashes[i].Alive) continue;
                    _splashes[i].Life += dt;
                    if (_splashes[i].Life >= 0.25f) _splashes[i].Alive = false;
                }
            }
            else if (_mode == "snow")
            {
                for (int i = 0; i < MaxSnowFlakes; i++)
                {
                    _snow[i].DriftPhase += dt * 1.45f;
                    _snow[i].X += (float)Math.Sin(_snow[i].DriftPhase) * 18f * dt;
                    _snow[i].Y += _snow[i].Vy * dt;
                    if (_snow[i].Y > fh + 6f)
                    {
                        _snow[i].Y = -6f - Rand01() * 24f;
                        _snow[i].X = Rand01() * fw;
                    }
                    if (_snow[i].X < -8f) _snow[i].X += fw + 16f;
                    else if (_snow[i].X > fw + 8f) _snow[i].X -= fw + 16f;
                }

                for (int i = 0; i < MaxPawPrints; i++)
                {
                    if (!_paws[i].Alive) continue;
                    _paws[i].Life += dt;
                    if (_paws[i].Life >= 3.0f) _paws[i].Alive = false;
                }
            }
            else if (_mode == "firefly")
            {
                for (int i = 0; i < MaxFireflies; i++)
                {
                    _fireflies[i].Phase += dt * _fireflies[i].Speed;
                    float p = _fireflies[i].Phase;
                    _fireflies[i].X = _fireflies[i].AnchorX + (float)Math.Sin(p * 1.1f) * 58f + (float)Math.Cos(p * 0.45f) * 24f;
                    _fireflies[i].Y = _fireflies[i].AnchorY + (float)Math.Cos(p * 0.85f) * 26f + (float)Math.Sin(p * 1.55f) * 10f;
                    if (_fireflies[i].X < 28f) _fireflies[i].X = 28f;
                    if (_fireflies[i].X > fw - 28f) _fireflies[i].X = fw - 28f;
                    if (_fireflies[i].Y < fh * 0.48f) _fireflies[i].Y = fh * 0.48f;
                    if (_fireflies[i].Y > fh - 26f) _fireflies[i].Y = fh - 26f;
                }
            }
        }

        private unsafe void ClearDirtyRectsOnly()
        {
            if (_dibBitsPtr == IntPtr.Zero || _w <= 0 || _h <= 0) return;
            uint* basePtr = (uint*)_dibBitsPtr.ToPointer();
            int stridePx = _w;
            for (int i = 0; i < _prevDirtyRects.Count; i++)
            {
                Rectangle r = _prevDirtyRects[i];
                int x1 = r.Left < 0 ? 0 : r.Left;
                int y1 = r.Top < 0 ? 0 : r.Top;
                int x2 = r.Right > _w ? _w : r.Right;
                int y2 = r.Bottom > _h ? _h : r.Bottom;
                if (x2 <= x1 || y2 <= y1) continue;
                for (int y = y1; y < y2; y++)
                {
                    uint* row = basePtr + y * stridePx + x1;
                    int count = x2 - x1;
                    for (int x = 0; x < count; x++)
                    {
                        row[x] = 0u;
                    }
                }
            }
        }

        private void AddDirty(int x, int y, int w, int h)
        {
            int x1 = x < 0 ? 0 : x;
            int y1 = y < 0 ? 0 : y;
            int x2 = x + w;
            int y2 = y + h;
            if (x2 > _w) x2 = _w;
            if (y2 > _h) y2 = _h;
            if (x2 > x1 && y2 > y1)
            {
                _curDirtyRects.Add(new Rectangle(x1, y1, x2 - x1, y2 - y1));
            }
        }

        private void RenderDirtyFrame(bool present)
        {
            if (IsDisposed || _g == null || _dibBitsPtr == IntPtr.Zero) return;

            // Zero ONLY last frame's tiny particle bounding boxes (never full-screen Clear!)
            ClearDirtyRectsOnly();
            _curDirtyRects.Clear();

            Graphics g = _g;
            if (_mode == "rain")
            {
                for (int i = 0; i < MaxRainDrops; i++)
                {
                    RainDrop d = _rain[i];
                    float x2 = d.X + d.Vx * (d.Len / Math.Max(100f, d.Vy));
                    float y2 = d.Y + d.Len;
                    Color col = Color.FromArgb((int)(255f * d.Alpha), 196, 224, 248);
                    using (Pen pen = new Pen(col, 1.35f))
                    {
                        pen.StartCap = LineCap.Round;
                        pen.EndCap = LineCap.Round;
                        g.DrawLine(pen, d.X, d.Y, x2, y2);
                    }
                    int bx = (int)Math.Floor(Math.Min(d.X, x2)) - 3;
                    int by = (int)Math.Floor(Math.Min(d.Y, y2)) - 3;
                    int bw = (int)Math.Ceiling(Math.Abs(x2 - d.X)) + 6;
                    int bh = (int)Math.Ceiling(Math.Abs(y2 - d.Y)) + 6;
                    AddDirty(bx, by, bw, bh);
                }

                for (int i = 0; i < MaxSplashes; i++)
                {
                    if (!_splashes[i].Alive) continue;
                    Splash sp = _splashes[i];
                    float u = sp.Life / 0.25f;
                    if (u > 1f) u = 1f;
                    float a = (1f - u) * 0.65f;
                    float rx = 2.5f + u * 8.5f;
                    float ry = 1.4f + u * 3.0f;
                    using (Pen spPen = new Pen(Color.FromArgb((int)(255f * a), 210, 232, 252), 1.15f))
                    {
                        g.DrawArc(spPen, sp.X - rx, sp.Y - ry, rx * 2f, ry * 2f, 190f, 160f);
                    }
                    AddDirty((int)Math.Floor(sp.X - rx - 3f), (int)Math.Floor(sp.Y - ry - 3f),
                        (int)Math.Ceiling(rx * 2f + 6f), (int)Math.Ceiling(ry * 2f + 6f));
                }
            }
            else if (_mode == "snow")
            {
                for (int i = 0; i < MaxPawPrints; i++)
                {
                    if (!_paws[i].Alive) continue;
                    PawPrint pp = _paws[i];
                    float u = pp.Life / 3.0f;
                    if (u > 1f) u = 1f;
                    float alpha = (u < 0.7f) ? 0.62f : (0.62f * (1f - (u - 0.7f) / 0.3f));
                    DrawTinyPawPrint(g, pp.X, pp.Y, pp.Scale, pp.RotDeg, alpha);
                    int rad = (int)Math.Ceiling(16f * pp.Scale) + 3;
                    AddDirty((int)Math.Floor(pp.X - rad), (int)Math.Floor(pp.Y - rad), rad * 2, rad * 2);
                }

                for (int i = 0; i < MaxSnowFlakes; i++)
                {
                    SnowFlake sf = _snow[i];
                    float r = sf.Radius;
                    using (SolidBrush glow = new SolidBrush(Color.FromArgb((int)(80f * sf.Alpha), 232, 242, 255)))
                    using (SolidBrush core = new SolidBrush(Color.FromArgb((int)(235f * sf.Alpha), 255, 255, 255)))
                    {
                        g.FillEllipse(glow, sf.X - r * 1.4f, sf.Y - r * 1.4f, r * 2.8f, r * 2.8f);
                        g.FillEllipse(core, sf.X - r, sf.Y - r, r * 2f, r * 2f);
                    }
                    int rad = (int)Math.Ceiling(r * 1.6f) + 3;
                    AddDirty((int)Math.Floor(sf.X - rad), (int)Math.Floor(sf.Y - rad), rad * 2, rad * 2);
                }
            }
            else if (_mode == "firefly")
            {
                for (int i = 0; i < MaxFireflies; i++)
                {
                    Firefly ff = _fireflies[i];
                    float pulse = 0.50f + 0.50f * (float)Math.Sin(_clockSec * 2.4f + i * 2.0f);
                    float haloR = 16f + pulse * 6f;
                    using (GraphicsPath hp = new GraphicsPath())
                    {
                        hp.AddEllipse(ff.X - haloR, ff.Y - haloR, haloR * 2f, haloR * 2f);
                        using (PathGradientBrush pgb = new PathGradientBrush(hp))
                        {
                            pgb.CenterPoint = new PointF(ff.X, ff.Y);
                            pgb.CenterColor = Color.FromArgb((int)(145f * pulse + 30f), 255, 232, 134);
                            pgb.SurroundColors = new Color[] { Color.FromArgb(0, 255, 224, 110) };
                            g.FillPath(pgb, hp);
                        }
                    }
                    float cr = ff.Radius;
                    using (SolidBrush core = new SolidBrush(Color.FromArgb((int)(210f + 45f * pulse), 255, 248, 200)))
                    {
                        g.FillEllipse(core, ff.X - cr, ff.Y - cr, cr * 2f, cr * 2f);
                    }
                    int rad = (int)Math.Ceiling(haloR) + 4;
                    AddDirty((int)Math.Floor(ff.X - rad), (int)Math.Floor(ff.Y - rad), rad * 2, rad * 2);
                }
            }

            g.Flush();

            _prevDirtyRects.Clear();
            _prevDirtyRects.AddRange(_curDirtyRects);

            if (present)
            {
                if (!IsHandleCreated) CreateHandle();
                if (!Visible) Show();

                Native.POINT dstPt = new Native.POINT { x = _workArea.Left, y = _workArea.Top };
                Native.POINT srcPt = new Native.POINT { x = 0, y = 0 };
                Native.SIZE sz = new Native.SIZE { cx = _w, cy = _h };
                Native.BLENDFUNCTION bf = new Native.BLENDFUNCTION
                {
                    BlendOp = Native.AC_SRC_OVER,
                    BlendFlags = 0,
                    SourceConstantAlpha = 255,
                    AlphaFormat = Native.AC_SRC_ALPHA
                };
                Native.UpdateLayeredWindow(Handle, _screenDc, ref dstPt, ref sz, _memDc, ref srcPt, 0, ref bf, Native.ULW_ALPHA);
            }
        }

        private static void DrawTinyPawPrint(Graphics g, float x, float y, float scale, float rotDeg, float alpha)
        {
            if (alpha <= 0.02f) return;
            GraphicsState st = g.Save();
            g.TranslateTransform(x, y);
            if (Math.Abs(rotDeg) > 0.1f) g.RotateTransform(rotDeg);
            float u = scale * 0.85f;
            using (SolidBrush br = new SolidBrush(Color.FromArgb((int)(215f * alpha), 226, 238, 252)))
            using (SolidBrush rim = new SolidBrush(Color.FromArgb((int)(120f * alpha), 152, 178, 210)))
            {
                // Soft shadow rim under snow indentation
                g.FillEllipse(rim, -5.8f * u, -0.2f * u, 11.6f * u, 7.6f * u);
                // Palm pad
                g.FillEllipse(br, -5.0f * u, -0.8f * u, 10.0f * u, 6.4f * u);
                // 4 tiny plum-blossom toe beans
                g.FillEllipse(br, -6.2f * u, -4.6f * u, 3.2f * u, 3.6f * u);
                g.FillEllipse(br, -2.5f * u, -6.8f * u, 3.2f * u, 3.6f * u);
                g.FillEllipse(br, 1.3f * u, -6.8f * u, 3.2f * u, 3.6f * u);
                g.FillEllipse(br, 4.6f * u, -4.6f * u, 3.2f * u, 3.6f * u);
            }
            g.Restore(st);
        }

        // Draws a cozy pastel sky-blue/cream mini umbrella with curved wooden handle cleanly inside the 220x220 cat canvas.
        // Positioned carefully above cat ears with generous headroom even at 150% scale (no clipping!).
        public static void DrawMiniUmbrella(Graphics g, float cx, float cy, float scale, float globalTime)
        {
            if (g == null) return;
            float sway = (float)Math.Sin(globalTime * 2.1f) * 3.0f;
            float ux = cx + 4f * scale;
            float uy = cy - 49f * scale;
            float halfW = 26f * scale;
            float domeH = 16.5f * scale;

            GraphicsState st = g.Save();
            g.TranslateTransform(ux, uy);
            g.RotateTransform(-5f + sway);

            // Wooden stick + cute curved J-handle resting beside cat's cheek
            using (Pen stickPen = new Pen(Color.FromArgb(245, 138, 92, 52), Math.Max(1.6f, 2.3f * scale)))
            {
                stickPen.StartCap = LineCap.Round;
                stickPen.EndCap = LineCap.Round;
                g.DrawLine(stickPen, 0f, -domeH - 3.5f * scale, 0f, 18f * scale);
                g.DrawArc(stickPen, -0.5f * scale, 14f * scale, 8.5f * scale, 8.5f * scale, 180f, -180f);
            }

            // Scalloped pastel cream/sky-blue dome canopy
            using (GraphicsPath canopy = new GraphicsPath())
            {
                canopy.AddArc(-halfW, -domeH, halfW * 2f, domeH * 2f, 180f, 180f);
                // 3 gentle scallops along bottom rim
                float sw = (halfW * 2f) / 3f;
                canopy.AddArc(halfW - sw, -3.2f * scale, sw, 6.4f * scale, 0f, -180f);
                canopy.AddArc(halfW - sw * 2f, -3.2f * scale, sw, 6.4f * scale, 0f, -180f);
                canopy.AddArc(-halfW, -3.2f * scale, sw, 6.4f * scale, 0f, -180f);
                canopy.CloseFigure();

                // Crisp white sticker outline
                using (Pen outline = new Pen(Color.FromArgb(242, 255, 255, 255), Math.Max(2.0f, 3.6f * scale)))
                {
                    outline.LineJoin = LineJoin.Round;
                    g.DrawPath(outline, canopy);
                }

                // Soft sky-blue -> cream gradient dome
                using (LinearGradientBrush dBr = new LinearGradientBrush(
                    new PointF(0f, -domeH), new PointF(0f, 4f * scale),
                    Color.FromArgb(250, 148, 206, 246),
                    Color.FromArgb(250, 244, 248, 255)))
                {
                    g.FillPath(dBr, canopy);
                }

                // Center cream panel highlight for charming striped look
                using (GraphicsPath midPanel = new GraphicsPath())
                {
                    midPanel.AddArc(-halfW * 0.36f, -domeH + 0.5f * scale, halfW * 0.72f, domeH * 2f - 1f * scale, 180f, 180f);
                    midPanel.CloseFigure();
                    using (SolidBrush creamBr = new SolidBrush(Color.FromArgb(200, 255, 248, 232)))
                    {
                        g.FillPath(creamBr, midPanel);
                    }
                }

                // Subtle rim border
                using (Pen rimPen = new Pen(Color.FromArgb(215, 92, 152, 210), Math.Max(1.0f, 1.3f * scale)))
                {
                    rimPen.LineJoin = LineJoin.Round;
                    g.DrawPath(rimPen, canopy);
                }
            }

            // Tiny golden umbrella top knob
            using (SolidBrush knobBr = new SolidBrush(Color.FromArgb(255, 242, 198, 92)))
            {
                float kr = Math.Max(1.5f, 2.2f * scale);
                g.FillEllipse(knobBr, -kr, -domeH - 4.2f * scale, kr * 2f, kr * 2f);
            }

            g.Restore(st);
        }

        // Exposed for windowless probe validation
        internal void ForceRenderOnceForProbe(string mode, Rectangle workArea)
        {
            _frameAccum = TargetFrameInterval;
            Advance(TargetFrameInterval, mode, workArea, null, IntPtr.Zero, IntPtr.Zero, IntPtr.Zero, false);
        }

        protected override void Dispose(bool disposing)
        {
            ReleaseSurface();
            base.Dispose(disposing);
        }
    }
}
