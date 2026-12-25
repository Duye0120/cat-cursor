using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Drawing.Text;

namespace CatCursorApp
{
    // =========================================================================
    // Procedural Die-Cut Sticker Cat Renderer (Black Cat & Orange Tabby)
    // Two-pass unified white contour + soft ground shadow + expressive poses
    // =========================================================================
    internal static class CatRenderer
    {
        private struct CatPalette
        {
            public Color Body;
            public Color Stripe;
            public Color Belly;
            public Color EyeRing;
            public Color EyePupil;
            public Color Nose;
            public Color Mouth;
            public Color InnerEar;
        }

        private static CatPalette GetPalette(CatSkin skin)
        {
            CatPalette p = new CatPalette();
            if (skin == CatSkin.Black)
            {
                p.Body = Color.FromArgb(255, 18, 18, 20);
                p.Stripe = Color.FromArgb(255, 32, 32, 36);
                p.Belly = Color.FromArgb(255, 18, 18, 20);
                p.EyeRing = Color.FromArgb(255, 244, 188, 48);
                p.EyePupil = Color.FromArgb(255, 16, 16, 18);
                p.Nose = Color.FromArgb(255, 232, 138, 152);
                p.Mouth = Color.FromArgb(255, 235, 112, 132);
                p.InnerEar = Color.FromArgb(255, 36, 30, 32);
            }
            else
            {
                p.Body = Color.FromArgb(255, 232, 134, 46);
                p.Stripe = Color.FromArgb(255, 186, 86, 20);
                p.Belly = Color.FromArgb(255, 250, 232, 202);
                p.EyeRing = Color.FromArgb(255, 42, 28, 18);
                p.EyePupil = Color.FromArgb(255, 24, 16, 10);
                p.Nose = Color.FromArgb(255, 236, 126, 126);
                p.Mouth = Color.FromArgb(255, 235, 104, 118);
                p.InnerEar = Color.FromArgb(255, 245, 178, 138);
            }
            return p;
        }

        public static void Render(
            Graphics g,
            float cx, float cy, float scale,
            CatSkin skin, CatState state,
            float stateTime, float globalTime,
            float facingX, float facingY,
            float rollAngle,
            bool showSpeechMeow,
            float volumeScalar,
            int typingHand,
            int typingCombo)
        {
            g.SmoothingMode = SmoothingMode.AntiAlias;
            g.InterpolationMode = InterpolationMode.HighQualityBicubic;
            g.PixelOffsetMode = PixelOffsetMode.HighQuality;
            g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;

            CatPalette pal = GetPalette(skin);

            // Blink cycle every ~3.8s
            float blinkMod = globalTime % 3.9f;
            bool isBlinking = (blinkMod > 3.74f && blinkMod < 3.87f);

            // Normalized horizontal direction (-1 left, +1 right)
            float dirX = facingX < -0.15f ? -1f : (facingX > 0.15f ? 1f : (facingX < 0 ? -1f : 1f));
            bool isSideProfile = (state == CatState.Walk || state == CatState.Run || state == CatState.Drag || state == CatState.Stretch);

            // Soft ground shadow (always beneath cat)
            float shadowW = 54f * scale;
            float shadowH = 14f * scale;
            float shadowY = cy + 28f * scale;
            if (state == CatState.Sleep || state == CatState.LieDown) { shadowW = 62f * scale; shadowY = cy + 22f * scale; }
            else if (state == CatState.Roll) { shadowW = 42f * scale; shadowY = cy + 24f * scale; }
            else if (state == CatState.SpinAndFall) { shadowW = 66f * scale; shadowY = cy + 22f * scale; }

            using (GraphicsPath sp = new GraphicsPath())
            {
                sp.AddEllipse(cx - shadowW * 0.5f, shadowY - shadowH * 0.5f, shadowW, shadowH);
                using (PathGradientBrush pgb = new PathGradientBrush(sp))
                {
                    pgb.CenterColor = Color.FromArgb(46, 0, 0, 0);
                    pgb.SurroundColors = new Color[] { Color.FromArgb(0, 0, 0, 0) };
                    g.FillPath(pgb, sp);
                }
            }

            // Two-pass rendering:
            // Pass 0: subtle outer sticker drop-shadow (+2px Y)
            // Pass 1: thick pure white die-cut sticker outline
            // Pass 2: interior cat body fills + tabby markings + face
            for (int pass = 0; pass < 3; pass++)
            {
                GraphicsState gs = g.Save();
                g.TranslateTransform(cx, cy);
                if (pass == 0) g.TranslateTransform(0f, 2.2f * scale);
                g.ScaleTransform(scale, scale);

                // Flip horizontally when facing left (except symmetrical/spin/typing states)
                bool flipH = (dirX < 0f) && (state != CatState.Roll) && (state != CatState.BothPaws) && (state != CatState.Typing);
                if (flipH) g.ScaleTransform(-1f, 1f);

                DrawPose(g, pass, pal, skin, state, stateTime, globalTime, facingX, facingY, rollAngle, isBlinking, isSideProfile, flipH, typingHand);
                g.Restore(gs);
            }

            // Overlays drawn cleanly in screen space (never flipped horizontally!)
            DrawOverlays(g, cx, cy, scale, skin, state, stateTime, globalTime, showSpeechMeow, volumeScalar, typingHand, typingCombo);
        }

        private static void PaintPath(Graphics g, GraphicsPath path, int pass, Color fillColor, float outlinePx)
        {
            if (pass == 0)
            {
                using (Pen sp = new Pen(Color.FromArgb(32, 0, 0, 0), outlinePx * 2f + 2.5f))
                {
                    sp.LineJoin = LineJoin.Round;
                    sp.StartCap = LineCap.Round;
                    sp.EndCap = LineCap.Round;
                    g.DrawPath(sp, path);
                }
            }
            else if (pass == 1)
            {
                using (Pen wp = new Pen(Color.White, outlinePx * 2f))
                {
                    wp.LineJoin = LineJoin.Round;
                    wp.StartCap = LineCap.Round;
                    wp.EndCap = LineCap.Round;
                    g.DrawPath(wp, path);
                }
                using (SolidBrush wb = new SolidBrush(Color.White))
                {
                    g.FillPath(wb, path);
                }
            }
            else
            {
                using (SolidBrush b = new SolidBrush(fillColor))
                {
                    g.FillPath(b, path);
                }
            }
        }

