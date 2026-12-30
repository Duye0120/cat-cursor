using System;
using System.Collections.Generic;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.IO;
using Microsoft.Win32;

namespace CatCursorApp
{
    // =========================================================================
    // Minimalist Running Black Cat Icon Generator (App .ico + Tray Icon)
    // - Fluid 2D bounding cat silhouette (100% vector, zero jagged edges)
    // - Auto-adapts Windows tray icon to Light (ink) / Dark (white) taskbar
    // - True 32-bit RGBA PNG-in-ICO + progressive 2x mip-chain downsampling
    // =========================================================================
    public static class CatIconGenerator
    {
        public static int GetTrayIconSizePx()
        {
            int sz = 0;
            try { sz = Native.GetSystemMetrics(Native.SM_CXSMICON); } catch { }
            if (sz < 16) sz = 16;
            if (sz > 64) sz = 64;
            return sz;
        }

        private static bool IsTaskbarLightTheme()
        {
            try
            {
                using (RegistryKey key = Registry.CurrentUser.OpenSubKey(@"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", false))
                {
                    if (key != null)
                    {
                        object v = key.GetValue("SystemUsesLightTheme");
                        if (v is int) return ((int)v) != 0;
                    }
                }
            }
            catch { }
            return true;
        }

        public static Icon CreateTrayIcon(CatSkin skin)
        {
            int exact = GetTrayIconSizePx();
            using (Bitmap master = RenderLive3DCatMaster(skin, CatAccessory.None, 256))
            using (Bitmap nativeBmp = DownsampleHighQuality(master, exact))
            {
                return BuildPngIcon(new Bitmap[] { nativeBmp });
            }
        }

        // Renders the actual refined 3D cat for the selected skin + accessory, tightly cropped to fill icons cleanly with zero GetHicon jaggedness
        public static Bitmap RenderLive3DCatMaster(CatSkin skin, CatAccessory acc, int px)
        {
            using (Bitmap raw = new Bitmap(px, px, PixelFormat.Format32bppPArgb))
            {
                using (Graphics g = Graphics.FromImage(raw))
                {
                    Pose3D pose = CatRig3D.EvaluateClip(CatState.Sit, 0.25f, 0.25f, 0f, 0f, 0.10f, 0.04f, false, 0.5f, 0, 0);
                    CatSdfRenderer.RenderToBitmap(raw, g, px * 0.50f, px * 0.60f, px / 106f, skin, pose, -16f, false, acc);
                }

                // Auto-crop transparent margins so the 3D cat fills ~92% of the small tray icon cleanly
                int minX = px, minY = px, maxX = 0, maxY = 0;
                BitmapData bd = raw.LockBits(new Rectangle(0, 0, px, px), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
                try
                {
                    unsafe
                    {
                        byte* scan0 = (byte*)bd.Scan0;
                        int stride = bd.Stride;
                        for (int y = 0; y < px; y++)
                        {
                            byte* row = scan0 + y * stride;
                            for (int x = 0; x < px; x++)
                            {
                                if (row[x * 4 + 3] > 24)
                                {
                                    if (x < minX) minX = x;
                                    if (x > maxX) maxX = x;
                                    if (y < minY) minY = y;
                                    if (y > maxY) maxY = y;
                                }
                            }
                        }
                    }
                }
                finally
                {
                    raw.UnlockBits(bd);
                }

                Bitmap outBmp = new Bitmap(px, px, PixelFormat.Format32bppArgb);
                using (Graphics og = Graphics.FromImage(outBmp))
                {
                    ConfigureHighQuality(og);
                    og.Clear(Color.Transparent);
                    if (maxX > minX && maxY > minY)
                    {
                        int cw = maxX - minX + 1;
                        int ch = maxY - minY + 1;
                        float pad = px * 0.04f;
                        float avail = px - pad * 2f;
                        float ratio = Math.Min(avail / cw, avail / ch);
                        float dw = cw * ratio;
                        float dh = ch * ratio;
                        using (ImageAttributes ia = new ImageAttributes())
                        {
                            ia.SetWrapMode(WrapMode.TileFlipXY);
                            og.DrawImage(raw,
                                new Rectangle((int)Math.Round((px - dw) * 0.5f), (int)Math.Round((px - dh) * 0.5f), Math.Max(1, (int)Math.Round(dw)), Math.Max(1, (int)Math.Round(dh))),
                                minX, minY, cw, ch, GraphicsUnit.Pixel, ia);
                        }
                    }
                    else
                    {
                        og.DrawImageUnscaled(raw, 0, 0);
                    }
                }
                return outBmp;
            }
        }

        private static Bitmap TryLoadEmbeddedAppIcon()
        {
            try
            {
                var asm = System.Reflection.Assembly.GetExecutingAssembly();
                using (Stream st = asm.GetManifestResourceStream("CatCursorApp.AppIcon.png"))
                {
                    if (st != null)
                    {
                        using (Image img = Image.FromStream(st))
                            return new Bitmap(img);
                    }
                }
            }
            catch { }
            try
            {
                string fallback = Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "assets", "AppIcon.png");
                if (File.Exists(fallback))
                {
                    using (Image img = Image.FromFile(fallback))
                        return new Bitmap(img);
                }
            }
            catch { }
            return null;
        }

