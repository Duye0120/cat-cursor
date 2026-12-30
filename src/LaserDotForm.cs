using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace CatCursorApp
{
    // Lightweight 100% click-through floating red laser dot overlay (128x128).
    // Never steals focus, never blocks clicks, never hijacks the system cursor.
    internal sealed class LaserDotForm : Form
    {
        private const int CanvasPx = 128;
        private const int OffsetX = 16;
        private const int OffsetY = 16;
        private const int EdgePad = 14;
        private const int MaxTrail = 4;
        private const float MaxTrailAge = 0.14f;

        private struct TrailPoint
        {
            public float X;
            public float Y;
            public float Age;
        }

        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _bmp;
        private Graphics _g;

        private readonly TrailPoint[] _trail = new TrailPoint[MaxTrail];
        private int _trailCount = 0;
        private float _dotX = 0f;
        private float _dotY = 0f;
        private float _timeSec = 0f;
        private bool _hasPos = false;

        public float DotX { get { return _dotX; } }
        public float DotY { get { return _dotY; } }

        public LaserDotForm()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Width = CanvasPx;
            Height = CanvasPx;

            InitSurface();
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

        private void InitSurface()
        {
            _screenDc = Native.GetDC(IntPtr.Zero);
            _memDc = Native.CreateCompatibleDC(_screenDc);

            Native.BITMAPINFO bmi = new Native.BITMAPINFO();
            bmi.bmiHeader.biSize = (uint)Marshal.SizeOf(typeof(Native.BITMAPINFOHEADER));
            bmi.bmiHeader.biWidth = CanvasPx;
            bmi.bmiHeader.biHeight = -CanvasPx; // top-down DIB matches GDI+ row order
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;

            _hDib = Native.CreateDIBSection(_memDc, ref bmi, 0, out _dibBitsPtr, IntPtr.Zero, 0);
            _hOldObj = Native.SelectObject(_memDc, _hDib);

            _bmp = new Bitmap(CanvasPx, CanvasPx, CanvasPx * 4, PixelFormat.Format32bppPArgb, _dibBitsPtr);
            _g = Graphics.FromImage(_bmp);
            _g.SmoothingMode = SmoothingMode.HighQuality;
            _g.PixelOffsetMode = PixelOffsetMode.HighQuality;
        }

        private static void ClampDotToScreen(int mouseX, int mouseY, out float dotX, out float dotY)
        {
            Rectangle bounds = Screen.FromPoint(new Point(mouseX, mouseY)).Bounds;
            float tx = mouseX + OffsetX;
            float ty = mouseY + OffsetY;
            if (!bounds.IsEmpty)
            {
                if (tx < bounds.Left + EdgePad) tx = bounds.Left + EdgePad;
                else if (tx > bounds.Right - EdgePad) tx = bounds.Right - EdgePad;
                if (ty < bounds.Top + EdgePad) ty = bounds.Top + EdgePad;
                else if (ty > bounds.Bottom - EdgePad) ty = bounds.Bottom - EdgePad;
            }
            dotX = tx;
            dotY = ty;
        }

        private void PushTrail(float x, float y)
        {
            int moveCount = Math.Min(_trailCount, MaxTrail - 1);
            for (int i = moveCount; i > 0; i--)
            {
                _trail[i] = _trail[i - 1];
            }
            _trail[0].X = x;
            _trail[0].Y = y;
            _trail[0].Age = 0f;
            if (_trailCount < MaxTrail) _trailCount++;
        }

        public void ShowAt(int x, int y)
        {
            if (IsDisposed) return;
            float dx, dy;
            ClampDotToScreen(x, y, out dx, out dy);
            _dotX = dx;
            _dotY = dy;
            _hasPos = true;
            _trailCount = 0;
            _timeSec = 0f;
            PushTrail(dx, dy);

            RenderAndPresent();
        }

        public void UpdateAt(int x, int y, float dt)
        {
            if (IsDisposed) return;
            if (dt < 0f) dt = 0f;
            if (dt > 0.1f) dt = 0.1f;
            _timeSec += dt;

            float dx, dy;
            ClampDotToScreen(x, y, out dx, out dy);

            if (!_hasPos)
            {
                _dotX = dx;
                _dotY = dy;
                _hasPos = true;
                _trailCount = 0;
                PushTrail(dx, dy);
            }
            else
            {
                for (int i = 0; i < _trailCount; i++)
                {
                    _trail[i].Age += dt;
                }
                while (_trailCount > 0 && _trail[_trailCount - 1].Age > MaxTrailAge)
                {
                    _trailCount--;
                }

                float mdx = dx - _dotX;
                float mdy = dy - _dotY;
                if (mdx * mdx + mdy * mdy >= 2.25f)
                {
                    PushTrail(dx, dy);
                }
                _dotX = dx;
                _dotY = dy;
            }

            RenderAndPresent();
        }

        public void HideImmediate()
        {
            _trailCount = 0;
            _hasPos = false;
            if (!IsDisposed && Visible) Hide();
        }

        private void RenderAndPresent()
        {
            if (IsDisposed || _g == null) return;
            int winX = (int)Math.Round(_dotX - CanvasPx * 0.5f);
            int winY = (int)Math.Round(_dotY - CanvasPx * 0.5f);
            DrawFrame(CanvasPx * 0.5f, CanvasPx * 0.5f);

            if (!IsHandleCreated) CreateHandle();
            if (!Visible) Show();

            Native.POINT dstPt = new Native.POINT { x = winX, y = winY };
            Native.POINT srcPt = new Native.POINT { x = 0, y = 0 };
            Native.SIZE sz = new Native.SIZE { cx = CanvasPx, cy = CanvasPx };
            Native.BLENDFUNCTION bf = new Native.BLENDFUNCTION
            {
                BlendOp = Native.AC_SRC_OVER,
                BlendFlags = 0,
                SourceConstantAlpha = 255,
                AlphaFormat = Native.AC_SRC_ALPHA
            };
            Native.UpdateLayeredWindow(Handle, _screenDc, ref dstPt, ref sz, _memDc, ref srcPt, 0, ref bf, Native.ULW_ALPHA);
        }

        private void DrawFrame(float cx, float cy)
        {
            Graphics g = _g;
            g.Clear(Color.Transparent);

            // 1. Short tapering crimson afterimage trail (oldest -> newest)
            for (int i = _trailCount - 1; i >= 0; i--)
            {
                TrailPoint tp = _trail[i];
                float offX = tp.X - _dotX;
                float offY = tp.Y - _dotY;
                if (offX * offX + offY * offY < 2.25f) continue;

                // Clamp trail dots strictly inside canvas margins so nothing hard-clips
                float tx = cx + offX;
                float ty = cy + offY;
                if (tx < 8f || tx > CanvasPx - 8f || ty < 8f || ty > CanvasPx - 8f) continue;

                float ageFade = 1f - (tp.Age / MaxTrailAge);
                if (ageFade <= 0.02f) continue;
                float idxFade = 1f - (i / (float)(MaxTrail + 1));
                float t = ageFade * idxFade;
                float rHalo = 6.0f * (0.45f + 0.55f * t);
                float rCore = 3.2f * (0.42f + 0.58f * t);

                using (SolidBrush tbHalo = new SolidBrush(Color.FromArgb((int)(72f * t), 255, 31, 61)))
                    g.FillEllipse(tbHalo, tx - rHalo, ty - rHalo, rHalo * 2f, rHalo * 2f);
                using (SolidBrush tbCore = new SolidBrush(Color.FromArgb((int)(145f * t), 255, 58, 86)))
                    g.FillEllipse(tbCore, tx - rCore, ty - rCore, rCore * 2f, rCore * 2f);
            }

            // Subtle breathing pulse while resting on screen
            float pulse = 0.90f + 0.10f * (float)Math.Sin(_timeSec * 8.5f);
            float haloR = 13.0f * pulse;
            float coreR = 4.5f * (0.94f + 0.06f * pulse);
            float hotR = 2.2f * (0.95f + 0.05f * pulse);

            // 2. Soft radial crimson glow (~13px radius)
            using (GraphicsPath haloPath = new GraphicsPath())
            {
                haloPath.AddEllipse(cx - haloR, cy - haloR, haloR * 2f, haloR * 2f);
                using (PathGradientBrush pgb = new PathGradientBrush(haloPath))
                {
                    pgb.CenterPoint = new PointF(cx, cy);
                    pgb.CenterColor = Color.FromArgb(170, 255, 31, 61);
                    pgb.SurroundColors = new Color[] { Color.FromArgb(0, 255, 31, 61) };
                    g.FillPath(pgb, haloPath);
                }
            }

            // 3. Vibrant crimson core (#FF1F3D, ~4.5px radius)
            using (SolidBrush coreBrush = new SolidBrush(Color.FromArgb(245, 255, 31, 61)))
                g.FillEllipse(coreBrush, cx - coreR, cy - coreR, coreR * 2f, coreR * 2f);

            // 4. White-hot center specular pinpoint (~2.2px radius)
            using (SolidBrush hotBrush = new SolidBrush(Color.FromArgb(250, 255, 245, 246)))
                g.FillEllipse(hotBrush, cx - hotR, cy - hotR, hotR * 2f, hotR * 2f);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (_g != null) { _g.Dispose(); _g = null; }
                if (_bmp != null) { _bmp.Dispose(); _bmp = null; }
            }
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
            base.Dispose(disposing);
        }
    }
}
