using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace CatCursorApp
{
    // Lightweight 100% click-through floating overlay for the Wave 7 Golden Dried Fish Tug-of-War.
    // Pure GDI+ vector art (0 external bitmaps). Zero redraw when hidden/idle.
    // Strictly pairs every GDI/DIB/DC/Bitmap handle for zero leak.
    internal sealed class FishTugForm : Form
    {
        public enum VisualMode
        {
            Hidden = 0,
            Whole = 1,
            SplitHalves = 2
        }

        private const int MaxCrumbCount = 12;

        private struct Crumb
        {
            public bool Alive;
            public float X, Y;
            public float Vx, Vy;
            public float Life, MaxLife;
            public float Size;
        }

        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _bmp;
        private Graphics _g;
        private int _canvasW = 0;
        private int _canvasH = 0;

        private bool _active = false;
        private int _winX = 0;
        private int _winY = 0;
        private readonly Crumb[] _crumbs = new Crumb[MaxCrumbCount];
        private int _crumbSeed = 7;

        public bool IsActive { get { return _active; } }

        public FishTugForm()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Width = 220;
            Height = 140;
            EnsureSurface(220, 140);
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

        private void EnsureSurface(int w, int h)
        {
            if (w < 160) w = 160;
            if (h < 120) h = 120;
            if ((w & 1) != 0) w++;
            if ((h & 1) != 0) h++;
            // Grow-only backing DIB to avoid per-frame DIB/DC destroy+recreate during split-halves slide/chew
            if (_bmp != null && _g != null && _memDc != IntPtr.Zero && w <= _canvasW && h <= _canvasH) return;

            int newW = Math.Max(w, _canvasW);
            int newH = Math.Max(h, _canvasH);
            if ((newW & 1) != 0) newW++;
            if ((newH & 1) != 0) newH++;
            // Round up modestly to cut reallocation frequency during wide tumbles
            if (_bmp != null)
            {
                if (newW > _canvasW) newW = Math.Min(780, ((newW + 63) & ~63));
                if (newH > _canvasH) newH = Math.Min(260, ((newH + 31) & ~31));
                if ((newW & 1) != 0) newW++;
                if ((newH & 1) != 0) newH++;
            }

            ReleaseSurface();

            _canvasW = newW;
            _canvasH = newH;
            Width = newW;
            Height = newH;

            _screenDc = Native.GetDC(IntPtr.Zero);
            _memDc = Native.CreateCompatibleDC(_screenDc);

            Native.BITMAPINFO bmi = new Native.BITMAPINFO();
            bmi.bmiHeader.biSize = (uint)Marshal.SizeOf(typeof(Native.BITMAPINFOHEADER));
            bmi.bmiHeader.biWidth = newW;
            bmi.bmiHeader.biHeight = -newH; // top-down DIB
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;

            _hDib = Native.CreateDIBSection(_memDc, ref bmi, 0, out _dibBitsPtr, IntPtr.Zero, 0);
            _hOldObj = Native.SelectObject(_memDc, _hDib);

            _bmp = new Bitmap(newW, newH, newW * 4, PixelFormat.Format32bppPArgb, _dibBitsPtr);
            _g = Graphics.FromImage(_bmp);
            _g.SmoothingMode = SmoothingMode.HighQuality;
            _g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            _g.PixelOffsetMode = PixelOffsetMode.HighQuality;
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
            _canvasW = 0;
            _canvasH = 0;
        }

        public void ResetCrumbs()
        {
            for (int i = 0; i < MaxCrumbCount; i++) _crumbs[i].Alive = false;
        }

        public void SpawnCrumb(float screenX, float screenY, float scale, float sideBias)
        {
            int slot = -1;
            for (int i = 0; i < MaxCrumbCount; i++)
            {
                if (!_crumbs[i].Alive) { slot = i; break; }
            }
            if (slot < 0) slot = _crumbSeed % MaxCrumbCount;

            _crumbSeed = unchecked(_crumbSeed * 1103515245 + 12345);
            float r1 = ((_crumbSeed & 0xFFFF) / 65535f) - 0.5f;
            _crumbSeed = unchecked(_crumbSeed * 1103515245 + 12345);
            float r2 = ((_crumbSeed & 0xFFFF) / 65535f);

            Crumb c = new Crumb();
            c.Alive = true;
            c.X = screenX + r1 * 14f * scale;
            c.Y = screenY - 2f * scale;
            c.Vx = (sideBias * 26f + r1 * 56f) * scale;
            c.Vy = (-34f - r2 * 48f) * scale;
            c.Life = 0f;
            c.MaxLife = 0.42f + r2 * 0.25f;
            c.Size = (2.2f + r2 * 2.0f) * scale;
            _crumbs[slot] = c;
        }

        public void StepCrumbs(float dt, float scale)
        {
            if (dt <= 0f) return;
            for (int i = 0; i < MaxCrumbCount; i++)
            {
                if (!_crumbs[i].Alive) continue;
                _crumbs[i].Life += dt;
                if (_crumbs[i].Life >= _crumbs[i].MaxLife)
                {
                    _crumbs[i].Alive = false;
                    continue;
                }
                _crumbs[i].Vy += 260f * scale * dt;
                _crumbs[i].X += _crumbs[i].Vx * dt;
                _crumbs[i].Y += _crumbs[i].Vy * dt;
            }
        }

        public void RenderWhole(
            float fishX, float fishY, float floorY, float scale,
            float rotDeg, float stretchX, float alpha, bool showSpark, float globalTime, bool present)
        {
            if (IsDisposed) return;
            int w = (int)Math.Ceiling(190f * Math.Max(0.75f, scale / 0.78f));
            int h = (int)Math.Ceiling(136f * Math.Max(0.75f, scale / 0.78f));
            EnsureSurface(w, h);

            _winX = (int)Math.Round(fishX - _canvasW * 0.5f);
            _winY = (int)Math.Round(Math.Max(fishY, floorY) - _canvasH * 0.68f);

            Graphics g = _g;
            g.Clear(Color.Transparent);

            float lx = fishX - _winX;
            float ly = fishY - _winY;
            float sLy = floorY - _winY;
            float a = Clamp(alpha, 0f, 1f);

            if (a > 0.01f)
            {
                // Soft elliptical drop shadow grounded at floorY
                float heightAbove = Math.Max(0f, floorY - fishY);
                float shScale = Clamp(1f - heightAbove / (240f * scale), 0.35f, 1f);
                float shRx = 36f * scale * shScale;
                float shRy = 7.5f * scale * shScale;
                int shAlpha = (int)(72f * a * shScale);
                if (shAlpha > 2 && sLy > 0f && sLy < _canvasH + 10f)
                {
                    using (SolidBrush shBr = new SolidBrush(Color.FromArgb(shAlpha, 60, 42, 20)))
                    {
                        g.FillEllipse(shBr, lx - shRx, sLy - shRy + 4f * scale, shRx * 2f, shRy * 2f);
                    }
                }

                DrawWholeFish(g, lx, ly, scale, rotDeg, stretchX, a);

                if (showSpark)
                {
                    DrawTensionSpark(g, lx, ly - 3f * scale, scale, globalTime, a);
                }
            }

            DrawCrumbs(g, a);
            g.Flush();

            _active = true;
            if (present) PresentWindow();
        }

        public void RenderSplitHalves(
            float leftX, float leftY, float leftRotDeg,
            float rightX, float rightY, float rightRotDeg,
            float scale, float halfScale, float alpha, bool present)
        {
            if (IsDisposed) return;
            float padX = 76f * Math.Max(0.75f, scale);
            float padY = 66f * Math.Max(0.75f, scale);

            float minX = Math.Min(leftX, rightX) - padX;
            float maxX = Math.Max(leftX, rightX) + padX;
            float minY = Math.Min(leftY, rightY) - padY;
            float maxY = Math.Max(leftY, rightY) + padY;

            // Keep surface reasonably sized even during wide tumbles
            int w = (int)Math.Ceiling(Math.Min(780f, Math.Max(220f, maxX - minX)));
            int h = (int)Math.Ceiling(Math.Min(260f, Math.Max(140f, maxY - minY)));
            EnsureSurface(w, h);

            float midX = (leftX + rightX) * 0.5f;
            float midY = (leftY + rightY) * 0.5f;
            _winX = (int)Math.Round(midX - _canvasW * 0.5f);
            _winY = (int)Math.Round(midY - _canvasH * 0.5f);

            Graphics g = _g;
            g.Clear(Color.Transparent);

            float a = Clamp(alpha, 0f, 1f);
            float hs = Clamp(halfScale, 0.05f, 1.25f);
            if (a > 0.01f)
            {
                DrawFishHalf(g, leftX - _winX, leftY - _winY, scale * hs, leftRotDeg, a, true);
                DrawFishHalf(g, rightX - _winX, rightY - _winY, scale * hs, rightRotDeg, a, false);
            }

            DrawCrumbs(g, 1f);
            g.Flush();

            _active = true;
            if (present) PresentWindow();
        }

        public void HideImmediate()
        {
            _active = false;
            ResetCrumbs();
            if (!IsDisposed && Visible) Hide();
        }

        private void PresentWindow()
        {
            if (IsDisposed || _memDc == IntPtr.Zero) return;
            if (!IsHandleCreated) CreateHandle();
            if (!Visible) Show();

            Native.POINT dstPt = new Native.POINT { x = _winX, y = _winY };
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

        private void DrawCrumbs(Graphics g, float alphaMul)
        {
            for (int i = 0; i < MaxCrumbCount; i++)
            {
                if (!_crumbs[i].Alive) continue;
                float u = Clamp(_crumbs[i].Life / _crumbs[i].MaxLife, 0f, 1f);
                float a = (1f - u) * alphaMul;
                if (a <= 0.02f) continue;
                float lx = _crumbs[i].X - _winX;
                float ly = _crumbs[i].Y - _winY;
                if (lx < -8f || ly < -8f || lx > _canvasW + 8f || ly > _canvasH + 8f) continue;
                float r = _crumbs[i].Size * (1f - u * 0.4f);
                Color col = (i % 2 == 0)
                    ? Color.FromArgb((int)(235f * a), 255, 224, 126)
                    : Color.FromArgb((int)(225f * a), 245, 168, 52);
                using (SolidBrush br = new SolidBrush(col))
                {
                    g.FillEllipse(br, lx - r, ly - r, r * 2f, r * 2f);
                }
            }
        }

        private static GraphicsPath BuildWholeFishPath(float s)
        {
            GraphicsPath p = new GraphicsPath();
            // Plump cute dried fish silhouette centered at (0, 0), facing left (-X head, +X tail)
            // Body ellipse + forked tail fin
            p.AddBezier(-34f * s, 0f, -28f * s, -16f * s, 6f * s, -17f * s, 21f * s, -5f * s);
            p.AddBezier(24f * s, -8f * s, 32f * s, -15f * s, 37f * s, -13f * s, 36f * s, -7f * s);
            p.AddBezier(35f * s, -3f * s, 30f * s, -1f * s, 29f * s, 0f, 29f * s, 0f);
            p.AddBezier(29f * s, 0f, 30f * s, 1f * s, 35f * s, 3f * s, 36f * s, 7f * s);
            p.AddBezier(37f * s, 13f * s, 32f * s, 15f * s, 24f * s, 8f * s, 21f * s, 5f * s);
            p.AddBezier(6f * s, 17f * s, -28f * s, 16f * s, -34f * s, 0f, -34f * s, 0f);
            p.CloseFigure();
            return p;
        }

        private static void DrawWholeFish(Graphics g, float cx, float cy, float scale, float rotDeg, float stretchX, float alpha)
        {
            GraphicsState st = g.Save();
            g.TranslateTransform(cx, cy);
            if (Math.Abs(rotDeg) > 0.05f) g.RotateTransform(rotDeg);
            float sx = Clamp(stretchX, 0.85f, 1.32f);
            float sy = 1f / (float)Math.Sqrt(sx);
            g.ScaleTransform(sx, sy);

            float s = scale * 1.18f;

            // Dorsal fin (cute warm amber triangle behind sticker stroke)
            PointF[] dorsal = new PointF[]
            {
                new PointF(-8f * s, -11f * s),
                new PointF(-2f * s, -22f * s),
                new PointF(10f * s, -11f * s)
            };
            using (GraphicsPath body = BuildWholeFishPath(s))
            {
                // Cream-white sticker outline
                using (Pen outline = new Pen(Color.FromArgb((int)(248f * alpha), 255, 250, 238), Math.Max(3.0f, 6.2f * s)))
                {
                    outline.LineJoin = LineJoin.Round;
                    g.DrawPolygon(outline, dorsal);
                    g.DrawPath(outline, body);
                }

                // Dorsal fin amber fill
                using (LinearGradientBrush dBr = new LinearGradientBrush(
                    new PointF(0f, -22f * s), new PointF(0f, -10f * s),
                    Color.FromArgb((int)(255f * alpha), 255, 206, 78),
                    Color.FromArgb((int)(255f * alpha), 214, 128, 22)))
                {
                    g.FillPolygon(dBr, dorsal);
                }

                // 3D warm golden-amber body gradient
                using (LinearGradientBrush bBr = new LinearGradientBrush(
                    new PointF(0f, -18f * s), new PointF(0f, 18f * s),
                    Color.FromArgb((int)(255f * alpha), 255, 228, 118),
                    Color.FromArgb((int)(255f * alpha), 217, 126, 20)))
                {
                    ColorBlend cb = new ColorBlend(3);
                    cb.Colors = new Color[]
                    {
                        Color.FromArgb((int)(255f * alpha), 255, 235, 146),
                        Color.FromArgb((int)(255f * alpha), 248, 184, 52),
                        Color.FromArgb((int)(255f * alpha), 198, 108, 16)
                    };
                    cb.Positions = new float[] { 0f, 0.56f, 1f };
                    bBr.InterpolationColors = cb;
                    g.FillPath(bBr, body);
                }

                // Crisp amber inner rim
                using (Pen rim = new Pen(Color.FromArgb((int)(210f * alpha), 156, 82, 12), Math.Max(1.0f, 1.5f * s)))
                {
                    rim.LineJoin = LineJoin.Round;
                    g.DrawPath(rim, body);
                }

                // Glossy top specular strip
                using (SolidBrush hiBr = new SolidBrush(Color.FromArgb((int)(145f * alpha), 255, 252, 230)))
                {
                    g.FillEllipse(hiBr, -22f * s, -10.5f * s, 32f * s, 5.2f * s);
                }

                // Subtle golden fish scale arcs & gill curve
                using (Pen gillPen = new Pen(Color.FromArgb((int)(175f * alpha), 162, 88, 14), Math.Max(1.0f, 1.6f * s)))
                {
                    gillPen.StartCap = LineCap.Round;
                    gillPen.EndCap = LineCap.Round;
                    g.DrawArc(gillPen, -22f * s, -9f * s, 11f * s, 18f * s, -68f, 136f);
                    g.DrawArc(gillPen, -6f * s, -6f * s, 8f * s, 12f * s, -62f, 124f);
                    g.DrawArc(gillPen, 3f * s, -5.5f * s, 8f * s, 11f * s, -62f, 124f);
                }

                // Side pectoral fin
                using (SolidBrush finBr = new SolidBrush(Color.FromArgb((int)(220f * alpha), 236, 152, 34)))
                {
                    g.FillEllipse(finBr, -10f * s, 2f * s, 11f * s, 6f * s);
                }

                // Cute round fish eye (left head)
                float ex = -21.5f * s;
                float ey = -3.0f * s;
                float er = 3.4f * s;
                using (SolidBrush eyeW = new SolidBrush(Color.FromArgb((int)(255f * alpha), 255, 252, 245)))
                using (SolidBrush eyeB = new SolidBrush(Color.FromArgb((int)(255f * alpha), 62, 38, 18)))
                using (SolidBrush eyeH = new SolidBrush(Color.FromArgb((int)(255f * alpha), 255, 255, 255)))
                {
                    g.FillEllipse(eyeW, ex - er, ey - er, er * 2f, er * 2f);
                    g.FillEllipse(eyeB, ex - er * 0.62f, ey - er * 0.58f, er * 1.24f, er * 1.24f);
                    g.FillEllipse(eyeH, ex - er * 0.35f, ey - er * 0.45f, er * 0.48f, er * 0.48f);
                }

                // Tail fin lines
                using (Pen tPen = new Pen(Color.FromArgb((int)(140f * alpha), 162, 88, 14), Math.Max(0.9f, 1.2f * s)))
                {
                    tPen.StartCap = LineCap.Round;
                    tPen.EndCap = LineCap.Round;
                    g.DrawLine(tPen, 22f * s, -2f * s, 32f * s, -7f * s);
                    g.DrawLine(tPen, 22f * s, 2f * s, 32f * s, 7f * s);
                }
            }

            g.Restore(st);
        }

        private static void DrawFishHalf(Graphics g, float cx, float cy, float scale, float rotDeg, float alpha, bool isHeadHalf)
        {
            GraphicsState st = g.Save();
            g.TranslateTransform(cx, cy);
            if (Math.Abs(rotDeg) > 0.05f) g.RotateTransform(rotDeg);

            float s = scale * 1.15f;
            using (GraphicsPath p = new GraphicsPath())
            {
                if (isHeadHalf)
                {
                    // Left half (head with playful jagged tear on right edge)
                    p.AddBezier(-24f * s, 0f, -18f * s, -15f * s, 4f * s, -15f * s, 10f * s, -12f * s);
                    p.AddLine(10f * s, -12f * s, 13f * s, -5f * s);
                    p.AddLine(13f * s, -5f * s, 8f * s, 0f);
                    p.AddLine(8f * s, 0f, 14f * s, 6f * s);
                    p.AddLine(14f * s, 6f * s, 9f * s, 12f * s);
                    p.AddBezier(4f * s, 15f * s, -18f * s, 15f * s, -24f * s, 0f, -24f * s, 0f);
                    p.CloseFigure();
                }
                else
                {
                    // Right half (tail with playful jagged tear on left edge)
                    p.AddLine(-12f * s, -11f * s, -8f * s, -5f * s);
                    p.AddLine(-8f * s, -5f * s, -13f * s, 0f);
                    p.AddLine(-13f * s, 0f, -7f * s, 6f * s);
                    p.AddLine(-7f * s, 6f * s, -11f * s, 11f * s);
                    p.AddBezier(-4f * s, 13f * s, 4f * s, 11f * s, 8f * s, 5f * s, 12f * s, 5f * s);
                    p.AddBezier(16f * s, 9f * s, 23f * s, 14f * s, 26f * s, 11f * s, 25f * s, 6f * s);
                    p.AddLine(25f * s, 6f * s, 20f * s, 0f);
                    p.AddLine(20f * s, 0f, 25f * s, -6f * s);
                    p.AddBezier(26f * s, -11f * s, 23f * s, -14f * s, 16f * s, -9f * s, 12f * s, -5f * s);
                    p.AddBezier(8f * s, -5f * s, 4f * s, -11f * s, -12f * s, -11f * s, -12f * s, -11f * s);
                    p.CloseFigure();
                }

                // Cream sticker border
                using (Pen outline = new Pen(Color.FromArgb((int)(246f * alpha), 255, 250, 238), Math.Max(2.8f, 5.4f * s)))
                {
                    outline.LineJoin = LineJoin.Round;
                    g.DrawPath(outline, p);
                }
                using (LinearGradientBrush br = new LinearGradientBrush(
                    new PointF(0f, -15f * s), new PointF(0f, 15f * s),
                    Color.FromArgb((int)(255f * alpha), 255, 232, 132),
                    Color.FromArgb((int)(255f * alpha), 204, 114, 18)))
                {
                    g.FillPath(br, p);
                }
                using (Pen rim = new Pen(Color.FromArgb((int)(205f * alpha), 156, 82, 12), Math.Max(0.9f, 1.4f * s)))
                {
                    rim.LineJoin = LineJoin.Round;
                    g.DrawPath(rim, p);
                }

                // Warm pale fish meat along torn edge
                using (Pen meatPen = new Pen(Color.FromArgb((int)(225f * alpha), 255, 240, 198), Math.Max(1.4f, 2.6f * s)))
                {
                    meatPen.StartCap = LineCap.Round;
                    meatPen.EndCap = LineCap.Round;
                    if (isHeadHalf)
                    {
                        g.DrawLine(meatPen, 9f * s, -8f * s, 8f * s, 8f * s);
                    }
                    else
                    {
                        g.DrawLine(meatPen, -9f * s, -8f * s, -9f * s, 8f * s);
                    }
                }

                if (isHeadHalf)
                {
                    float ex = -12.5f * s;
                    float ey = -2.5f * s;
                    float er = 3.0f * s;
                    using (SolidBrush eyeW = new SolidBrush(Color.FromArgb((int)(255f * alpha), 255, 252, 245)))
                    using (SolidBrush eyeB = new SolidBrush(Color.FromArgb((int)(255f * alpha), 62, 38, 18)))
                    {
                        g.FillEllipse(eyeW, ex - er, ey - er, er * 2f, er * 2f);
                        g.FillEllipse(eyeB, ex - er * 0.60f, ey - er * 0.56f, er * 1.20f, er * 1.20f);
                    }
                }
            }

            g.Restore(st);
        }

        private static void DrawTensionSpark(Graphics g, float cx, float cy, float scale, float globalTime, float alpha)
        {
            float pulse = 0.65f + 0.35f * (float)Math.Sin(globalTime * 28.0);
            float r = (5.0f + 2.8f * pulse) * scale;
            float inner = r * 0.30f;
            float rot = globalTime * 3.5f;
            PointF[] pts = new PointF[8];
            for (int i = 0; i < 8; i++)
            {
                double ang = rot + i * (Math.PI / 4.0);
                float rad = (i % 2 == 0) ? r : inner;
                pts[i] = new PointF(cx + (float)Math.Cos(ang) * rad, cy + (float)Math.Sin(ang) * rad);
            }
            using (SolidBrush br = new SolidBrush(Color.FromArgb((int)(235f * alpha * pulse), 255, 248, 200)))
            {
                g.FillPolygon(br, pts);
            }
        }

        private static float Clamp(float v, float lo, float hi)
        {
            return v < lo ? lo : (v > hi ? hi : v);
        }

        protected override void Dispose(bool disposing)
        {
            ReleaseSurface();
            base.Dispose(disposing);
        }
    }
}
