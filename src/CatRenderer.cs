using System;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;

namespace CatCursorApp
{
    // =========================================================================
    // Tray Icon Generator + 3D SDF Contact Sheet Preview + Frame Benchmark
    // =========================================================================
    public static class CatRenderer
    {
        public static Icon CreateTrayIcon(CatSkin skin)
        {
            using (Bitmap hi = new Bitmap(96, 96, PixelFormat.Format32bppPArgb))
            using (Graphics hg = Graphics.FromImage(hi))
            {
                Pose3D pose = CatRig3D.EvaluateClip(CatState.Sit, 0f, 0f, 0f, 0f, 0f, 0f, false, 0.5f, 0, 0);
                CatSdfRenderer.RenderToBitmap(hi, hg, 48f, 52f, 0.78f, skin, pose, 16f, false);
                return CreateIconFromBitmap(hi);
            }
        }

        public static Icon CreateIconFromBitmap(Bitmap src)
        {
            using (Bitmap bmp = new Bitmap(32, 32, PixelFormat.Format32bppArgb))
            using (Graphics g = Graphics.FromImage(bmp))
            {
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                g.Clear(Color.Transparent);
                float ratio = Math.Min(30f / Math.Max(1, src.Width), 30f / Math.Max(1, src.Height));
                float w = src.Width * ratio;
                float h = src.Height * ratio;
                g.DrawImage(src, (32f - w) * 0.5f, (32f - h) * 0.5f, w, h);
                IntPtr hIcon = bmp.GetHicon();
                try
                {
                    using (Icon tmp = Icon.FromHandle(hIcon))
                    {
                        return (Icon)tmp.Clone();
                    }
                }
                finally
                {
                    Native.DestroyIcon(hIcon);
                }
            }
        }