        private static void PaintStroke(Graphics g, GraphicsPath path, int pass, Color strokeColor, float width, float outlinePx)
        {
            if (pass == 0)
            {
                using (Pen sp = new Pen(Color.FromArgb(30, 0, 0, 0), width + outlinePx * 2f + 2.5f))
                {
                    sp.LineJoin = LineJoin.Round;
                    sp.StartCap = LineCap.Round;
                    sp.EndCap = LineCap.Round;
                    g.DrawPath(sp, path);
                }
            }
            else if (pass == 1)
            {
                using (Pen wp = new Pen(Color.White, width + outlinePx * 2f))
                {
                    wp.LineJoin = LineJoin.Round;
                    wp.StartCap = LineCap.Round;
                    wp.EndCap = LineCap.Round;
                    g.DrawPath(wp, path);
                }
            }
            else
            {
                using (Pen p = new Pen(strokeColor, width))
                {
                    p.LineJoin = LineJoin.Round;
                    p.StartCap = LineCap.Round;
                    p.EndCap = LineCap.Round;
                    g.DrawPath(p, path);
                }
            }
        }

        private static GraphicsPath CreateCatHeadPath(float hx, float hy, float r, float earPerk)
        {
            GraphicsPath gp = new GraphicsPath(FillMode.Winding);
            // Slightly wider cute rounded head
            float rx = r * 1.08f;
            float ry = r * 0.94f;
            gp.AddEllipse(hx - rx, hy - ry, rx * 2f, ry * 2f);

            // Left ear (rounded triangular ear, clockwise winding matching ellipse)
            PointF[] leftEar = new PointF[] {
                new PointF(hx - rx * 0.92f, hy - ry * 0.05f),
                new PointF(hx - rx * 0.74f, hy - ry * (1.56f + earPerk)),
                new PointF(hx - rx * 0.10f, hy - ry * 0.74f),
                new PointF(hx - rx * 0.35f, hy - ry * 0.10f)
            };
            gp.AddClosedCurve(leftEar, 0.32f);

            // Right ear
            PointF[] rightEar = new PointF[] {
                new PointF(hx + rx * 0.10f, hy - ry * 0.74f),
                new PointF(hx + rx * 0.74f, hy - ry * (1.56f + earPerk)),
                new PointF(hx + rx * 0.92f, hy - ry * 0.05f),
                new PointF(hx + rx * 0.35f, hy - ry * 0.10f)
            };
            gp.AddClosedCurve(rightEar, 0.32f);

            return gp;
        }

        private static void DrawTail(Graphics g, int pass, CatPalette pal, CatSkin skin, float x0, float y0, float x1, float y1, float x2, float y2, float x3, float y3, float width, float outline)
        {
            using (GraphicsPath tp = new GraphicsPath())
            {
                tp.AddBezier(x0, y0, x1, y1, x2, y2, x3, y3);
                PaintStroke(g, tp, pass, pal.Body, width, outline);
                if (pass == 2 && skin == CatSkin.Orange)
                {
                    using (Pen st = new Pen(pal.Stripe, width * 0.6f))
                    {
                        st.DashStyle = DashStyle.Dot;
                        st.StartCap = LineCap.Round;
                        st.EndCap = LineCap.Round;
                        g.DrawPath(st, tp);
                    }
                }
            }
        }

        private static void DrawPaw(Graphics g, int pass, CatPalette pal, CatSkin skin, float x0, float y0, float x1, float y1, float w, float outline)
        {
            using (GraphicsPath pp = new GraphicsPath())
            {
                pp.AddLine(x0, y0, x1, y1);
                PaintStroke(g, pp, pass, pal.Body, w, outline);
            }
            if (pass == 2 && skin == CatSkin.Orange)
            {
                using (SolidBrush sb = new SolidBrush(pal.Belly))
                {
                    g.FillEllipse(sb, x1 - w * 0.42f, y1 - w * 0.35f, w * 0.84f, w * 0.72f);
                }
            }
        }

