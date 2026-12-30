using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace CatCursorApp
{
    // Lightweight 100% click-through floating creamy cat treat stick overlay (96x96).
    // Never steals focus, never blocks clicks, never hijacks the system cursor.
    internal sealed class TreatStickForm : Form
    {
        private const int CanvasPx = 96;

        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _bmp;
        private Graphics _g;
        private bool _isPopping = false;

        public bool IsPopping
        {
            get { return _isPopping; }
            set { _isPopping = value; }
        }

        public void HideImmediate()
        {
            _isPopping = false;
            if (!IsDisposed && Visible) Hide();
        }

        public TreatStickForm()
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
            bmi.bmiHeader.biHeight = -CanvasPx;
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

        // Updates stick position relative to cursor, draws shortened sleeve + squeezed puree tip,
        // and returns screen coordinates of the creamy puree mouth tip so cats aim accurately.
        public void UpdateStick(
            int mouseX, int mouseY, Rectangle workArea,
            float progress, float timeSec, float fadeScale, float fadeAlpha,
            out float tipScreenX, out float tipScreenY)
        {
            float p = Math.Max(0f, Math.Min(1f, progress));
            int winX = mouseX + 26;
            int winY = mouseY + 24;
            if (!workArea.IsEmpty)
            {
                if (winX + CanvasPx > workArea.Right) winX = workArea.Right - CanvasPx;
                if (winY + CanvasPx > workArea.Bottom) winY = workArea.Bottom - CanvasPx;
                if (winX < workArea.Left) winX = workArea.Left;
                if (winY < workArea.Top) winY = workArea.Top;
            }

            tipScreenX = winX + 24f;
            tipScreenY = winY + 22f;

            DrawTreatFrame(p, timeSec, fadeScale, fadeAlpha);

            if (!IsHandleCreated) CreateHandle();
            if (!Visible) Show();

            Native.POINT dstPt = new Native.POINT { x = winX, y = winY };
            Native.POINT srcPt = new Native.POINT { x = 0, y = 0 };
            Native.SIZE sz = new Native.SIZE { cx = CanvasPx, cy = CanvasPx };
            Native.BLENDFUNCTION bf = new Native.BLENDFUNCTION
            {
                BlendOp = Native.AC_SRC_OVER,
                BlendFlags = 0,
                SourceConstantAlpha = (byte)Math.Max(0, Math.Min(255, (int)Math.Round(fadeAlpha * 255f))),
                AlphaFormat = Native.AC_SRC_ALPHA
            };
            Native.UpdateLayeredWindow(Handle, _screenDc, ref dstPt, ref sz, _memDc, ref srcPt, 0, ref bf, Native.ULW_ALPHA);
        }

        private void DrawTreatFrame(float progress, float timeSec, float fadeScale, float fadeAlpha)
        {
            Graphics g = _g;
            g.Clear(Color.Transparent);
            if (fadeAlpha <= 0.01f || fadeScale <= 0.05f) return;

            float bob = (float)Math.Sin(timeSec * 5.2f) * 1.4f;
            GraphicsState st = g.Save();
            try
            {
                g.TranslateTransform(26f, 24f + bob);
                if (Math.Abs(fadeScale - 1f) > 0.005f)
                {
                    g.TranslateTransform(18f, 18f);
                    g.ScaleTransform(fadeScale, fadeScale);
                    g.TranslateTransform(-18f, -18f);
                }
                g.RotateTransform(42f); // Diagonal held pose pointing tip upper-left toward cat

                // Tube visibly shrinks as the cat licks it down (58px -> 14px)
                float fullLen = 58f;
                float tubeLen = fullLen * (1f - progress * 0.76f);
                float tubeW = 20f;
                float topY = -tubeW * 0.5f;

                // Soft warm drop shadow for floating depth
                using (GraphicsPath shadowP = CatIconGenerator.CreateRoundedRect(2f, topY + 2.5f, tubeLen + 6f, tubeW, 4f))
                using (SolidBrush sb = new SolidBrush(Color.FromArgb(46, 30, 20, 12)))
                    g.FillPath(sb, shadowP);

                // Flattened crimped tail end (wrinkled foil showing squeeze progress!)
                float crimpW = 7f + progress * 6f;
                using (GraphicsPath crimpP = CatIconGenerator.CreateRoundedRect(tubeLen - 2f, topY + 1.5f, crimpW, tubeW - 3f, 2f))
                using (SolidBrush cb = new SolidBrush(Color.FromArgb(255, 242, 224, 198)))
                using (Pen cp = new Pen(Color.FromArgb(255, 198, 134, 92), 1.1f))
                {
                    g.FillPath(cb, crimpP);
                    g.DrawPath(cp, crimpP);
                    int pleats = progress > 0.45f ? 3 : 2;
                    for (int i = 1; i <= pleats; i++)
                    {
                        float px = tubeLen + crimpW * (i / (float)(pleats + 1));
                        g.DrawLine(cp, px, topY + 2.5f, px, topY + tubeW - 2.5f);
                    }
                }

                // Warm cream body sleeve with coral-orange stripes
                using (GraphicsPath bodyP = CatIconGenerator.CreateRoundedRect(0f, topY, tubeLen, tubeW, 3.5f))
                using (LinearGradientBrush bodyGrad = new LinearGradientBrush(
                    new RectangleF(0f, topY, Math.Max(4f, tubeLen), tubeW),
                    Color.FromArgb(255, 255, 248, 232),
                    Color.FromArgb(255, 250, 232, 202),
                    LinearGradientMode.Vertical))
                {
                    g.FillPath(bodyGrad, bodyP);

                    g.SetClip(bodyP);
                    using (SolidBrush stripeB = new SolidBrush(Color.FromArgb(255, 255, 127, 77)))
                    {
                        g.FillRectangle(stripeB, 0f, topY + 2f, tubeLen, 4.2f);
                        g.FillRectangle(stripeB, 0f, topY + tubeW - 6.2f, tubeLen, 4.2f);
                    }
                    // Tiny diagonal decorative foil chevron band
                    if (tubeLen > 24f)
                    {
                        using (SolidBrush bandB = new SolidBrush(Color.FromArgb(230, 255, 168, 120)))
                            g.FillRectangle(bandB, tubeLen * 0.42f, topY, 6f, tubeW);
                    }
                    // Top glossy highlight
                    using (SolidBrush hiB = new SolidBrush(Color.FromArgb(115, 255, 255, 255)))
                        g.FillRectangle(hiB, 2f, topY + 1.2f, Math.Max(2f, tubeLen - 4f), 3.0f);
                    g.ResetClip();

                    using (Pen outline = new Pen(Color.FromArgb(255, 186, 108, 66), 1.35f))
                        g.DrawPath(outline, bodyP);
                }

                // Creamy squeezed puree dollop peeking out of the open left tip!
                float creamScale = progress < 0.85f ? 1f : Math.Max(0.25f, 1f - (progress - 0.85f) / 0.15f * 0.75f);
                float creamR = (6.8f + (float)Math.Sin(timeSec * 9f) * 0.45f) * creamScale;
                using (SolidBrush creamShadow = new SolidBrush(Color.FromArgb(140, 224, 184, 138)))
                    g.FillEllipse(creamShadow, -creamR * 1.15f, -creamR * 0.78f + 1.2f, creamR * 2.0f, creamR * 1.56f);
                using (SolidBrush creamB = new SolidBrush(Color.FromArgb(255, 255, 241, 214)))
                using (Pen creamPen = new Pen(Color.FromArgb(220, 224, 182, 134), 1.0f))
                {
                    g.FillEllipse(creamB, -creamR * 1.15f, -creamR * 0.82f, creamR * 1.95f, creamR * 1.64f);
                    g.DrawEllipse(creamPen, -creamR * 1.15f, -creamR * 0.82f, creamR * 1.95f, creamR * 1.64f);
                }
                using (SolidBrush creamGlint = new SolidBrush(Color.FromArgb(215, 255, 255, 255)))
                    g.FillEllipse(creamGlint, -creamR * 0.82f, -creamR * 0.56f, creamR * 0.68f, creamR * 0.46f);

                // Tiny cheerful sparkle near tip when actively being licked
                if (progress > 0.01f && progress < 0.96f)
                {
                    float tw = 0.55f + 0.45f * (float)Math.Sin(timeSec * 14f);
                    float sx = -creamR * 1.25f;
                    float sy = -creamR * 0.95f;
                    float sr = 3.2f * tw;
                    using (Pen sp = new Pen(Color.FromArgb((int)(210 * tw), 255, 232, 148), 1.4f) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                    {
                        g.DrawLine(sp, sx - sr, sy, sx + sr, sy);
                        g.DrawLine(sp, sx, sy - sr, sx, sy + sr);
                    }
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
