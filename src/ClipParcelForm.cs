using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace CatCursorApp
{
    // Lightweight 100% click-through floating overlay for the tossed Ctrl+V mini dried fish
    // and its arrival stardust burst. Zero redraw when hidden/idle.
    internal sealed class ClipParcelForm : Form
    {
        private const int CanvasPx = 128;
        private const float FlightDuration = 0.28f;
        private const float BurstDuration = 0.32f;
        private const float TotalDuration = FlightDuration + BurstDuration;
        private const int SparkCount = 7;

        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _bmp;
        private Graphics _g;

        private bool _active = false;
        private float _elapsed = 0f;
        private float _startX = 0f, _startY = 0f;
        private float _targetX = 0f, _targetY = 0f;
        private float _arcLift = 48f;
        private float _scale = 0.78f;

        private readonly float[] _sparkAngles = new float[SparkCount] { 0.15f, 1.05f, 1.98f, 2.86f, 3.74f, 4.62f, 5.48f };
        private readonly float[] _sparkSpeeds = new float[SparkCount] { 30f, 36f, 26f, 34f, 29f, 38f, 31f };
        private readonly float[] _sparkRadii = new float[SparkCount] { 3.2f, 2.4f, 2.8f, 3.4f, 2.2f, 2.9f, 2.5f };

        public bool IsActive { get { return _active; } }

        public ClipParcelForm()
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
            bmi.bmiHeader.biHeight = -CanvasPx; // top-down DIB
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

        public void Launch(float startX, float startY, float targetX, float targetY, float scale)
        {
            if (IsDisposed) return;
            _scale = Math.Max(0.50f, Math.Min(1.50f, scale));
            _startX = startX;
            _startY = startY;
            _targetX = targetX;
            _targetY = targetY;
            float dx = targetX - startX;
            float dy = targetY - startY;
            float dist = (float)Math.Sqrt(dx * dx + dy * dy);
            float minArc = 28f * _scale;
            float maxArc = 112f * _scale;
            _arcLift = Math.Max(minArc, Math.Min(maxArc, dist * 0.22f));
            _elapsed = 0f;
            _active = true;
            RenderAndPresent();
        }

        public void Advance(float dt)
        {
            if (!_active || IsDisposed) return;
            if (dt < 0f) dt = 0f;
            if (dt > 0.1f) dt = 0.1f;
            _elapsed += dt;
            if (_elapsed >= TotalDuration)
            {
                HideImmediate();
                return;
            }
            RenderAndPresent();
        }

        public void HideImmediate()
        {
            _active = false;
            _elapsed = 0f;
            if (!IsDisposed && Visible) Hide();
        }

        // Draws a crisp, instantly recognizable miniature roasted dried fish held horizontally in the cat's mouth
        // (head on left, playful forked tail on right; sticks out naturally on both sides of the muzzle).
        internal static void DrawMiniFish(Graphics g, float cx, float cy, float lengthPx, float rotDeg, float alpha)
        {
            if (g == null || alpha <= 0.01f || lengthPx <= 2f) return;
            float a = Math.Max(0f, Math.Min(1f, alpha));
            float u = lengthPx / 28f; // normalized so u=1 gives a crisp ~28px fish (head -14 .. tail +14)

            GraphicsState st = g.Save();
            g.TranslateTransform(cx, cy);
            if (Math.Abs(rotDeg) > 0.05f) g.RotateTransform(rotDeg);

            // Plump fish body + crisp playful forked tail silhouette
            using (GraphicsPath fish = new GraphicsPath())
            {
                // Start at snout (left) -> arched back -> forked tail -> rounded belly -> snout
                fish.AddBezier(-13.8f * u, 0.2f * u, -11.4f * u, -5.6f * u, 1.8f * u, -5.8f * u, 7.2f * u, -1.7f * u);
                fish.AddBezier(9.0f * u, -3.2f * u, 12.6f * u, -6.2f * u, 14.3f * u, -5.4f * u, 13.8f * u, -2.5f * u);
                fish.AddLine(13.8f * u, -2.5f * u, 10.6f * u, 0f);
                fish.AddLine(10.6f * u, 0f, 13.8f * u, 2.5f * u);
                fish.AddBezier(14.3f * u, 5.4f * u, 12.6f * u, 6.2f * u, 9.0f * u, 3.2f * u, 7.2f * u, 1.7f * u);
                fish.AddBezier(1.8f * u, 5.8f * u, -11.4f * u, 5.6f * u, -13.8f * u, 0.2f * u, -13.8f * u, 0.2f * u);
                fish.CloseFigure();

                // Tiny dorsal fin bump on top back
                PointF[] dorsal = new PointF[]
                {
                    new PointF(-3.4f * u, -3.8f * u),
                    new PointF(-0.6f * u, -7.2f * u),
                    new PointF(3.2f * u, -3.5f * u)
                };

                // Soft delicate white sticker rim so it reads crisply on both light Siamese & dark Tabby fur
                float outW = Math.Max(1.8f, 2.8f * u);
                using (Pen outline = new Pen(Color.FromArgb((int)(244f * a), 255, 252, 245), outW))
                {
                    outline.LineJoin = LineJoin.Round;
                    g.DrawPolygon(outline, dorsal);
                    g.DrawPath(outline, fish);
                }

                // Roasted warm golden dorsal fin
                using (SolidBrush finBr = new SolidBrush(Color.FromArgb((int)(250f * a), 232, 148, 42)))
                {
                    g.FillPolygon(finBr, dorsal);
                }

                // Roasted warm gold -> honey-amber 3D gradient body (vivid & tasty at mini scale)
                using (LinearGradientBrush bodyBr = new LinearGradientBrush(
                    new PointF(0f, -6.2f * u),
                    new PointF(0f, 6.2f * u),
                    Color.FromArgb((int)(255f * a), 255, 224, 122),
                    Color.FromArgb((int)(255f * a), 204, 118, 28)))
                {
                    ColorBlend cb = new ColorBlend(3);
                    cb.Colors = new Color[]
                    {
                        Color.FromArgb((int)(255f * a), 255, 232, 142),
                        Color.FromArgb((int)(255f * a), 244, 172, 54),
                        Color.FromArgb((int)(255f * a), 192, 106, 22)
                    };
                    cb.Positions = new float[] { 0f, 0.56f, 1f };
                    bodyBr.InterpolationColors = cb;
                    g.FillPath(bodyBr, fish);
                }

                // Crisp amber edge contour
                using (Pen rimPen = new Pen(Color.FromArgb((int)(215f * a), 138, 72, 14), Math.Max(0.8f, 1.05f * u)))
                {
                    rimPen.LineJoin = LineJoin.Round;
                    g.DrawPath(rimPen, fish);
                }

                // Soft glossy top sheen along the roasted back
                using (SolidBrush hiBr = new SolidBrush(Color.FromArgb((int)(148f * a), 255, 252, 232)))
                {
                    g.FillEllipse(hiBr, -8.8f * u, -3.5f * u, 12.2f * u, 2.2f * u);
                }

                // Subtle gill arc so head vs tail reads instantaneously
                using (Pen gillPen = new Pen(Color.FromArgb((int)(178f * a), 144, 76, 16), Math.Max(0.7f, 0.95f * u)))
                {
                    gillPen.StartCap = LineCap.Round;
                    gillPen.EndCap = LineCap.Round;
                    g.DrawArc(gillPen, -8.2f * u, -3.1f * u, 4.4f * u, 6.2f * u, -66f, 132f);
                }

                // Cute crisp mini fish eye (left side)
                float ex = -9.4f * u;
                float ey = -0.8f * u;
                float er = Math.Max(1.0f, 1.55f * u);
                using (SolidBrush eyeW = new SolidBrush(Color.FromArgb((int)(252f * a), 255, 252, 244)))
                using (SolidBrush eyeB = new SolidBrush(Color.FromArgb((int)(255f * a), 52, 32, 18)))
                using (SolidBrush eyeH = new SolidBrush(Color.FromArgb((int)(245f * a), 255, 255, 255)))
                {
                    g.FillEllipse(eyeW, ex - er, ey - er, er * 2f, er * 2f);
                    g.FillEllipse(eyeB, ex - er * 0.62f, ey - er * 0.58f, er * 1.24f, er * 1.24f);
                    g.FillEllipse(eyeH, ex - er * 0.34f, ey - er * 0.44f, er * 0.46f, er * 0.46f);
                }
            }

            g.Restore(st);
        }

        private void EvalFlightPoint(float u, out float x, out float y)
        {
            float e = u * u * (3f - 2f * u);
            x = _startX + (_targetX - _startX) * e;
            y = _startY + (_targetY - _startY) * e - 4f * u * (1f - u) * _arcLift;
        }

        private void RenderAndPresent()
        {
            if (IsDisposed || _g == null) return;
            Graphics g = _g;
            g.Clear(Color.Transparent);

            float centerScreenX, centerScreenY;
            float cx = CanvasPx * 0.5f;
            float cy = CanvasPx * 0.5f;

            if (_elapsed < FlightDuration)
            {
                float u = Math.Max(0f, Math.Min(1f, _elapsed / FlightDuration));
                EvalFlightPoint(u, out centerScreenX, out centerScreenY);

                // Subtle 3-point glow tail along the arc
                for (int i = 3; i >= 1; i--)
                {
                    float tu = u - i * 0.075f;
                    if (tu <= 0f) continue;
                    float tx, ty;
                    EvalFlightPoint(tu, out tx, out ty);
                    float ox = tx - centerScreenX;
                    float oy = ty - centerScreenY;
                    float tAlpha = (1f - i * 0.28f) * 0.55f;
                    float tr = (5.0f - i * 1.1f) * _scale;
                    if (Math.Abs(ox) < CanvasPx * 0.45f && Math.Abs(oy) < CanvasPx * 0.45f)
                    {
                        using (SolidBrush tb = new SolidBrush(Color.FromArgb((int)(205f * tAlpha), 255, 228, 152)))
                        {
                            g.FillEllipse(tb, cx + ox - tr, cy + oy - tr, tr * 2f, tr * 2f);
                        }
                    }
                }

                float fishLen = 20.0f * _scale * (1.0f + 0.14f * (float)Math.Sin(u * Math.PI));
                float dir = (_targetX >= _startX) ? 1f : -1f;
                float rot = dir * (-14f + 360f * u * 0.60f);
                DrawMiniFish(g, cx, cy, fishLen, rot, 1f);
            }
            else
            {
                centerScreenX = _targetX;
                centerScreenY = _targetY;
                float p = Math.Max(0f, Math.Min(1f, (_elapsed - FlightDuration) / BurstDuration));
                float easeOut = 1f - (1f - p) * (1f - p);
                float fade = 1f - p;

                // Soft central golden ripple ring
                float ringR = (8f + 26f * easeOut) * _scale;
                using (Pen ringPen = new Pen(Color.FromArgb((int)(145f * fade), 255, 224, 148), Math.Max(1.2f, 2.4f * _scale * (1f - p * 0.5f))))
                {
                    g.DrawEllipse(ringPen, cx - ringR, cy - ringR, ringR * 2f, ringR * 2f);
                }

                // 7 delicate warm-gold / soft-cream stardust sparkles
                for (int i = 0; i < SparkCount; i++)
                {
                    float ang = _sparkAngles[i];
                    float dist = _sparkSpeeds[i] * _scale * easeOut;
                    float sx = cx + (float)Math.Cos(ang) * dist;
                    float sy = cy + (float)Math.Sin(ang) * dist;
                    float sr = _sparkRadii[i] * _scale * (1f - p * 0.55f);
                    Color c = (i % 2 == 0)
                        ? Color.FromArgb((int)(235f * fade), 255, 245, 206)
                        : Color.FromArgb((int)(225f * fade), 255, 206, 118);
                    DrawSparkDiamond(g, sx, sy, sr, c);
                }
            }

            g.Flush();

            int winX = (int)Math.Round(centerScreenX - CanvasPx * 0.5f);
            int winY = (int)Math.Round(centerScreenY - CanvasPx * 0.5f);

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

        private static void DrawSparkDiamond(Graphics g, float x, float y, float r, Color c)
        {
            if (r < 0.4f || c.A <= 2) return;
            float inner = r * 0.36f;
            PointF[] pts = new PointF[]
            {
                new PointF(x, y - r * 1.35f),
                new PointF(x + inner, y - inner),
                new PointF(x + r * 1.35f, y),
                new PointF(x + inner, y + inner),
                new PointF(x, y + r * 1.35f),
                new PointF(x - inner, y + inner),
                new PointF(x - r * 1.35f, y),
                new PointF(x - inner, y - inner)
            };
            using (SolidBrush br = new SolidBrush(c))
            {
                g.FillPolygon(br, pts);
            }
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