        private static void DrawFace(
            Graphics g, CatPalette pal, CatSkin skin,
            float hx, float hy, float r,
            float lookX, float lookY,
            bool closedHappy, bool sleeping, bool mouthOpen, bool wideSurprised, bool dizzy, bool loadingForehead,
            float globalTime)
        {
            // Orange cat forehead M-stripes & cream muzzle
            if (skin == CatSkin.Orange)
            {
                using (SolidBrush muzzle = new SolidBrush(pal.Belly))
                {
                    g.FillEllipse(muzzle, hx - r * 0.48f, hy + r * 0.08f, r * 0.96f, r * 0.62f);
                }
                using (Pen st = new Pen(pal.Stripe, 2.0f))
                {
                    st.StartCap = LineCap.Round; st.EndCap = LineCap.Round;
                    g.DrawLine(st, hx - 4f, hy - r * 0.82f, hx - 3f, hy - r * 0.42f);
                    g.DrawLine(st, hx, hy - r * 0.86f, hx, hy - r * 0.38f);
                    g.DrawLine(st, hx + 4f, hy - r * 0.82f, hx + 3f, hy - r * 0.42f);
                }
            }

            float eyeSep = r * 0.42f;
            float eyeY = hy + r * 0.04f + lookY * 1.5f;
            float eyeLx = hx - eyeSep + lookX * 2.2f;
            float eyeRx = hx + eyeSep + lookX * 2.2f;
            float eyeR = wideSurprised ? r * 0.28f : r * 0.24f;

            if (sleeping)
            {
                using (Pen ep = new Pen(skin == CatSkin.Black ? pal.EyeRing : pal.EyePupil, 2.0f))
                {
                    ep.StartCap = LineCap.Round; ep.EndCap = LineCap.Round;
                    g.DrawArc(ep, eyeLx - 4.5f, eyeY - 2.5f, 9f, 6f, 15, 150);
                    g.DrawArc(ep, eyeRx - 4.5f, eyeY - 2.5f, 9f, 6f, 15, 150);
                }
            }
            else if (closedHappy)
            {
                using (Pen ep = new Pen(skin == CatSkin.Black ? pal.EyeRing : pal.EyePupil, 2.2f))
                {
                    ep.StartCap = LineCap.Round; ep.EndCap = LineCap.Round;
                    g.DrawArc(ep, eyeLx - 4.5f, eyeY - 2f, 9f, 6f, 195, 150);
                    g.DrawArc(ep, eyeRx - 4.5f, eyeY - 2f, 9f, 6f, 195, 150);
                }
            }
            else if (dizzy)
            {
                // Cute X / spiral dizzy eyes
                using (Pen ep = new Pen(skin == CatSkin.Black ? pal.EyeRing : pal.EyePupil, 2.0f))
                {
                    ep.StartCap = LineCap.Round; ep.EndCap = LineCap.Round;
                    float d = 3.6f;
                    g.DrawLine(ep, eyeLx - d, eyeY - d, eyeLx + d, eyeY + d);
                    g.DrawLine(ep, eyeLx + d, eyeY - d, eyeLx - d, eyeY + d);
                    g.DrawLine(ep, eyeRx - d, eyeY - d, eyeRx + d, eyeY + d);
                    g.DrawLine(ep, eyeRx + d, eyeY - d, eyeRx - d, eyeY + d);
                }
            }
            else
            {
                if (skin == CatSkin.Black)
                {
                    // Iconic golden-yellow ring eyes with dark pupil (matching closeup!)
                    using (SolidBrush ring = new SolidBrush(pal.EyeRing))
                    using (SolidBrush pup = new SolidBrush(pal.EyePupil))
                    using (SolidBrush glint = new SolidBrush(Color.FromArgb(220, 255, 255, 255)))
                    {
                        g.FillEllipse(ring, eyeLx - eyeR, eyeY - eyeR, eyeR * 2f, eyeR * 2f);
                        g.FillEllipse(ring, eyeRx - eyeR, eyeY - eyeR, eyeR * 2f, eyeR * 2f);

                        float pr = eyeR * 0.56f;
                        float pxOff = lookX * 0.9f;
                        float pyOff = lookY * 0.7f;
                        g.FillEllipse(pup, eyeLx - pr + pxOff, eyeY - pr + pyOff, pr * 2f, pr * 2f);
                        g.FillEllipse(pup, eyeRx - pr + pxOff, eyeY - pr + pyOff, pr * 2f, pr * 2f);

                        g.FillEllipse(glint, eyeLx - pr * 0.5f, eyeY - pr * 0.65f, 1.8f, 1.8f);
                        g.FillEllipse(glint, eyeRx - pr * 0.5f, eyeY - pr * 0.65f, 1.8f, 1.8f);
                    }
                }
                else
                {
                    // Cute warm expressive eyes for Orange Cat
                    using (SolidBrush pup = new SolidBrush(pal.EyePupil))
                    using (SolidBrush glint = new SolidBrush(Color.White))
                    {
                        float pr = eyeR * 0.85f;
                        g.FillEllipse(pup, eyeLx - pr, eyeY - pr, pr * 2f, pr * 2f);
                        g.FillEllipse(pup, eyeRx - pr, eyeY - pr, pr * 2f, pr * 2f);
                        g.FillEllipse(glint, eyeLx - pr * 0.45f, eyeY - pr * 0.55f, 2.2f, 2.2f);
                        g.FillEllipse(glint, eyeRx - pr * 0.45f, eyeY - pr * 0.55f, 2.2f, 2.2f);
                    }
                }
            }

            // Tiny cute nose for orange cat or when meowing
            if (skin == CatSkin.Orange || mouthOpen)
            {
                using (SolidBrush nb = new SolidBrush(pal.Nose))
                {
                    g.FillEllipse(nb, hx - 2.2f + lookX * 1.4f, eyeY + 3.8f, 4.4f, 3.0f);
                }
            }

            // Open pink mouth when meowing
            if (mouthOpen)
            {
                float mw = 6.5f;
                float mh = 5.5f + 1.5f * (float)Math.Abs(Math.Sin(globalTime * 16.0));
                using (SolidBrush mb = new SolidBrush(pal.Mouth))
                {
                    g.FillEllipse(mb, hx - mw * 0.5f + lookX * 1.4f, eyeY + 6.0f, mw, mh);
                }
            }

            // Loading forehead orbiting dots
            if (loadingForehead)
            {
                for (int i = 0; i < 6; i++)
                {
                    double a = globalTime * 6.0 + i * (Math.PI * 2.0 / 6.0);
                    float dx = hx + (float)Math.Cos(a) * 5.2f;
                    float dy = hy - r * 0.36f + (float)Math.Sin(a) * 3.8f;
                    int alpha = 70 + (int)(185.0 * (0.5 + 0.5 * Math.Sin(a)));
                    using (SolidBrush db = new SolidBrush(Color.FromArgb(alpha, 255, 255, 255)))
                    {
                        g.FillEllipse(db, dx - 1.5f, dy - 1.5f, 3.0f, 3.0f);
                    }
                }
            }
        }