        // High-res visual QA contact sheet: Row 1 = 6 sculpted coats, Row 2 = 6 reactions, Row 3 = 6 more reactions/360 spin/bones
        public static void ExportPreviewSheet(string outputPath)
        {
            const int cols = 6;
            const int rows = 3;
            const int cellW = 190;
            const int cellH = 210;

            using (Bitmap sheet = new Bitmap(cols * cellW, rows * cellH, PixelFormat.Format32bppArgb))
            using (Graphics sg = Graphics.FromImage(sheet))
            using (Bitmap cellBmp = new Bitmap(cellW, cellW, PixelFormat.Format32bppPArgb))
            using (Graphics cg = Graphics.FromImage(cellBmp))
            using (Font labelFont = new Font("Segoe UI", 10.5f, FontStyle.Bold))
            using (SolidBrush labelBrush = new SolidBrush(Color.FromArgb(255, 42, 42, 46)))
            using (StringFormat sf = new StringFormat { Alignment = StringAlignment.Center })
            {
                sg.SmoothingMode = SmoothingMode.AntiAlias;
                sg.TextRenderingHint = System.Drawing.Text.TextRenderingHint.AntiAliasGridFit;
                sg.Clear(Color.FromArgb(255, 238, 238, 236));

                // Row 0: 3D Accessories & New Cindy-Inspired Poses Showcase!
                CatSkin[] coats = new CatSkin[]
                {
                    CatSkin.Siamese, CatSkin.DarkTabby, CatSkin.Siamese,
                    CatSkin.DarkTabby, CatSkin.Siamese, CatSkin.DarkTabby
                };
                CatAccessory[] cAccs = new CatAccessory[]
                {
                    CatAccessory.BellCollar, CatAccessory.Sunglasses, CatAccessory.PinkBow,
                    CatAccessory.Scarf, CatAccessory.BellCollar, CatAccessory.BellCollar
                };
                CatState[] cStates = new CatState[]
                {
                    CatState.Sit, CatState.Sit, CatState.Sit,
                    CatState.Sit, CatState.Carried, CatState.WindowPeek
                };
                float[] cYaws = new float[] { -16f, -14f, -16f, 16f, 0f, -12f };
                float[] cSquash = new float[] { 0f, 0f, 0.9f, 0f, 0f, 0f };
                float[] cSwing = new float[] { 0f, 0f, 0f, 0f, 0.65f, 0f };
                string[] coatNames = new string[]
                {
                    "Red Bell Collar", "Aviator Shades", "Pink Bow + Pet Squish",
                    "Mint Knit Scarf", "Picked Up (Scruff)", "Window Edge Peek"
                };
                for (int c = 0; c < 6; c++)
                {
                    Pose3D pose = CatRig3D.EvaluateClip(cStates[c], 0.35f, 0.4f, 1.2f, 0f, 0.12f, 0.10f, false, 0.5f, 0, 0, cSquash[c], cSwing[c], 0f);
                    CatSdfRenderer.RenderToBitmap(cellBmp, cg, cellW * 0.5f, cellW * 0.54f, 1.05f, coats[c], pose, cYaws[c], false, cAccs[c]);
                    sg.DrawImageUnscaled(cellBmp, c * cellW, 0);
                    sg.DrawString(coatNames[c], labelFont, labelBrush, new RectangleF(c * cellW, cellW - 8, cellW, 24), sf);
                }

                // Row 1: Core reactions (Black cat)
                CatState[] r1States = new CatState[]
                {
                    CatState.LeftPaw, CatState.BothPaws, CatState.Drag,
                    CatState.Roll, CatState.Meow, CatState.Loading
                };
                float[] r1Times = new float[] { 0.18f, 0.24f, 0.8f, 0.3f, 0.45f, 0.8f };
                float[] r1Yaws = new float[] { 25f, 10f, 45f, 22f, 20f, 0f };
                string[] r1Names = new string[]
                {
                    "Left Click", "Middle Click", "Drag / Stretch",
                    "Scroll Roll", "Volume Meow", "Loading"
                };
                for (int c = 0; c < 6; c++)
                {
                    Pose3D pose = CatRig3D.EvaluateClip(r1States[c], r1Times[c], 0.9f, 2.2f, 28f, 0f, 0f, r1States[c] == CatState.Meow, 0.7f, 0, 0);
                    CatSdfRenderer.RenderToBitmap(cellBmp, cg, cellW * 0.5f, cellW * 0.56f, 1.02f, (c % 2 == 0) ? CatSkin.Siamese : CatSkin.DarkTabby, pose, r1Yaws[c], false);
                    sg.DrawImageUnscaled(cellBmp, c * cellW, cellH);
                    sg.DrawString(r1Names[c], labelFont, labelBrush, new RectangleF(c * cellW, cellH + cellW - 8, cellW, 24), sf);
                }

                // Row 2: Signature 360° spins, Sleep, Typing, Back-3/4 view, Show Bones
                for (int c = 0; c < 6; c++)
                {
                    Pose3D pose;
                    CatSkin sk = CatSkin.DarkTabby;
                    float yaw = 22f;
                    bool bones = false;
                    string title;
                    if (c == 0)
                    {
                        pose = CatRig3D.EvaluateClip(CatState.Purr, 0.75f, 0.8f, 0f, 0f, 0f, 0f, false, 0.5f, 0, 0);
                        title = "Purr & Turn 360°";
                    }
                    else if (c == 1)
                    {
                        pose = CatRig3D.EvaluateClip(CatState.SpinAndFall, 1.85f, 1.85f, 0f, 0f, 0f, 0f, false, 0.5f, 0, 0);
                        title = "Spin & Fall";
                    }
                    else if (c == 2)
                    {
                        pose = CatRig3D.EvaluateClip(CatState.Sleep, 1.2f, 1.2f, 0f, 0f, 0f, 0f, false, 0.5f, 0, 0);
                        title = "Sleep (Zzz)";
                    }
                    else if (c == 3)
                    {
                        pose = CatRig3D.EvaluateClip(CatState.Typing, 0.08f, 0.4f, 0f, 0f, 0f, 0f, false, 0.5f, 0, 10);
                        sk = CatSkin.Siamese;
                        title = "Typing Bongo";
                    }
                    else if (c == 4)
                    {
                        pose = CatRig3D.EvaluateClip(CatState.Walk, 0.4f, 0.4f, 1.8f, 0f, 0f, 0f, false, 0.5f, 0, 0);
                        sk = CatSkin.Siamese;
                        yaw = 135f;
                        title = "Walk Rear 135°";
                    }
                    else
                    {
                        pose = CatRig3D.EvaluateClip(CatState.Walk, 0.4f, 0.4f, 1.8f, 0f, 0f, 0f, false, 0.5f, 0, 0);
                        yaw = 42f;
                        bones = true;
                        title = "Show 3D Bones";
                    }
                    CatSdfRenderer.RenderToBitmap(cellBmp, cg, cellW * 0.5f, cellW * 0.56f, 1.02f, sk, pose, yaw, bones);
                    sg.DrawImageUnscaled(cellBmp, c * cellW, cellH * 2);
                    sg.DrawString(title, labelFont, labelBrush, new RectangleF(c * cellW, cellH * 2 + cellW - 8, cellW, 24), sf);
                }

                sheet.Save(outputPath, ImageFormat.Png);
            }
        }

