using System;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Windows.Forms;

namespace CatCursorApp
{
    // =========================================================================
    // Modern Win11-style Context Menu for Tray Icon
    // - Native Win11 DWM rounded corners + ambient drop shadow (zero jagged corners)
    // - Exact uniform row height (32px @ 100%) so hover capsule fills the full row
    //   with balanced spacing above/below separators (no floating gaps!)
    // - Minimal hairline vector chevron '>' and checkmark (no XP blue box / arrow)
    // =========================================================================
    internal static class ModernTrayMenu
    {
        private static readonly Color MenuBg = Color.FromArgb(255, 255, 255, 255);
        private static readonly Color MenuBorder = Color.FromArgb(255, 224, 228, 236);
        private static readonly Color HoverFill = Color.FromArgb(255, 239, 241, 246);
        private static readonly Color SepColor = Color.FromArgb(255, 234, 237, 243);
        private static readonly Color InkPrimary = Color.FromArgb(255, 20, 23, 31);
        private static readonly Color InkMuted = Color.FromArgb(255, 148, 156, 170);
        private static readonly Color ArrowIdle = Color.FromArgb(255, 102, 110, 126);
        private static readonly Color CheckInk = Color.FromArgb(255, 24, 27, 34);

        private static readonly Font MenuFont = new Font("Microsoft YaHei UI", 9.2f, FontStyle.Regular);
        private static readonly Font MenuFontBold = new Font("Microsoft YaHei UI", 9.2f, FontStyle.Bold);

        private static readonly float Dpi = QueryDpi();
        private static readonly ModernRenderer SharedRenderer = new ModernRenderer(Dpi);

        private static float QueryDpi()
        {
            try
            {
                using (Graphics g = Graphics.FromHwnd(IntPtr.Zero))
                {
                    return Math.Max(1.0f, Math.Min(2.0f, g.DpiX / 96f));
                }
            }
            catch
            {
                return 1.0f;
            }
        }

        private static int S(float px) { return (int)Math.Round(px * Dpi); }

        public static Font RegularFont { get { return MenuFont; } }
        public static Font BoldFont { get { return MenuFontBold; } }

        public static void Apply(ContextMenuStrip menu)
        {
            if (menu == null) return;
            StyleDropDown(menu);
        }

        public static void StyleDropDown(ToolStripDropDown dropDown)
        {
            if (dropDown == null) return;

            dropDown.Renderer = SharedRenderer;
            dropDown.BackColor = MenuBg;
            dropDown.ForeColor = InkPrimary;
            dropDown.Font = MenuFont;
            dropDown.Padding = new Padding(S(4), S(5), S(4), S(5));
            dropDown.AutoClose = true;
            dropDown.AutoSize = true;
            // Avoid WinForms legacy hard-edge drop shadow (and never toggle DropShadowEnabled in Opening,
            // which would trigger RecreateHandle while the popup is opening!).
            if (!dropDown.IsHandleCreated)
            {
                dropDown.DropShadowEnabled = false;
            }

            ToolStripDropDownMenu ddm = dropDown as ToolStripDropDownMenu;
            if (ddm != null)
            {
                ddm.ShowImageMargin = false;
                ddm.ShowCheckMargin = true;
            }

            if (dropDown.Tag == null)
            {
                dropDown.Tag = "styled";
                dropDown.HandleCreated += delegate
                {
                    ApplyWindowChrome(dropDown);
                };
                dropDown.Opening += delegate
                {
                    LayoutDropDownItems(dropDown);
                    ApplyWindowChrome(dropDown);
                };
            }

            LayoutDropDownItems(dropDown);

            if (dropDown.IsHandleCreated)
            {
                ApplyWindowChrome(dropDown);
            }

            for (int i = 0; i < dropDown.Items.Count; i++)
            {
                ToolStripMenuItem mi = dropDown.Items[i] as ToolStripMenuItem;
                if (mi != null && mi.HasDropDownItems)
                {
                    StyleDropDown(mi.DropDown);
                }
            }
        }