        public static Icon CreateAppWindowIcon()
        {
            using (Bitmap master = RenderAppIconMaster(256))
            using (Bitmap b16 = DownsampleHighQuality(master, 16))
            using (Bitmap b24 = DownsampleHighQuality(master, 24))
            using (Bitmap b32 = DownsampleHighQuality(master, 32))
            using (Bitmap b48 = DownsampleHighQuality(master, 48))
            using (Bitmap b64 = DownsampleHighQuality(master, 64))
            {
                return BuildPngIcon(new Bitmap[] { b16, b24, b32, b48, b64 });
            }
        }

        public static Icon CreateCatWindowIcon(CatSkin skin, CatAccessory acc, Bitmap customFrame)
        {
            Bitmap master = null;
            try
            {
                if (customFrame != null)
                {
                    const int px = 256;
                    master = new Bitmap(px, px, PixelFormat.Format32bppArgb);
                    using (Graphics g = Graphics.FromImage(master))
                    {
                        ConfigureHighQuality(g);
                        g.Clear(Color.Transparent);
                        float pad = px * 0.04f;
                        float avail = px - pad * 2f;
                        float ratio = Math.Min(avail / Math.Max(1, customFrame.Width), avail / Math.Max(1, customFrame.Height));
                        float dw = customFrame.Width * ratio;
                        float dh = customFrame.Height * ratio;
                        using (ImageAttributes ia = new ImageAttributes())
                        {
                            ia.SetWrapMode(WrapMode.TileFlipXY);
                            Rectangle dest = new Rectangle(
                                (int)Math.Round((px - dw) * 0.5f),
                                (int)Math.Round((px - dh) * 0.5f),
                                Math.Max(1, (int)Math.Round(dw)),
                                Math.Max(1, (int)Math.Round(dh)));
                            g.DrawImage(customFrame, dest, 0, 0, customFrame.Width, customFrame.Height, GraphicsUnit.Pixel, ia);
                        }
                    }
                }
                else
                {
                    master = RenderLive3DCatMaster(skin, acc, 256);
                }

                using (Bitmap b16 = DownsampleHighQuality(master, 16))
                using (Bitmap b24 = DownsampleHighQuality(master, 24))
                using (Bitmap b32 = DownsampleHighQuality(master, 32))
                using (Bitmap b48 = DownsampleHighQuality(master, 48))
                using (Bitmap b64 = DownsampleHighQuality(master, 64))
                {
                    return BuildPngIcon(new Bitmap[] { b16, b24, b32, b48, b64 });
                }
            }
            finally
            {
                if (master != null) master.Dispose();
            }
        }

        public static Icon CreateCustomTrayIcon(Bitmap src)
        {
            int exact = GetTrayIconSizePx();
            int super = Math.Max(exact * 4, 128);
            using (Bitmap hi = new Bitmap(super, super, PixelFormat.Format32bppArgb))
            using (Graphics g = Graphics.FromImage(hi))
            {
                ConfigureHighQuality(g);
                g.Clear(Color.Transparent);
                float pad = super * 0.04f;
                float avail = super - pad * 2f;
                float ratio = Math.Min(avail / Math.Max(1, src.Width), avail / Math.Max(1, src.Height));
                float w = src.Width * ratio;
                float h = src.Height * ratio;
                using (ImageAttributes ia = new ImageAttributes())
                {
                    ia.SetWrapMode(WrapMode.TileFlipXY);
                    Rectangle dest = new Rectangle(
                        (int)Math.Round((super - w) * 0.5f),
                        (int)Math.Round((super - h) * 0.5f),
                        Math.Max(1, (int)Math.Round(w)),
                        Math.Max(1, (int)Math.Round(h)));
                    g.DrawImage(src, dest, 0, 0, src.Width, src.Height, GraphicsUnit.Pixel, ia);
                }
                using (Bitmap nativeBmp = DownsampleHighQuality(hi, exact))
                {
                    return BuildPngIcon(new Bitmap[] { nativeBmp });
                }
            }
        }