        private static void DrawPose(
            Graphics g, int pass, CatPalette pal, CatSkin skin,
            CatState state, float st, float gt,
            float facingX, float facingY, float rollAngle,
            bool isBlinking, bool isSideProfile, bool flippedH,
            int typingHand)
        {
            const float outline = 4.2f;
            float tailWave = (float)Math.Sin(gt * 3.2);

            if (state == CatState.Roll)
            {
                GraphicsState rs = g.Save();
                g.RotateTransform(rollAngle);
                // Curled tight cat ball with subtle ear bumps
                using (GraphicsPath bp = new GraphicsPath(FillMode.Winding))
                {
                    bp.AddEllipse(-20f, -20f, 40f, 40f);
                    bp.AddEllipse(-14f, -21f, 9f, 9f);
                    bp.AddEllipse(5f, -21f, 9f, 9f);
                    PaintPath(g, bp, pass, pal.Body, outline);
                }
                if (pass == 2)
                {
                    if (skin == CatSkin.Orange)
                    {
                        using (Pen sp = new Pen(pal.Stripe, 3.2f))
                        {
                            sp.StartCap = LineCap.Round; sp.EndCap = LineCap.Round;
                            g.DrawArc(sp, -15f, -15f, 30f, 30f, 200, 65);
                            g.DrawArc(sp, -15f, -15f, 30f, 30f, 25, 65);
                        }
                    }
                    // Peeking cute eyes inside ball
                    DrawFace(g, pal, skin, 0f, -2f, 15f, 0f, 0f, false, false, false, false, false, false, gt);
                }
                g.Restore(rs);
                return;
            }

            if (state == CatState.Sleep || state == CatState.LieDown)
            {
                float breath = (float)Math.Sin(gt * 2.1) * 1.1f;
                // Curled sleeping loaf body
                DrawTail(g, pass, pal, skin, -16f, 16f, -28f, 18f, -26f, 4f, -14f, 6f, 6.2f, outline);
                using (GraphicsPath body = new GraphicsPath())
                {
                    body.AddEllipse(-24f, 0f - breath * 0.5f, 46f, 25f + breath);
                    PaintPath(g, body, pass, pal.Body, outline);
                }
                using (GraphicsPath head = CreateCatHeadPath(12f, 7f - breath * 0.3f, 14.5f, -0.08f))
                {
                    PaintPath(g, head, pass, pal.Body, outline);
                }
                if (pass == 2)
                {
                    if (skin == CatSkin.Orange)
                    {
                        using (Pen stp = new Pen(pal.Stripe, 3.0f))
                        {
                            stp.StartCap = LineCap.Round; stp.EndCap = LineCap.Round;
                            g.DrawArc(stp, -18f, 2f, 16f, 14f, 210, 110);
                            g.DrawArc(stp, -8f, 2f, 16f, 14f, 210, 110);
                        }
                    }
                    DrawFace(g, pal, skin, 12f, 8f, 14.5f, 0.2f, 0.4f, false, state == CatState.Sleep, false, false, false, false, gt);
                }
                return;
            }

            if (state == CatState.SpinAndFall)
            {
                // Dizzy! Flipped upside down on back with 4 paws wiggling in air
                float wiggle = (float)Math.Sin(st * 18.0) * 4.5f;
                float rollIn = st < 0.25f ? (st / 0.25f) * 180f : 180f;
                GraphicsState ds = g.Save();
                if (st < 0.25f)
                {
                    g.RotateTransform(rollIn);
                }
                else
                {
                    // Lying on back!
                    DrawTail(g, pass, pal, skin, -20f, 15f, -34f, 14f, -38f, 6f + wiggle * 0.4f, -30f, 2f, 6.0f, outline);
                    // 4 cute paws sticking up & kicking
                    DrawPaw(g, pass, pal, skin, -12f, 10f, -18f + wiggle * 0.4f, -8f, 7.2f, outline);
                    DrawPaw(g, pass, pal, skin, -4f, 10f, -6f - wiggle * 0.4f, -10f, 7.2f, outline);
                    DrawPaw(g, pass, pal, skin, 8f, 10f, 6f + wiggle * 0.5f, -9f, 7.2f, outline);
                    DrawPaw(g, pass, pal, skin, 16f, 10f, 20f - wiggle * 0.5f, -6f, 7.2f, outline);

                    using (GraphicsPath body = new GraphicsPath())
                    {
                        body.AddEllipse(-22f, 4f, 44f, 20f);
                        PaintPath(g, body, pass, pal.Body, outline);
                    }
                    using (GraphicsPath head = CreateCatHeadPath(18f, 12f, 13.5f, -0.1f))
                    {
                        PaintPath(g, head, pass, pal.Body, outline);
                    }
                    if (pass == 2)
                    {
                        if (skin == CatSkin.Orange)
                        {
                            using (SolidBrush bb = new SolidBrush(pal.Belly))
                            {
                                g.FillEllipse(bb, -14f, 5f, 26f, 12f);
                            }
                        }
                        DrawFace(g, pal, skin, 18f, 12f, 13.5f, 0f, -0.3f, false, false, false, false, true, false, gt);
                    }
                    g.Restore(ds);
                    return;
                }
                g.Restore(ds);
            }

            if (state == CatState.Stretch || state == CatState.Drag)
            {
                // Playful bow stretch: chest low, front paws stretched far forward, rump & tail high!
                float bounce = (state == CatState.Drag) ? (float)Math.Sin(gt * 14.0) * 2.0f : (float)Math.Sin(st * 3.5) * 1.5f;
                DrawTail(g, pass, pal, skin, -20f, -2f, -26f, -20f, -20f + tailWave * 4f, -34f, -14f + tailWave * 5f, -38f, 6.2f, outline);

                // Back legs tall
                DrawPaw(g, pass, pal, skin, -16f, 4f, -19f, 23f, 8.2f, outline);
                DrawPaw(g, pass, pal, skin, -9f, 6f, -10f, 23f, 8.2f, outline);

                // Sloped stretched torso
                using (GraphicsPath torso = new GraphicsPath())
                {
                    PointF[] pts = new PointF[] {
                        new PointF(-22f, 2f),
                        new PointF(-12f, -8f),
                        new PointF(14f, 6f + bounce),
                        new PointF(18f, 18f + bounce),
                        new PointF(-14f, 16f)
                    };
                    torso.AddClosedCurve(pts, 0.45f);
                    PaintPath(g, torso, pass, pal.Body, outline);
                }

                // Stretched front paws forward
                DrawPaw(g, pass, pal, skin, 10f, 16f + bounce, 28f, 22f, 7.6f, outline);
                DrawPaw(g, pass, pal, skin, 14f, 17f + bounce, 32f, 19f - Math.Abs(bounce), 7.6f, outline);

                // Low head peering forward
                using (GraphicsPath head = CreateCatHeadPath(18f, 6f + bounce, 14.5f, 0.08f))
                {
                    PaintPath(g, head, pass, pal.Body, outline);
                }

                if (pass == 2)
                {
                    if (skin == CatSkin.Orange)
                    {
                        using (Pen stp = new Pen(pal.Stripe, 3.0f))
                        {
                            stp.StartCap = LineCap.Round; stp.EndCap = LineCap.Round;
                            g.DrawLine(stp, -12f, -5f, -10f, 6f);
                            g.DrawLine(stp, -4f, -2f, -3f, 9f);
                            g.DrawLine(stp, 4f, 2f, 4f, 12f);
                        }
                    }
                    DrawFace(g, pal, skin, 18f, 6f + bounce, 14.5f, 0.6f, 0.1f, false, false, false, false, false, false, gt);
                }
                return;
            }

            if (state == CatState.Walk || state == CatState.Run)
            {
                bool running = (state == CatState.Run);
                float freq = running ? 16.0f : 9.5f;
                float stride = running ? 12.5f : 7.5f;
                float bob = Math.Abs((float)Math.Sin(gt * freq)) * (running ? -5.0f : -2.6f);
                float legA = (float)Math.Sin(gt * freq) * stride;
                float legB = (float)Math.Sin(gt * freq + Math.PI) * stride;
                float liftA = Math.Max(0f, (float)Math.Cos(gt * freq)) * (running ? 6.5f : 3.5f);
                float liftB = Math.Max(0f, (float)Math.Cos(gt * freq + Math.PI)) * (running ? 6.5f : 3.5f);

                // Expressive high S-tail
                float tw = (float)Math.Sin(gt * (running ? 11f : 5f)) * 5f;
                DrawTail(g, pass, pal, skin,
                    -20f, 2f + bob,
                    -32f, -6f + bob,
                    -34f + tw, -24f + bob,
                    -24f + tw, -30f + bob,
                    6.2f, outline);

                // Far legs
                DrawPaw(g, pass, pal, skin, -14f, 10f + bob, -15f + legB, 25f - liftB, 7.6f, outline);
                DrawPaw(g, pass, pal, skin, 10f, 10f + bob, 11f + legA, 25f - liftA, 7.6f, outline);

                // Plump horizontal body
                using (GraphicsPath body = new GraphicsPath())
                {
                    body.AddEllipse(-23f, -4f + bob, 44f, 24f);
                    PaintPath(g, body, pass, pal.Body, outline);
                }

                // Near legs
                DrawPaw(g, pass, pal, skin, -10f, 11f + bob, -11f + legA, 25f - liftA, 8.0f, outline);
                DrawPaw(g, pass, pal, skin, 13f, 11f + bob, 14f + legB, 25f - liftB, 8.0f, outline);

                // Head slightly forward
                float hx = 17f;
                float hy = -9f + bob * 0.8f;
                using (GraphicsPath head = CreateCatHeadPath(hx, hy, 15.0f, running ? 0.1f : 0f))
                {
                    PaintPath(g, head, pass, pal.Body, outline);
                }

                if (pass == 2)
                {
                    if (skin == CatSkin.Orange)
                    {
                        using (SolidBrush bb = new SolidBrush(pal.Belly))
                        {
                            g.FillEllipse(bb, -12f, 10f + bob, 26f, 10f);
                        }
                        using (Pen stp = new Pen(pal.Stripe, 3.0f))
                        {
                            stp.StartCap = LineCap.Round; stp.EndCap = LineCap.Round;
                            g.DrawLine(stp, -12f, -3f + bob, -11f, 8f + bob);
                            g.DrawLine(stp, -4f, -4f + bob, -4f, 8f + bob);
                            g.DrawLine(stp, 4f, -3f + bob, 4f, 8f + bob);
                        }
                    }
                    DrawFace(g, pal, skin, hx, hy, 15.0f, 0.55f, facingY * 0.35f, isBlinking, false, false, false, false, false, gt);
                }
                return;
            }

            // =================================================================
            // Upright / Seated Poses: Idle, Sit, Loading, Meow, Purr, WakeUp,
            // LeftPaw, RightPaw, BothPaws
            // =================================================================
            float sway = (state == CatState.Purr) ? (float)Math.Sin(gt * 15.0) * 3.8f : 0f;
            float hop = 0f;
            if (state == CatState.WakeUp) hop = -(float)Math.Sin(Math.Min(1f, st / 0.35f) * Math.PI) * 11f;
            else if (state == CatState.BothPaws) hop = -(float)Math.Sin(Math.Min(1f, st / 0.35f) * Math.PI) * 8f;
            else if (state == CatState.Meow) hop = -(float)Math.Sin(Math.Min(1f, st / 0.25f) * Math.PI) * 4f;

            float breathY = (float)Math.Sin(gt * 2.6) * 0.8f;

            // Tail curved gracefully out to the side (matching bottom-right closeup!)
            if (state == CatState.Meow || state == CatState.Purr)
            {
                // Tail high & happy
                DrawTail(g, pass, pal, skin,
                    -12f + sway * 0.5f, 16f + hop,
                    -26f + sway, 10f + hop,
                    -28f + tailWave * 5f, -10f + hop,
                    -22f + tailWave * 6f, -20f + hop,
                    6.0f, outline);
            }
            else
            {
                // Classic seated curved tail resting along ground
                DrawTail(g, pass, pal, skin,
                    -14f + sway * 0.5f, 20f + hop,
                    -28f, 22f + hop,
                    -34f, 18f + hop + tailWave * 3f,
                    -36f, 12f + hop + tailWave * 4.5f,
                    6.0f, outline);
            }

            // Pear-shaped adorable seated body (just like the bottom-right closeup!)
            using (GraphicsPath body = new GraphicsPath())
            {
                PointF[] bpts = new PointF[] {
                    new PointF(-12f + sway * 0.4f, -4f + hop + breathY),
                    new PointF(12f + sway * 0.4f, -4f + hop + breathY),
                    new PointF(18f + sway * 0.2f, 14f + hop),
                    new PointF(14f, 25f + hop),
                    new PointF(-14f, 25f + hop),
                    new PointF(-18f + sway * 0.2f, 14f + hop)
                };
                body.AddClosedCurve(bpts, 0.45f);
                PaintPath(g, body, pass, pal.Body, outline);
            }

            // Paw actions (LeftPaw / RightPaw / BothPaws / Typing Bongo Paws)
            float pawAnim = (float)Math.Sin(Math.Min(1f, st / 0.36f) * Math.PI);
            float typeImpact = (state == CatState.Typing) ? (float)Math.Exp(-st * 16.0) : 0f;
            float typeBob = (state == CatState.Typing) ? (typingHand == 2 ? -typeImpact * 6.0f : typeImpact * 2.4f) : 0f;
            if (state == CatState.LeftPaw)
            {
                DrawPaw(g, pass, pal, skin, 9f, 8f + hop, 24f + pawAnim * 6f, -2f - pawAnim * 12f, 8.2f, outline);
            }
            else if (state == CatState.RightPaw)
            {
                DrawPaw(g, pass, pal, skin, -9f, 8f + hop, -24f - pawAnim * 6f, -4f - pawAnim * 12f, 8.2f, outline);
            }
            else if (state == CatState.BothPaws)
            {
                DrawPaw(g, pass, pal, skin, -11f, 6f + hop, -25f, -6f - pawAnim * 10f, 8.2f, outline);
                DrawPaw(g, pass, pal, skin, 11f, 6f + hop, 25f, -6f - pawAnim * 10f, 8.2f, outline);
            }
            else if (state == CatState.Typing)
            {
                // Bongo Cat keyboard paws!
                // typingHand: 0 = left paw slam, 1 = right paw slam, 2 = Enter both-paw slam, 3 = Backspace rapid scratch
                float ly, ry, lxOff = 0f, rxOff = 0f;
                if (typingHand == 2)
                {
                    // Enter slam: both paws smack down hard
                    ly = 21f + typeImpact * 4f;
                    ry = 21f + typeImpact * 4f;
                    lxOff = -2f;
                    rxOff = 2f;
                }
                else if (typingHand == 3)
                {
                    // Backspace scratch wiggle
                    float scr = (float)Math.Sin(gt * 42.0) * 5.5f;
                    ly = 13f + scr;
                    ry = 13f - scr;
                    lxOff = scr * 0.5f;
                    rxOff = -scr * 0.5f;
                }
                else if (typingHand == 0)
                {
                    // Left paw down, right paw raised ready
                    ly = 21f + typeImpact * 3f;
                    ry = 4f - typeImpact * 5f;
                }
                else
                {
                    // Right paw down, left paw raised ready
                    ly = 4f - typeImpact * 5f;
                    ry = 21f + typeImpact * 3f;
                }
                DrawPaw(g, pass, pal, skin, -10f, 10f + hop + typeBob, -17f + lxOff, ly + hop, 8.4f, outline);
                DrawPaw(g, pass, pal, skin, 10f, 10f + hop + typeBob, 17f + rxOff, ry + hop, 8.4f, outline);
            }

            // Cute big rounded head with perked ears
            float headX = sway * 0.6f + ((state == CatState.Typing && typingHand < 2) ? (typingHand == 0 ? -1.4f : 1.4f) * typeImpact : 0f);
            float headY = -12f + hop + breathY * 0.6f + typeBob;
            float earPerk = (state == CatState.Meow || state == CatState.BothPaws || state == CatState.Loading || (state == CatState.Typing && typingHand == 2)) ? 0.14f : 0f;
            using (GraphicsPath head = CreateCatHeadPath(headX, headY, 16.5f, earPerk))
            {
                PaintPath(g, head, pass, pal.Body, outline);
            }

            if (pass == 2)
            {
                // Orange cat cream belly & cute stripes on seated body
                if (skin == CatSkin.Orange)
                {
                    using (SolidBrush bb = new SolidBrush(pal.Belly))
                    {
                        g.FillEllipse(bb, -9f + sway * 0.3f, 6f + hop, 18f, 17f);
                    }
                    using (Pen stp = new Pen(pal.Stripe, 2.8f))
                    {
                        stp.StartCap = LineCap.Round; stp.EndCap = LineCap.Round;
                        g.DrawLine(stp, -15f, 8f + hop, -9f, 10f + hop);
                        g.DrawLine(stp, -16f, 14f + hop, -10f, 15f + hop);
                        g.DrawLine(stp, 15f, 8f + hop, 9f, 10f + hop);
                        g.DrawLine(stp, 16f, 14f + hop, 10f, 15f + hop);
                    }
                }

                float lx = (state == CatState.Typing) ? 0f : (flippedH ? -facingX : facingX);
                float ly = (state == CatState.Loading) ? -0.45f : ((state == CatState.Typing) ? 0.45f : facingY * 0.4f);
                bool happyEyes = (state == CatState.Purr) || (state == CatState.Typing && typingHand == 2 && st < 0.22f) || isBlinking;
                bool mouthOpen = (state == CatState.Meow);
                bool wide = (state == CatState.BothPaws || state == CatState.WakeUp || (state == CatState.Typing && typingHand == 3));
                bool loadingDots = (state == CatState.Loading);

                DrawFace(g, pal, skin, headX, headY, 16.5f, lx * 0.5f, ly, happyEyes, false, mouthOpen, wide, false, loadingDots, gt);
            }
        }