        // Comic VFX overlays reused by CustomSkins (GIF/PNG/ZIP packs like Mica)
        public static void DrawOverlays(
            Graphics g, float cx, float cy, float scale, CatSkin skin, CatState state,
            float st, float gt, bool showSpeechMeow, float volumeScalar, int typingHand, int typingCombo)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            float s = scale * 0.88f;

            if (showSpeechMeow)
            {
                float pop = 0.9f + 0.12f * (float)Math.Sin(Math.Min(1f, st * 4f) * Math.PI);
                float bw = 78f * s * pop;
                float bh = 25f * s * pop;
                float bx = cx - bw * 0.5f;
                float by = cy - 66f * s;
                using (GraphicsPath gp = new GraphicsPath())
                using (SolidBrush bg = new SolidBrush(Color.White))
                using (Pen border = new Pen(Color.FromArgb(255, 18, 18, 22), Math.Max(1.5f, 2f * s)))
                {
                    float d = bh * 0.96f;
                    gp.AddArc(bx, by, d, d, 180, 90);
                    gp.AddArc(bx + bw - d, by, d, d, 270, 90);
                    gp.AddArc(bx + bw - d, by + bh - d, d, d, 0, 90);
                    gp.AddArc(bx, by + bh - d, d, d, 90, 90);
                    gp.CloseFigure();
                    g.FillPath(bg, gp);
                    g.DrawPath(border, gp);
                }
                using (Font f = new Font("Segoe UI", Math.Max(7.2f, 9.4f * s * pop), FontStyle.Bold))
                using (SolidBrush tb = new SolidBrush(Color.FromArgb(255, 18, 18, 22)))
                using (StringFormat sf = new StringFormat { Alignment = StringAlignment.Center, LineAlignment = StringAlignment.Center, FormatFlags = StringFormatFlags.NoClip })
                {
                    g.DrawString("MEOW!", f, tb, new RectangleF(bx - 2f, by, bw + 4f, bh + 1f), sf);
                }
            }