        private static void LayoutDropDownItems(ToolStripDropDown dropDown)
        {
            if (dropDown == null || dropDown.IsDisposed) return;

            int leftGutter = S(30);
            int rightPadArrow = S(28);
            int rightPadPlain = S(16);
            int minRowW = S(188);
            int itemH = S(31);
            int sepH = S(11);

            int maxRowW = minRowW;
            TextFormatFlags measureFlags = TextFormatFlags.SingleLine | TextFormatFlags.NoPadding;

            for (int i = 0; i < dropDown.Items.Count; i++)
            {
                ToolStripMenuItem mi = dropDown.Items[i] as ToolStripMenuItem;
                if (mi == null) continue;

                bool isBold = mi.Font != null && mi.Font.Bold;
                Font f = isBold ? MenuFontBold : MenuFont;
                if (mi.Font != f) mi.Font = f;

                Size sz = TextRenderer.MeasureText(mi.Text ?? "", f, new Size(int.MaxValue, int.MaxValue), measureFlags);
                int neededW = leftGutter + sz.Width + (mi.HasDropDownItems ? rightPadArrow : rightPadPlain);
                if (neededW > maxRowW) maxRowW = neededW;
            }

            dropDown.SuspendLayout();
            try
            {
                for (int i = 0; i < dropDown.Items.Count; i++)
                {
                    ToolStripItem item = dropDown.Items[i];
                    ToolStripSeparator sep = item as ToolStripSeparator;
                    if (sep != null)
                    {
                        sep.AutoSize = false;
                        sep.Margin = Padding.Empty;
                        sep.Padding = Padding.Empty;
                        sep.Size = new Size(maxRowW, sepH);
                        continue;
                    }

                    ToolStripMenuItem mi = item as ToolStripMenuItem;
                    if (mi != null)
                    {
                        mi.AutoSize = false;
                        mi.Padding = Padding.Empty;
                        mi.Margin = new Padding(0, S(1), 0, S(1));
                        mi.Size = new Size(maxRowW, itemH);
                        mi.ForeColor = mi.Enabled ? InkPrimary : InkMuted;
                    }
                }
            }
            finally
            {
                dropDown.ResumeLayout(true);
            }
        }

        private static void ApplyWindowChrome(ToolStripDropDown dropDown)
        {
            if (dropDown == null || dropDown.IsDisposed || !dropDown.IsHandleCreated) return;
            bool rounded = Native.TryEnableRoundedWindow(dropDown.Handle, MenuBorder);
            dropDown.Tag = rounded ? "win11" : "win10";
        }

        private sealed class ModernColorTable : ProfessionalColorTable
        {
            public override Color MenuBorder { get { return ModernTrayMenu.MenuBorder; } }
            public override Color ToolStripDropDownBackground { get { return MenuBg; } }
            public override Color ImageMarginGradientBegin { get { return MenuBg; } }
            public override Color ImageMarginGradientMiddle { get { return MenuBg; } }
            public override Color ImageMarginGradientEnd { get { return MenuBg; } }
            public override Color MenuItemSelected { get { return HoverFill; } }
            public override Color MenuItemBorder { get { return Color.Transparent; } }
            public override Color SeparatorDark { get { return SepColor; } }
            public override Color SeparatorLight { get { return Color.Transparent; } }
        }

        private sealed class ModernRenderer : ToolStripProfessionalRenderer
        {
            private readonly float _dpi;

            public ModernRenderer(float dpi) : base(new ModernColorTable())
            {
                _dpi = dpi;
                RoundedEdges = false;
            }

            protected override void OnRenderToolStripBackground(ToolStripRenderEventArgs e)
            {
                e.Graphics.Clear(MenuBg);
            }

            protected override void OnRenderImageMargin(ToolStripRenderEventArgs e)
            {
                // Intentionally empty: no retro gray vertical gutter
            }

            protected override void OnRenderToolStripBorder(ToolStripRenderEventArgs e)
            {
                // On Win11 DWM draws crisp rounded border; only draw 1px fallback border on Win10
                if (string.Equals(e.ToolStrip.Tag as string, "win11", StringComparison.Ordinal))
                    return;

                using (Pen p = new Pen(MenuBorder, 1f))
                {
                    e.Graphics.DrawRectangle(p, 0, 0, e.AffectedBounds.Width - 1, e.AffectedBounds.Height - 1);
                }
            }

