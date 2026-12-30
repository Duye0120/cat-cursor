using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace CatCursorApp
{
    // 100% click-through fourth-wall close-up overlay:
    // Beat 1 (0.00..0.30s): smooth zoom close to the "screen glass"
    // Beat 2 (0.30..1.80s): warm milky breath fog + fluffy paw stamp leaving rosy plum-blossom toe beans
    // Beat 3 (1.80..3.85s): shy/happy squint slide down + fog & paw print softly fade away
    // Zero redraw when hidden/idle. All GDI/DIB/Bitmap handles strictly paired and disposed.
    internal sealed class ScreenGlassForm : Form
    {
        public const float Beat1End = 0.30f;
        public const float PawStampTime = 0.65f;
        public const float Beat2End = 1.80f;
        public const float CatSlideEnd = 2.65f;
        public const float TotalDuration = 3.85f;
        public const float RestoreCatTime = 2.28f;

        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _bmp;
        private Graphics _g;
        private int _canvasPx = 0;

        private Bitmap _bakedCurBmp;
        private Bitmap _bakedShyBmp;

        private bool _active = false;
        private float _elapsed = 0f;
        private int _winX = 0;
        private int _winY = 0;
        private CatSkin _skin = CatSkin.Siamese;

        public bool IsActive { get { return _active; } }
        public float Elapsed { get { return _elapsed; } }
        public int CanvasSize { get { return _canvasPx; } }

        public ScreenGlassForm()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Width = 340;
            Height = 340;
            EnsureSurface(340);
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

        private static int ComputeCanvasPx(float catScale)
        {
            float factor = Math.Max(0.76f, Math.Min(1.22f, catScale / 0.78f));
            int px = (int)Math.Round(340f * factor);
            if ((px & 1) != 0) px++;
            return px;
        }

        private void EnsureSurface(int px)
        {
            if (_canvasPx == px && _bmp != null && _g != null && _memDc != IntPtr.Zero) return;
            ReleaseSurface();

            _canvasPx = px;
            Width = px;
            Height = px;

            _screenDc = Native.GetDC(IntPtr.Zero);
            _memDc = Native.CreateCompatibleDC(_screenDc);

            Native.BITMAPINFO bmi = new Native.BITMAPINFO();
            bmi.bmiHeader.biSize = (uint)Marshal.SizeOf(typeof(Native.BITMAPINFOHEADER));
            bmi.bmiHeader.biWidth = px;
            bmi.bmiHeader.biHeight = -px; // top-down DIB
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0;

            _hDib = Native.CreateDIBSection(_memDc, ref bmi, 0, out _dibBitsPtr, IntPtr.Zero, 0);
            _hOldObj = Native.SelectObject(_memDc, _hDib);

            _bmp = new Bitmap(px, px, px * 4, PixelFormat.Format32bppPArgb, _dibBitsPtr);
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
            _canvasPx = 0;
        }

        private void ReleaseBakedBitmaps()
        {
            if (_bakedCurBmp != null) { _bakedCurBmp.Dispose(); _bakedCurBmp = null; }
            if (_bakedShyBmp != null) { _bakedShyBmp.Dispose(); _bakedShyBmp = null; }
        }

        private static Bitmap BakeCloseUpFrame(int px, CatSkin skin, CatAccessory accessory, float nightWarmth, bool shySmile)
        {
            float bakeScale = (px / 340f) * 3.05f;
            Pose3D pose = CatRig3D.EvaluateClip(
                CatState.Sit, 0.5f, 0f, 0f, 0f,
                0f, 0f, false, 0f, 0, 0,
                0f, 0f, 0f, 0f, 0f, 0f, 0f, 0f);
            pose.RootYaw = 0f;
            pose.RootPitch = 0f;
            pose.RootRoll = 0f;
            pose.HeadYaw = 0f;
            pose.NightWarmth = nightWarmth;

            if (!shySmile)
            {
                // Curious wide round eyes pressing nose close to the glass
                pose.HeadPitch = -0.10f;
                pose.HeadRoll = 0.04f;
                pose.EyeOpen = 1.15f;
                pose.EyeLookX = 0f;
                pose.EyeLookY = 0f;
                pose.EyeHappy = 0.06f;
                pose.EarLPitch = 0.24f;
                pose.EarRPitch = 0.24f;
                pose.EarLSplay = -0.04f;
                pose.EarRSplay = -0.04f;
            }
            else
            {
                // Shy happy squinted eyes when slipping away
                pose.HeadPitch = 0.07f;
                pose.HeadRoll = -0.09f;
                pose.EyeOpen = 0.16f;
                pose.EyeHappy = 0.94f;
                pose.EarLPitch = 0.10f;
                pose.EarRPitch = 0.10f;
                pose.EarLSplay = 0.12f;
                pose.EarRSplay = 0.12f;
            }

            // Position the face cleanly in the center of the canvas with room for ears, sticker outline & breath fog
            float drawCx = px * 0.5f;
            float drawCy = px * 0.5f + 10f * (px / 340f);

            Bitmap bmp = new Bitmap(px, px, PixelFormat.Format32bppPArgb);
            Rectangle rect = new Rectangle(0, 0, px, px);
            BitmapData data = bmp.LockBits(rect, ImageLockMode.WriteOnly, PixelFormat.Format32bppPArgb);
            try
            {
                unsafe
                {
                    byte* ptr = (byte*)data.Scan0.ToPointer();
                    int totalBytes = Math.Abs(data.Stride) * px;
                    for (int i = 0; i < totalBytes; i += 4)
                    {
                        ptr[i] = 0; ptr[i + 1] = 0; ptr[i + 2] = 0; ptr[i + 3] = 0;
                    }
                }
                using (Graphics bg = Graphics.FromImage(bmp))
                {
                    CatSdfRenderer.RenderToBuffer(
                        data.Scan0, px, px, data.Stride, bg,
                        drawCx, drawCy, bakeScale, skin, pose, 0f, false, accessory);
                }
            }
            finally
            {
                bmp.UnlockBits(data);
            }
            return bmp;
        }

        private static Bitmap BakeCustomSkinFrame(int px, Bitmap customFrame)
        {
            Bitmap bmp = new Bitmap(px, px, PixelFormat.Format32bppPArgb);
            using (Graphics bg = Graphics.FromImage(bmp))
            {
                bg.Clear(Color.Transparent);
                bg.SmoothingMode = SmoothingMode.HighQuality;
                bg.InterpolationMode = InterpolationMode.HighQualityBicubic;
                bg.PixelOffsetMode = PixelOffsetMode.HighQuality;

                int srcW = customFrame.Width;
                int srcH = customFrame.Height;
                if (srcW > 0 && srcH > 0)
                {
                    float maxDim = px * 0.72f;
                    float fit = Math.Min(maxDim / srcW, maxDim / srcH);
                    float dw = srcW * fit;
                    float dh = srcH * fit;
                    float dx = (px - dw) * 0.5f;
                    float dy = px * 0.54f - dh * 0.5f;
                    bg.DrawImage(customFrame, dx, dy, dw, dh);
                }
            }
            return bmp;
        }

        public void StartShow(Rectangle workArea, float catX, float catScale, CatSkin skin, CatAccessory accessory, float nightWarmth, Bitmap customFrame = null)
        {
            if (IsDisposed) return;
            int px = ComputeCanvasPx(catScale);
            EnsureSurface(px);
            ReleaseBakedBitmaps();

            _skin = skin;
            if (customFrame != null)
            {
                _bakedCurBmp = BakeCustomSkinFrame(px, customFrame);
                _bakedShyBmp = (Bitmap)_bakedCurBmp.Clone();
            }
            else
            {
                _bakedCurBmp = BakeCloseUpFrame(px, skin, accessory, nightWarmth, false);
                _bakedShyBmp = BakeCloseUpFrame(px, skin, accessory, nightWarmth, true);
            }

            if (workArea.IsEmpty)
            {
                Screen ps = Screen.PrimaryScreen;
                workArea = (ps != null && !ps.WorkingArea.IsEmpty) ? ps.WorkingArea : new Rectangle(0, 0, 1920, 1080);
            }

            float targetCenterX = Clamp(catX, workArea.Left + px * 0.52f, workArea.Right - px * 0.52f);
            _winX = (int)Math.Round(targetCenterX - px * 0.5f);
            _winY = workArea.Bottom - px - 6;
            if (_winY < workArea.Top + 8) _winY = workArea.Top + 8;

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
            ReleaseBakedBitmaps();
        }

        internal void RenderAtForProbe(float elapsedSec, Rectangle workArea, float catScale, CatSkin skin, CatAccessory accessory)
        {
            if (!_active)
            {
                int px = ComputeCanvasPx(catScale);
                EnsureSurface(px);
                ReleaseBakedBitmaps();
                _skin = skin;
                _bakedCurBmp = BakeCloseUpFrame(px, skin, accessory, 0f, false);
                _bakedShyBmp = BakeCloseUpFrame(px, skin, accessory, 0f, true);
                _winX = workArea.Left;
                _winY = workArea.Top;
                _active = true;
            }
            _elapsed = elapsedSec;
            DrawFrame();
        }

        private void RenderAndPresent()
        {
            if (IsDisposed || _g == null) return;
            DrawFrame();

            if (!IsHandleCreated) CreateHandle();
            if (!Visible) Show();

            Native.POINT dstPt = new Native.POINT { x = _winX, y = _winY };
            Native.POINT srcPt = new Native.POINT { x = 0, y = 0 };
            Native.SIZE sz = new Native.SIZE { cx = _canvasPx, cy = _canvasPx };
            Native.BLENDFUNCTION bf = new Native.BLENDFUNCTION
            {
                BlendOp = Native.AC_SRC_OVER,
                BlendFlags = 0,
                SourceConstantAlpha = 255,
                AlphaFormat = Native.AC_SRC_ALPHA
            };
            Native.UpdateLayeredWindow(Handle, _screenDc, ref dstPt, ref sz, _memDc, ref srcPt, 0, ref bf, Native.ULW_ALPHA);
        }

        private void DrawFrame()
        {
            Graphics g = _g;
            int px = _canvasPx;
            float unit = px / 340f;
            g.Clear(Color.Transparent);

            float t = _elapsed;

            // Compute subtle Q-elastic shake when paw slaps the glass at 0.65s
            float shakeX = 0f, shakeY = 0f;
            if (t >= PawStampTime && t < PawStampTime + 0.14f)
            {
                float sp = (t - PawStampTime) / 0.14f;
                float decay = (1f - sp) * (1f - sp);
                shakeX = (float)Math.Sin(sp * Math.PI * 5.0) * 3.8f * unit * decay;
                shakeY = (float)Math.Cos(sp * Math.PI * 4.0) * 3.2f * unit * decay;
            }

            // 1. Cat close-up bitmap (Beat 1 zoom-in, Beat 2 curious breathing, Beat 3 shy slide-down)
            if (t < CatSlideEnd)
            {
                float catScale = 1f;
                float catOffsetY = 0f;
                float catAlpha = 1f;
                float catTilt = 0f;
                Bitmap srcBmp = _bakedCurBmp;

                if (t < Beat1End)
                {
                    float u = Clamp(t / Beat1End, 0f, 1f);
                    catScale = 0.56f + 0.44f * EaseOutBack(u);
                    float eOut = 1f - (1f - u) * (1f - u);
                    catOffsetY = (1f - eOut) * 52f * unit;
                    catAlpha = 0.35f + 0.65f * Math.Min(1f, u * 1.4f);
                }
                else if (t < Beat2End)
                {
                    float bt = t - Beat1End;
                    catScale = 1.0f + 0.016f * (float)Math.Sin(bt * 4.2f);
                    catOffsetY = (float)Math.Sin(bt * 2.1f) * 1.6f * unit;
                }
                else
                {
                    srcBmp = _bakedShyBmp ?? _bakedCurBmp;
                    float u = Clamp((t - Beat2End) / (CatSlideEnd - Beat2End), 0f, 1f);
                    float eIn = u * u * (2.2f - 1.2f * u);
                    catOffsetY = eIn * px * 0.56f;
                    catScale = 1.0f - 0.14f * eIn;
                    catTilt = -6.5f * eIn;
                    catAlpha = 1f - Clamp((u - 0.25f) / 0.75f, 0f, 1f);
                }

                if (srcBmp != null && catAlpha > 0.01f)
                {
                    GraphicsState st = g.Save();
                    g.TranslateTransform(px * 0.5f + shakeX, px * 0.56f + catOffsetY + shakeY);
                    if (Math.Abs(catTilt) > 0.05f) g.RotateTransform(catTilt);
                    g.ScaleTransform(catScale, catScale);
                    DrawBitmapWithAlpha(g, srcBmp, -px * 0.5f, -px * 0.56f, px, px, catAlpha);
                    g.Restore(st);
                }
            }

            // 2. Milky-white breath fog on the glass (Beat 2 exhale, Beat 3 gentle evaporate)
            float fogAlpha = 0f;
            float fogSpread = 1f;
            if (t >= Beat1End && t < TotalDuration)
            {
                if (t < 0.72f)
                {
                    float u = Clamp((t - Beat1End) / 0.42f, 0f, 1f);
                    fogAlpha = 1f - (1f - u) * (1f - u);
                    fogSpread = 0.52f + 0.48f * fogAlpha;
                }
                else if (t < CatSlideEnd)
                {
                    float pulse = 0.88f + 0.12f * (float)Math.Sin((t - 0.72f) * 3.8f);
                    fogAlpha = pulse;
                    fogSpread = 1.0f + 0.08f * (float)Math.Sin((t - 0.72f) * 2.4f);
                }
                else
                {
                    float u = Clamp((t - CatSlideEnd) / (TotalDuration - CatSlideEnd), 0f, 1f);
                    fogAlpha = 0.88f * (1f - u) * (1f - u * 0.35f);
                    fogSpread = 1.04f + 0.14f * u;
                }
            }

            if (fogAlpha > 0.015f)
            {
                float fogCx = px * 0.50f + shakeX * 0.3f;
                float fogCy = px * 0.56f + shakeY * 0.3f;
                DrawBreathFog(g, fogCx, fogCy, unit * fogSpread, fogAlpha);
            }

            // 3. Cute paw slap & rosy plum-blossom paw print on the glass
            if (t >= PawStampTime && t < TotalDuration)
            {
                float pt = t - PawStampTime;
                float printAlpha;
                if (pt < 0.06f) printAlpha = pt / 0.06f;
                else if (t < CatSlideEnd) printAlpha = 0.94f;
                else
                {
                    float u = Clamp((t - CatSlideEnd) / (TotalDuration - CatSlideEnd), 0f, 1f);
                    printAlpha = 0.94f * (1f - u) * (1f - u * 0.4f);
                }

                float pawCx = px * 0.67f;
                float pawCy = px * 0.59f;

                // Brief translucent fluffy paw cuff slapping down (0.65..1.45s)
                if (t < 1.45f)
                {
                    float slapScale = (pt < 0.07f) ? (1.28f - 0.28f * (pt / 0.07f)) : 1.0f;
                    float pawFade = (t < 1.12f) ? 1f : Clamp(1f - (t - 1.12f) / 0.33f, 0f, 1f);
                    DrawFluffyPawBack(g, pawCx + shakeX * 0.6f, pawCy + shakeY * 0.6f, unit * slapScale, pawFade * 0.90f, _skin);
                }

                // Crisp rosy plum-blossom toe-bean print left on the steamed glass
                if (printAlpha > 0.015f)
                {
                    float printPop = (pt < 0.08f) ? (0.86f + 0.14f * EaseOutBack(pt / 0.08f)) : 1.0f;
                    DrawPlumBlossomPawPrint(g, pawCx, pawCy, unit * printPop, printAlpha);
                }
            }

            g.Flush();
        }

        private static void DrawBitmapWithAlpha(Graphics g, Bitmap bmp, float x, float y, float w, float h, float alpha)
        {
            if (alpha >= 0.995f)
            {
                g.DrawImage(bmp, x, y, w, h);
                return;
            }
            ColorMatrix cm = new ColorMatrix();
            cm.Matrix33 = Clamp(alpha, 0f, 1f);
            using (ImageAttributes ia = new ImageAttributes())
            {
                ia.SetColorMatrix(cm, ColorMatrixFlag.Default, ColorAdjustType.Bitmap);
                Rectangle dst = new Rectangle((int)Math.Round(x), (int)Math.Round(y), (int)Math.Round(w), (int)Math.Round(h));
                g.DrawImage(bmp, dst, 0, 0, bmp.Width, bmp.Height, GraphicsUnit.Pixel, ia);
            }
        }

        private static void DrawBreathFog(Graphics g, float cx, float cy, float unit, float alpha)
        {
            DrawSoftMistPuff(g, cx, cy, 82f * unit, 52f * unit, Color.FromArgb((int)(145f * alpha), 255, 253, 250));
            DrawSoftMistPuff(g, cx - 28f * unit, cy + 6f * unit, 52f * unit, 34f * unit, Color.FromArgb((int)(105f * alpha), 248, 250, 255));
            DrawSoftMistPuff(g, cx + 30f * unit, cy - 4f * unit, 56f * unit, 36f * unit, Color.FromArgb((int)(110f * alpha), 255, 252, 248));
            DrawSoftMistPuff(g, cx, cy - 10f * unit, 44f * unit, 26f * unit, Color.FromArgb((int)(95f * alpha), 255, 255, 255));
        }

        private static void DrawSoftMistPuff(Graphics g, float cx, float cy, float rx, float ry, Color centerCol)
        {
            if (rx < 2f || ry < 2f || centerCol.A <= 1) return;
            using (GraphicsPath path = new GraphicsPath())
            {
                path.AddEllipse(cx - rx, cy - ry, rx * 2f, ry * 2f);
                using (PathGradientBrush pgb = new PathGradientBrush(path))
                {
                    pgb.CenterPoint = new PointF(cx, cy);
                    pgb.CenterColor = centerCol;
                    pgb.SurroundColors = new Color[] { Color.FromArgb(0, centerCol.R, centerCol.G, centerCol.B) };
                    g.FillPath(pgb, path);
                }
            }
        }

        private static void DrawFluffyPawBack(Graphics g, float cx, float cy, float unit, float alpha, CatSkin skin)
        {
            Color furColor = (skin == CatSkin.DarkTabby)
                ? Color.FromArgb((int)(230f * alpha), 94, 88, 92)
                : Color.FromArgb((int)(238f * alpha), 246, 238, 226);
            Color rimColor = Color.FromArgb((int)(242f * alpha), 255, 255, 255);

            GraphicsState st = g.Save();
            g.TranslateTransform(cx, cy);
            g.RotateTransform(-12f);

            float r = 30f * unit;
            using (SolidBrush rimBr = new SolidBrush(rimColor))
            using (SolidBrush furBr = new SolidBrush(furColor))
            {
                // Crisp outer white sticker border for the slapping paw
                g.FillEllipse(rimBr, -r - 4f * unit, -r * 0.92f - 4f * unit, (r + 4f * unit) * 2f, (r * 0.92f + 4f * unit) * 2f);
                g.FillEllipse(rimBr, -r * 0.85f - 3f * unit, r * 0.25f, r * 1.70f + 6f * unit, r * 1.45f);
                // Fluffy fur pad body + arm wrist receding slightly down-right
                g.FillEllipse(furBr, -r, -r * 0.92f, r * 2f, r * 1.84f);
                g.FillEllipse(furBr, -r * 0.82f, r * 0.30f, r * 1.64f, r * 1.35f);
            }

            g.Restore(st);
        }

        private static void DrawPlumBlossomPawPrint(Graphics g, float cx, float cy, float unit, float alpha)
        {
            GraphicsState st = g.Save();
            g.TranslateTransform(cx, cy);
            g.RotateTransform(-12f);

            // Soft foggy halo around the whole paw print so it looks pressed onto steamed glass
            DrawSoftMistPuff(g, 0f, -1f * unit, 38f * unit, 36f * unit, Color.FromArgb((int)(88f * alpha), 255, 232, 238));

            Color padOuter = Color.FromArgb((int)(120f * alpha), 248, 174, 194);
            Color padCore = Color.FromArgb((int)(228f * alpha), 244, 142, 168);
            Color padHi = Color.FromArgb((int)(155f * alpha), 255, 212, 224);

            // 1 plump rounded heart-like main palm pad
            using (GraphicsPath palm = new GraphicsPath())
            {
                palm.AddEllipse(-17.5f * unit, -3.5f * unit, 35f * unit, 23.5f * unit);
                using (SolidBrush brOut = new SolidBrush(padOuter))
                using (SolidBrush brCore = new SolidBrush(padCore))
                using (SolidBrush brHi = new SolidBrush(padHi))
                {
                    g.FillEllipse(brOut, -19.5f * unit, -5.5f * unit, 39f * unit, 27.5f * unit);
                    g.FillPath(brCore, palm);
                    g.FillEllipse(brHi, -10.5f * unit, 1.5f * unit, 13f * unit, 6.5f * unit);
                }
            }

            // 4 rosy plum-blossom toe beans arched cleanly above the main palm pad
            float[] tx = new float[] { -20.5f, -7.8f, 7.8f, 20.5f };
            float[] ty = new float[] { -8.5f, -19.5f, -19.5f, -8.5f };
            float[] tr = new float[] { -26f, -9f, 9f, 26f };
            float[] rx = new float[] { 6.2f, 6.8f, 6.8f, 6.2f };
            float[] ry = new float[] { 8.0f, 8.8f, 8.8f, 8.0f };

            using (SolidBrush brOut = new SolidBrush(padOuter))
            using (SolidBrush brCore = new SolidBrush(padCore))
            using (SolidBrush brHi = new SolidBrush(padHi))
            {
                for (int i = 0; i < 4; i++)
                {
                    GraphicsState ts = g.Save();
                    g.TranslateTransform(tx[i] * unit, ty[i] * unit);
                    g.RotateTransform(tr[i]);
                    float w = rx[i] * unit;
                    float h = ry[i] * unit;
                    g.FillEllipse(brOut, -(w + 1.8f * unit), -(h + 1.8f * unit), (w + 1.8f * unit) * 2f, (h + 1.8f * unit) * 2f);
                    g.FillEllipse(brCore, -w, -h, w * 2f, h * 2f);
                    g.FillEllipse(brHi, -w * 0.48f, -h * 0.56f, w * 0.72f, h * 0.52f);
                    g.Restore(ts);
                }
            }

            g.Restore(st);
        }

        private static float EaseOutBack(float t)
        {
            float x = Clamp(t, 0f, 1f) - 1f;
            const float c1 = 1.70158f;
            const float c3 = c1 + 1f;
            return 1f + c3 * x * x * x + c1 * x * x;
        }

        private static float Clamp(float v, float lo, float hi)
        {
            return v < lo ? lo : (v > hi ? hi : v);
        }

        protected override void Dispose(bool disposing)
        {
            ReleaseBakedBitmaps();
            ReleaseSurface();
            base.Dispose(disposing);
        }
    }
}