        public static void ExportMultiSizeIco(string outputPath)
        {
            int[] sizes = new int[] { 16, 20, 24, 32, 48, 64, 128, 256 };
            List<Bitmap> frames = new List<Bitmap>(sizes.Length);
            try
            {
                using (Bitmap master = RenderAppIconMaster(1024))
                using (Bitmap tight = RenderRunningCatTile(1024, 0.025f, false))
                {
                    for (int i = 0; i < sizes.Length; i++)
                    {
                        Bitmap src = (sizes[i] <= 32) ? tight : master;
                        frames.Add(DownsampleHighQuality(src, sizes[i]));
                    }
                    string dir = Path.GetDirectoryName(outputPath);
                    if (!string.IsNullOrEmpty(dir))
                    {
                        if (!Directory.Exists(dir)) Directory.CreateDirectory(dir);
                        using (Bitmap png512 = DownsampleHighQuality(master, 512))
                        {
                            png512.Save(Path.Combine(dir, "AppIcon.png"), ImageFormat.Png);
                        }
                    }
                }
                byte[] bytes = EncodePngIcoBytes(frames);
                File.WriteAllBytes(outputPath, bytes);
            }
            finally
            {
                for (int i = 0; i < frames.Count; i++) frames[i].Dispose();
            }
        }

        public static void ExportIconQaSheet(string outputPath)
        {
            using (Bitmap sheet = new Bitmap(760, 340, PixelFormat.Format32bppArgb))
            using (Graphics g = Graphics.FromImage(sheet))
            using (Font font = new Font("Segoe UI", 9.5f, FontStyle.Bold))
            using (SolidBrush darkTxt = new SolidBrush(Color.FromArgb(255, 36, 35, 33)))
            using (SolidBrush lightTxt = new SolidBrush(Color.FromArgb(255, 232, 230, 226)))
            using (Bitmap appMaster = RenderAppIconMaster(512))
            using (Bitmap appTight = RenderRunningCatTile(512, 0.025f, false))
            using (Bitmap lightTray = RenderTrayHeadMaster(CatSkin.Siamese, 256, true))
            using (Bitmap darkTray = RenderTrayHeadMaster(CatSkin.Siamese, 256, false))
            {
                ConfigureHighQuality(g);
                g.Clear(Color.FromArgb(255, 240, 241, 244));
                using (SolidBrush darkStrip = new SolidBrush(Color.FromArgb(255, 26, 28, 34)))
                    g.FillRectangle(darkStrip, 0, 178, 760, 162);

                g.DrawString("App Icon (128 / 64 / 32 / 16)", font, darkTxt, 20, 12);
                int[] appSizes = new int[] { 128, 64, 32, 16 };
                int x = 20;
                for (int i = 0; i < appSizes.Length; i++)
                {
                    int sz = appSizes[i];
                    using (Bitmap b = DownsampleHighQuality(sz <= 32 ? appTight : appMaster, sz))
                        g.DrawImageUnscaled(b, x, 36 + (128 - sz) / 2);
                    x += sz + 18;
                }

                g.DrawString("Tray Icon - Light Taskbar (64 / 32 / 24 / 20 / 16)", font, darkTxt, 370, 12);
                int[] tSizes = new int[] { 64, 32, 24, 20, 16 };
                int tx = 370;
                for (int i = 0; i < tSizes.Length; i++)
                {
                    int sz = tSizes[i];
                    using (Bitmap b = DownsampleHighQuality(lightTray, sz))
                        g.DrawImageUnscaled(b, tx, 62 + (64 - sz) / 2);
                    tx += sz + 22;
                }

                g.DrawString("App Icon on Dark (128 / 48 / 24)", font, lightTxt, 20, 190);
                int dx = 20;
                int[] dApp = new int[] { 128, 48, 24 };
                for (int i = 0; i < dApp.Length; i++)
                {
                    int sz = dApp[i];
                    using (Bitmap b = DownsampleHighQuality(sz <= 32 ? appTight : appMaster, sz))
                        g.DrawImageUnscaled(b, dx, 212 + (116 - sz) / 2);
                    dx += sz + 20;
                }

                g.DrawString("Tray Icon - Dark Taskbar (64 / 32 / 24 / 20 / 16)", font, lightTxt, 370, 190);
                tx = 370;
                for (int i = 0; i < tSizes.Length; i++)
                {
                    int sz = tSizes[i];
                    using (Bitmap b = DownsampleHighQuality(darkTray, sz))
                        g.DrawImageUnscaled(b, tx, 232 + (64 - sz) / 2);
                    tx += sz + 22;
                }

                sheet.Save(outputPath, ImageFormat.Png);
            }
        }