        public static void DrawOverlays(
            Graphics g, float cx, float cy, float scale,
            CatSkin skin, CatState state, float st, float gt,
            bool showSpeechMeow, float volumeScalar,
            int typingHand, int typingCombo)
        {
            // 1. MEOW! comic pill speech bubble (exact style from video 24.8s!)
            if (state == CatState.Meow || showSpeechMeow)
            {
                float pop = Math.Min(1f, st / 0.14f);
                float ease = 1f - (1f - pop) * (1f - pop);
                float bs = scale * (0.75f + 0.25f * ease);
                float bx = cx - 4f * scale;
                float by = cy - 57f * scale - (1f - ease) * 8f * scale;

                float bw = 76f * bs;
                float bh = 24f * bs;

                using (GraphicsPath pill = RoundedRect(bx - bw * 0.5f, by - bh * 0.5f, bw, bh, bh * 0.48f))
                {
                    using (SolidBrush sb = new SolidBrush(Color.FromArgb(40, 0, 0, 0)))
                    {
                        g.TranslateTransform(0, 2f * bs);
                        g.FillPath(sb, pill);
                        g.TranslateTransform(0, -2f * bs);
                    }
                    using (SolidBrush wb = new SolidBrush(Color.White))
                    using (Pen bp = new Pen(Color.FromArgb(255, 24, 24, 28), 1.8f * bs))
                    {
                        g.FillPath(wb, pill);
                        g.DrawPath(bp, pill);
                        // Tiny speech bubble tail dots
                        g.FillEllipse(wb, bx + 4f * bs, by + bh * 0.5f + 2f * bs, 5f * bs, 5f * bs);
                        g.DrawEllipse(bp, bx + 4f * bs, by + bh * 0.5f + 2f * bs, 5f * bs, 5f * bs);
                    }
                }
                using (Font f = new Font("Segoe UI", Math.Max(7f, 8.2f * bs), FontStyle.Bold))
                using (SolidBrush tb = new SolidBrush(Color.FromArgb(255, 22, 22, 26)))
                {
                    StringFormat sf = new StringFormat(StringFormatFlags.NoWrap);
                    sf.Alignment = StringAlignment.Center;
                    sf.LineAlignment = StringAlignment.Center;
                    g.DrawString("MEOW!", f, tb, new RectangleF(bx - bw * 0.5f, by - bh * 0.5f + 0.5f * bs, bw, bh), sf);
                }
            }

            // 2. Purr & turn: floating golden hearts + gentle wiggle marks
            if (state == CatState.Purr)
            {
                using (Pen wp = new Pen(Color.FromArgb(160, 140, 140, 150), 1.8f * scale))
                {
                    wp.StartCap = LineCap.Round; wp.EndCap = LineCap.Round;
                    float wig = (float)Math.Sin(gt * 14.0) * 2f * scale;
                    g.DrawArc(wp, cx - 34f * scale + wig, cy - 10f * scale, 8f * scale, 22f * scale, 130, 100);
                    g.DrawArc(wp, cx + 26f * scale - wig, cy - 10f * scale, 8f * scale, 22f * scale, -50, 100);
                }
                for (int i = 0; i < 2; i++)
                {
                    float phase = (gt * 1.4f + i * 0.5f) % 1.0f;
                    float hx = cx + (i == 0 ? -24f : 24f) * scale + (float)Math.Sin(phase * 6.0) * 4f * scale;
                    float hy = cy - 26f * scale - phase * 24f * scale;
                    int alpha = (int)((1f - phase) * 235f);
                    DrawMiniHeart(g, hx, hy, 5.2f * scale, Color.FromArgb(alpha, 245, 185, 55));
                }
            }

            // 3. Spin and fall (Shake hard): orbiting golden dizzy stars
            if (state == CatState.SpinAndFall)
            {
                for (int i = 0; i < 3; i++)
                {
                    double a = gt * 5.5 + i * (Math.PI * 2.0 / 3.0);
                    float sx = cx + (float)Math.Cos(a) * 24f * scale;
                    float sy = cy - 26f * scale + (float)Math.Sin(a) * 7f * scale;
                    DrawMiniStar(g, sx, sy, 5.5f * scale, Color.FromArgb(245, 246, 192, 48));
                }
            }

            // 3b. Typing (Bongo Paws): crisp tap bursts + Enter slam stars + combo sparks
            if (state == CatState.Typing)
            {
                float burst = (float)Math.Exp(-st * 12.0);
                if (burst > 0.08f)
                {
                    int alpha = Math.Min(255, (int)(burst * 240f));
                    using (Pen tp = new Pen(Color.FromArgb(alpha, 244, 184, 48), 2.1f * scale))
                    {
                        tp.StartCap = LineCap.Round; tp.EndCap = LineCap.Round;
                        if (typingHand == 0 || typingHand == 2)
                        {
                            float px = cx - 22f * scale;
                            float py = cy + 25f * scale;
                            g.DrawLine(tp, px - 7f * scale, py - 2f * scale, px - 12f * scale, py - 5f * scale);
                            g.DrawLine(tp, px - 5f * scale, py + 4f * scale, px - 10f * scale, py + 7f * scale);
                        }
                        if (typingHand == 1 || typingHand == 2)
                        {
                            float px = cx + 22f * scale;
                            float py = cy + 25f * scale;
                            g.DrawLine(tp, px + 7f * scale, py - 2f * scale, px + 12f * scale, py - 5f * scale);
                            g.DrawLine(tp, px + 5f * scale, py + 4f * scale, px + 10f * scale, py + 7f * scale);
                        }
                    }
                    if (typingHand == 2)
                    {
                        // Enter slam celebratory mini stars!
                        float rise = (1f - burst) * 14f * scale;
                        DrawMiniStar(g, cx - 22f * scale, cy - 32f * scale - rise, 5.0f * scale, Color.FromArgb(alpha, 246, 192, 48));
                        DrawMiniStar(g, cx + 22f * scale, cy - 32f * scale - rise, 5.0f * scale, Color.FromArgb(alpha, 246, 192, 48));
                    }
                }
                if (typingCombo >= 8)
                {
                    float ph = (gt * 2.4f) % 1.0f;
                    int ca = (int)(Math.Sin(ph * Math.PI) * 230f);
                    float sx = cx + ((typingCombo % 2 == 0) ? 24f : -24f) * scale;
                    float sy = cy - 28f * scale - ph * 18f * scale;
                    DrawMiniStar(g, sx, sy, 4.2f * scale, Color.FromArgb(ca, 246, 192, 48));
                }
            }

            // 4. Sleep: rising floating Z z
            if (state == CatState.Sleep)
            {
                for (int i = 0; i < 2; i++)
                {
                    float phase = (gt * 0.55f + i * 0.5f) % 1.0f;
                    float zx = cx + 18f * scale + phase * 12f * scale;
                    float zy = cy - 10f * scale - phase * 26f * scale;
                    int alpha = (int)(Math.Sin(phase * Math.PI) * 220f);
                    float fSize = (7.5f + i * 2.2f) * scale;
                    using (Font zf = new Font("Segoe UI", Math.Max(6f, fSize), FontStyle.Bold))
                    using (SolidBrush zb = new SolidBrush(Color.FromArgb(alpha, 70, 72, 82)))
                    {
                        g.DrawString(i == 0 ? "z" : "Z", zf, zb, zx, zy);
                    }
                }
            }
        }