            if (state == CatState.Tired)
            {
                float dropPhase = (gt * 0.95f) % 1f;
                int a = (int)(230 * (float)Math.Sin(dropPhase * Math.PI));
                if (a > 12)
                {
                    float dx = cx + 22f * s;
                    float dy = cy - 30f * s + dropPhase * 12f * s;
                    float dr = 4.2f * s;
                    using (GraphicsPath gp = new GraphicsPath())
                    using (SolidBrush br = new SolidBrush(Color.FromArgb(a, 118, 198, 250)))
                    {
                        gp.AddBezier(dx, dy - dr * 1.35f, dx - dr * 1.1f, dy + dr * 0.25f, dx - dr * 0.85f, dy + dr * 1.15f, dx, dy + dr * 1.15f);
                        gp.AddBezier(dx, dy + dr * 1.15f, dx + dr * 0.85f, dy + dr * 1.15f, dx + dr * 1.1f, dy + dr * 0.25f, dx, dy - dr * 1.35f);
                        gp.CloseFigure();
                        g.FillPath(br, gp);
                    }
                }
            }
            else if (state == CatState.Sleep)
            {
                for (int i = 0; i < 3; i++)
                {
                    float ph = (gt * 0.42f + i * 0.33f) % 1f;
                    int alpha = (int)(225 * (float)Math.Sin(ph * Math.PI));
                    if (alpha > 10)
                    {
                        using (Font f = new Font("Segoe UI", Math.Max(7f, (8.5f + ph * 4.5f) * s), FontStyle.Bold))
                        using (SolidBrush br = new SolidBrush(Color.FromArgb(alpha, 95, 102, 118)))
                        {
                            g.DrawString("Z", f, br, cx + (16f + ph * 16f) * s, cy - (24f + ph * 28f) * s);
                        }
                    }
                }
            }
            else if (state == CatState.Purr || (state == CatState.Typing && typingCombo >= 8))
            {
                for (int i = 0; i < 3; i++)
                {
                    float ph = (gt * 1.1f + i * 0.33f) % 1f;
                    int alpha = (int)(240 * (float)Math.Sin(ph * Math.PI));
                    if (alpha > 8)
                    {
                        float x = cx + ((i - 1) * 22f) * s;
                        float y = cy - (38f + ph * 22f) * s;
                        float r = 4.6f * s;
                        using (GraphicsPath gp = new GraphicsPath())
                        using (SolidBrush br = new SolidBrush(Color.FromArgb(alpha, 234, 183, 60)))
                        {
                            gp.AddBezier(x, y + r * 0.65f, x - r * 1.15f, y - r * 0.1f, x - r * 0.65f, y - r * 1.15f, x, y - r * 0.35f);
                            gp.AddBezier(x, y - r * 0.35f, x + r * 0.65f, y - r * 1.15f, x + r * 1.15f, y - r * 0.1f, x, y + r * 0.65f);
                            g.FillPath(br, gp);
                        }
                    }
                }
            }
            else if (state == CatState.SpinAndFall || (state == CatState.Typing && typingHand == 2))
            {
                for (int i = 0; i < 3; i++)
                {
                    float ang = gt * 4.5f + i * (float)(Math.PI * 2.0 / 3.0);
                    float sx = cx + (float)Math.Cos(ang) * 24f * s;
                    float sy = cy - 42f * s + (float)Math.Sin(ang) * 7f * s;
                    float r = 5.2f * s;
                    float ri = r * 0.36f;
                    PointF[] pts = new PointF[8];
                    for (int k = 0; k < 8; k++)
                    {
                        float a = k * (float)(Math.PI / 4.0);
                        float rad = (k % 2 == 0) ? r : ri;
                        pts[k] = new PointF(sx + (float)Math.Cos(a) * rad, sy + (float)Math.Sin(a) * rad);
                    }
                    using (SolidBrush br = new SolidBrush(Color.FromArgb(245, 234, 183, 60))) g.FillPolygon(br, pts);
                }
            }
        }