        public static Bitmap RenderAppIconMaster(int px)
        {
            using (Bitmap embedded = TryLoadEmbeddedAppIcon())
            {
                if (embedded != null)
                {
                    if (embedded.Width == px && embedded.Height == px)
                        return new Bitmap(embedded);
                    return DownsampleHighQuality(embedded, px);
                }
            }
            return RenderRunningCatTile(px, 0.055f, true);
        }

        public static Bitmap RenderTrayHeadMaster(CatSkin skin, int px)
        {
            return RenderTrayHeadMaster(skin, px, IsTaskbarLightTheme());
        }

        private static Bitmap RenderTrayHeadMaster(CatSkin skin, int px, bool lightTaskbar)
        {
            Bitmap bmp = new Bitmap(px, px, PixelFormat.Format32bppArgb);
            using (Graphics g = Graphics.FromImage(bmp))
            {
                ConfigureHighQuality(g);
                g.Clear(Color.Transparent);
                float ox = px * 0.02f;
                float oy = px * 0.02f;
                float s = (px * 0.96f) / 100f;
                Color bodyCol = lightTaskbar ? Color.FromArgb(255, 20, 22, 27) : Color.FromArgb(255, 246, 247, 250);
                Color eyeCol = lightTaskbar ? Color.FromArgb(255, 255, 255, 255) : Color.FromArgb(255, 24, 26, 32);
                DrawRunningCat(g, ox, oy, s, bodyCol, eyeCol);
            }
            return bmp;
        }

        private static Bitmap RenderRunningCatTile(int px, float marginPct, bool withShadow)
        {
            Bitmap bmp = new Bitmap(px, px, PixelFormat.Format32bppArgb);
            using (Graphics g = Graphics.FromImage(bmp))
            {
                ConfigureHighQuality(g);
                g.Clear(Color.Transparent);

                float m = px * marginPct;
                float box = px - 2f * m;
                float rad = box * 0.238f;

                if (withShadow)
                {
                    for (int i = 4; i >= 1; i--)
                    {
                        float exp = i * (px * 0.0045f);
                        int alpha = 10 - i * 2;
                        using (GraphicsPath sp = CreateRoundedRect(m - exp * 0.4f, m + px * 0.012f - exp * 0.2f, box + exp * 0.8f, box + exp * 0.8f, rad + exp * 0.4f))
                        using (SolidBrush sb = new SolidBrush(Color.FromArgb(alpha, 15, 20, 32)))
                            g.FillPath(sb, sp);
                    }
                }

                using (GraphicsPath tile = CreateRoundedRect(m, m, box, box, rad))
                using (LinearGradientBrush bg = new LinearGradientBrush(
                    new PointF(0f, m), new PointF(0f, m + box),
                    Color.White, Color.FromArgb(255, 240, 242, 246)))
                using (Pen border = new Pen(Color.FromArgb(255, 218, 222, 230), Math.Max(1.0f, px * 0.012f)))
                {
                    g.FillPath(bg, tile);
                    g.DrawPath(border, tile);
                }

                float ox = m + box * 0.07f;
                float oy = m + box * 0.07f;
                float s = (box * 0.86f) / 100f;
                DrawRunningCat(g, ox, oy, s, Color.FromArgb(255, 18, 20, 24), Color.White);
            }
            return bmp;
        }