        private static GraphicsPath RoundedRect(float x, float y, float w, float h, float r)
        {
            GraphicsPath gp = new GraphicsPath();
            float d = r * 2f;
            gp.AddArc(x, y, d, d, 180, 90);
            gp.AddArc(x + w - d, y, d, d, 270, 90);
            gp.AddArc(x + w - d, y + h - d, d, d, 0, 90);
            gp.AddArc(x, y + h - d, d, d, 90, 90);
            gp.CloseFigure();
            return gp;
        }

        private static void DrawMiniHeart(Graphics g, float x, float y, float s, Color color)
        {
            using (SolidBrush b = new SolidBrush(color))
            {
                g.FillEllipse(b, x - s, y - s * 0.6f, s * 1.15f, s * 1.15f);
                g.FillEllipse(b, x - s * 0.15f, y - s * 0.6f, s * 1.15f, s * 1.15f);
                PointF[] tri = new PointF[] {
                    new PointF(x - s * 0.95f, y + s * 0.15f),
                    new PointF(x + s * 0.95f, y + s * 0.15f),
                    new PointF(x, y + s * 1.25f)
                };
                g.FillPolygon(b, tri);
            }
        }

        private static void DrawMiniStar(Graphics g, float x, float y, float r, Color color)
        {
            PointF[] pts = new PointF[8];
            for (int i = 0; i < 8; i++)
            {
                double a = i * Math.PI / 4.0;
                float rad = (i % 2 == 0) ? r : r * 0.36f;
                pts[i] = new PointF(x + (float)Math.Cos(a) * rad, y + (float)Math.Sin(a) * rad);
            }
            using (SolidBrush b = new SolidBrush(color))
            {
                g.FillPolygon(b, pts);
            }
        }

