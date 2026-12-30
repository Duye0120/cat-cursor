using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace CatCursorApp
{
    // Lightweight 100% click-through floating vector yarn ball overlay (zero textures, zero idle redraws).
    // Never steals focus, never blocks clicks, never hijacks the system cursor.
    internal sealed class YarnBallForm : Form
    {
        private const int TailNodes = 4;

        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _bmp;
        private Graphics _g;

        private int _canvasPx = 148;
        private float _scale = 0.78f;
        private int _colorVariant = 0; // 0 = warm coral pink, 1 = cream blue

        // World-space 4-node elastic trailing yarn tail (index 0 = nearest ball rim, index 3 = free tip)
        private readonly float[] _tailX = new float[TailNodes];
        private readonly float[] _tailY = new float[TailNodes];
        private bool _tailInitialized = false;
        private float _timeSec = 0f;

        private float _ballX = 0f;
        private float _ballY = 0f;
        private float _ballAngle = 0f;

        public float BallX { get { return _ballX; } }
        public float BallY { get { return _ballY; } }
        public float BallAngle { get { return _ballAngle; } }
        public int ColorVariant { get { return _colorVariant; } set { _colorVariant = (value & 1); } }
        public int CanvasSize { get { return _canvasPx; } }

        public static float GetBallRadius(float scale)
        {
            float s = Math.Max(0.50f, Math.Min(1.50f, scale));
            return 17.5f * s;
        }

        private static int ComputeCanvasPx(float scale)
        {
            float s = Math.Max(0.50f, Math.Min(1.50f, scale));
            return Math.Max(120, (int)Math.Ceiling(164f * s));
        }

        public YarnBallForm()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            _canvasPx = ComputeCanvasPx(_scale);
            Width = _canvasPx;
            Height = _canvasPx;

            InitSurface(_canvasPx);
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

        private void InitSurface(int px)
        {
            ReleaseSurface();
            _canvasPx = px;
            Width = px;
            Height = px;

            _screenDc = Native.GetDC(IntPtr.Zero);
            _memDc = Native.CreateCompatibleDC(_screenDc);

            Native.BITMAPINFO bmi = new Native.BITMAPINFO();
            bmi.bmiHeader.biSize = (uint)Marshal.SizeOf(typeof(Native.BITMAPINFOHEADER));
            bmi.bmiHeader.biWidth = px;
            bmi.bmiHeader.biHeight = -px; // top-down DIB matches GDI+ row order
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;

            _hDib = Native.CreateDIBSection(_memDc, ref bmi, 0, out _dibBitsPtr, IntPtr.Zero, 0);
            _hOldObj = Native.SelectObject(_memDc, _hDib);

            _bmp = new Bitmap(px, px, px * 4, PixelFormat.Format32bppPArgb, _dibBitsPtr);
            _g = Graphics.FromImage(_bmp);
            _g.SmoothingMode = SmoothingMode.HighQuality;
            _g.PixelOffsetMode = PixelOffsetMode.HighQuality;
        }

        public void ResetTailAt(float x, float y, float scale, int colorVariant)
        {
            _scale = Math.Max(0.50f, Math.Min(1.50f, scale));
            _colorVariant = (colorVariant & 1);
            int targetPx = ComputeCanvasPx(_scale);
            if (targetPx != _canvasPx) InitSurface(targetPx);

            _ballX = x;
            _ballY = y;
            _timeSec = 0f;
            float r = GetBallRadius(_scale);
            float segLen = 8.5f * _scale;
            for (int i = 0; i < TailNodes; i++)
            {
                _tailX[i] = x - r * 0.72f - segLen * (i + 1) * 0.85f;
                _tailY[i] = y + r * 0.35f + (i + 1) * 1.5f * _scale;
            }
            _tailInitialized = true;
        }

        private void StepTail(float ballX, float ballY, float ballAngle, float floorY, float dt)
        {
            float r = GetBallRadius(_scale);
            float anchorX = ballX - (float)Math.Cos(ballAngle * 0.35f) * r * 0.78f;
            float anchorY = ballY + (float)Math.Sin(ballAngle * 0.35f) * r * 0.38f + r * 0.25f;
            float segLen = 8.5f * _scale;

            if (!_tailInitialized)
            {
                for (int i = 0; i < TailNodes; i++)
                {
                    _tailX[i] = anchorX - segLen * (i + 1) * 0.85f;
                    _tailY[i] = anchorY + (i + 1) * 1.5f * _scale;
                }
                _tailInitialized = true;
            }

            float grav = 210f * _scale * dt;
            float prevX = anchorX;
            float prevY = anchorY;
            float maxReach = _canvasPx * 0.44f;

            for (int i = 0; i < TailNodes; i++)
            {
                // Soft elastic flutter + gentle gravity droop
                float flutter = (float)Math.Sin(_timeSec * 7.5f + i * 1.25f) * 28f * _scale * dt;
                _tailY[i] += grav + flutter * 0.15f;

                float dx = _tailX[i] - prevX;
                float dy = _tailY[i] - prevY;
                float dist = (float)Math.Sqrt(dx * dx + dy * dy);
                if (dist < 0.001f) { dx = -1f; dy = 0f; dist = 1f; }
                // Follow smoothly so tail trails behind ball motion and never stretches rigidly
                float targetDist = segLen;
                if (dist > targetDist)
                {
                    float pull = 1f - (float)Math.Exp(-24.0 * dt);
                    float idealX = prevX + (dx / dist) * targetDist;
                    float idealY = prevY + (dy / dist) * targetDist;
                    _tailX[i] += (idealX - _tailX[i]) * pull;
                    _tailY[i] += (idealY - _tailY[i]) * pull;
                    // Hard leash clamp to keep chain crisp and unclipped
                    dx = _tailX[i] - prevX;
                    dy = _tailY[i] - prevY;
                    dist = (float)Math.Sqrt(dx * dx + dy * dy);
                    if (dist > targetDist * 1.28f)
                    {
                        _tailX[i] = prevX + (dx / dist) * (targetDist * 1.28f);
                        _tailY[i] = prevY + (dy / dist) * (targetDist * 1.28f);
                    }
                }

                // Keep tail softly above the desktop floor line
                float maxTailY = floorY - 2f * _scale;
                if (_tailY[i] > maxTailY) _tailY[i] = maxTailY;

                // Keep inside canvas safe bounds so nothing ever clips at the window border
                float ox = _tailX[i] - ballX;
                float oy = _tailY[i] - ballY;
                float od = (float)Math.Sqrt(ox * ox + oy * oy);
                if (od > maxReach)
                {
                    _tailX[i] = ballX + (ox / od) * maxReach;
                    _tailY[i] = ballY + (oy / od) * maxReach;
                }

                prevX = _tailX[i];
                prevY = _tailY[i];
            }
        }

        public void UpdateBall(float x, float y, float angle, float floorY, float scale, float alpha, float dt)
        {
            if (IsDisposed) return;
            float a = Math.Max(0f, Math.Min(1f, alpha));
            if (a <= 0.005f)
            {
                HideImmediate();
                return;
            }

            if (dt < 0f) dt = 0f;
            if (dt > 0.05f) dt = 0.05f;
            _timeSec += dt;

            float nextScale = Math.Max(0.50f, Math.Min(1.50f, scale));
            int targetPx = ComputeCanvasPx(nextScale);
            if (Math.Abs(nextScale - _scale) > 0.005f || targetPx != _canvasPx)
            {
                _scale = nextScale;
                InitSurface(targetPx);
            }

            _ballX = x;
            _ballY = y;
            _ballAngle = angle;

            StepTail(x, y, angle, floorY, dt);
            DrawFrame(floorY, a);

            int winX = (int)Math.Round(x - _canvasPx * 0.5f);
            int winY = (int)Math.Round(y - _canvasPx * 0.5f);

            if (!IsHandleCreated) CreateHandle();
            if (!Visible) Show();

            Native.POINT dstPt = new Native.POINT { x = winX, y = winY };
            Native.POINT srcPt = new Native.POINT { x = 0, y = 0 };
            Native.SIZE sz = new Native.SIZE { cx = _canvasPx, cy = _canvasPx };
            Native.BLENDFUNCTION bf = new Native.BLENDFUNCTION
            {
                BlendOp = Native.AC_SRC_OVER,
                BlendFlags = 0,
                SourceConstantAlpha = (byte)Math.Max(0, Math.Min(255, (int)Math.Round(a * 255f))),
                AlphaFormat = Native.AC_SRC_ALPHA
            };
            Native.UpdateLayeredWindow(Handle, _screenDc, ref dstPt, ref sz, _memDc, ref srcPt, 0, ref bf, Native.ULW_ALPHA);
        }

        public void HideImmediate()
        {
            _tailInitialized = false;
            if (!IsDisposed && Visible) Hide();
        }

        // Headless probe helper: exercises tail stepping + full GDI+ vector draw without showing a window.
        internal void RenderOffscreenForProbe(float x, float y, float angle, float floorY, float scale, float alpha, float dt)
        {
            if (IsDisposed) return;
            _scale = Math.Max(0.50f, Math.Min(1.50f, scale));
            int targetPx = ComputeCanvasPx(_scale);
            if (targetPx != _canvasPx) InitSurface(targetPx);
            _timeSec += Math.Max(0f, dt);
            _ballX = x;
            _ballY = y;
            _ballAngle = angle;
            StepTail(x, y, angle, floorY, Math.Max(0.001f, Math.Min(0.05f, dt)));
            DrawFrame(floorY, Math.Max(0f, Math.Min(1f, alpha)));
        }

        private void DrawFrame(float floorY, float alpha)
        {
            if (_g == null) return;
            Graphics g = _g;
            g.Clear(Color.Transparent);
            if (alpha <= 0.005f) return;

            float s = _scale;
            float cx = _canvasPx * 0.5f;
            float cy = _canvasPx * 0.5f;
            float r = GetBallRadius(s);

            // Palette selection: warm coral pink (0) or cream blue (1)
            Color baseLight, baseMid, baseDark, strandLight, strandDark, outlineCol, tailCol;
            if (_colorVariant == 0)
            {
                baseLight = Color.FromArgb(255, 255, 168, 170);
                baseMid = Color.FromArgb(255, 240, 114, 122);
                baseDark = Color.FromArgb(255, 190, 68, 82);
                strandLight = Color.FromArgb(190, 255, 214, 214);
                strandDark = Color.FromArgb(165, 156, 48, 62);
                outlineCol = Color.FromArgb(235, 126, 40, 52);
                tailCol = Color.FromArgb(255, 232, 98, 108);
            }
            else
            {
                baseLight = Color.FromArgb(255, 188, 224, 248);
                baseMid = Color.FromArgb(255, 112, 170, 214);
                baseDark = Color.FromArgb(255, 68, 118, 166);
                strandLight = Color.FromArgb(195, 230, 246, 255);
                strandDark = Color.FromArgb(165, 48, 88, 134);
                outlineCol = Color.FromArgb(235, 42, 74, 112);
                tailCol = Color.FromArgb(255, 98, 158, 204);
            }

            // 1. Soft ground shadow fading with height above workArea bottom
            float heightAboveFloor = Math.Max(0f, floorY - (_ballY + r));
            float shFactor = Math.Max(0f, 1f - heightAboveFloor / (260f * s));
            if (shFactor > 0.04f)
            {
                float shOffset = Math.Min(_canvasPx * 0.5f - r * 0.45f, r + Math.Min(heightAboveFloor, 26f * s));
                float shW = r * (2.05f + (1f - shFactor) * 0.75f);
                float shH = r * (0.58f + (1f - shFactor) * 0.14f);
                float shCy = cy + shOffset - 2f * s;
                using (GraphicsPath shPath = new GraphicsPath())
                {
                    shPath.AddEllipse(cx - shW * 0.5f, shCy - shH * 0.5f, shW, shH);
                    using (PathGradientBrush pgb = new PathGradientBrush(shPath))
                    {
                        pgb.CenterPoint = new PointF(cx, shCy);
                        pgb.CenterColor = Color.FromArgb((int)(78f * shFactor), 42, 34, 38);
                        pgb.SurroundColors = new Color[] { Color.FromArgb(0, 42, 34, 38) };
                        g.FillPath(pgb, shPath);
                    }
                }
            }

            // 2. Flexible 4-node trailing yarn tail drawn behind the ball
            if (_tailInitialized)
            {
                float anchorX = cx - (float)Math.Cos(_ballAngle * 0.35f) * r * 0.78f;
                float anchorY = cy + (float)Math.Sin(_ballAngle * 0.35f) * r * 0.38f + r * 0.25f;
                PointF[] pts = new PointF[TailNodes + 1];
                pts[0] = new PointF(anchorX, anchorY);
                for (int i = 0; i < TailNodes; i++)
                {
                    pts[i + 1] = new PointF(cx + (_tailX[i] - _ballX), cy + (_tailY[i] - _ballY));
                }

                using (Pen tailShadow = new Pen(Color.FromArgb(72, 48, 36, 40), Math.Max(2.2f, 3.6f * s)) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                using (Pen tailOutline = new Pen(outlineCol, Math.Max(2.0f, 3.4f * s)) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                using (Pen tailPen = new Pen(tailCol, Math.Max(1.3f, 2.2f * s)) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                {
                    g.DrawCurve(tailShadow, pts, 0.55f);
                    g.DrawCurve(tailOutline, pts, 0.55f);
                    g.DrawCurve(tailPen, pts, 0.55f);
                }

                // Tiny fluffy tuft tip at the end of the yarn tail
                PointF tip = pts[TailNodes];
                float tuftR = Math.Max(1.6f, 2.3f * s);
                using (SolidBrush tuftB = new SolidBrush(baseLight))
                using (Pen tuftP = new Pen(outlineCol, Math.Max(0.8f, 1.0f * s)))
                {
                    g.FillEllipse(tuftB, tip.X - tuftR, tip.Y - tuftR, tuftR * 2f, tuftR * 2f);
                    g.DrawEllipse(tuftP, tip.X - tuftR, tip.Y - tuftR, tuftR * 2f, tuftR * 2f);
                }
            }

            // 3. Plump spherical yarn ball body
            RectangleF ballRect = new RectangleF(cx - r, cy - r, r * 2f, r * 2f);
            using (GraphicsPath clipPath = new GraphicsPath())
            {
                clipPath.AddEllipse(ballRect);

                // Radial sphere shading (upper-left studio key light)
                using (PathGradientBrush sphere = new PathGradientBrush(clipPath))
                {
                    sphere.CenterPoint = new PointF(cx - r * 0.30f, cy - r * 0.32f);
                    sphere.CenterColor = baseLight;
                    sphere.SurroundColors = new Color[] { baseDark };
                    g.FillPath(sphere, clipPath);
                }

                // Inner subtle velvet fill reinforcement
                using (SolidBrush midTint = new SolidBrush(Color.FromArgb(65, baseMid.R, baseMid.G, baseMid.B)))
                {
                    g.FillEllipse(midTint, ballRect);
                }

                // 4. Rotating cross-wrapped yarn strand arcs (true spin driven by _ballAngle)
                GraphicsState st = g.Save();
                try
                {
                    g.SetClip(clipPath);
                    g.TranslateTransform(cx, cy);
                    g.RotateTransform(_ballAngle * (180f / (float)Math.PI));

                    using (Pen strandDarkPen = new Pen(strandDark, Math.Max(1.1f, 1.75f * s)) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                    using (Pen strandLightPen = new Pen(strandLight, Math.Max(0.95f, 1.45f * s)) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                    {
                        DrawYarnBandGroup(g, r, 0f, strandDarkPen, strandLightPen);
                        DrawYarnBandGroup(g, r, 58f, strandDarkPen, strandLightPen);
                        DrawYarnBandGroup(g, r, -54f, strandDarkPen, strandLightPen);
                        DrawYarnBandGroup(g, r, 114f, strandDarkPen, strandLightPen);
                    }
                }
                finally
                {
                    g.Restore(st);
                }

                // 5. Crisp soft specular highlight + delicate outer contour
                using (SolidBrush specB = new SolidBrush(Color.FromArgb(118, 255, 255, 255)))
                {
                    g.FillEllipse(specB, cx - r * 0.56f, cy - r * 0.60f, r * 0.62f, r * 0.42f);
                }
                using (SolidBrush rimDot = new SolidBrush(Color.FromArgb(170, 255, 255, 255)))
                {
                    g.FillEllipse(rimDot, cx - r * 0.42f, cy - r * 0.48f, r * 0.22f, r * 0.16f);
                }
                using (Pen outline = new Pen(outlineCol, Math.Max(1.2f, 1.55f * s)))
                {
                    g.DrawEllipse(outline, ballRect);
                }
            }
        }

        private static void DrawYarnBandGroup(Graphics g, float r, float deg, Pen darkPen, Pen lightPen)
        {
            GraphicsState st = g.Save();
            try
            {
                g.RotateTransform(deg);
                // Three parallel slightly arched yarn wraps across the sphere
                float[] offsets = new float[] { -r * 0.48f, 0f, r * 0.48f };
                for (int i = 0; i < offsets.Length; i++)
                {
                    float oy = offsets[i];
                    float arch = (i == 1) ? r * 0.34f : r * 0.26f;
                    g.DrawBezier(darkPen,
                        -r * 1.15f, oy + arch * 0.45f,
                        -r * 0.40f, oy - arch,
                        r * 0.40f, oy - arch,
                        r * 1.15f, oy + arch * 0.45f);
                    g.DrawBezier(lightPen,
                        -r * 1.12f, oy + arch * 0.45f - 1.3f,
                        -r * 0.40f, oy - arch - 1.3f,
                        r * 0.40f, oy - arch - 1.3f,
                        r * 1.12f, oy + arch * 0.45f - 1.3f);
                }
            }
            finally
            {
                g.Restore(st);
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                ReleaseSurface();
            }
            else
            {
                ReleaseSurface();
            }
            base.Dispose(disposing);
        }
    }
}