            protected override void OnRenderMenuItemBackground(ToolStripItemRenderEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                if (!e.Item.Selected || !e.Item.Enabled) return;

                float mx = 2f * _dpi;
                float my = 0.5f * _dpi;
                float rw = Math.Max(4f, e.Item.Width - mx * 2f);
                float rh = Math.Max(4f, e.Item.Height - my * 2f);
                float rad = 6f * _dpi;

                using (GraphicsPath path = CatIconGenerator.CreateRoundedRect(mx, my, rw, rh, rad))
                using (SolidBrush br = new SolidBrush(HoverFill))
                {
                    g.FillPath(br, path);
                }
            }

            protected override void OnRenderItemText(ToolStripItemTextRenderEventArgs e)
            {
                ToolStripMenuItem mi = e.Item as ToolStripMenuItem;
                Color fg = e.Item.Enabled ? InkPrimary : InkMuted;
                Font f = (e.TextFont != null && e.TextFont.Bold) ? MenuFontBold : MenuFont;

                int textX = (int)Math.Round(30f * _dpi);
                int rightPad = (mi != null && mi.HasDropDownItems) ? (int)Math.Round(24f * _dpi) : (int)Math.Round(10f * _dpi);
                int textW = Math.Max(10, e.Item.Width - textX - rightPad);

                TextRenderer.DrawText(
                    e.Graphics,
                    e.Text,
                    f,
                    new Rectangle(textX, 0, textW, e.Item.Height),
                    fg,
                    TextFormatFlags.Left | TextFormatFlags.VerticalCenter | TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPadding);
            }

            protected override void OnRenderItemCheck(ToolStripItemImageRenderEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;

                // Clean hairline vector checkmark without any retro blue square background
                float cx = 15.5f * _dpi;
                float cy = e.Item.Height * 0.5f;
                float s = 4.5f * _dpi;
                using (Pen pen = new Pen(e.Item.Enabled ? CheckInk : InkMuted, Math.Max(1.5f, 1.65f * _dpi))
                {
                    StartCap = LineCap.Round,
                    EndCap = LineCap.Round,
                    LineJoin = LineJoin.Round
                })
                {
                    g.DrawLines(pen, new PointF[]
                    {
                        new PointF(cx - s * 0.92f, cy + s * 0.02f),
                        new PointF(cx - s * 0.22f, cy + s * 0.72f),
                        new PointF(cx + s * 1.05f, cy - s * 0.68f)
                    });
                }
            }

            protected override void OnRenderArrow(ToolStripArrowRenderEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;

                // Minimal Mole/Win11 style hairline '>' chevron pinned cleanly near right edge
                float cx = e.Item.Width - 14f * _dpi;
                float cy = e.Item.Height * 0.5f;
                float w = 3.2f * _dpi;
                float h = 4.2f * _dpi;
                Color col = !e.Item.Enabled ? InkMuted : (e.Item.Selected ? InkPrimary : ArrowIdle);
                using (Pen pen = new Pen(col, Math.Max(1.25f, 1.35f * _dpi))
                {
                    StartCap = LineCap.Round,
                    EndCap = LineCap.Round,
                    LineJoin = LineJoin.Round
                })
                {
                    g.DrawLines(pen, new PointF[]
                    {
                        new PointF(cx - w * 0.5f, cy - h),
                        new PointF(cx + w * 0.65f, cy),
                        new PointF(cx - w * 0.5f, cy + h)
                    });
                }
            }

            protected override void OnRenderSeparator(ToolStripSeparatorRenderEventArgs e)
            {
                Graphics g = e.Graphics;
                int y = e.Item.Height / 2;
                int pad = (int)Math.Round(10f * _dpi);
                using (Pen p = new Pen(SepColor, 1f))
                {
                    g.DrawLine(p, pad, y, e.Item.Width - pad, y);
                }
            }
        }
    }
}