        public static Icon CreateTrayIcon(CatSkin skin)
        {
            using (Bitmap bmp = new Bitmap(32, 32, PixelFormat.Format32bppArgb))
            {
                using (Graphics g = Graphics.FromImage(bmp))
                {
                    g.Clear(Color.Transparent);
                    g.SmoothingMode = SmoothingMode.AntiAlias;
                    CatPalette pal = GetPalette(skin);
                    using (GraphicsPath head = CreateCatHeadPath(16f, 18f, 10.5f, 0.05f))
                    {
                        PaintPath(g, head, 1, Color.White, 2.2f);
                        PaintPath(g, head, 2, pal.Body, 2.2f);
                    }
                    DrawFace(g, pal, skin, 16f, 18f, 10.5f, 0f, 0f, false, false, false, false, false, false, 0f);
                }
                IntPtr hIcon = bmp.GetHicon();
                Icon cloned = (Icon)Icon.FromHandle(hIcon).Clone();
                Native.DestroyIcon(hIcon);
                return cloned;
            }
        }

        public static Icon CreateIconFromBitmap(Bitmap src)
        {
            using (Bitmap bmp = new Bitmap(32, 32, PixelFormat.Format32bppArgb))
            {
                using (Graphics g = Graphics.FromImage(bmp))
                {
                    g.Clear(Color.Transparent);
                    g.SmoothingMode = SmoothingMode.AntiAlias;
                    g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                    g.DrawImage(src, new Rectangle(2, 2, 28, 28));
                }
                IntPtr hIcon = bmp.GetHicon();
                Icon cloned = (Icon)Icon.FromHandle(hIcon).Clone();
                Native.DestroyIcon(hIcon);
                return cloned;
            }
        }