        // Real p50/p95/p99 frame-time benchmark comparing Hardware D3D11 GPU vs CPU fallback
        public static string RunBenchmark(int frames)
        {
            var ci = System.Globalization.CultureInfo.InvariantCulture;
            System.Text.StringBuilder sb = new System.Text.StringBuilder();

            using (Bitmap bmp = new Bitmap(220, 220, PixelFormat.Format32bppPArgb))
            using (Graphics g = Graphics.FromImage(bmp))
            using (GpuSdfRenderer gpu = new GpuSdfRenderer(220, 220))
            {
                sb.AppendLine("GPU D3D11 Available: " + gpu.IsAvailable + (gpu.IsAvailable ? "" : (" (" + gpu.InitError + ")")));

                if (gpu.IsAvailable)
                {
                    BitmapData bd = bmp.LockBits(new Rectangle(0, 0, 220, 220), ImageLockMode.ReadWrite, PixelFormat.Format32bppPArgb);
                    try
                    {
                        // Warmup GPU pipeline
                        Pose3D wp = CatRig3D.EvaluateClip(CatState.Walk, 0.3f, 0.3f, 1.5f, 0f, 0f, 0f, false, 0.5f, 0, 0);
                        gpu.RenderToBuffer(bd.Scan0, bd.Stride, g, 110f, 128f, 0.78f, CatSkin.Siamese, wp, 22f, false);

                        double[] times = new double[frames];
                        Stopwatch sw = new Stopwatch();
                        for (int i = 0; i < frames; i++)
                        {
                            Pose3D pose = CatRig3D.EvaluateClip(CatState.Walk, (i * 0.02f) % 2.2f, i * 0.02f, i * 0.3f, 0f, 0.3f, -0.2f, false, 0.5f, 0, 0);
                            sw.Restart();
                            gpu.RenderToBuffer(bd.Scan0, bd.Stride, g, 110f, 128f, 0.78f, (CatSkin)(i % 2), pose, (i * 12f) % 360f - 180f, false);
                            sw.Stop();
                            times[i] = sw.Elapsed.TotalMilliseconds;
                        }
                        Array.Sort(times);
                        double avg = 0;
                        for (int i = 0; i < frames; i++) avg += times[i];
                        avg /= Math.Max(1, frames);
                        sb.AppendLine(string.Format(ci, "GPU D3D11 ({0} frames): avg={1:0.00} ms | p50={2:0.00} ms | p95={3:0.00} ms | p99={4:0.00} ms ({5:0} max FPS)",
                            frames, avg, times[frames / 2], times[(int)(frames * 0.95)], times[Math.Min(frames - 1, (int)(frames * 0.99))], 1000.0 / Math.Max(0.01, avg)));
                    }
                    finally
                    {
                        bmp.UnlockBits(bd);
                    }

                    // Also export a GPU visual check image alongside bench if requested
                    Pose3D checkP = CatRig3D.EvaluateClip(CatState.Sit, 0.4f, 0.4f, 0f, 0f, 0.3f, -0.15f, false, 0.5f, 0, 0);
                    BitmapData bd2 = bmp.LockBits(new Rectangle(0, 0, 220, 220), ImageLockMode.ReadWrite, PixelFormat.Format32bppPArgb);
                    try { gpu.RenderToBuffer(bd2.Scan0, bd2.Stride, g, 110f, 128f, 1.0f, CatSkin.Siamese, checkP, 18f, false); }
                    finally { bmp.UnlockBits(bd2); }
                    bmp.Save(System.IO.Path.Combine(AppDomain.CurrentDomain.BaseDirectory, "gpu_verify.png"), ImageFormat.Png);
                }

                // CPU 4-thread fallback benchmark
                Pose3D cp = CatRig3D.EvaluateClip(CatState.Walk, 0.3f, 0.3f, 1.5f, 0f, 0f, 0f, false, 0.5f, 0, 0);
                CatSdfRenderer.RenderToBitmap(bmp, g, 110f, 128f, 0.78f, CatSkin.DarkTabby, cp, 35f, false);
                double[] cpuTimes = new double[frames];
                Stopwatch csw = new Stopwatch();
                for (int i = 0; i < frames; i++)
                {
                    Pose3D pose = CatRig3D.EvaluateClip(CatState.Walk, (i * 0.02f) % 2.2f, i * 0.02f, i * 0.3f, 0f, 0.3f, -0.2f, false, 0.5f, 0, 0);
                    csw.Restart();
                    CatSdfRenderer.RenderToBitmap(bmp, g, 110f, 128f, 0.78f, (CatSkin)(i % 2), pose, (i * 12f) % 360f - 180f, false);
                    csw.Stop();
                    cpuTimes[i] = csw.Elapsed.TotalMilliseconds;
                }
                Array.Sort(cpuTimes);
                double cavg = 0;
                for (int i = 0; i < frames; i++) cavg += cpuTimes[i];
                cavg /= Math.Max(1, frames);
                sb.AppendLine(string.Format(ci, "CPU Fallback ({0} frames): avg={1:0.00} ms | p50={2:0.00} ms | p95={3:0.00} ms | p99={4:0.00} ms ({5:0} max FPS)",
                    frames, cavg, cpuTimes[frames / 2], cpuTimes[(int)(frames * 0.95)], cpuTimes[Math.Min(frames - 1, (int)(frames * 0.99))], 1000.0 / Math.Max(0.01, cavg)));
            }
            return sb.ToString();
        }
    }
}