        // Minimalist bounding running cat silhouette facing left (pure vector curves)
        private static void DrawRunningCat(Graphics g, float ox, float oy, float s, Color bodyColor, Color eyeColor)
        {
            using (GraphicsPath cat = new GraphicsPath())
            using (SolidBrush bodyB = new SolidBrush(bodyColor))
            using (SolidBrush eyeB = new SolidBrush(eyeColor))
            {
                cat.AddBezier(ox + 9.5f * s, oy + 42.5f * s, ox + 10.5f * s, oy + 36.5f * s, ox + 13.5f * s, oy + 34.0f * s, ox + 15.5f * s, oy + 31.5f * s);
                cat.AddBezier(ox + 15.5f * s, oy + 31.5f * s, ox + 16.0f * s, oy + 24.5f * s, ox + 18.0f * s, oy + 21.5f * s, ox + 20.5f * s, oy + 22.8f * s);
                cat.AddBezier(ox + 20.5f * s, oy + 22.8f * s, ox + 22.5f * s, oy + 24.0f * s, ox + 24.5f * s, oy + 28.0f * s, ox + 26.2f * s, oy + 29.5f * s);
                cat.AddBezier(ox + 26.2f * s, oy + 29.5f * s, ox + 28.8f * s, oy + 24.2f * s, ox + 31.5f * s, oy + 22.5f * s, ox + 33.8f * s, oy + 24.5f * s);
                cat.AddBezier(ox + 33.8f * s, oy + 24.5f * s, ox + 35.8f * s, oy + 26.5f * s, ox + 35.8f * s, oy + 33.0f * s, ox + 35.5f * s, oy + 37.5f * s);
                cat.AddBezier(ox + 35.5f * s, oy + 37.5f * s, ox + 45.0f * s, oy + 37.0f * s, ox + 56.0f * s, oy + 38.5f * s, ox + 64.5f * s, oy + 41.5f * s);
                cat.AddBezier(ox + 64.5f * s, oy + 41.5f * s, ox + 75.5f * s, oy + 39.2f * s, ox + 87.5f * s, oy + 40.5f * s, ox + 94.5f * s, oy + 45.8f * s);
                cat.AddBezier(ox + 94.5f * s, oy + 45.8f * s, ox + 96.2f * s, oy + 47.2f * s, ox + 94.8f * s, oy + 50.2f * s, ox + 91.5f * s, oy + 49.5f * s);
                cat.AddBezier(ox + 91.5f * s, oy + 49.5f * s, ox + 84.0f * s, oy + 46.2f * s, ox + 74.5f * s, oy + 45.8f * s, ox + 67.5f * s, oy + 48.2f * s);
                cat.AddBezier(ox + 67.5f * s, oy + 48.2f * s, ox + 73.5f * s, oy + 52.5f * s, ox + 80.0f * s, oy + 58.2f * s, ox + 82.8f * s, oy + 61.8f * s);
                cat.AddBezier(ox + 82.8f * s, oy + 61.8f * s, ox + 84.2f * s, oy + 63.8f * s, ox + 81.8f * s, oy + 66.8f * s, ox + 78.2f * s, oy + 65.5f * s);
                cat.AddBezier(ox + 78.2f * s, oy + 65.5f * s, ox + 74.0f * s, oy + 63.8f * s, ox + 69.5f * s, oy + 61.2f * s, ox + 67.5f * s, oy + 60.5f * s);
                cat.AddBezier(ox + 67.5f * s, oy + 60.5f * s, ox + 70.8f * s, oy + 66.0f * s, ox + 73.2f * s, oy + 71.5f * s, ox + 72.5f * s, oy + 74.8f * s);
                cat.AddBezier(ox + 72.5f * s, oy + 74.8f * s, ox + 71.8f * s, oy + 77.2f * s, ox + 68.0f * s, oy + 77.2f * s, ox + 65.5f * s, oy + 74.2f * s);
                cat.AddBezier(ox + 65.5f * s, oy + 74.2f * s, ox + 60.8f * s, oy + 68.5f * s, ox + 56.5f * s, oy + 63.0f * s, ox + 51.5f * s, oy + 59.5f * s);
                cat.AddBezier(ox + 51.5f * s, oy + 59.5f * s, ox + 43.0f * s, oy + 57.5f * s, ox + 35.0f * s, oy + 57.0f * s, ox + 29.0f * s, oy + 57.5f * s);
                cat.AddBezier(ox + 29.0f * s, oy + 57.5f * s, ox + 23.5f * s, oy + 61.0f * s, ox + 18.0f * s, oy + 64.5f * s, ox + 14.0f * s, oy + 64.2f * s);
                cat.AddBezier(ox + 14.0f * s, oy + 64.2f * s, ox + 10.5f * s, oy + 63.8f * s, ox + 10.5f * s, oy + 60.0f * s, ox + 13.5f * s, oy + 58.2f * s);
                cat.AddBezier(ox + 13.5f * s, oy + 58.2f * s, ox + 10.2f * s, oy + 58.0f * s, ox + 8.5f * s, oy + 55.2f * s, ox + 11.2f * s, oy + 52.8f * s);
                cat.AddBezier(ox + 11.2f * s, oy + 52.8f * s, ox + 14.2f * s, oy + 50.2f * s, ox + 17.5f * s, oy + 49.5f * s, ox + 18.8f * s, oy + 48.5f * s);
                cat.AddBezier(ox + 18.8f * s, oy + 48.5f * s, ox + 13.5f * s, oy + 48.2f * s, ox + 8.8f * s, oy + 46.2f * s, ox + 9.5f * s, oy + 42.5f * s);
                cat.CloseFigure();

                g.FillPath(bodyB, cat);

                // Two crisp bright eyes looking forward
                g.FillEllipse(eyeB, ox + 14.8f * s, oy + 36.8f * s, 3.8f * s, 4.4f * s);
                g.FillEllipse(eyeB, ox + 22.8f * s, oy + 37.2f * s, 3.8f * s, 4.4f * s);
            }
        }