        public static void ExportPreviewSheet(string outPath)
        {
            CatState[] states = new CatState[] {
                CatState.Idle, CatState.Walk, CatState.LeftPaw, CatState.RightPaw, CatState.BothPaws, CatState.Drag,
                CatState.Loading, CatState.Roll, CatState.Meow, CatState.Purr, CatState.SpinAndFall, CatState.Sleep
            };
            string[] labels = new string[] {
                "Idle / Move", "Walk / Run", "Left click", "Right click", "Middle click", "Drag / Stretch",
                "Load", "Scroll (Roll)", "Volume (Meow)", "Shake gently", "Shake hard", "Rest (Sleep)"
            };
            int cols = 6, rows = 4;
            int cw = 180, ch = 180;
            using (Bitmap bmp = new Bitmap(cols * cw, rows * ch, PixelFormat.Format32bppArgb))
            using (Graphics g = Graphics.FromImage(bmp))
            {
                g.Clear(Color.FromArgb(255, 240, 241, 240));
                g.SmoothingMode = SmoothingMode.AntiAlias;
                g.TextRenderingHint = TextRenderingHint.AntiAliasGridFit;
                using (Font lf = new Font("Segoe UI", 10f, FontStyle.Regular))
                using (SolidBrush tb = new SolidBrush(Color.FromArgb(255, 65, 68, 74)))
                {
                    StringFormat sf = new StringFormat();
                    sf.Alignment = StringAlignment.Center;
                    for (int sIdx = 0; sIdx < 2; sIdx++)
                    {
                        CatSkin skin = sIdx == 0 ? CatSkin.Black : CatSkin.Orange;
                        for (int i = 0; i < states.Length; i++)
                        {
                            int r = sIdx * 2 + (i / cols);
                            int c = i % cols;
                            float cx = c * cw + cw * 0.5f;
                            float cy = r * ch + ch * 0.52f;
                            float st = (states[i] == CatState.SpinAndFall) ? 0.5f : 0.2f;
                            Render(g, cx, cy, 1.35f, skin, states[i], st, 1.2f, 1f, 0f, 35f, states[i] == CatState.Meow, 0.7f, 0, 0);
                            g.DrawString(labels[i], lf, tb, new RectangleF(c * cw, r * ch + ch - 30, cw, 28), sf);
                        }
                    }
                }
                bmp.Save(outPath, ImageFormat.Png);
            }
        }
    }
}