        public static GraphicsPath CreateRoundedRect(float x, float y, float w, float h, float radius)
        {
            GraphicsPath path = new GraphicsPath();
            float d = Math.Min(radius * 2f, Math.Min(w, h));
            if (d <= 0.5f)
            {
                path.AddRectangle(new RectangleF(x, y, w, h));
                return path;
            }
            path.AddArc(x, y, d, d, 180f, 90f);
            path.AddArc(x + w - d, y, d, d, 270f, 90f);
            path.AddArc(x + w - d, y + h - d, d, d, 0f, 90f);
            path.AddArc(x, y + h - d, d, d, 90f, 90f);
            path.CloseFigure();
            return path;
        }

        // Crisp vector accessory icons shared across SettingsForm chips and cards
        public static void DrawAccessoryVectorIcon(Graphics g, float cx, float cy, float sz, CatAccessory acc, bool onDark, float dpi)
        {
            float r = sz * 0.5f;
            if (acc == CatAccessory.None)
            {
                Color c = onDark ? Color.FromArgb(220, 255, 255, 255) : Color.FromArgb(255, 118, 126, 142);
                using (Pen p = new Pen(c, Math.Max(1.4f, 1.5f * dpi)))
                {
                    g.DrawEllipse(p, cx - r * 0.78f, cy - r * 0.78f, r * 1.56f, r * 1.56f);
                    g.DrawLine(p, cx - r * 0.52f, cy + r * 0.52f, cx + r * 0.52f, cy - r * 0.52f);
                }
            }
            else if (acc == CatAccessory.BellCollar)
            {
                using (Pen cp = new Pen(Color.FromArgb(255, 224, 68, 62), Math.Max(2.2f, 2.4f * dpi)) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                    g.DrawArc(cp, cx - r * 0.95f, cy - r * 0.75f, r * 1.90f, r * 1.10f, 18f, 144f);
                float br = r * 0.44f;
                using (SolidBrush bb = new SolidBrush(Color.FromArgb(255, 248, 198, 56)))
                    g.FillEllipse(bb, cx - br, cy + r * 0.06f, br * 2f, br * 2f);
                using (SolidBrush sh = new SolidBrush(Color.FromArgb(230, 255, 255, 235)))
                    g.FillEllipse(sh, cx - br * 0.45f, cy + r * 0.20f, br * 0.50f, br * 0.40f);
            }
            else if (acc == CatAccessory.Scarf)
            {
                Color mint = Color.FromArgb(255, 76, 196, 166);
                Color mintDeep = Color.FromArgb(255, 50, 164, 138);
                using (GraphicsPath tail = CreateRoundedRect(cx + r * 0.14f, cy - r * 0.10f, r * 0.54f, r * 0.98f, 2.2f * dpi))
                using (SolidBrush tb = new SolidBrush(mintDeep))
                    g.FillPath(tb, tail);
                using (GraphicsPath band = CreateRoundedRect(cx - r * 0.92f, cy - r * 0.45f, r * 1.84f, r * 0.68f, 3.2f * dpi))
                using (SolidBrush bb = new SolidBrush(mint))
                    g.FillPath(bb, band);
            }
            else if (acc == CatAccessory.Sunglasses)
            {
                Color frame = onDark ? Color.FromArgb(255, 238, 196, 98) : Color.FromArgb(255, 52, 56, 66);
                Color lens = onDark ? Color.FromArgb(255, 78, 92, 118) : Color.FromArgb(255, 28, 34, 44);
                using (Pen fp = new Pen(frame, Math.Max(1.4f, 1.5f * dpi)))
                using (SolidBrush lb = new SolidBrush(lens))
                {
                    g.DrawLine(fp, cx - r * 0.20f, cy - r * 0.15f, cx + r * 0.20f, cy - r * 0.15f);
                    g.FillEllipse(lb, cx - r * 0.98f, cy - r * 0.40f, r * 0.84f, r * 0.78f);
                    g.FillEllipse(lb, cx + r * 0.14f, cy - r * 0.40f, r * 0.84f, r * 0.78f);
                    g.DrawEllipse(fp, cx - r * 0.98f, cy - r * 0.40f, r * 0.84f, r * 0.78f);
                    g.DrawEllipse(fp, cx + r * 0.14f, cy - r * 0.40f, r * 0.84f, r * 0.78f);
                }
            }
            else if (acc == CatAccessory.PinkBow)
            {
                Color pink = Color.FromArgb(255, 244, 114, 160);
                Color pinkDeep = Color.FromArgb(255, 224, 78, 132);
                PointF[] leftWing = new PointF[]
                {
                    new PointF(cx, cy),
                    new PointF(cx - r * 0.92f, cy - r * 0.58f),
                    new PointF(cx - r * 0.92f, cy + r * 0.58f)
                };
                PointF[] rightWing = new PointF[]
                {
                    new PointF(cx, cy),
                    new PointF(cx + r * 0.92f, cy - r * 0.58f),
                    new PointF(cx + r * 0.92f, cy + r * 0.58f)
                };
                using (SolidBrush pb = new SolidBrush(pink))
                using (SolidBrush kb = new SolidBrush(pinkDeep))
                {
                    g.FillPolygon(pb, leftWing);
                    g.FillPolygon(pb, rightWing);
                    float kr = r * 0.30f;
                    g.FillEllipse(kb, cx - kr, cy - kr, kr * 2f, kr * 2f);
                }
            }
            else if (acc == CatAccessory.Tangerine)
            {
                // Vibrant plump tangerine + brown stem + tilted green leaf
                using (SolidBrush ob = new SolidBrush(Color.FromArgb(255, 255, 140, 26)))
                    g.FillEllipse(ob, cx - r * 0.88f, cy - r * 0.52f, r * 1.76f, r * 1.40f);
                using (SolidBrush sh = new SolidBrush(Color.FromArgb(145, 255, 226, 178)))
                    g.FillEllipse(sh, cx - r * 0.52f, cy - r * 0.32f, r * 0.56f, r * 0.36f);
                using (Pen sp = new Pen(Color.FromArgb(255, 92, 59, 30), Math.Max(1.6f, 1.7f * dpi)) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                    g.DrawLine(sp, cx, cy - r * 0.48f, cx + r * 0.06f, cy - r * 0.88f);
                PointF[] leaf = new PointF[]
                {
                    new PointF(cx + r * 0.05f, cy - r * 0.62f),
                    new PointF(cx + r * 0.52f, cy - r * 1.00f),
                    new PointF(cx + r * 0.86f, cy - r * 0.68f),
                    new PointF(cx + r * 0.34f, cy - r * 0.46f)
                };
                using (SolidBrush lb = new SolidBrush(Color.FromArgb(255, 71, 184, 86)))
                    g.FillClosedCurve(lb, leaf, FillMode.Alternate, 0.45f);
            }
            else if (acc == CatAccessory.Crown)
            {
                // Warm golden 5-point royal crown + front ruby gem
                PointF[] crownPts = new PointF[]
                {
                    new PointF(cx - r * 0.86f, cy + r * 0.62f),
                    new PointF(cx - r * 0.96f, cy - r * 0.34f),
                    new PointF(cx - r * 0.46f, cy + r * 0.08f),
                    new PointF(cx, cy - r * 0.72f),
                    new PointF(cx + r * 0.46f, cy + r * 0.08f),
                    new PointF(cx + r * 0.96f, cy - r * 0.34f),
                    new PointF(cx + r * 0.86f, cy + r * 0.62f)
                };
                using (SolidBrush gb = new SolidBrush(Color.FromArgb(255, 246, 200, 76)))
                using (Pen gp = new Pen(Color.FromArgb(255, 198, 146, 28), Math.Max(1.0f, 1.0f * dpi)) { LineJoin = LineJoin.Round })
                {
                    g.FillPolygon(gb, crownPts);
                    g.DrawPolygon(gp, crownPts);
                }
                using (SolidBrush ruby = new SolidBrush(Color.FromArgb(255, 232, 59, 85)))
                {
                    float jr = r * 0.23f;
                    g.FillEllipse(ruby, cx - jr, cy + r * 0.14f, jr * 2f, jr * 2f);
                }
                using (SolidBrush pearl = new SolidBrush(Color.FromArgb(255, 255, 232, 138)))
                {
                    float pr = r * 0.13f;
                    g.FillEllipse(pearl, cx - pr, cy - r * 0.84f, pr * 2f, pr * 2f);
                    g.FillEllipse(pearl, cx - r * 0.98f - pr * 0.5f, cy - r * 0.44f, pr * 1.8f, pr * 1.8f);
                    g.FillEllipse(pearl, cx + r * 0.98f - pr * 1.3f, cy - r * 0.44f, pr * 1.8f, pr * 1.8f);
                }
            }
            else if (acc == CatAccessory.Headphones)
            {
                // Matte charcoal headband + symmetric ear cups + warm orange rings
                Color dark = onDark ? Color.FromArgb(255, 232, 236, 244) : Color.FromArgb(255, 43, 46, 53);
                Color accent = Color.FromArgb(255, 255, 140, 26);
                using (Pen hp = new Pen(dark, Math.Max(2.2f, 2.3f * dpi)) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                    g.DrawArc(hp, cx - r * 0.80f, cy - r * 0.78f, r * 1.60f, r * 1.48f, 180f, 180f);
                using (GraphicsPath cupL = CreateRoundedRect(cx - r * 1.00f, cy - r * 0.08f, r * 0.46f, r * 0.84f, 2.2f * dpi))
                using (GraphicsPath cupR = CreateRoundedRect(cx + r * 0.54f, cy - r * 0.08f, r * 0.46f, r * 0.84f, 2.2f * dpi))
                using (SolidBrush db = new SolidBrush(dark))
                using (Pen ap = new Pen(accent, Math.Max(1.3f, 1.4f * dpi)))
                {
                    g.FillPath(db, cupL);
                    g.FillPath(db, cupR);
                    g.DrawLine(ap, cx - r * 0.86f, cy + r * 0.14f, cx - r * 0.86f, cy + r * 0.54f);
                    g.DrawLine(ap, cx + r * 0.86f, cy + r * 0.14f, cx + r * 0.86f, cy + r * 0.54f);
                }
            }
        }

        private static Bitmap DownsampleHighQuality(Bitmap src, int targetPx)
        {
            Bitmap cur = src;
            bool ownsCur = false;
            try
            {
                while (cur.Width > targetPx * 2)
                {
                    int nextPx = Math.Max(targetPx, cur.Width / 2);
                    Bitmap next = ResizeStep(cur, nextPx);
                    if (ownsCur) cur.Dispose();
                    cur = next;
                    ownsCur = true;
                }
                return ResizeStep(cur, targetPx);
            }
            finally
            {
                if (ownsCur && cur != null) cur.Dispose();
            }
        }

        private static Bitmap ResizeStep(Bitmap src, int targetPx)
        {
            Bitmap dst = new Bitmap(targetPx, targetPx, PixelFormat.Format32bppArgb);
            using (Graphics g = Graphics.FromImage(dst))
            {
                ConfigureHighQuality(g);
                g.Clear(Color.Transparent);
                using (ImageAttributes ia = new ImageAttributes())
                {
                    ia.SetWrapMode(WrapMode.TileFlipXY);
                    g.DrawImage(src, new Rectangle(0, 0, targetPx, targetPx), 0, 0, src.Width, src.Height, GraphicsUnit.Pixel, ia);
                }
            }
            return dst;
        }

        private static void ConfigureHighQuality(Graphics g)
        {
            g.SmoothingMode = SmoothingMode.HighQuality;
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.CompositingQuality = CompositingQuality.HighQuality;
        }

        private static byte[] EncodePngIcoBytes(IList<Bitmap> frames)
        {
            List<byte[]> pngData = new List<byte[]>(frames.Count);
            for (int i = 0; i < frames.Count; i++)
            {
                using (MemoryStream ps = new MemoryStream())
                {
                    frames[i].Save(ps, ImageFormat.Png);
                    pngData.Add(ps.ToArray());
                }
            }

            using (MemoryStream ms = new MemoryStream())
            using (BinaryWriter bw = new BinaryWriter(ms))
            {
                bw.Write((ushort)0);
                bw.Write((ushort)1);
                bw.Write((ushort)frames.Count);

                int offset = 6 + 16 * frames.Count;
                for (int i = 0; i < frames.Count; i++)
                {
                    int w = frames[i].Width;
                    int h = frames[i].Height;
                    bw.Write((byte)(w >= 256 ? 0 : w));
                    bw.Write((byte)(h >= 256 ? 0 : h));
                    bw.Write((byte)0);
                    bw.Write((byte)0);
                    bw.Write((ushort)1);
                    bw.Write((ushort)32);
                    bw.Write((uint)pngData[i].Length);
                    bw.Write((uint)offset);
                    offset += pngData[i].Length;
                }
                for (int i = 0; i < pngData.Count; i++)
                {
                    bw.Write(pngData[i]);
                }
                bw.Flush();
                return ms.ToArray();
            }
        }

        private static Icon BuildPngIcon(IList<Bitmap> frames)
        {
            byte[] bytes = EncodePngIcoBytes(frames);
            using (MemoryStream ms = new MemoryStream(bytes))
            {
                return new Icon(ms);
            }
        }
    }
}
