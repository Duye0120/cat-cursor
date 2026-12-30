using System;
using System.Collections.Generic;
using System.Diagnostics;
using System.Drawing;
using System.Drawing.Drawing2D;
using System.Drawing.Imaging;
using System.Threading;
using System.Windows.Forms;

namespace CatCursorApp
{
    // =========================================================================
    // Modern Studio Settings Panel (Zero External Dependencies)
    // - Clean modern neutral palette (Apple HIG / Linear / Craft aesthetic)
    // - Windows 11 DWM seamless title bar blending
    // - 60fps inertial smooth-scroll viewport with global mouse-wheel capture
    //   and sleek custom overlay scrollbar (no jerky native WinForms scroll!)
    // - High-DPI supersampled live 3D cat showcase stage cards with accessories
    // =========================================================================
    internal sealed class SettingsForm : Form, IMessageFilter
    {
        private const int WM_MOUSEWHEEL = 0x020A;

        // Modern Studio Palette (Crisp, airy, restrained)
        private static readonly Color BgCanvas = Color.FromArgb(255, 246, 247, 249);
        private static readonly Color BgSidebar = Color.FromArgb(255, 239, 241, 245);
        private static readonly Color BorderHairline = Color.FromArgb(255, 226, 229, 236);
        private static readonly Color CardBg = Color.FromArgb(255, 255, 255, 255);
        private static readonly Color CardBorder = Color.FromArgb(255, 229, 232, 239);
        private static readonly Color RowDivider = Color.FromArgb(255, 238, 240, 245);
        private static readonly Color InkPrimary = Color.FromArgb(255, 20, 23, 31);
        private static readonly Color InkSecondary = Color.FromArgb(255, 58, 66, 80);
        private static readonly Color InkMuted = Color.FromArgb(255, 96, 105, 122);
        private static readonly Color AccentInk = Color.FromArgb(255, 24, 27, 34);
        private static readonly Color AccentAmber = Color.FromArgb(255, 217, 119, 6);
        private static readonly Color AccentAmberSoft = Color.FromArgb(255, 254, 246, 232);
        private static readonly Color AccentGreen = Color.FromArgb(255, 22, 163, 74);
        private static readonly Color SurfaceSubtle = Color.FromArgb(255, 242, 244, 248);
        private static readonly Color SurfaceHover = Color.FromArgb(255, 233, 236, 242);

        // Unified crisp typography scale (all rendered through native GDI TextRenderer)
        private const string UiFontFamily = "Microsoft YaHei UI";
        private static readonly Font FPageTitle = new Font(UiFontFamily, 13.5f, FontStyle.Bold);
        private static readonly Font FBrand = new Font(UiFontFamily, 11.0f, FontStyle.Bold);
        private static readonly Font FSectionTitle = new Font(UiFontFamily, 9.5f, FontStyle.Bold);
        private static readonly Font FBodyBold = new Font(UiFontFamily, 9.0f, FontStyle.Bold);
        private static readonly Font FBody = new Font(UiFontFamily, 9.0f, FontStyle.Regular);
        private static readonly Font FCaptionBold = new Font(UiFontFamily, 8.5f, FontStyle.Bold);
        private static readonly Font FCaption = new Font(UiFontFamily, 8.5f, FontStyle.Regular);
        private static readonly Font FBadge = new Font(UiFontFamily, 8.0f, FontStyle.Bold);

        private static readonly TextFormatFlags CrispBaseFlags =
            TextFormatFlags.SingleLine | TextFormatFlags.EndEllipsis | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding;

        private static void DrawCrispText(Graphics g, string text, Font font, Rectangle rect, Color foreColor, TextFormatFlags alignFlags)
        {
            if (string.IsNullOrEmpty(text) || rect.Width <= 0 || rect.Height <= 0) return;
            TextRenderer.DrawText(g, text, font, rect, foreColor, CrispBaseFlags | alignFlags);
        }

        private static Size MeasureCrispText(Graphics g, string text, Font font)
        {
            if (string.IsNullOrEmpty(text)) return Size.Empty;
            return TextRenderer.MeasureText(
                g, text, font, new Size(int.MaxValue, int.MaxValue),
                TextFormatFlags.SingleLine | TextFormatFlags.NoPrefix | TextFormatFlags.NoPadding);
        }

        private readonly CatOverlayForm _host;
        private readonly float _dpi;
        private int _activeTab = 0; // 0=Appearance, 1=Behavior, 2=System, 3=Play & About

        private Panel _sidebar;
        private Panel _headerBar;
        private SmoothScrollViewport _viewport;
        private BrandHeaderPanel _brandHeader;
        private SidebarStatusCard _statusCard;
        private Label _headerTitle;
        private Label _headerSub;
        private Label _fishBalanceLabel;
        private ModernButton _feedTreatBtn;
        private ModernButton _laserToggleBtn;
        private ModernButton _yarnBallBtn;
        private ModernButton _fishTugBtn;
        private ModernCard _discoveryCard;
        private DiscoveryEggTile[] _discoveryTiles;
        private ModernCard _bedCard;
        private CatBedSkinChip[] _bedSkinChips;
        private string _bedUnlockHint;
        private string _accUnlockHint;
        private string _partnerAccUnlockHint;
        private readonly List<NavItemButton> _navButtons = new List<NavItemButton>();

        // Process-wide cached 3D showcase portraits (instant reopen without re-rendering 320px SDF)
        private static Bitmap _thumbSiamese;
        private static Bitmap _thumbTabby;
        private static CatAccessory _cachedThumbAcc = (CatAccessory)(-1);
        private string _cachedHeaderKey;
        private Icon _winIcon;
        private bool _filterInstalled;

        public SettingsForm(CatOverlayForm host)
        {
            _host = host;
            using (Graphics g = CreateGraphics())
            {
                _dpi = Math.Max(1.0f, Math.Min(2.0f, g.DpiX / 96f));
            }

            DoubleBuffered = true;
            AutoScaleMode = AutoScaleMode.None;
            FormBorderStyle = FormBorderStyle.None;
            MaximizeBox = false;
            MinimizeBox = true;
            StartPosition = FormStartPosition.CenterScreen;
            ClientSize = new Size(S(860), S(640));
            BackColor = BgCanvas;
            Font = FBody;
            Opacity = 0.0;
            _winIcon = null;

            SuspendLayout();
            try
            {
                BuildShell();
                RefreshAll(true, true);
            }
            finally
            {
                ResumeLayout(true);
            }
            Application.AddMessageFilter(this);
            _filterInstalled = true;
        }

        protected override CreateParams CreateParams
        {
            get
            {
                CreateParams cp = base.CreateParams;
                cp.Style |= Native.WS_MINIMIZEBOX;
                cp.ClassStyle |= Native.CS_DROPSHADOW;
                return cp;
            }
        }

        protected override void OnShown(EventArgs e)
        {
            base.OnShown(e);
            PerformLayout();
            Update();
            Opacity = 1.0;
        }

        protected override void OnHandleCreated(EventArgs e)
        {
            base.OnHandleCreated(e);
            Native.TryEnableRoundedWindow(Handle, BorderHairline);
        }

        private void AttachWindowDrag(Control ctrl)
        {
            ctrl.MouseDown += delegate(object s, MouseEventArgs e)
            {
                if (e.Button == MouseButtons.Left) Native.DragWindow(Handle);
            };
        }

        private int S(float logicalPx) { return (int)Math.Round(logicalPx * _dpi); }
        private string T(string zh, string en) { return _host.IsChinese ? zh : en; }

        // Global smooth mouse wheel interception + instant snapshot-scroll exit on click
        public bool PreFilterMessage(ref Message m)
        {
            if (!Visible || IsDisposed || _viewport == null || _viewport.IsDisposed) return false;

            if (m.Msg == WM_MOUSEWHEEL)
            {
                Point pt = Control.MousePosition;
                Rectangle rect = _viewport.RectangleToScreen(_viewport.ClientRectangle);
                if (rect.Contains(pt))
                {
                    int delta = (short)((long)m.WParam >> 16);
                    if (delta != 0)
                    {
                        _viewport.AddWheelImpulse(delta);
                        return true;
                    }
                }
            }
            else if (m.Msg == Native.WM_LBUTTONDOWN && _viewport.IsInSnapshotScroll)
            {
                Point pt = Control.MousePosition;
                if (_viewport.IsPointInContentArea(pt))
                {
                    _viewport.CommitAndExitSnapshotScroll();
                    Control target = FindDeepestChildAtScreenPoint(_viewport, pt);
                    if (target != null && target != _viewport && target.IsHandleCreated)
                    {
                        Point cPt = target.PointToClient(pt);
                        IntPtr lParam = (IntPtr)(((cPt.Y & 0xFFFF) << 16) | (cPt.X & 0xFFFF));
                        Native.SendMessage(target.Handle, Native.WM_LBUTTONDOWN, m.WParam, lParam);
                        return true;
                    }
                }
            }
            return false;
        }

        private static Control FindDeepestChildAtScreenPoint(Control root, Point screenPt)
        {
            Control cur = root;
            while (cur != null)
            {
                Point local = cur.PointToClient(screenPt);
                Control next = cur.GetChildAtPoint(local, GetChildAtPointSkip.Invisible | GetChildAtPointSkip.Disabled);
                if (next == null || next == cur) break;
                cur = next;
            }
            return cur;
        }

        private void BuildShell()
        {
            int sideW = S(212);
            int headerH = S(78);

            // Left Sidebar (seamless full-height modern layout)
            _sidebar = new Panel
            {
                Location = new Point(0, 0),
                Size = new Size(sideW, ClientSize.Height),
                BackColor = BgSidebar
            };
            _sidebar.Paint += delegate(object s, PaintEventArgs e)
            {
                using (Pen p = new Pen(BorderHairline, 1f))
                    e.Graphics.DrawLine(p, _sidebar.Width - 1, 0, _sidebar.Width - 1, _sidebar.Height);
            };
            AttachWindowDrag(_sidebar);
            Controls.Add(_sidebar);

            _brandHeader = new BrandHeaderPanel(_dpi)
            {
                Location = new Point(0, 0),
                Size = new Size(sideW - 1, S(86))
            };
            AttachWindowDrag(_brandHeader);
            _sidebar.Controls.Add(_brandHeader);

            for (int i = 0; i < 4; i++)
            {
                int idx = i;
                NavItemButton btn = new NavItemButton(_dpi, idx)
                {
                    Location = new Point(S(14), S(96 + i * 44)),
                    Size = new Size(sideW - S(28), S(38))
                };
                btn.Click += delegate
                {
                    if (_activeTab != idx)
                    {
                        _activeTab = idx;
                        UpdateNavSelection();
                        RebuildTabContent(true);
                    }
                };
                _navButtons.Add(btn);
                _sidebar.Controls.Add(btn);
            }

            // Bottom Companion Status Card inside sidebar
            _statusCard = new SidebarStatusCard(_dpi)
            {
                Location = new Point(S(14), ClientSize.Height - S(82)),
                Size = new Size(sideW - S(28), S(64))
            };
            _statusCard.Click += delegate
            {
                if (_host.IsInSelfPlay || _host.IsInCornerShoo)
                {
                    _host.ToggleStandbyOrShooFromUi();
                }
                else
                {
                    _host.SetPausedFromUi(!_host.IsPaused);
                }
                RefreshAll(true, false);
            };
            _sidebar.Controls.Add(_statusCard);

            // Right Seamless Header (draggable + crisp 1:1 square window buttons)
            _headerBar = new Panel
            {
                Location = new Point(sideW, 0),
                Size = new Size(ClientSize.Width - sideW, headerH),
                BackColor = BgCanvas
            };
            _headerBar.Paint += delegate(object s, PaintEventArgs e)
            {
                using (Pen p = new Pen(BorderHairline, 1f))
                    e.Graphics.DrawLine(p, S(28), _headerBar.Height - 1, _headerBar.Width - S(28), _headerBar.Height - 1);
            };
            AttachWindowDrag(_headerBar);
            Controls.Add(_headerBar);

            int winBtnSz = S(30);
            int winBtnGap = S(6);
            int winBtnMarginR = S(14);
            int winBtnTop = S(12);

            WindowCaptionButton btnClose = new WindowCaptionButton(_dpi, true)
            {
                Location = new Point(_headerBar.Width - winBtnMarginR - winBtnSz, winBtnTop),
                Size = new Size(winBtnSz, winBtnSz)
            };
            btnClose.Click += delegate { Close(); };
            _headerBar.Controls.Add(btnClose);

            WindowCaptionButton btnMin = new WindowCaptionButton(_dpi, false)
            {
                Location = new Point(btnClose.Left - winBtnGap - winBtnSz, winBtnTop),
                Size = new Size(winBtnSz, winBtnSz)
            };
            btnMin.Click += delegate { WindowState = FormWindowState.Minimized; };
            _headerBar.Controls.Add(btnMin);

            int titleRightReserve = winBtnMarginR + winBtnSz * 2 + winBtnGap + S(16);
            _headerTitle = new Label
            {
                Location = new Point(S(28), S(16)),
                Size = new Size(_headerBar.Width - S(28) - titleRightReserve, S(28)),
                Font = FPageTitle,
                ForeColor = InkPrimary,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false
            };
            AttachWindowDrag(_headerTitle);
            _headerBar.Controls.Add(_headerTitle);

            _headerSub = new Label
            {
                Location = new Point(S(28), S(47)),
                Size = new Size(_headerBar.Width - S(56), S(20)),
                Font = FCaption,
                ForeColor = InkMuted,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false
            };
            AttachWindowDrag(_headerSub);
            _headerBar.Controls.Add(_headerSub);

            // Smooth Inertial Scrollable Content Viewport
            _viewport = new SmoothScrollViewport(_dpi)
            {
                Location = new Point(sideW, headerH),
                Size = new Size(ClientSize.Width - sideW, ClientSize.Height - headerH),
                BackColor = BgCanvas
            };
            Controls.Add(_viewport);
        }

        public void RefreshAll(bool rebuildContent)
        {
            RefreshAll(rebuildContent, false);
        }

        internal void RefreshFishState()
        {
            if (IsDisposed) return;
            if (_fishBalanceLabel != null && !_fishBalanceLabel.IsDisposed)
            {
                _fishBalanceLabel.Text = T("🐟 小鱼干: ", "🐟 Fish Treats: ") + _host.FishTreats;
            }
            if (_feedTreatBtn != null && !_feedTreatBtn.IsDisposed)
            {
                bool active = _host.IsTreatActive;
                _feedTreatBtn.Text = active ? T("收起猫条", "Put Away Treat") : T("🍖 喂一根猫条 (2 🐟)", "🍖 Feed Treat Stick (2 🐟)");
                _feedTreatBtn.Tone = active ? ButtonTone.Outline : ButtonTone.AccentSoft;
                _feedTreatBtn.Enabled = active || (_host.FishTreats >= CatOverlayForm.TreatStickCost && !_host.IsPaused);
                _feedTreatBtn.Invalidate();
            }
            if (_laserToggleBtn != null && !_laserToggleBtn.IsDisposed)
            {
                bool laserOn = _host.IsLaserActive;
                _laserToggleBtn.Text = laserOn ? T("⏹ 关闭激光笔", "⏹ Stop Laser") : T("🔴 激光笔逗猫", "🔴 Laser Pointer");
                _laserToggleBtn.Tone = laserOn ? ButtonTone.DangerSoft : ButtonTone.Outline;
                _laserToggleBtn.Enabled = laserOn || !_host.IsPaused;
                _laserToggleBtn.Invalidate();
            }
            if (_yarnBallBtn != null && !_yarnBallBtn.IsDisposed)
            {
                bool yarnOn = _host.IsYarnBallActive;
                _yarnBallBtn.Text = yarnOn ? T("⏹ 收起毛线球", "⏹ Put Away Yarn") : T("🧶 扔个毛线球", "🧶 Toss Yarn Ball");
                _yarnBallBtn.Tone = yarnOn ? ButtonTone.DangerSoft : ButtonTone.Outline;
                _yarnBallBtn.Enabled = yarnOn || !_host.IsPaused;
                _yarnBallBtn.Invalidate();
            }
            if (_fishTugBtn != null && !_fishTugBtn.IsDisposed)
            {
                bool fishOn = _host.IsFishTugActive;
                _fishTugBtn.Text = fishOn ? T("⏹ 收起大鱼干", "⏹ Put Away Fish") : T("🐟 扔条大鱼干", "🐟 Toss Golden Fish");
                _fishTugBtn.Tone = fishOn ? ButtonTone.DangerSoft : ButtonTone.Outline;
                _fishTugBtn.Enabled = fishOn || !_host.IsPaused;
                _fishTugBtn.Invalidate();
            }
            if (_discoveryCard != null && !_discoveryCard.IsDisposed)
            {
                _discoveryCard.RightHint = T("已发现 ", "Discovered ") + _host.DiscoveredEggCount + " / " + CatOverlayForm.AllEggs.Length;
            }
            if (_discoveryTiles != null)
            {
                for (int i = 0; i < _discoveryTiles.Length && i < CatOverlayForm.AllEggs.Length; i++)
                {
                    if (_discoveryTiles[i] != null && !_discoveryTiles[i].IsDisposed)
                    {
                        _discoveryTiles[i].SetUnlocked(_host.IsEggDiscovered(CatOverlayForm.AllEggs[i].Id));
                    }
                }
            }
            if (_bedCard != null && !_bedCard.IsDisposed)
            {
                _bedCard.RightHint = !string.IsNullOrEmpty(_bedUnlockHint)
                    ? _bedUnlockHint
                    : T("一次解锁，单/双人间通用", "Unlocked once for both layouts");
            }
            if (_bedSkinChips != null)
            {
                for (int i = 0; i < _bedSkinChips.Length && i < CatOverlayForm.AllBedSkins.Length; i++)
                {
                    CatBedSkinChip chip = _bedSkinChips[i];
                    if (chip == null || chip.IsDisposed) continue;
                    CatBedSkin sk = CatOverlayForm.AllBedSkins[i];
                    bool unlocked = _host.IsBedSkinUnlocked(sk);
                    bool selected = (_host.CurrentBedSkin == sk);
                    int price = CatOverlayForm.GetBedSkinPrice(sk);
                    string badge = unlocked ? (price == 0 ? T("免费", "Free") : (selected ? T("使用中", "Active") : T("已解锁", "Owned"))) : ("🔒 " + price + "🐟");
                    chip.UpdateState(selected, !unlocked, badge);
                }
            }
        }

        private void RefreshAll(bool rebuildContent, bool resetScroll)
        {
            if (IsDisposed) return;
            Text = T("CatCursor 设置", "CatCursor Preferences");

            string[] labels = new string[]
            {
                T("外观与装扮", "Appearance"),
                T("性格与手感", "Behavior"),
                T("互动与系统", "System"),
                T("玩法与关于", "Play & About")
            };
            for (int i = 0; i < _navButtons.Count; i++)
            {
                _navButtons[i].Text = labels[i];
            }

            EnsureThumbnails();
            _brandHeader.UpdateInfo(GetActiveAvatarBitmap(), "v" + AppVersion.Current, _host.HasUpdateAvailable);

            string catName = _host.IsUsingCustomSkin
                ? (_host.ActiveCustomSkinName ?? T("自定义皮肤", "Custom Skin"))
                : (_host.CurrentSkin == CatSkin.Siamese ? T("暹罗猫", "Siamese") : T("黑烟虎斑狸花", "Dark Tabby"));
            string stateSub = _host.IsPaused
                ? T("已暂时隐藏 · 点击唤出", "Hidden · Click to show")
                : (_host.IsInSelfPlay
                    ? T("专注待机中 · 点击召回", "Solo standby · Click to wake")
                    : (_host.IsInCornerShoo
                        ? T("角落打盹中 · 点击召回", "Corner nap · Click to wake")
                        : T("桌面陪伴中 · 点击隐藏", "Active · Click to hide")));
            _statusCard.UpdateStatus(catName, stateSub, !_host.IsPaused);

            UpdateNavSelection();
            if (rebuildContent) RebuildTabContent(resetScroll);
        }

        private void UpdateNavSelection()
        {
            for (int i = 0; i < _navButtons.Count; i++)
            {
                _navButtons[i].IsActive = (i == _activeTab);
            }
            if (_activeTab == 0)
            {
                _headerTitle.Text = T("外观与装扮", "Appearance & Dress Up");
                _headerSub.Text = T("切换内置 3D 小猫、佩戴实时立体配饰、缩放体型或导入 AI 专属皮肤", "Switch built-in 3D cats, wear live accessories, scale size, or import AI skins");
            }
            else if (_activeTab == 1)
            {
                _headerTitle.Text = T("性格与手感", "Personality & Behavior");
                _headerSub.Text = T("决定小猫的黏人程度、跟随物理手感，以及休息和待机习惯", "Choose personality, cursor follow physics, and perch or standby habits");
            }
            else if (_activeTab == 2)
            {
                _headerTitle.Text = T("互动与系统", "Interactions & System");
                _headerSub.Text = T("打字拍爪、音效反馈、双猫陪伴、全屏隐身与开机自启设置", "Typing paws, audio cues, dual-cat mode, fullscreen auto-hide, and startup");
            }
            else
            {
                _headerTitle.Text = T("玩法与关于", "Play & About");
                _headerSub.Text = T("随时一键试玩 3D 动作并查看真实触发手势、极客调试与版本更新", "Preview 3D animations with gesture guides, debug tools, and updates");
            }
        }

        private Bitmap GetActiveAvatarBitmap()
        {
            return (_host.IsUsingCustomSkin && _host.ActiveCustomSkinFrame != null)
                ? _host.ActiveCustomSkinFrame
                : (_host.CurrentSkin == CatSkin.Siamese ? _thumbSiamese : _thumbTabby);
        }

        private void EnsureThumbnails()
        {
            CatAccessory acc = _host.CurrentAccessory;
            if (_thumbSiamese == null || _thumbTabby == null || _cachedThumbAcc != acc)
            {
                _cachedThumbAcc = acc;
                if (_thumbSiamese != null) _thumbSiamese.Dispose();
                if (_thumbTabby != null) _thumbTabby.Dispose();
                _thumbSiamese = RenderCatShowcaseThumb(CatSkin.Siamese, acc, 320);
                _thumbTabby = RenderCatShowcaseThumb(CatSkin.DarkTabby, acc, 320);
            }

            string headerKey = _host.IsUsingCustomSkin
                ? ("custom|" + (_host.ActiveCustomSkinName ?? ""))
                : ("builtin|" + (int)_host.CurrentSkin + "|" + (int)acc);
            if (_cachedHeaderKey != headerKey || _winIcon == null)
            {
                _cachedHeaderKey = headerKey;
                Bitmap customFrame = _host.IsUsingCustomSkin ? _host.ActiveCustomSkinFrame : null;
                Icon newIcon = CatIconGenerator.CreateCatWindowIcon(_host.CurrentSkin, acc, customFrame);
                Icon oldIcon = _winIcon;
                _winIcon = newIcon;
                Icon = newIcon;
                if (oldIcon != null) oldIcon.Dispose();
            }
        }

        // High-res supersampled & tightly auto-cropped 3D cat portrait so it fills the showcase stage richly
        private static Bitmap RenderCatShowcaseThumb(CatSkin skin, CatAccessory acc, int px)
        {
            using (Bitmap raw = new Bitmap(px, px, PixelFormat.Format32bppPArgb))
            {
                using (Graphics g = Graphics.FromImage(raw))
                {
                    Pose3D pose = CatRig3D.EvaluateClip(CatState.Sit, 0.28f, 0.28f, 0f, 0f, 0.14f, 0.04f, false, 0.5f, 0, 0);
                    CatSdfRenderer.RenderToBitmap(raw, g, px * 0.50f, px * 0.62f, px / 108f, skin, pose, -18f, false, acc);
                }

                // Tight alpha bounding box crop with gentle uniform padding so every breed fills the stage cleanly
                Rectangle bounds = FindOpaqueBounds(raw);
                int pad = Math.Max(6, px / 36);
                int bx = Math.Max(0, bounds.X - pad);
                int by = Math.Max(0, bounds.Y - pad);
                int br = Math.Min(px, bounds.Right + pad);
                int bb = Math.Min(px, bounds.Bottom + pad);
                int bw = Math.Max(1, br - bx);
                int bh = Math.Max(1, bb - by);

                Bitmap cropped = new Bitmap(bw, bh, PixelFormat.Format32bppArgb);
                using (Graphics cg = Graphics.FromImage(cropped))
                {
                    cg.SmoothingMode = SmoothingMode.HighQuality;
                    cg.InterpolationMode = InterpolationMode.HighQualityBicubic;
                    cg.PixelOffsetMode = PixelOffsetMode.HighQuality;
                    cg.DrawImage(raw, new Rectangle(0, 0, bw, bh), new Rectangle(bx, by, bw, bh), GraphicsUnit.Pixel);
                }
                return cropped;
            }
        }

        private static Rectangle FindOpaqueBounds(Bitmap bmp)
        {
            int w = bmp.Width, h = bmp.Height;
            int minX = w, minY = h, maxX = 0, maxY = 0;
            BitmapData bd = bmp.LockBits(new Rectangle(0, 0, w, h), ImageLockMode.ReadOnly, PixelFormat.Format32bppArgb);
            try
            {
                unsafe
                {
                    byte* scan0 = (byte*)bd.Scan0;
                    int stride = bd.Stride;
                    for (int y = 0; y < h; y++)
                    {
                        byte* row = scan0 + y * stride;
                        for (int x = 0; x < w; x++)
                        {
                            if (row[x * 4 + 3] > 18)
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
                bmp.UnlockBits(bd);
            }
            if (maxX <= minX || maxY <= minY) return new Rectangle(0, 0, w, h);
            return new Rectangle(minX, minY, maxX - minX + 1, maxY - minY + 1);
        }

        private void RebuildTabContent(bool resetScroll)
        {
            float savedScroll = resetScroll ? 0f : _viewport.ScrollY;
            _viewport.BeginUpdate();
            try
            {
                _viewport.ClearContent();

                int padX = S(28);
                int rightReserve = S(28);
                int w = _viewport.Width - padX - rightReserve;
                int y = S(18);

                if (_activeTab == 0) y = BuildAppearanceTab(padX, y, w);
                else if (_activeTab == 1) y = BuildBehaviorTab(padX, y, w);
                else if (_activeTab == 2) y = BuildSystemTab(padX, y, w);
                else y = BuildPlayAboutTab(padX, y, w);

                _viewport.SetContentHeight(y + S(18), savedScroll);
            }
            finally
            {
                _viewport.EndUpdate();
            }
        }

        // =====================================================================
        // Tab 0: Appearance & Dress Up
        // =====================================================================
        private int BuildAppearanceTab(int x, int y, int w)
        {
            int pad = S(16);
            int gap = S(12);

            // Card 0: Fish Treat Balance, Feed Treat Stick, Laser Pointer, Yarn Ball & Golden Fish Tug
            ModernCard fishCard = AddCard(x, y, w, S(164),
                T("小鱼干与逗猫互动", "Fish Treats & Play"),
                T("敲键盘 40 次 +1 · 摸头呼噜 +2 · 新彩蛋 +3", "40 keys +1 · Purr +2 · New egg +3"));
            _fishBalanceLabel = new Label
            {
                Location = new Point(pad, S(42)),
                Size = new Size(w - pad * 2, S(26)),
                Font = FBrand,
                ForeColor = InkPrimary,
                BackColor = Color.Transparent,
                TextAlign = ContentAlignment.MiddleLeft,
                UseCompatibleTextRendering = false,
                Text = T("🐟 小鱼干: ", "🐟 Fish Treats: ") + _host.FishTreats
            };
            fishCard.Controls.Add(_fishBalanceLabel);

            int btnGap = S(10);
            int btnW = (w - pad * 2 - btnGap) / 2;
            int btnRightW = w - pad * 2 - btnW - btnGap;
            int btnY1 = S(74);
            int btnY2 = S(116);
            int btnH = S(34);

            bool treatActive = _host.IsTreatActive;
            bool canFeed = treatActive || (_host.FishTreats >= CatOverlayForm.TreatStickCost && !_host.IsPaused);
            _feedTreatBtn = new ModernButton(
                _dpi,
                treatActive ? T("收起猫条", "Put Away Treat") : T("🍖 喂一根猫条 (2 🐟)", "🍖 Feed Treat Stick (2 🐟)"),
                treatActive ? ButtonTone.Outline : ButtonTone.AccentSoft)
            {
                Location = new Point(pad, btnY1),
                Size = new Size(btnW, btnH),
                Enabled = canFeed
            };
            _feedTreatBtn.Click += delegate
            {
                if (_host.ToggleTreatStick())
                {
                    _accUnlockHint = null;
                    RefreshFishState();
                }
                else
                {
                    _fishBalanceLabel.Text = T("🐟 小鱼干: ", "🐟 Fish Treats: ") + _host.FishTreats + T("（需至少 2 条）", " (need 2+)");
                }
            };
            fishCard.Controls.Add(_feedTreatBtn);

            bool laserActive = _host.IsLaserActive;
            _laserToggleBtn = new ModernButton(
                _dpi,
                laserActive ? T("⏹ 关闭激光笔", "⏹ Stop Laser") : T("🔴 激光笔逗猫", "🔴 Laser Pointer"),
                laserActive ? ButtonTone.DangerSoft : ButtonTone.Outline)
            {
                Location = new Point(pad + btnW + btnGap, btnY1),
                Size = new Size(btnRightW, btnH),
                Enabled = laserActive || !_host.IsPaused
            };
            _laserToggleBtn.Click += delegate
            {
                _host.ToggleLaserPointer();
                RefreshFishState();
            };
            fishCard.Controls.Add(_laserToggleBtn);

            bool yarnActive = _host.IsYarnBallActive;
            _yarnBallBtn = new ModernButton(
                _dpi,
                yarnActive ? T("⏹ 收起毛线球", "⏹ Put Away Yarn") : T("🧶 扔个毛线球", "🧶 Toss Yarn Ball"),
                yarnActive ? ButtonTone.DangerSoft : ButtonTone.Outline)
            {
                Location = new Point(pad, btnY2),
                Size = new Size(btnW, btnH),
                Enabled = yarnActive || !_host.IsPaused
            };
            _yarnBallBtn.Click += delegate
            {
                _host.ToggleYarnBall();
                RefreshFishState();
            };
            fishCard.Controls.Add(_yarnBallBtn);

            bool fishTugActive = _host.IsFishTugActive;
            _fishTugBtn = new ModernButton(
                _dpi,
                fishTugActive ? T("⏹ 收起大鱼干", "⏹ Put Away Fish") : T("🐟 扔条大鱼干", "🐟 Toss Golden Fish"),
                fishTugActive ? ButtonTone.DangerSoft : ButtonTone.Outline)
            {
                Location = new Point(pad + btnW + btnGap, btnY2),
                Size = new Size(btnRightW, btnH),
                Enabled = fishTugActive || !_host.IsPaused
            };
            _fishTugBtn.Click += delegate
            {
                _host.ToggleFishTug();
                RefreshFishState();
            };
            fishCard.Controls.Add(_fishTugBtn);
            y += fishCard.Height + S(14);

            // Card 1: Built-in 3D Cats (Large Studio Showcase Cards)
            ModernCard catCard = AddCard(x, y, w, S(220), T("内置双猫", "Built-in 3D Cats"), T("3D 实时雕塑 · 点击即刻切换", "Live 3D sculpt · Click to switch"));
            int innerW = (w - pad * 2 - gap) / 2;

            bool isSiamese = !_host.IsUsingCustomSkin && _host.CurrentSkin == CatSkin.Siamese;
            bool isTabby = !_host.IsUsingCustomSkin && _host.CurrentSkin == CatSkin.DarkTabby;

            CatShowcaseCard c1 = new CatShowcaseCard(
                _dpi,
                _thumbSiamese,
                T("暹罗猫", "Siamese"),
                T("娇小瘦脸 · 冰蓝眼", "Petite · Ice-Blue Eyes"),
                T("陪伴中", "Active"),
                Color.FromArgb(255, 250, 246, 239),
                Color.FromArgb(255, 241, 234, 222),
                isSiamese)
            {
                Location = new Point(pad, S(42)),
                Size = new Size(innerW, S(162))
            };
            c1.Click += delegate { _host.SelectBuiltInSkinFromUi(CatSkin.Siamese); RefreshAll(true, false); };
            catCard.Controls.Add(c1);

            CatShowcaseCard c2 = new CatShowcaseCard(
                _dpi,
                _thumbTabby,
                T("黑烟虎斑狸花", "Dark Tabby"),
                T("圆润胖脸 · 柠檬绿眼", "Chubby · Green Eyes"),
                T("陪伴中", "Active"),
                Color.FromArgb(255, 243, 245, 249),
                Color.FromArgb(255, 231, 236, 243),
                isTabby)
            {
                Location = new Point(pad + innerW + gap, S(42)),
                Size = new Size(innerW, S(162))
            };
            c2.Click += delegate { _host.SelectBuiltInSkinFromUi(CatSkin.DarkTabby); RefreshAll(true, false); };
            catCard.Controls.Add(c2);
            y += catCard.Height + S(14);

            // Card 2: 3D Accessories with crisp custom vector icons (all 8: None + 4 free + 3 unlockable)
            string defaultAccHint = _host.IsUsingCustomSkin
                ? T("当前为 2D 皮肤，3D 立体配饰仅对内置 3D 猫生效", "3D accessories apply to built-in 3D cats only")
                : T("上方小猫实时预览佩戴效果 · 新配饰一次解锁双猫共享", "Live preview above · Unlocked once, shared by both cats");
            string accHint = !string.IsNullOrEmpty(_accUnlockHint) ? _accUnlockHint : defaultAccHint;
            ModernCard accCard = AddCard(x, y, w, S(182), T("3D 配饰换装", "3D Accessories"), accHint);
            CatAccessory[] accVals = CatOverlayForm.AllAccessories;
            string[] accLabels = new string[]
            {
                T("裸猫", "None"),
                T("红铃铛", "Bell"),
                T("薄荷围巾", "Scarf"),
                T("飞行墨镜", "Shades"),
                T("樱花结", "Bow"),
                T("小橘子", "Tangerine"),
                T("小皇冠", "Crown"),
                T("小耳机", "Headphones")
            };
            int pGap = S(10);
            int cols = 4;
            int chipW = (w - pad * 2 - (cols - 1) * pGap) / cols;
            for (int i = 0; i < accVals.Length; i++)
            {
                CatAccessory val = accVals[i];
                bool unlocked = _host.IsAccessoryUnlocked(val);
                int price = CatOverlayForm.GetAccessoryPrice(val);
                string chipText = unlocked ? accLabels[i] : (accLabels[i] + " 🔒 " + price + "🐟");
                int c = i % cols;
                int r = i / cols;
                AccessoryChip chip = new AccessoryChip(_dpi, val, chipText, _host.CurrentAccessory == val, !unlocked)
                {
                    Location = new Point(pad + c * (chipW + pGap), S(44 + r * 64)),
                    Size = new Size(chipW, S(56))
                };
                chip.Click += delegate
                {
                    if (_host.IsAccessoryUnlocked(val) || _host.TryUnlockAccessory(val))
                    {
                        _accUnlockHint = null;
                        _host.SetAccessoryFromUi(val);
                        RefreshAll(true, false);
                    }
                    else
                    {
                        int need = CatOverlayForm.GetAccessoryPrice(val) - _host.FishTreats;
                        _accUnlockHint = T("还差 " + need + " 条小鱼干，敲键盘/摸头可静默积攒", "Need " + need + " more fish treats (type or pet to earn)");
                        RefreshAll(true, false);
                    }
                };
                accCard.Controls.Add(chip);
            }
            y += accCard.Height + S(14);

            // Card 3: Continuous Size Slider + Apple-style Segmented Control
            ModernCard sizeCard = AddCard(x, y, w, S(128), T("小猫大小", "Cat Scale"), null);
            ValueBadge pctBadge = new ValueBadge(_dpi, Math.Round(_host.CurrentScale * 100f) + "%")
            {
                Location = new Point(w - pad - S(58), S(11)),
                Size = new Size(S(58), S(24))
            };
            sizeCard.Controls.Add(pctBadge);

            float[] presets = new float[] { 0.62f, 0.78f, 1.00f, 1.25f };
            string[] presetNames = new string[]
            {
                T("迷你 62%", "62% Mini"),
                T("小号 78%", "78% Small"),
                T("中号 100%", "100% Standard"),
                T("大号 125%", "125% Large")
            };
            int activePreset = -1;
            for (int i = 0; i < presets.Length; i++)
                if (Math.Abs(_host.CurrentScale - presets[i]) < 0.02f) activePreset = i;

            SegmentedBar seg = new SegmentedBar(_dpi, presetNames, activePreset)
            {
                Location = new Point(pad, S(78)),
                Size = new Size(w - pad * 2, S(34))
            };
            ModernSlider slider = new ModernSlider(_dpi, 0.50f, 1.50f, _host.CurrentScale)
            {
                Location = new Point(pad, S(42)),
                Size = new Size(w - pad * 2, S(28))
            };
            slider.ValueChanged += delegate(float val)
            {
                pctBadge.ValueText = Math.Round(val * 100f) + "%";
                int match = -1;
                for (int i = 0; i < presets.Length; i++)
                    if (Math.Abs(val - presets[i]) < 0.02f) match = i;
                seg.SelectedIndex = match;
                _host.SetScaleFromUi(val, false);
            };
            slider.ValueCommitted += delegate(float val)
            {
                _host.SetScaleFromUi(val, true);
            };
            seg.SelectionChanged += delegate(int idx)
            {
                float pv = presets[idx];
                slider.Value = pv;
                pctBadge.ValueText = Math.Round(pv * 100f) + "%";
                _host.SetScaleFromUi(pv, true);
            };
            sizeCard.Controls.Add(slider);
            sizeCard.Controls.Add(seg);
            y += sizeCard.Height + S(14);

            // Card 4: AI Custom Skins
            List<CustomSkinEntry> skins = _host.GetDiscoveredSkins();
            int skinRows = skins.Count > 0 ? ((skins.Count + 2) / 3) : 1;
            int customH = S(108 + skinRows * 38);
            ModernCard skinCard = AddCard(x, y, w, customH, T("自定义 2D 动图皮肤 (GIF / PNG / ZIP)", "Custom 2D Skins (GIF / PNG / ZIP)"), T("导入前自动校验，重名不覆盖", "Validated before import; no overwrite"));

            int sy = S(44);
            if (skins.Count == 0)
            {
                Label empty = new Label
                {
                    Location = new Point(pad, sy + S(4)),
                    Size = new Size(w - pad * 2, S(24)),
                    Font = FCaption,
                    ForeColor = InkMuted,
                    BackColor = Color.Transparent,
                    UseCompatibleTextRendering = false,
                    Text = T("暂无已导入皮肤 — 复制下方 Prompt 发给 AI Agent 生成动图后直接导入即可使用", "No custom skins yet — copy the AI Agent prompt below and import your pack")
                };
                skinCard.Controls.Add(empty);
                sy += S(38);
            }
            else
            {
                int colW = (w - pad * 2 - 2 * pGap) / 3;
                for (int i = 0; i < skins.Count; i++)
                {
                    CustomSkinEntry entry = skins[i];
                    bool active = _host.IsUsingCustomSkin && string.Equals(_host.ActiveCustomSkinName, entry.Name, StringComparison.OrdinalIgnoreCase);
                    int col = i % 3;
                    int row = i / 3;
                    ModernButton item = new ModernButton(_dpi, entry.Name, active ? ButtonTone.Primary : ButtonTone.Subtle)
                    {
                        Location = new Point(pad + col * (colW + pGap), sy + row * S(38)),
                        Size = new Size(colW, S(32))
                    };
                    item.Click += delegate { _host.SelectCustomSkinFromUi(entry); RefreshAll(true, false); };
                    skinCard.Controls.Add(item);
                }
                sy += S(skinRows * 38 + 8);
            }

            int bw = (w - pad * 2 - 3 * pGap) / 4;
            ModernButton btnImport = new ModernButton(_dpi, T("导入皮肤...", "Import..."), ButtonTone.Primary) { Location = new Point(pad, sy), Size = new Size(bw, S(34)) };
            btnImport.Click += delegate { _host.ImportSkinFromUi(); RefreshAll(true, false); };
            skinCard.Controls.Add(btnImport);

            ModernButton btnPrompt = new ModernButton(_dpi, T("复制 Prompt", "Copy Prompt"), ButtonTone.Outline) { Location = new Point(pad + (bw + pGap), sy), Size = new Size(bw, S(34)) };
            btnPrompt.Click += delegate { _host.CopyAiSkinPromptFromUi(); };
            skinCard.Controls.Add(btnPrompt);

            ModernButton btnFolder = new ModernButton(_dpi, T("皮肤目录", "Skins Folder"), ButtonTone.Outline) { Location = new Point(pad + (bw + pGap) * 2, sy), Size = new Size(bw, S(34)) };
            btnFolder.Click += delegate { _host.OpenSkinsFolderFromUi(); };
            skinCard.Controls.Add(btnFolder);

            ModernButton btnGuide = new ModernButton(_dpi, T("制作教程", "Guide"), ButtonTone.Outline) { Location = new Point(pad + (bw + pGap) * 3, sy), Size = new Size(bw, S(34)) };
            btnGuide.Click += delegate { _host.ShowAiSkinGuideFromUi(); };
            skinCard.Controls.Add(btnGuide);

            return y + skinCard.Height + S(12);
        }

        // =====================================================================
        // Tab 1: Personality & Behavior
        // =====================================================================
        private int BuildBehaviorTab(int x, int y, int w)
        {
            int pad = S(16);

            ModernCard persCard = AddCard(x, y, w, S(284), T("猫咪性格预设", "Cat Personality"), T("决定跟随积极性与互动脾气", "Controls follow mood & reactions"));
            CatPersonality[] pVals = new CatPersonality[]
            {
                CatPersonality.Aloof, CatPersonality.Curious, CatPersonality.Clingy, CatPersonality.Lazy, CatPersonality.Chaotic
            };
            string[] pTitles = new string[]
            {
                T("高冷主子", "Aloof Boss"),
                T("好奇宝宝", "Curious Kitty"),
                T("热情粘人", "Clingy Cat"),
                T("佛系懒猫", "Lazy Loaf"),
                T("跑酷戏精", "Zoomies")
            };
            string[] pBadges = new string[] { "", T("默认", "Default"), "", "", "" };
            string[] pDescs = new string[]
            {
                T("爱跟不跟，大部分时间懒得理你，摸它还可能被一爪拍开", "Follows on a whim; may swat your cursor away if petted"),
                T("像真猫一样慢半拍，停稳或逗它才过来，平时安静陪伴", "True-cat pacing: observes first, strolls over when invited"),
                T("最积极追随你的鼠标，轻抚一会就会眯眼打滚呼噜", "Eagerly follows your cursor and purrs after gentle petting"),
                T("慢吞吞走两步就想趴着睡觉，体力小、跑几秒就喘气", "Strolls slowly, naps fast, and tires quickly"),
                T("精力过剩，偶尔原地疯跑翻滚、突然起跳戏特别多", "Hyperactive zoomies with spontaneous rolls and pounces")
            };

            for (int i = 0; i < pVals.Length; i++)
            {
                CatPersonality pv = pVals[i];
                PersonalityRow row = new PersonalityRow(_dpi, pTitles[i], pBadges[i], pDescs[i], _host.CurrentPersonality == pv)
                {
                    Location = new Point(S(12), S(42 + i * 46)),
                    Size = new Size(w - S(24), S(42))
                };
                row.Click += delegate { _host.SetPersonalityFromUi(pv); RebuildTabContent(false); };
                persCard.Controls.Add(row);
            }
            y += persCard.Height + S(14);

            ModernCard followCard = AddCard(x, y, w, S(94), T("跟随手感", "Follow Physics"), T("只影响移动速度与跟手距离，不改变性格与互动", "Tunes movement speed & follow distance only"));
            FollowMode[] fVals = new FollowMode[] { FollowMode.YarnChase, FollowMode.Snappy, FollowMode.Chase, FollowMode.InstantLock };
            string[] fNames = new string[] { T("逗毛线球", "Yarn Play"), T("敏捷扑抓", "Snappy"), T("慵懒漫步", "Lazy Stroll"), T("零延迟紧跟", "Instant") };
            int fIdx = Array.IndexOf(fVals, _host.CurrentFollowMode);
            SegmentedBar followSeg = new SegmentedBar(_dpi, fNames, fIdx)
            {
                Location = new Point(pad, S(44)),
                Size = new Size(w - pad * 2, S(34))
            };
            followSeg.SelectionChanged += delegate(int idx)
            {
                _host.SetFollowModeFromUi(fVals[idx]);
            };
            followCard.Controls.Add(followSeg);
            y += followCard.Height + S(14);

            ModernCard habitCard = AddCard(x, y, w, S(244), T("休息、驱赶与待机", "Rest, Shoo & Standby"), null);
            AddToggleRow(habitCard, S(42), w, true,
                T("闲置趴到任务栏 / 窗口边沿休息", "Perch on Taskbar / Window Edge When Idle"),
                T("大部分时间安静趴着看你干活，靠近逛游或逗它才过来", "Rests calmly on edges; follows only when you linger nearby"),
                _host.PerchEnabled,
                delegate(bool v) { _host.SetPerchEnabledFromUi(v); });

            AddToggleRow(habitCard, S(96), w, true,
                T("点击小猫驱赶去右下角睡觉", "Click Cat to Shoo to Bottom-Right Corner"),
                T("挡字时左键点一下走开；拖到任务栏进入专注待机自己玩", "Click sends it away; drag onto taskbar for solo standby"),
                _host.ShooEnabled,
                delegate(bool v) { _host.SetShooEnabledFromUi(v); });

            AddToggleRow(habitCard, S(150), w, false,
                T("跑步疲劳喘气机制", "Running Stamina & Panting Rest"),
                T("连续狂奔跑太久会原地趴平吐舌喘气，撸两下可提前回血", "Pants and rests after sprinting; pet gently to recover"),
                _host.FatigueEnabled,
                delegate(bool v) { _host.SetFatigueEnabledFromUi(v); });

            string standbyText = _host.IsInSelfPlay
                ? T("解除专注待机 · 叫小猫回来", "Wake Cat from Solo Standby")
                : (_host.IsInCornerShoo
                    ? T("把小猫从角落叫回来", "Call Cat Back from Corner")
                    : T("现在让小猫去右下角打盹", "Send Cat to Corner Nap Now"));
            ModernButton standbyBtn = new ModernButton(_dpi, standbyText, (_host.IsInSelfPlay || _host.IsInCornerShoo) ? ButtonTone.AccentSoft : ButtonTone.Outline)
            {
                Location = new Point(pad, S(198)),
                Size = new Size(w - pad * 2, S(34))
            };
            standbyBtn.Click += delegate { _host.ToggleStandbyOrShooFromUi(); RefreshAll(true, false); };
            habitCard.Controls.Add(standbyBtn);

            return y + habitCard.Height + S(12);
        }

        // =====================================================================
        // Tab 2: Interactions & System
        // =====================================================================
        private int BuildSystemTab(int x, int y, int w)
        {
            int pad = S(16);

            ModernCard interCard = AddCard(x, y, w, S(520), T("互动体验", "Interactions"), null);
            AddToggleRow(interCard, S(42), w, true,
                T("打字联动拍爪 (Bongo Paws)", "Keyboard Bongo Paws"),
                T("醒着时敲键盘跟着节奏拍爪，零字符记录、不干扰输入法", "Taps paws to typing rhythm (zero keylogging, raw input)"),
                _host.KeyboardEnabled,
                delegate(bool v) { _host.SetKeyboardEnabledFromUi(v); });

            AddToggleRow(interCard, S(96), w, true,
                T("喵叫与呼噜音效", "Meow & Purr Sound Effects"),
                T("调节系统音量时喵叫，撸猫呼噜时播放温柔呼噜声", "Plays gentle meow on volume changes and purr when petted"),
                _host.SoundEnabled,
                delegate(bool v) { _host.SetSoundEnabledFromUi(v); });

            AddToggleRow(interCard, S(150), w, true,
                T("全屏游戏 / 视频自动隐身", "Auto-Hide in Fullscreen Apps & Games"),
                T("检测到全屏独占应用或全屏播放视频时悄悄藏起，退出自动回来", "Automatically hides during fullscreen games or videos"),
                _host.AutoHideFullscreen,
                delegate(bool v) { _host.SetAutoHideFullscreenFromUi(v); });

            AddToggleRow(interCard, S(204), w, true,
                T("完全鼠标穿透（绝不挡鼠标）", "Full Click-Through (Never Block Mouse)"),
                T("开启后彻底不拦截点击与拖拽；仍保留跟随、摸头、滚轮、打字等体验", "Never blocks clicks/drags; passive reactions stay active"),
                _host.FullClickThrough,
                delegate(bool v) { _host.SetFullClickThroughFromUi(v); });

            AddToggleRow(interCard, S(258), w, true,
                T("🎵 听歌律动陪伴", "🎵 Music Vibe Companion"),
                T("仅读取系统输出音量峰值（零录音权限），播放音乐时轻轻点头飘音符", "Reads output peak only (zero mic access); nods & floats notes to music"),
                _host.MusicVibeEnabled,
                delegate(bool v) { _host.SetMusicVibeEnabledFromUi(v); });

            AddToggleRow(interCard, S(312), w, true,
                T("自动偶发大型彩蛋（贴贴屏幕 / 爬墙翻正 / 抢大鱼干）", "Auto Big Easter Eggs (Glass / Wall Climb / Fish Tug)"),
                T("默认关闭防办公突袭；手动菜单和按钮随时可用", "Off by default; manual menus and buttons always work"),
                _host.AutoBigEggsEnabled,
                delegate(bool v) { _host.SetAutoBigEggsEnabledFromUi(v); });

            Label nightLbl = new Label
            {
                Location = new Point(pad, S(374)),
                Size = new Size(w - pad * 2, S(22)),
                Font = FBodyBold,
                ForeColor = InkPrimary,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false,
                Text = T("🌙 深夜暖光氛围（猫窝小夜灯 + 温柔台灯轮廓光）", "🌙 Cozy Night-Lamp Glow (Bed lamp + warm rim light)")
            };
            interCard.Controls.Add(nightLbl);

            string[] ngModes = new string[] { "auto", "on", "off" };
            string[] ngLabels = new string[]
            {
                T("自动深夜 (21:30-05:30)", "Auto (21:30-05:30)"),
                T("始终暖光", "Always On"),
                T("关闭", "Off")
            };
            int ngIdx = Array.IndexOf(ngModes, _host.NightGlowMode);
            if (ngIdx < 0) ngIdx = 0;
            SegmentedBar nightSeg = new SegmentedBar(_dpi, ngLabels, ngIdx)
            {
                Location = new Point(pad, S(402)),
                Size = new Size(w - pad * 2, S(32))
            };
            nightSeg.SelectionChanged += delegate(int idx)
            {
                _host.SetNightGlowModeFromUi(ngModes[idx]);
            };
            interCard.Controls.Add(nightSeg);

            interCard.AddDividerY(S(442));
            Label weatherLbl = new Label
            {
                Location = new Point(pad, S(452)),
                Size = new Size(w - pad * 2, S(22)),
                Font = FBodyBold,
                ForeColor = InkPrimary,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false,
                Text = T("☔ 桌面微气候（极轻量 30fps 脏矩形 · 默认关闭零打扰）", "☔ Desktop Weather (Ultra-light 30fps · Off by default)")
            };
            interCard.Controls.Add(weatherLbl);

            string[] wModes = new string[] { "off", "rain", "snow", "firefly", "auto" };
            string[] wLabels = new string[]
            {
                T("关", "Off"),
                T("小雨打伞", "Rain"),
                T("轻雪留印", "Snow"),
                T("萤火虫", "Firefly"),
                T("自动", "Auto")
            };
            int wIdx = Array.IndexOf(wModes, _host.WeatherMode);
            if (wIdx < 0) wIdx = 0;
            SegmentedBar weatherSeg = new SegmentedBar(_dpi, wLabels, wIdx)
            {
                Location = new Point(pad, S(478)),
                Size = new Size(w - pad * 2, S(32))
            };
            weatherSeg.SelectionChanged += delegate(int idx)
            {
                _host.SetWeatherModeFromUi(wModes[idx]);
            };
            interCard.Controls.Add(weatherSeg);
            y += interCard.Height + S(14);

            // Standalone Cat Bed & Skins card
            string bedHint = !string.IsNullOrEmpty(_bedUnlockHint)
                ? _bedUnlockHint
                : T("一次解锁，单/双人间通用", "Unlocked once for both layouts");
            _bedCard = AddCard(x, y, w, S(248), T("🏡 猫窝与皮肤", "🏡 Cat Bed & Skins"), bedHint);

            AddToggleRow(_bedCard, S(42), w, true,
                T("显示角落猫窝", "Show Corner Cat Bed"),
                T("拎猫放进窝安静打盹，拖动底座换位，右键弹出快捷玩具盒", "Drop cat inside to nap quietly, drag base to move, right-click for toys"),
                _host.CatBoxEnabled,
                delegate(bool v) { _host.SetCatBoxEnabledFromUi(v); });

            Label bedLayoutLbl = new Label
            {
                Location = new Point(pad, S(100)),
                Size = new Size(S(140), S(24)),
                Font = FBodyBold,
                ForeColor = InkPrimary,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false,
                Text = T("猫窝房型", "Bed Layout")
            };
            _bedCard.Controls.Add(bedLayoutLbl);

            CatBedLayout[] bedLayouts = new CatBedLayout[] { CatBedLayout.Auto, CatBedLayout.Single, CatBedLayout.Double };
            string[] bedLayoutLabels = new string[] { T("自动", "Auto"), T("单人间", "Single"), T("双人间", "Double") };
            int blIdx = Array.IndexOf(bedLayouts, _host.CurrentBedLayout);
            if (blIdx < 0) blIdx = 0;
            SegmentedBar bedLayoutSeg = new SegmentedBar(_dpi, bedLayoutLabels, blIdx)
            {
                Location = new Point(w - pad - S(248), S(96)),
                Size = new Size(S(248), S(30))
            };
            bedLayoutSeg.SelectionChanged += delegate(int idx)
            {
                _host.SetCatBedLayoutFromUi(bedLayouts[idx]);
                if (_bedSkinChips != null)
                {
                    bool dbl = _host.ResolveBedIsDouble();
                    for (int ci = 0; ci < _bedSkinChips.Length; ci++)
                    {
                        if (_bedSkinChips[ci] != null && !_bedSkinChips[ci].IsDisposed)
                            _bedSkinChips[ci].SetPreviewDouble(dbl);
                    }
                }
            };
            _bedCard.Controls.Add(bedLayoutSeg);

            CatBedSkin[] bedSkins = CatOverlayForm.AllBedSkins;
            _bedSkinChips = new CatBedSkinChip[bedSkins.Length];
            int bGap = S(10);
            int bChipW = (w - pad * 2 - (bedSkins.Length - 1) * bGap) / bedSkins.Length;
            int bChipH = S(96);
            bool previewDbl = _host.ResolveBedIsDouble();
            for (int i = 0; i < bedSkins.Length; i++)
            {
                CatBedSkin sk = bedSkins[i];
                bool unlocked = _host.IsBedSkinUnlocked(sk);
                bool selected = (_host.CurrentBedSkin == sk);
                int price = CatOverlayForm.GetBedSkinPrice(sk);
                string badge = unlocked
                    ? (price == 0 ? T("免费", "Free") : (selected ? T("使用中", "Active") : T("已解锁", "Owned")))
                    : ("🔒 " + price + "🐟");
                string shortName = CatOverlayForm.GetBedSkinShortName(sk, _host.IsChinese);
                CatBedSkinChip chip = new CatBedSkinChip(_dpi, sk, shortName, badge, selected, !unlocked, previewDbl)
                {
                    Location = new Point(pad + i * (bChipW + bGap), S(136)),
                    Size = new Size(bChipW, bChipH)
                };
                chip.Click += delegate
                {
                    if (_host.IsBedSkinUnlocked(sk) || _host.TryUnlockBedSkin(sk))
                    {
                        _bedUnlockHint = null;
                        _host.SetCatBedSkinFromUi(sk);
                        RefreshFishState();
                    }
                    else
                    {
                        int need = CatOverlayForm.GetBedSkinPrice(sk) - _host.FishTreats;
                        _bedUnlockHint = T("还差 " + need + " 条小鱼干，敲键盘/摸头可轻松积攒", "Need " + need + " more fish treats to unlock");
                        RefreshFishState();
                    }
                };
                _bedSkinChips[i] = chip;
                _bedCard.Controls.Add(chip);
            }
            y += _bedCard.Height + S(14);

            int dualCardH = _host.DualCatEnabled ? S(374) : S(98);
            ModernCard dualCard = AddCard(x, y, w, dualCardH,
                T("双猫同屏陪伴", "Dual-Cat Companion"),
                T("两只独立活猫，支持各自拎起放窗、独立性格与配饰", "Two independent cats with separate dragging, personality & accessories"));
            AddToggleRow(dualCard, S(42), w, false,
                T("开启第二只独立小猫", "Enable Second Independent Cat"),
                T("两只猫各自独立互动、拎上窗沿或并排贴贴", "Independent drag, perch, personality & cozy side-by-side play"),
                _host.DualCatEnabled,
                delegate(bool v) { _host.SetDualCatEnabledFromUi(v); RebuildTabContent(false); });

            if (_host.DualCatEnabled)
            {
                int[] pIds = new int[] { -1, (int)CatSkin.Siamese, (int)CatSkin.DarkTabby };
                string[] pLabels = new string[] { T("自动配对", "Auto-Pair"), T("搭子：暹罗", "Siamese"), T("搭子：黑烟狸花", "Dark Tabby") };
                int pIdx = Array.IndexOf(pIds, _host.PartnerSkinOverride);
                SegmentedBar partnerSeg = new SegmentedBar(_dpi, pLabels, pIdx < 0 ? 0 : pIdx)
                {
                    Location = new Point(pad, S(102)),
                    Size = new Size(w - pad * 2, S(32))
                };
                partnerSeg.SelectionChanged += delegate(int idx)
                {
                    _host.SetPartnerSkinFromUi(pIds[idx]);
                };
                dualCard.Controls.Add(partnerSeg);

                Label pPersLbl = new Label
                {
                    Location = new Point(pad, S(144)),
                    Size = new Size(w - pad * 2, S(20)),
                    Font = FCaption,
                    ForeColor = InkMuted,
                    BackColor = Color.Transparent,
                    UseCompatibleTextRendering = false,
                    Text = T("搭子性格（默认自动反差配对）", "Partner Personality (Auto contrast pairing by default)")
                };
                dualCard.Controls.Add(pPersLbl);

                string[] ppVals = new string[] { "Auto", "Aloof", "Curious", "Clingy", "Lazy", "Chaotic" };
                string[] ppLabels = new string[]
                {
                    T("自动反差", "Auto"),
                    T("高冷", "Aloof"),
                    T("好奇", "Curious"),
                    T("粘人", "Clingy"),
                    T("懒猫", "Lazy"),
                    T("跑酷", "Chaotic")
                };
                int ppIdx = 0;
                string curPP = _host.PartnerPersonalitySetting;
                for (int i = 0; i < ppVals.Length; i++)
                {
                    if (string.Equals(ppVals[i], curPP, StringComparison.OrdinalIgnoreCase)) { ppIdx = i; break; }
                }
                SegmentedBar pPersSeg = new SegmentedBar(_dpi, ppLabels, ppIdx)
                {
                    Location = new Point(pad, S(168)),
                    Size = new Size(w - pad * 2, S(32))
                };
                pPersSeg.SelectionChanged += delegate(int idx)
                {
                    _host.SetPartnerPersonalityFromUi(ppVals[idx]);
                };
                dualCard.Controls.Add(pPersSeg);

                Label pAccLbl = new Label
                {
                    Location = new Point(pad, S(210)),
                    Size = new Size(w - pad * 2, S(20)),
                    Font = FCaption,
                    ForeColor = !string.IsNullOrEmpty(_partnerAccUnlockHint) ? Color.FromArgb(255, 198, 92, 18) : InkMuted,
                    BackColor = Color.Transparent,
                    UseCompatibleTextRendering = false,
                    Text = !string.IsNullOrEmpty(_partnerAccUnlockHint)
                        ? _partnerAccUnlockHint
                        : T("搭子配饰（独立换装 · 与主猫共享解锁池）", "Partner Accessory (Independent · Shared unlocks)")
                };
                dualCard.Controls.Add(pAccLbl);

                CatAccessory[] paVals = CatOverlayForm.AllAccessories;
                string[] paLabels = new string[]
                {
                    T("无", "None"),
                    T("铃铛", "Bell"),
                    T("围巾", "Scarf"),
                    T("墨镜", "Shades"),
                    T("蝴蝶结", "Bow"),
                    T("小橘子", "Tangerine"),
                    T("小皇冠", "Crown"),
                    T("小耳机", "Headphones")
                };
                int paCols = 4;
                int paGap = S(10);
                int paW = (w - pad * 2 - (paCols - 1) * paGap) / paCols;
                for (int i = 0; i < paVals.Length; i++)
                {
                    CatAccessory val = paVals[i];
                    bool unlocked = _host.IsAccessoryUnlocked(val);
                    int price = CatOverlayForm.GetAccessoryPrice(val);
                    string chipText = unlocked ? paLabels[i] : (paLabels[i] + " 🔒 " + price + "🐟");
                    int c = i % paCols;
                    int r = i / paCols;
                    AccessoryChip chip = new AccessoryChip(_dpi, val, chipText, _host.PartnerAccessory == val, !unlocked)
                    {
                        Location = new Point(pad + c * (paW + paGap), S(236 + r * 62)),
                        Size = new Size(paW, S(54))
                    };
                    chip.Click += delegate
                    {
                        if (_host.IsAccessoryUnlocked(val) || _host.TryUnlockAccessory(val))
                        {
                            _partnerAccUnlockHint = null;
                            _host.SetPartnerAccessoryFromUi(val);
                            RefreshAll(true, false);
                        }
                        else
                        {
                            int need = CatOverlayForm.GetAccessoryPrice(val) - _host.FishTreats;
                            _partnerAccUnlockHint = T("搭子换装提示：还差 " + need + " 条小鱼干，敲键盘/摸头可轻松积攒", "Need " + need + " more fish treats to unlock");
                            RefreshAll(true, false);
                        }
                    };
                    dualCard.Controls.Add(chip);
                }
            }
            y += dualCard.Height + S(14);

            ModernCard sysCard = AddCard(x, y, w, S(196), T("系统与语言", "System & Language"), null);
            AddToggleRow(sysCard, S(42), w, true,
                T("开机自动启动", "Run at Windows Startup"),
                T("仅在开启时写入当前用户启动项；关闭即清理零注册表残留", "Writes HKCU Run key only when enabled; cleaned when off"),
                _host.IsStartupEnabledFromUi(),
                delegate(bool v) { _host.SetStartupEnabledFromUi(v); });

            AddToggleRow(sysCard, S(96), w, true,
                T("暂时隐藏小猫", "Pause / Hide Cat"),
                T("临时隐藏桌面小猫但保留在系统托盘随时唤出", "Temporarily hide the desktop cat while keeping tray active"),
                _host.IsPaused,
                delegate(bool v) { _host.SetPausedFromUi(v); RefreshAll(false, false); });

            Label langLbl = new Label
            {
                Location = new Point(pad, S(156)),
                Size = new Size(S(200), S(24)),
                Font = FBodyBold,
                ForeColor = InkPrimary,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false,
                Text = T("界面语言 / Language", "Language / 界面语言")
            };
            sysCard.Controls.Add(langLbl);

            SegmentedBar langSeg = new SegmentedBar(_dpi, new string[] { "简体中文", "English" }, _host.IsChinese ? 0 : 1)
            {
                Location = new Point(w - pad - S(196), S(150)),
                Size = new Size(S(196), S(32))
            };
            langSeg.SelectionChanged += delegate(int idx)
            {
                _host.SetLanguageFromUi(idx == 0);
                RefreshAll(true, false);
            };
            sysCard.Controls.Add(langSeg);

            return y + sysCard.Height + S(12);
        }

        // =====================================================================
        // Tab 3: Playground & About
        // =====================================================================
        private int BuildPlayAboutTab(int x, int y, int w)
        {
            int pad = S(16);
            int pGap = S(10);

            // Discovery Log card (2x8 rounded egg tiles, quiet +3 fish rewards)
            CatOverlayForm.EggDef[] eggs = CatOverlayForm.AllEggs;
            int eggCols = 2;
            int eggGap = S(10);
            int eggTileW = (w - pad * 2 - eggGap) / eggCols;
            int eggTileH = S(58);
            int eggRows = (eggs.Length + eggCols - 1) / eggCols;
            int discH = S(44) + eggRows * eggTileH + (eggRows - 1) * S(8) + S(14);
            _discoveryCard = AddCard(x, y, w, discH,
                T("📖 桌面彩蛋图鉴", "📖 Discovery Log"),
                T("已发现 ", "Discovered ") + _host.DiscoveredEggCount + " / " + eggs.Length);
            _discoveryTiles = new DiscoveryEggTile[eggs.Length];
            for (int i = 0; i < eggs.Length; i++)
            {
                CatOverlayForm.EggDef ed = eggs[i];
                int ec = i % eggCols;
                int er = i / eggCols;
                DiscoveryEggTile tile = new DiscoveryEggTile(
                    _dpi,
                    ed.Id,
                    T(ed.TitleZh, ed.TitleEn),
                    T(ed.CommentZh, ed.CommentEn),
                    T(ed.HintZh, ed.HintEn),
                    _host.IsEggDiscovered(ed.Id))
                {
                    Location = new Point(pad + ec * (eggTileW + eggGap), S(44) + er * (eggTileH + S(8))),
                    Size = new Size(eggTileW, eggTileH)
                };
                _discoveryTiles[i] = tile;
                _discoveryCard.Controls.Add(tile);
            }
            y += _discoveryCard.Height + S(14);

            ModernCard poseCard = AddCard(x, y, w, S(286), T("玩法指南与一键试玩", "Play Guide & Live Demos"), T("点击立即在桌面演示（隐藏时会自动唤出）", "Click to demo live (auto-shows if hidden)"));
            string[] names = new string[]
            {
                T("扭屁股扑跳", "Pounce"),
                T("莫名抓蝴蝶", "Butterfly"),
                T("360° 呼噜", "Purr Spin"),
                T("猛晃晕倒", "Dizzy"),
                T("滚轮翻滚", "Scroll Roll"),
                T("大声喵叫!", "Meow!"),
                T("伸大懒腰", "Stretch"),
                T("累趴喘气", "Tired"),
                T("拎起晃荡", "Scruff"),
                T("任务栏偷看", "Edge Peek"),
                T("趴下睡觉", "Sleep"),
                T("起床伸展", "Wake Up")
            };
            string[] hints = new string[]
            {
                T("中距来回晃鼠标", "Wiggle cursor nearby"),
                T("专注待机随机触发", "Random in solo standby"),
                T("在猫身上来回轻抚", "Rub cursor on cat"),
                T("附近快速画圈/猛晃", "Circle or shake fast"),
                T("停稳滚轮滚动", "Scroll wheel beside cat"),
                T("调系统音量", "Adjust system volume"),
                T("准备休息前触发", "Before resting"),
                T("连续狂奔跑累时", "After sprinting hard"),
                T("按住身体拖到任务栏", "Drag body to taskbar"),
                T("闲置自动去任务栏", "Idle perch on taskbar"),
                T("轻点小猫去角落", "Click cat to shoo/nap"),
                T("点击或轻抚叫醒", "Click or pet to wake")
            };
            int cols = 3;
            int bw = (w - pad * 2 - (cols - 1) * pGap) / cols;
            for (int i = 0; i < names.Length; i++)
            {
                int actionIdx = i;
                int c = i % cols;
                int r = i / cols;
                DemoActionButton btn = new DemoActionButton(_dpi, names[i], hints[i])
                {
                    Location = new Point(pad + c * (bw + pGap), S(44 + r * 58)),
                    Size = new Size(bw, S(48))
                };
                btn.Click += delegate { _host.TriggerDemoActionFromUi(actionIdx); };
                poseCard.Controls.Add(btn);
            }
            y += poseCard.Height + S(14);

            ModernCard aboutCard = AddCard(x, y, w, S(148), T("关于与版本更新", "About & Updates"), null);
            AvatarTile bigIcon = new AvatarTile(_dpi, GetActiveAvatarBitmap())
            {
                Location = new Point(pad, S(44)),
                Size = new Size(S(74), S(74))
            };
            aboutCard.Controls.Add(bigIcon);

            int textX = pad + S(90);
            Label verInfo = new Label
            {
                Location = new Point(textX, S(44)),
                Size = new Size(w - textX - pad, S(24)),
                Font = FBrand,
                ForeColor = InkPrimary,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false,
                Text = "CatCursor  v" + AppVersion.Current + (_host.IsGpuActive ? T("  ·  D3D11 GPU 加速", "  ·  D3D11 GPU") : T("  ·  CPU 渲染", "  ·  CPU Fallback"))
            };
            aboutCard.Controls.Add(verInfo);

            Label subInfo = new Label
            {
                Location = new Point(textX, S(70)),
                Size = new Size(w - textX - pad, S(20)),
                Font = FCaption,
                ForeColor = InkMuted,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false,
                Text = T("单文件绿色免安装 · 零注册表侵占 · github.com/Duye0120/cat-cursor", "Portable single-exe · Zero registry footprint · github.com/Duye0120/cat-cursor")
            };
            aboutCard.Controls.Add(subInfo);

            int btnUpdW = S(168);
            int btnGhW = S(116);
            ModernButton btnUpd = new ModernButton(_dpi, _host.GetUpdateButtonLabelFromUi(), _host.HasUpdateAvailable ? ButtonTone.Primary : ButtonTone.Outline)
            {
                Location = new Point(textX, S(98)),
                Size = new Size(btnUpdW, S(32))
            };
            btnUpd.Click += delegate { _host.CheckUpdatesFromUi(); };
            aboutCard.Controls.Add(btnUpd);

            ModernButton btnGh = new ModernButton(_dpi, "GitHub", ButtonTone.Outline)
            {
                Location = new Point(textX + btnUpdW + pGap, S(98)),
                Size = new Size(btnGhW, S(32))
            };
            btnGh.Click += delegate
            {
                try { Process.Start(new ProcessStartInfo("https://github.com/Duye0120/cat-cursor/releases") { UseShellExecute = true }); } catch { }
            };
            aboutCard.Controls.Add(btnGh);
            y += aboutCard.Height + S(14);

            ModernCard debugCard = AddCard(x, y, w, S(96), T("极客调试", "Debug"), null);
            AddToggleRow(debugCard, S(42), w, false,
                T("显示 3D 骨骼线框", "Show 3D Skeleton Overlay"),
                T("调试与观赏模式：实时显示 3D 骨架关节点连线", "Visualize the live 3D articulated cat rig joints"),
                _host.ShowBones,
                delegate(bool v) { _host.SetShowBonesFromUi(v); });

            return y + debugCard.Height + S(12);
        }

        private ModernCard AddCard(int x, int y, int w, int h, string title, string rightHint)
        {
            ModernCard card = new ModernCard(_dpi, title, rightHint)
            {
                Location = new Point(x, y),
                Size = new Size(w, h)
            };
            _viewport.AddContentControl(card);
            return card;
        }

        private void AddToggleRow(ModernCard card, int y, int cardW, bool drawDivider, string title, string desc, bool initial, Action<bool> onChanged)
        {
            int pad = S(16);
            Label lbl = new Label
            {
                Location = new Point(pad, y + S(2)),
                Size = new Size(cardW - S(86), S(20)),
                Font = FBodyBold,
                ForeColor = InkPrimary,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false,
                Text = title
            };
            card.Controls.Add(lbl);

            Label sub = new Label
            {
                Location = new Point(pad, y + S(23)),
                Size = new Size(cardW - S(86), S(20)),
                Font = FCaption,
                ForeColor = InkMuted,
                BackColor = Color.Transparent,
                UseCompatibleTextRendering = false,
                Text = desc
            };
            card.Controls.Add(sub);

            ModernToggle sw = new ModernToggle(initial)
            {
                Location = new Point(cardW - S(58), y + S(10)),
                Size = new Size(S(42), S(24))
            };
            sw.Toggled += onChanged;
            card.Controls.Add(sw);

            if (drawDivider)
            {
                card.AddDividerY(y + S(48));
            }
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (_filterInstalled)
                {
                    try { Application.RemoveMessageFilter(this); } catch { }
                    _filterInstalled = false;
                }
                if (_winIcon != null) { _winIcon.Dispose(); _winIcon = null; }
            }
            base.Dispose(disposing);
        }

        // =====================================================================
        // DWM VSync-Locked Inertial Smooth-Scroll Viewport (60/120/144/240Hz)
        // =====================================================================
        private sealed class SmoothScrollViewport : Panel
        {
            private readonly float _dpi;
            private readonly Panel _stage;
            private readonly OverlayScrollTrack _scrollBar;
            private readonly object _vsyncLock = new object();
            private readonly ManualResetEventSlim _vsyncWake = new ManualResetEventSlim(false);
            private readonly Stopwatch _animSw = Stopwatch.StartNew();

            private Thread _vsyncThread;
            private volatile bool _vsyncRunning;
            private bool _animating;
            private int _vsyncPosted;
            private IntPtr _cachedHwnd;
            private double _lastStepSec;

            private float _scrollY;
            private float _targetY;
            private int _contentH;
            private Bitmap _scrollSnapshot;
            private bool _inSnapshotScroll;

            public float ScrollY { get { return _targetY; } }
            public bool IsInSnapshotScroll { get { return _inSnapshotScroll; } }

            public bool IsPointInContentArea(Point screenPt)
            {
                Rectangle vpRect = RectangleToScreen(ClientRectangle);
                if (!vpRect.Contains(screenPt)) return false;
                if (_scrollBar.Visible)
                {
                    Rectangle sbRect = _scrollBar.RectangleToScreen(_scrollBar.ClientRectangle);
                    if (sbRect.Contains(screenPt)) return false;
                }
                return true;
            }

            public SmoothScrollViewport(float dpi)
            {
                _dpi = dpi;
                DoubleBuffered = true;
                AutoScroll = false;
                BackColor = BgCanvas;

                _stage = new Panel
                {
                    Location = new Point(0, 0),
                    Size = new Size(100, 100),
                    BackColor = BgCanvas
                };
                Controls.Add(_stage);

                _scrollBar = new OverlayScrollTrack(dpi);
                _scrollBar.ScrollRequested += delegate(float ratio)
                {
                    float maxS = MaxScroll();
                    _targetY = Math.Max(0f, Math.Min(maxS, ratio * maxS));
                    _scrollY = _targetY;
                    lock (_vsyncLock) { _animating = false; }
                    if (!_inSnapshotScroll && maxS > 1f) EnterSnapshotScroll();
                    ApplyPosition();
                };
                _scrollBar.DragEnded += delegate
                {
                    CommitAndExitSnapshotScroll();
                };
                Controls.Add(_scrollBar);
                _scrollBar.BringToFront();
            }

            protected override void OnHandleCreated(EventArgs e)
            {
                base.OnHandleCreated(e);
                _cachedHwnd = Handle;
                if (!_vsyncRunning)
                {
                    _vsyncRunning = true;
                    _vsyncThread = new Thread(VsyncLoop)
                    {
                        IsBackground = true,
                        Priority = ThreadPriority.AboveNormal,
                        Name = "CatCursor-SettingsScrollVsync"
                    };
                    _vsyncThread.Start();
                }
            }

            protected override void OnHandleDestroyed(EventArgs e)
            {
                _cachedHwnd = IntPtr.Zero;
                base.OnHandleDestroyed(e);
            }

            private void VsyncLoop()
            {
                Stopwatch sw = Stopwatch.StartNew();
                int fastFlushStreak = 0;
                while (true)
                {
                    bool shouldRun;
                    bool keepAlive;
                    lock (_vsyncLock)
                    {
                        keepAlive = _vsyncRunning;
                        shouldRun = keepAlive && _animating;
                        if (keepAlive && !shouldRun)
                        {
                            _vsyncWake.Reset();
                        }
                    }
                    if (!keepAlive) break;
                    if (!shouldRun)
                    {
                        fastFlushStreak = 0;
                        try { _vsyncWake.Wait(); }
                        catch (ObjectDisposedException) { break; }
                        continue;
                    }

                    double t0 = sw.Elapsed.TotalMilliseconds;
                    int hr = 0;
                    try { hr = Native.DwmFlush(); }
                    catch { hr = -1; }
                    double waitedMs = sw.Elapsed.TotalMilliseconds - t0;

                    if (hr != 0)
                    {
                        fastFlushStreak = 0;
                        Thread.Sleep(6);
                    }
                    else if (waitedMs < 0.5)
                    {
                        fastFlushStreak++;
                        if (fastFlushStreak >= 4) Thread.Sleep(4);
                    }
                    else
                    {
                        fastFlushStreak = 0;
                    }

                    lock (_vsyncLock)
                    {
                        if (!_vsyncRunning || !_animating) continue;
                    }
                    IntPtr hwnd = _cachedHwnd;
                    if (hwnd != IntPtr.Zero && Interlocked.CompareExchange(ref _vsyncPosted, 1, 0) == 0)
                    {
                        if (!Native.PostMessage(hwnd, Native.WM_APP_VSYNC, IntPtr.Zero, IntPtr.Zero))
                        {
                            Interlocked.Exchange(ref _vsyncPosted, 0);
                        }
                    }
                }
            }

            protected override void WndProc(ref Message m)
            {
                if (m.Msg == Native.WM_APP_VSYNC)
                {
                    try
                    {
                        bool active;
                        lock (_vsyncLock) { active = _animating; }
                        if (active && !IsDisposed) StepScrollAnimation();
                    }
                    finally
                    {
                        Interlocked.Exchange(ref _vsyncPosted, 0);
                    }
                    return;
                }
                base.WndProc(ref m);
            }

            private float MaxScroll()
            {
                return Math.Max(0f, _contentH - Height);
            }

            public void BeginUpdate() { _stage.SuspendLayout(); SuspendLayout(); }
            public void EndUpdate() { _stage.ResumeLayout(true); ResumeLayout(true); UpdateScrollBar(); }

            public void ClearContent()
            {
                CommitAndExitSnapshotScroll();
                while (_stage.Controls.Count > 0)
                {
                    Control c = _stage.Controls[0];
                    _stage.Controls.RemoveAt(0);
                    c.Dispose();
                }
            }

            public void AddContentControl(Control ctrl)
            {
                _stage.Controls.Add(ctrl);
            }

            public void SetContentHeight(int h, float restoreScroll)
            {
                CommitAndExitSnapshotScroll();
                _contentH = Math.Max(Height, h);
                _stage.Size = new Size(Width, _contentH);
                float maxS = MaxScroll();
                _targetY = Math.Max(0f, Math.Min(maxS, restoreScroll));
                _scrollY = _targetY;
                ApplyPosition();
                UpdateScrollBar();
            }

            private void ReleaseScrollSnapshot()
            {
                if (_scrollSnapshot != null)
                {
                    _scrollSnapshot.Dispose();
                    _scrollSnapshot = null;
                }
            }

            private void EnterSnapshotScroll()
            {
                if (_inSnapshotScroll || _stage.Width <= 1 || _stage.Height <= 1) return;
                try
                {
                    ReleaseScrollSnapshot();
                    // Format32bppRgb (no alpha) preserves crisp native GDI ClearType text in WM_PRINT snapshot
                    Bitmap snap = new Bitmap(_stage.Width, _stage.Height, PixelFormat.Format32bppRgb);
                    using (Graphics g = Graphics.FromImage(snap))
                    {
                        g.Clear(BgCanvas);
                    }
                    _stage.DrawToBitmap(snap, new Rectangle(0, 0, _stage.Width, _stage.Height));
                    _scrollSnapshot = snap;
                    _inSnapshotScroll = true;
                    Invalidate();
                    Update();
                    _stage.Visible = false;
                }
                catch
                {
                    ReleaseScrollSnapshot();
                    _inSnapshotScroll = false;
                    _stage.Visible = true;
                }
            }

            public void CommitAndExitSnapshotScroll()
            {
                lock (_vsyncLock) { _animating = false; }
                int top = -(int)Math.Round(_scrollY);
                if (_stage.Top != top) _stage.Top = top;
                if (_inSnapshotScroll)
                {
                    _inSnapshotScroll = false;
                    _stage.Visible = true;
                    _stage.Update();
                    ReleaseScrollSnapshot();
                }
                UpdateScrollBar();
            }

            public void AddWheelImpulse(int wheelDelta)
            {
                float maxS = MaxScroll();
                if (maxS <= 0.5f) return;

                // Crisp, responsive step for both notched mouse wheel (120) and precision trackpads
                float step = -(wheelDelta / 120f) * (96f * _dpi);
                _targetY = Math.Max(0f, Math.Min(maxS, _targetY + step));
                _scrollBar.NotifyActivity();

                if (!_inSnapshotScroll)
                {
                    EnterSnapshotScroll();
                }

                lock (_vsyncLock)
                {
                    if (!_vsyncRunning) return;
                    if (!_animating)
                    {
                        _lastStepSec = _animSw.Elapsed.TotalSeconds;
                        _animating = true;
                    }
                    _vsyncWake.Set();
                }
            }

            private void StepScrollAnimation()
            {
                double now = _animSw.Elapsed.TotalSeconds;
                double dt = Math.Max(0.001, Math.Min(0.05, now - _lastStepSec));
                _lastStepSec = now;

                float diff = _targetY - _scrollY;
                if (Math.Abs(diff) < 0.35f)
                {
                    _scrollY = _targetY;
                    CommitAndExitSnapshotScroll();
                    return;
                }
                // Frame-rate independent exponential smoothing (identical buttery curve at 60Hz, 144Hz, 240Hz)
                float alpha = 1f - (float)Math.Exp(-18.5 * dt);
                _scrollY += diff * alpha;
                ApplyPosition();
            }

            private void ApplyPosition()
            {
                int top = -(int)Math.Round(_scrollY);
                if (_inSnapshotScroll && _scrollSnapshot != null)
                {
                    // Single zero-tearing double-buffered BitBlt (<0.2ms/frame @ 144/240Hz VSync!)
                    Invalidate();
                    Update();
                }
                else if (_stage.Top != top)
                {
                    _stage.Top = top;
                }
                UpdateScrollBar();
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                if (_inSnapshotScroll && _scrollSnapshot != null)
                {
                    int top = -(int)Math.Round(_scrollY);
                    e.Graphics.Clear(BgCanvas);
                    e.Graphics.DrawImageUnscaled(_scrollSnapshot, 0, top);
                    return;
                }
                base.OnPaint(e);
            }

            protected override void OnResize(EventArgs e)
            {
                base.OnResize(e);
                CommitAndExitSnapshotScroll();
                int barW = (int)Math.Round(12f * _dpi);
                _scrollBar.Bounds = new Rectangle(Width - barW - (int)Math.Round(4f * _dpi), (int)Math.Round(6f * _dpi), barW, Math.Max(20, Height - (int)Math.Round(12f * _dpi)));
                _scrollBar.BringToFront();
                _stage.Width = Width;
                UpdateScrollBar();
            }

            private void UpdateScrollBar()
            {
                float maxS = MaxScroll();
                if (maxS <= 1f)
                {
                    if (_scrollBar.Visible) _scrollBar.Visible = false;
                }
                else
                {
                    if (!_scrollBar.Visible) _scrollBar.Visible = true;
                    _scrollBar.UpdateMetrics(Height / (float)_contentH, _scrollY / maxS);
                }
            }

            protected override void Dispose(bool disposing)
            {
                if (disposing)
                {
                    _cachedHwnd = IntPtr.Zero;
                    ReleaseScrollSnapshot();
                    lock (_vsyncLock)
                    {
                        _animating = false;
                        _vsyncRunning = false;
                        try { _vsyncWake.Set(); } catch { }
                    }
                    bool exited = true;
                    if (_vsyncThread != null && _vsyncThread.IsAlive)
                    {
                        try { exited = _vsyncThread.Join(250); } catch { exited = false; }
                    }
                    _vsyncThread = null;
                    if (exited)
                    {
                        try { _vsyncWake.Dispose(); } catch { }
                    }
                }
                base.Dispose(disposing);
            }
        }

        private sealed class OverlayScrollTrack : Control
        {
            private readonly float _dpi;
            private readonly System.Windows.Forms.Timer _fadeTimer;
            private float _viewRatio = 1f;
            private float _scrollRatio = 0f;
            private bool _hover;
            private bool _dragging;
            private float _dragGrabOffset;
            private float _activeAlpha = 0.26f;

            public event Action<float> ScrollRequested;
            public event Action DragEnded;

            public OverlayScrollTrack(float dpi)
            {
                _dpi = dpi;
                DoubleBuffered = true;
                BackColor = BgCanvas;
                Cursor = Native.SystemHandCursor;
                _fadeTimer = new System.Windows.Forms.Timer { Interval = 30 };
                _fadeTimer.Tick += delegate
                {
                    float target = (_hover || _dragging) ? 0.65f : 0.22f;
                    _activeAlpha += (target - _activeAlpha) * 0.16f;
                    if (Math.Abs(_activeAlpha - target) < 0.015f)
                    {
                        _activeAlpha = target;
                        _fadeTimer.Stop();
                    }
                    Invalidate();
                };
            }

            public void NotifyActivity()
            {
                _activeAlpha = Math.Max(_activeAlpha, 0.56f);
                Invalidate();
                if (!_fadeTimer.Enabled) _fadeTimer.Start();
            }

            public void UpdateMetrics(float viewRatio, float scrollRatio)
            {
                float vr = Math.Max(0.12f, Math.Min(1f, viewRatio));
                float sr = Math.Max(0f, Math.Min(1f, scrollRatio));
                if (Math.Abs(vr - _viewRatio) < 0.0004f && Math.Abs(sr - _scrollRatio) < 0.0004f) return;
                _viewRatio = vr;
                _scrollRatio = sr;
                Invalidate();
            }

            private void GetThumbRect(out float ty, out float th)
            {
                float minH = 34f * _dpi;
                th = Math.Max(minH, Height * _viewRatio);
                float travel = Math.Max(1f, Height - th);
                ty = travel * _scrollRatio;
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; NotifyActivity(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; if (!_fadeTimer.Enabled) _fadeTimer.Start(); base.OnMouseLeave(e); }

            protected override void OnMouseDown(MouseEventArgs e)
            {
                if (e.Button == MouseButtons.Left)
                {
                    float ty, th;
                    GetThumbRect(out ty, out th);
                    _dragging = true;
                    Capture = true;
                    if (e.Y >= ty && e.Y <= ty + th)
                    {
                        _dragGrabOffset = e.Y - ty;
                    }
                    else
                    {
                        _dragGrabOffset = th * 0.5f;
                        PushY(e.Y - _dragGrabOffset, th);
                    }
                    NotifyActivity();
                }
                base.OnMouseDown(e);
            }

            protected override void OnMouseMove(MouseEventArgs e)
            {
                if (_dragging)
                {
                    float ty, th;
                    GetThumbRect(out ty, out th);
                    PushY(e.Y - _dragGrabOffset, th);
                }
                base.OnMouseMove(e);
            }

            protected override void OnMouseUp(MouseEventArgs e)
            {
                FinishDrag();
                base.OnMouseUp(e);
            }

            protected override void OnMouseCaptureChanged(EventArgs e)
            {
                if (_dragging && !Capture) FinishDrag();
                base.OnMouseCaptureChanged(e);
            }

            private void FinishDrag()
            {
                if (_dragging)
                {
                    _dragging = false;
                    if (Capture) Capture = false;
                    if (!_fadeTimer.Enabled) _fadeTimer.Start();
                    if (DragEnded != null) DragEnded();
                }
            }

            private void PushY(float newTop, float th)
            {
                float travel = Math.Max(1f, Height - th);
                float ratio = Math.Max(0f, Math.Min(1f, newTop / travel));
                if (ScrollRequested != null) ScrollRequested(ratio);
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(BgCanvas);

                float ty, th;
                GetThumbRect(out ty, out th);
                float barW = (_hover || _dragging) ? (6f * _dpi) : (4.2f * _dpi);
                float bx = (Width - barW) * 0.5f;
                int alpha = Math.Max(28, Math.Min(210, (int)Math.Round(_activeAlpha * 255f)));
                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(bx, ty, barW, th, barW * 0.5f))
                using (SolidBrush br = new SolidBrush(Color.FromArgb(alpha, 90, 98, 114)))
                {
                    g.FillPath(br, p);
                }
            }

            protected override void Dispose(bool disposing)
            {
                if (disposing) { _fadeTimer.Stop(); _fadeTimer.Dispose(); }
                base.Dispose(disposing);
            }
        }

        // =====================================================================
        // Sidebar Brand Header & Companion Status Mini-Card
        // =====================================================================
        private sealed class WindowCaptionButton : Control
        {
            private readonly float _dpi;
            private readonly bool _isClose;
            private bool _hover;
            private bool _pressed;

            public WindowCaptionButton(float dpi, bool isClose)
            {
                _dpi = dpi;
                _isClose = isClose;
                DoubleBuffered = true;
                BackColor = BgCanvas;
                Cursor = Native.SystemHandCursor;
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; _pressed = false; Invalidate(); base.OnMouseLeave(e); }
            protected override void OnMouseDown(MouseEventArgs e) { if (e.Button == MouseButtons.Left) { _pressed = true; Invalidate(); } base.OnMouseDown(e); }
            protected override void OnMouseUp(MouseEventArgs e) { _pressed = false; Invalidate(); base.OnMouseUp(e); }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(BgCanvas);

                Color fill = Color.Transparent;
                Color glyph = InkSecondary;
                if (_isClose)
                {
                    if (_pressed) { fill = Color.FromArgb(255, 205, 50, 56); glyph = Color.White; }
                    else if (_hover) { fill = Color.FromArgb(255, 229, 72, 77); glyph = Color.White; }
                }
                else
                {
                    if (_pressed) { fill = Color.FromArgb(255, 222, 226, 234); glyph = InkPrimary; }
                    else if (_hover) { fill = SurfaceHover; glyph = InkPrimary; }
                }

                if (fill != Color.Transparent)
                {
                    using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 1.5f, 7.5f * _dpi))
                    using (SolidBrush br = new SolidBrush(fill))
                        g.FillPath(br, p);
                }

                float cx = Width * 0.5f;
                float cy = Height * 0.5f;
                float stroke = Math.Max(1.25f, 1.35f * _dpi);
                using (Pen pen = new Pen(glyph, stroke) { StartCap = LineCap.Round, EndCap = LineCap.Round })
                {
                    if (_isClose)
                    {
                        float r = 4.3f * _dpi;
                        g.DrawLine(pen, cx - r, cy - r, cx + r, cy + r);
                        g.DrawLine(pen, cx + r, cy - r, cx - r, cy + r);
                    }
                    else
                    {
                        float r = 4.8f * _dpi;
                        g.DrawLine(pen, cx - r, cy, cx + r, cy);
                    }
                }
            }
        }

        private sealed class AvatarTile : Control
        {
            private readonly float _dpi;
            private readonly Bitmap _iconBmp;

            public AvatarTile(float dpi, Bitmap iconBmp)
            {
                _dpi = dpi;
                _iconBmp = iconBmp;
                DoubleBuffered = true;
                BackColor = CardBg;
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                g.Clear(CardBg);

                float padOuter = 2f * _dpi;
                float x = padOuter;
                float y = padOuter;
                float sz = Math.Min(Width, Height) - padOuter * 2f - 1f * _dpi;
                float rad = 16f * _dpi;

                using (GraphicsPath sh = CatIconGenerator.CreateRoundedRect(x, y + 1.5f * _dpi, sz, sz, rad))
                using (SolidBrush sb = new SolidBrush(Color.FromArgb(16, 15, 23, 42)))
                    g.FillPath(sb, sh);

                using (GraphicsPath card = CatIconGenerator.CreateRoundedRect(x, y, sz, sz, rad))
                using (LinearGradientBrush bg = new LinearGradientBrush(
                    new PointF(x, y), new PointF(x, y + sz),
                    Color.White, Color.FromArgb(255, 247, 249, 253)))
                using (Pen border = new Pen(BorderHairline, 1f))
                {
                    g.FillPath(bg, card);
                    if (_iconBmp != null && _iconBmp.Width > 0 && _iconBmp.Height > 0)
                    {
                        float innerPad = 6f * _dpi;
                        float avail = sz - innerPad * 2f;
                        float ratio = Math.Min(avail / _iconBmp.Width, avail / _iconBmp.Height);
                        float dw = _iconBmp.Width * ratio;
                        float dh = _iconBmp.Height * ratio;
                        float dx = x + (sz - dw) * 0.5f;
                        float dy = y + (sz - dh) * 0.5f;
                        GraphicsState st = g.Save();
                        g.SetClip(card);
                        using (ImageAttributes ia = new ImageAttributes())
                        {
                            ia.SetWrapMode(WrapMode.TileFlipXY);
                            g.DrawImage(
                                _iconBmp,
                                new Rectangle((int)Math.Round(dx), (int)Math.Round(dy), Math.Max(1, (int)Math.Round(dw)), Math.Max(1, (int)Math.Round(dh))),
                                0, 0, _iconBmp.Width, _iconBmp.Height,
                                GraphicsUnit.Pixel,
                                ia);
                        }
                        g.Restore(st);
                    }
                    g.DrawPath(border, card);
                }
            }
        }

        private sealed class BrandHeaderPanel : Control
        {
            private readonly float _dpi;
            private Bitmap _iconBmp;
            private string _verText = "";
            private bool _hasUpdate;

            public BrandHeaderPanel(float dpi)
            {
                _dpi = dpi;
                DoubleBuffered = true;
                BackColor = BgSidebar;
            }

            public void UpdateInfo(Bitmap iconBmp, string verText, bool hasUpdate)
            {
                _iconBmp = iconBmp;
                _verText = verText;
                _hasUpdate = hasUpdate;
                Invalidate();
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                g.Clear(BgSidebar);

                int iconSz = (int)Math.Round(46f * _dpi);
                int ix = (int)Math.Round(16f * _dpi);
                int iy = (int)Math.Round(20f * _dpi);
                float rad = 12f * _dpi;

                // Soft subtle drop shadow under rounded avatar card
                using (GraphicsPath shOuter = CatIconGenerator.CreateRoundedRect(ix - 0.5f * _dpi, iy + 1.5f * _dpi, iconSz + 1f * _dpi, iconSz + 1f * _dpi, rad + 0.5f * _dpi))
                using (SolidBrush sbOuter = new SolidBrush(Color.FromArgb(14, 15, 23, 42)))
                using (GraphicsPath shInner = CatIconGenerator.CreateRoundedRect(ix, iy + 1f * _dpi, iconSz, iconSz, rad))
                using (SolidBrush sbInner = new SolidBrush(Color.FromArgb(18, 15, 23, 42)))
                {
                    g.FillPath(sbOuter, shOuter);
                    g.FillPath(sbInner, shInner);
                }

                // Pure white / soft studio card surface + 1px hairline border
                using (GraphicsPath card = CatIconGenerator.CreateRoundedRect(ix, iy, iconSz, iconSz, rad))
                using (LinearGradientBrush bg = new LinearGradientBrush(
                    new PointF(ix, iy), new PointF(ix, iy + iconSz),
                    Color.White, Color.FromArgb(255, 248, 250, 253)))
                using (Pen border = new Pen(BorderHairline, 1f))
                {
                    g.FillPath(bg, card);

                    if (_iconBmp != null && _iconBmp.Width > 0 && _iconBmp.Height > 0)
                    {
                        float pad = 4f * _dpi;
                        float avail = iconSz - pad * 2f;
                        float ratio = Math.Min(avail / _iconBmp.Width, avail / _iconBmp.Height);
                        float dw = _iconBmp.Width * ratio;
                        float dh = _iconBmp.Height * ratio;
                        float dx = ix + (iconSz - dw) * 0.5f;
                        float dy = iy + (iconSz - dh) * 0.5f;

                        GraphicsState st = g.Save();
                        g.SetClip(card);
                        g.PixelOffsetMode = PixelOffsetMode.HighQuality;
                        using (ImageAttributes ia = new ImageAttributes())
                        {
                            ia.SetWrapMode(WrapMode.TileFlipXY);
                            g.DrawImage(
                                _iconBmp,
                                new Rectangle((int)Math.Round(dx), (int)Math.Round(dy), Math.Max(1, (int)Math.Round(dw)), Math.Max(1, (int)Math.Round(dh))),
                                0, 0, _iconBmp.Width, _iconBmp.Height,
                                GraphicsUnit.Pixel,
                                ia);
                        }
                        g.Restore(st);
                    }

                    g.DrawPath(border, card);
                }

                int tx = (int)Math.Round(ix + iconSz + 12f * _dpi);
                DrawCrispText(
                    g, "CatCursor", FBrand,
                    new Rectangle(tx, iy + (int)Math.Round(1f * _dpi), Math.Max(10, Width - tx - (int)Math.Round(8f * _dpi)), (int)Math.Round(22f * _dpi)),
                    InkPrimary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);

                // Sleek pill version badge
                Size vs = MeasureCrispText(g, _verText, FBadge);
                int badgePadL = (int)Math.Round(7f * _dpi);
                int badgePadR = (int)Math.Round((_hasUpdate ? 16f : 7f) * _dpi);
                int bw = vs.Width + badgePadL + badgePadR;
                int bh = (int)Math.Round(19f * _dpi);
                int by = iy + (int)Math.Round(25f * _dpi);
                using (GraphicsPath bp = CatIconGenerator.CreateRoundedRect(tx, by, bw, bh, bh * 0.5f))
                using (SolidBrush bg = new SolidBrush(Color.FromArgb(255, 226, 229, 236)))
                {
                    g.FillPath(bg, bp);
                }
                DrawCrispText(
                    g, _verText, FBadge,
                    new Rectangle(tx + badgePadL, by, Math.Max(4, vs.Width + 2), bh),
                    InkSecondary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);
                if (_hasUpdate)
                {
                    float d = 6f * _dpi;
                    using (SolidBrush dot = new SolidBrush(AccentAmber))
                        g.FillEllipse(dot, tx + bw - 10f * _dpi, by + (bh - d) * 0.5f, d, d);
                }
            }
        }

        private sealed class SidebarStatusCard : Control
        {
            private readonly float _dpi;
            private string _title = "";
            private string _sub = "";
            private bool _active = true;
            private bool _hover;

            public SidebarStatusCard(float dpi)
            {
                _dpi = dpi;
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
                BackColor = BgSidebar;
            }

            public void UpdateStatus(string title, string sub, bool active)
            {
                _title = title;
                _sub = sub;
                _active = active;
                Invalidate();
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; Invalidate(); base.OnMouseLeave(e); }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(BgSidebar);

                Color fill = _hover ? Color.White : Color.FromArgb(255, 250, 251, 253);
                using (GraphicsPath sh = CatIconGenerator.CreateRoundedRect(1f, 2.5f, Width - 2f, Height - 3.5f, 11f * _dpi))
                using (SolidBrush sb = new SolidBrush(Color.FromArgb(14, 15, 23, 42)))
                    g.FillPath(sb, sh);

                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 2.5f, 11f * _dpi))
                using (SolidBrush b = new SolidBrush(fill))
                using (Pen border = new Pen(_hover ? Color.FromArgb(255, 206, 211, 222) : BorderHairline, 1f))
                {
                    g.FillPath(b, p);
                    g.DrawPath(border, p);
                }

                float dot = 8f * _dpi;
                Color dotCol = _active ? AccentGreen : InkMuted;
                using (SolidBrush glow = new SolidBrush(Color.FromArgb(46, dotCol)))
                    g.FillEllipse(glow, 11f * _dpi, 14f * _dpi, dot + 6f * _dpi, dot + 6f * _dpi);
                using (SolidBrush db = new SolidBrush(dotCol))
                    g.FillEllipse(db, 14f * _dpi, 17f * _dpi, dot, dot);

                DrawCrispText(
                    g, _title, FBodyBold,
                    new Rectangle((int)Math.Round(30f * _dpi), (int)Math.Round(11f * _dpi), Math.Max(10, Width - (int)Math.Round(38f * _dpi)), (int)Math.Round(21f * _dpi)),
                    InkPrimary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);
                DrawCrispText(
                    g, _sub, FCaption,
                    new Rectangle((int)Math.Round(14f * _dpi), (int)Math.Round(35f * _dpi), Math.Max(10, Width - (int)Math.Round(24f * _dpi)), (int)Math.Round(19f * _dpi)),
                    InkMuted, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);
            }
        }

        // =====================================================================
        // Crisp Modern Controls (Vector Icons, Elevated Cards, Segmented Bar)
        // =====================================================================
        private sealed class NavItemButton : Control
        {
            private readonly float _dpi;
            private readonly int _iconKind;
            private bool _active;
            private bool _hover;
            public bool IsActive { get { return _active; } set { _active = value; Invalidate(); } }

            public NavItemButton(float dpi, int iconKind)
            {
                _dpi = dpi;
                _iconKind = iconKind;
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
                Font = FBodyBold;
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; Invalidate(); base.OnMouseLeave(e); }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(BgSidebar);

                if (_active)
                {
                    // Apple / Linear elevated white pill card
                    using (GraphicsPath sh = CatIconGenerator.CreateRoundedRect(1f, 2f, Width - 2f, Height - 3f, 9f * _dpi))
                    using (SolidBrush sb = new SolidBrush(Color.FromArgb(18, 15, 23, 42)))
                        g.FillPath(sb, sh);

                    using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 2.5f, 9f * _dpi))
                    using (SolidBrush b = new SolidBrush(Color.White))
                    using (Pen bp = new Pen(Color.FromArgb(255, 224, 228, 236), 1f))
                    {
                        g.FillPath(b, p);
                        g.DrawPath(bp, p);
                    }
                    // Subtle accent indicator bar on left edge
                    using (GraphicsPath ind = CatIconGenerator.CreateRoundedRect(4.5f * _dpi, 10f * _dpi, 3f * _dpi, Height - 20f * _dpi, 1.5f * _dpi))
                    using (SolidBrush ib = new SolidBrush(AccentAmber))
                        g.FillPath(ib, ind);
                }
                else if (_hover)
                {
                    using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 2.5f, 9f * _dpi))
                    using (SolidBrush b = new SolidBrush(Color.FromArgb(255, 248, 249, 252)))
                        g.FillPath(b, p);
                }

                // Crisp 1.6px vector line icon
                Color iconCol = _active ? InkPrimary : InkSecondary;
                DrawNavIcon(g, _iconKind, 16f * _dpi, Height * 0.5f, 15f * _dpi, iconCol);

                int tx = (int)Math.Round(39f * _dpi);
                DrawCrispText(
                    g, Text, _active ? FBodyBold : FBody,
                    new Rectangle(tx, 0, Math.Max(10, Width - tx - (int)Math.Round(8f * _dpi)), Height - 1),
                    _active ? InkPrimary : InkSecondary,
                    TextFormatFlags.Left | TextFormatFlags.VerticalCenter);
            }

            private void DrawNavIcon(Graphics g, int kind, float x, float cy, float sz, Color col)
            {
                float r = sz * 0.5f;
                float cx = x + r;
                using (Pen pen = new Pen(col, Math.Max(1.4f, 1.55f * _dpi)) { LineJoin = LineJoin.Round, StartCap = LineCap.Round, EndCap = LineCap.Round })
                {
                    if (kind == 0)
                    {
                        // Minimal cat head outline
                        PointF[] pts = new PointF[]
                        {
                            new PointF(cx - r * 0.80f, cy - r * 0.05f),
                            new PointF(cx - r * 0.82f, cy - r * 0.85f),
                            new PointF(cx - r * 0.30f, cy - r * 0.48f),
                            new PointF(cx + r * 0.30f, cy - r * 0.48f),
                            new PointF(cx + r * 0.82f, cy - r * 0.85f),
                            new PointF(cx + r * 0.80f, cy - r * 0.05f)
                        };
                        g.DrawLines(pen, pts);
                        g.DrawArc(pen, cx - r * 0.80f, cy - r * 0.55f, r * 1.60f, r * 1.38f, 0f, 180f);
                    }
                    else if (kind == 1)
                    {
                        // Heart / Sparkle personality icon
                        using (GraphicsPath hp = new GraphicsPath())
                        {
                            hp.AddBezier(cx, cy + r * 0.78f, cx - r * 1.05f, cy + r * 0.05f, cx - r * 0.82f, cy - r * 0.90f, cx, cy - r * 0.25f);
                            hp.AddBezier(cx, cy - r * 0.25f, cx + r * 0.82f, cy - r * 0.90f, cx + r * 1.05f, cy + r * 0.05f, cx, cy + r * 0.78f);
                            g.DrawPath(pen, hp);
                        }
                    }
                    else if (kind == 2)
                    {
                        // Sliders / System icon
                        g.DrawLine(pen, cx - r * 0.85f, cy - r * 0.42f, cx + r * 0.85f, cy - r * 0.42f);
                        g.DrawLine(pen, cx - r * 0.85f, cy + r * 0.42f, cx + r * 0.85f, cy + r * 0.42f);
                        using (SolidBrush fb = new SolidBrush(_active ? Color.White : BgSidebar))
                        {
                            g.FillEllipse(fb, cx - r * 0.48f, cy - r * 0.68f, r * 0.52f, r * 0.52f);
                            g.DrawEllipse(pen, cx - r * 0.48f, cy - r * 0.68f, r * 0.52f, r * 0.52f);
                            g.FillEllipse(fb, cx + r * 0.02f, cy + r * 0.16f, r * 0.52f, r * 0.52f);
                            g.DrawEllipse(pen, cx + r * 0.02f, cy + r * 0.16f, r * 0.52f, r * 0.52f);
                        }
                    }
                    else
                    {
                        // Play triangle inside soft rounded circle
                        g.DrawEllipse(pen, cx - r * 0.86f, cy - r * 0.86f, r * 1.72f, r * 1.72f);
                        PointF[] tri = new PointF[]
                        {
                            new PointF(cx - r * 0.22f, cy - r * 0.36f),
                            new PointF(cx + r * 0.42f, cy),
                            new PointF(cx - r * 0.22f, cy + r * 0.36f)
                        };
                        using (SolidBrush tb = new SolidBrush(col)) g.FillPolygon(tb, tri);
                    }
                }
            }
        }

        private sealed class ModernCard : Panel
        {
            private readonly float _dpi;
            private readonly string _title;
            private string _rightHint;
            private readonly List<int> _dividerYs = new List<int>();

            public string RightHint
            {
                get { return _rightHint; }
                set { if (!string.Equals(_rightHint, value, StringComparison.Ordinal)) { _rightHint = value; Invalidate(); } }
            }

            public ModernCard(float dpi, string title, string rightHint)
            {
                _dpi = dpi;
                _title = title;
                _rightHint = rightHint;
                DoubleBuffered = true;
                BackColor = BgCanvas;
            }

            public void AddDividerY(int y) { _dividerYs.Add(y); }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;

                // Subtle dual-layer ambient shadow
                using (GraphicsPath sh = CatIconGenerator.CreateRoundedRect(1f, 3f, Width - 2f, Height - 4f, 14f * _dpi))
                using (SolidBrush sb = new SolidBrush(Color.FromArgb(14, 15, 23, 42)))
                    g.FillPath(sb, sh);

                using (GraphicsPath path = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 3.0f, 14f * _dpi))
                using (SolidBrush bg = new SolidBrush(CardBg))
                using (Pen border = new Pen(CardBorder, 1f))
                {
                    g.FillPath(bg, path);
                    g.DrawPath(border, path);
                }

                int padX = (int)Math.Round(16f * _dpi);
                int titleY = (int)Math.Round(11f * _dpi);
                int titleH = (int)Math.Round(22f * _dpi);
                if (!string.IsNullOrEmpty(_title))
                {
                    DrawCrispText(
                        g, _title, FSectionTitle,
                        new Rectangle(padX, titleY, Math.Max(10, Width - padX * 2), titleH),
                        InkPrimary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);
                }
                if (!string.IsNullOrEmpty(_rightHint))
                {
                    DrawCrispText(
                        g, _rightHint, FCaption,
                        new Rectangle(padX, titleY, Math.Max(10, Width - padX * 2), titleH),
                        InkMuted, TextFormatFlags.Right | TextFormatFlags.VerticalCenter);
                }

                if (_dividerYs.Count > 0)
                {
                    using (Pen dp = new Pen(RowDivider, 1f))
                    {
                        for (int i = 0; i < _dividerYs.Count; i++)
                        {
                            g.DrawLine(dp, 16f * _dpi, _dividerYs[i], Width - 16f * _dpi, _dividerYs[i]);
                        }
                    }
                }
            }
        }

        private sealed class CatShowcaseCard : Control
        {
            private readonly float _dpi;
            private readonly Bitmap _thumb;
            private readonly string _title;
            private readonly string _sub;
            private readonly string _activeTag;
            private readonly Color _stageTop;
            private readonly Color _stageBot;
            private readonly bool _selected;
            private bool _hover;
            private Bitmap _stageCache;
            private Size _cachedStageSize;

            public CatShowcaseCard(float dpi, Bitmap thumb, string title, string sub, string activeTag, Color stageTop, Color stageBot, bool selected)
            {
                _dpi = dpi;
                _thumb = thumb;
                _title = title;
                _sub = sub;
                _activeTag = activeTag;
                _stageTop = stageTop;
                _stageBot = stageBot;
                _selected = selected;
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; Invalidate(); base.OnMouseLeave(e); }

            private void EnsureStageCache(int sw, int sh)
            {
                if (sw <= 1 || sh <= 1) return;
                if (_stageCache != null && _cachedStageSize.Width == sw && _cachedStageSize.Height == sh) return;
                if (_stageCache != null) { _stageCache.Dispose(); _stageCache = null; }
                _cachedStageSize = new Size(sw, sh);

                Bitmap bmp = new Bitmap(sw, sh, PixelFormat.Format32bppPArgb);
                using (Graphics cg = Graphics.FromImage(bmp))
                {
                    cg.SmoothingMode = SmoothingMode.HighQuality;
                    cg.InterpolationMode = InterpolationMode.HighQualityBicubic;
                    cg.PixelOffsetMode = PixelOffsetMode.HighQuality;
                    cg.Clear(Color.White);

                    using (GraphicsPath sp = CatIconGenerator.CreateRoundedRect(0f, 0f, sw - 0.5f, sh - 0.5f, 9f * _dpi))
                    using (LinearGradientBrush sg = new LinearGradientBrush(
                        new PointF(0f, 0f), new PointF(0f, sh), _stageTop, _stageBot))
                    {
                        cg.FillPath(sg, sp);

                        GraphicsState st = cg.Save();
                        cg.SetClip(sp);
                        using (GraphicsPath halo = new GraphicsPath())
                        {
                            float hr = sh * 1.15f;
                            halo.AddEllipse((sw - hr) * 0.5f, sh * 0.08f, hr, hr * 0.85f);
                            using (PathGradientBrush pgb = new PathGradientBrush(halo))
                            {
                                pgb.CenterColor = Color.FromArgb(145, 255, 255, 255);
                                pgb.SurroundColors = new Color[] { Color.FromArgb(0, 255, 255, 255) };
                                cg.FillPath(pgb, halo);
                            }
                        }

                        if (_thumb != null)
                        {
                            float maxH = sh * 0.90f;
                            float maxW = sw * 0.82f;
                            float ratio = Math.Min(maxW / Math.Max(1, _thumb.Width), maxH / Math.Max(1, _thumb.Height));
                            float dw = _thumb.Width * ratio;
                            float dh = _thumb.Height * ratio;
                            float dx = (sw - dw) * 0.5f;
                            float dy = (sh - dh) * 0.52f;
                            using (ImageAttributes ia = new ImageAttributes())
                            {
                                ia.SetWrapMode(WrapMode.TileFlipXY);
                                cg.DrawImage(_thumb,
                                    new Rectangle((int)Math.Round(dx), (int)Math.Round(dy), Math.Max(1, (int)Math.Round(dw)), Math.Max(1, (int)Math.Round(dh))),
                                    0, 0, _thumb.Width, _thumb.Height, GraphicsUnit.Pixel, ia);
                            }
                        }
                        cg.Restore(st);
                    }
                }
                _stageCache = bmp;
            }

            protected override void Dispose(bool disposing)
            {
                if (disposing && _stageCache != null)
                {
                    _stageCache.Dispose();
                    _stageCache = null;
                }
                base.Dispose(disposing);
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                // Card outer frame
                float bw = _selected ? Math.Max(1.8f, 1.8f * _dpi) : 1f;
                Color borderCol = _selected ? AccentInk : (_hover ? Color.FromArgb(255, 198, 204, 216) : CardBorder);
                using (GraphicsPath outer = CatIconGenerator.CreateRoundedRect(1f, 1f, Width - 2.5f, Height - 2.5f, 12f * _dpi))
                using (SolidBrush bg = new SolidBrush(Color.White))
                {
                    g.FillPath(bg, outer);

                    // Top studio stage area blitted from pre-rendered high-res cache (<0.05ms per frame!)
                    int stageMargin = (int)Math.Round(6f * _dpi);
                    int stageW = Math.Max(2, Width - stageMargin * 2);
                    int stageH = Math.Max(2, Height - (int)Math.Round(56f * _dpi));
                    RectangleF stageRect = new RectangleF(stageMargin, stageMargin, stageW, stageH);
                    EnsureStageCache(stageW, stageH);
                    if (_stageCache != null)
                    {
                        g.DrawImageUnscaled(_stageCache, stageMargin, stageMargin);
                    }

                    // Top-right crisp check badge
                    float badgeD = 20f * _dpi;
                    float bx = stageRect.Right - badgeD - 8f * _dpi;
                    float by = stageRect.Top + 8f * _dpi;
                    if (_selected)
                    {
                        using (SolidBrush cb = new SolidBrush(AccentInk))
                            g.FillEllipse(cb, bx, by, badgeD, badgeD);
                        using (Pen ck = new Pen(Color.White, Math.Max(1.7f, 1.8f * _dpi)) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                        {
                            g.DrawLines(ck, new PointF[]
                            {
                                new PointF(bx + badgeD * 0.28f, by + badgeD * 0.52f),
                                new PointF(bx + badgeD * 0.45f, by + badgeD * 0.68f),
                                new PointF(bx + badgeD * 0.74f, by + badgeD * 0.34f)
                            });
                        }
                    }
                    else
                    {
                        using (SolidBrush cb = new SolidBrush(Color.FromArgb(140, 255, 255, 255)))
                        using (Pen cp = new Pen(Color.FromArgb(255, 206, 211, 222), 1.2f * _dpi))
                        {
                            g.FillEllipse(cb, bx, by, badgeD, badgeD);
                            g.DrawEllipse(cp, bx, by, badgeD, badgeD);
                        }
                    }

                    // Bottom title + subtitle bar
                    int infoTop = (int)Math.Round(stageRect.Bottom + 6f * _dpi);
                    int padL = (int)Math.Round(12f * _dpi);
                    int badgeReserve = 0;

                    if (_selected)
                    {
                        Size ts = MeasureCrispText(g, _activeTag, FBadge);
                        int tw = ts.Width + (int)Math.Round(14f * _dpi);
                        int th = (int)Math.Round(19f * _dpi);
                        int tx = Width - tw - (int)Math.Round(10f * _dpi);
                        int ty = infoTop + (int)Math.Round(1f * _dpi);
                        badgeReserve = tw + (int)Math.Round(8f * _dpi);
                        using (GraphicsPath tp = CatIconGenerator.CreateRoundedRect(tx, ty, tw, th, th * 0.5f))
                        using (SolidBrush tbg = new SolidBrush(AccentAmberSoft))
                        {
                            g.FillPath(tbg, tp);
                        }
                        DrawCrispText(
                            g, _activeTag, FBadge,
                            new Rectangle(tx, ty, tw, th),
                            AccentAmber, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
                    }

                    DrawCrispText(
                        g, _title, FSectionTitle,
                        new Rectangle(padL, infoTop, Math.Max(10, Width - padL * 2 - badgeReserve), (int)Math.Round(21f * _dpi)),
                        InkPrimary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);
                    DrawCrispText(
                        g, _sub, FCaption,
                        new Rectangle(padL, infoTop + (int)Math.Round(22f * _dpi), Math.Max(10, Width - padL * 2), (int)Math.Round(19f * _dpi)),
                        InkMuted, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);

                    using (Pen pen = new Pen(borderCol, bw))
                        g.DrawPath(pen, outer);
                }
            }
        }

        private sealed class AccessoryChip : Control
        {
            private readonly float _dpi;
            private readonly CatAccessory _acc;
            private readonly bool _selected;
            private readonly bool _locked;
            private bool _hover;

            public AccessoryChip(float dpi, CatAccessory acc, string label, bool selected, bool locked = false)
            {
                _dpi = dpi;
                _acc = acc;
                Text = label;
                _selected = selected;
                _locked = locked;
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; Invalidate(); base.OnMouseLeave(e); }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                Color fill = _selected ? AccentInk : (_hover ? SurfaceHover : (_locked ? Color.FromArgb(255, 248, 246, 242) : SurfaceSubtle));
                Color border = _selected ? AccentInk : (_hover ? Color.FromArgb(255, 206, 211, 222) : (_locked ? Color.FromArgb(255, 236, 226, 212) : Color.FromArgb(255, 234, 237, 243)));
                Color fg = _selected ? Color.White : (_locked ? Color.FromArgb(255, 134, 108, 78) : InkPrimary);

                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 1.5f, 10f * _dpi))
                using (SolidBrush b = new SolidBrush(fill))
                using (Pen pen = new Pen(border, 1f))
                {
                    g.FillPath(b, p);
                    g.DrawPath(pen, p);
                }

                // Crisp custom vector icon in upper half (shared from CatIconGenerator)
                CatIconGenerator.DrawAccessoryVectorIcon(g, Width * 0.5f, 19f * _dpi, 16f * _dpi, _acc, _selected, _dpi);

                DrawCrispText(
                    g, Text, _selected ? FCaptionBold : FCaption,
                    new Rectangle(3, (int)Math.Round(32f * _dpi), Math.Max(4, Width - 6), (int)Math.Round(20f * _dpi)),
                    fg, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);
            }
        }

        private sealed class CatBedSkinChip : Control
        {
            private readonly float _dpi;
            private readonly CatBedSkin _skin;
            private readonly string _title;
            private string _badge;
            private bool _selected;
            private bool _locked;
            private bool _isDoublePreview;
            private bool _hover;
            private Bitmap _previewBmp;
            private int _previewW;
            private int _previewH;
            private bool _previewDouble;

            public CatBedSkinChip(float dpi, CatBedSkin skin, string title, string badge, bool selected, bool locked, bool isDoublePreview)
            {
                _dpi = dpi;
                _skin = skin;
                _title = title;
                _badge = badge;
                _selected = selected;
                _locked = locked;
                _isDoublePreview = isDoublePreview;
                DoubleBuffered = true;
                BackColor = CardBg;
                Cursor = Native.SystemHandCursor;
            }

            private void ReleasePreviewBmp()
            {
                if (_previewBmp != null)
                {
                    _previewBmp.Dispose();
                    _previewBmp = null;
                    _previewW = 0;
                    _previewH = 0;
                }
            }

            private Bitmap EnsurePreviewBmp(int w, int h)
            {
                if (_previewBmp != null && _previewW == w && _previewH == h && _previewDouble == _isDoublePreview)
                    return _previewBmp;
                ReleasePreviewBmp();
                _previewBmp = CatBedSdfBaker.BakePreview(_skin, _isDoublePreview, w, h, 0f);
                _previewW = w;
                _previewH = h;
                _previewDouble = _isDoublePreview;
                return _previewBmp;
            }

            protected override void Dispose(bool disposing)
            {
                if (disposing) ReleasePreviewBmp();
                base.Dispose(disposing);
            }

            public void UpdateState(bool selected, bool locked, string badge)
            {
                if (_selected != selected || _locked != locked || !string.Equals(_badge, badge, StringComparison.Ordinal))
                {
                    _selected = selected;
                    _locked = locked;
                    _badge = badge;
                    Invalidate();
                }
            }

            public void SetPreviewDouble(bool isDouble)
            {
                if (_isDoublePreview != isDouble)
                {
                    _isDoublePreview = isDouble;
                    ReleasePreviewBmp();
                    Invalidate();
                }
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; Invalidate(); base.OnMouseLeave(e); }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                Color fill = _selected
                    ? Color.FromArgb(255, 255, 248, 232)
                    : (_hover ? SurfaceHover : (_locked ? Color.FromArgb(255, 248, 246, 242) : SurfaceSubtle));
                Color border = _selected
                    ? Color.FromArgb(255, 234, 179, 64)
                    : (_hover ? Color.FromArgb(255, 206, 211, 222) : (_locked ? Color.FromArgb(255, 234, 224, 210) : Color.FromArgb(255, 230, 234, 241)));
                float borderW = _selected ? 1.8f : 1.0f;

                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.8f, 0.8f, Width - 1.8f, Height - 1.8f, 11f * _dpi))
                using (SolidBrush bg = new SolidBrush(fill))
                using (Pen pen = new Pen(border, borderW))
                {
                    g.FillPath(bg, p);
                    g.DrawPath(pen, p);
                }

                // Cached 3D SDF blind-box thumbnail preview
                RectangleF previewRect = new RectangleF(8f * _dpi, 5f * _dpi, Width - 16f * _dpi, Height - 42f * _dpi);
                if (previewRect.Width >= 12f && previewRect.Height >= 12f)
                {
                    int pw = Math.Max(32, (int)Math.Ceiling(previewRect.Width));
                    int ph = Math.Max(28, (int)Math.Ceiling(previewRect.Height));
                    Bitmap thumb = EnsurePreviewBmp(pw, ph);
                    if (thumb != null)
                    {
                        g.InterpolationMode = InterpolationMode.HighQualityBicubic;
                        g.DrawImage(thumb, previewRect);
                    }
                }

                // Skin name
                Color titleCol = _selected ? Color.FromArgb(255, 146, 84, 14) : InkPrimary;
                DrawCrispText(
                    g, _title, _selected ? FCaptionBold : FCaption,
                    new Rectangle(4, (int)Math.Round(Height - 38f * _dpi), Math.Max(4, Width - 8), (int)Math.Round(18f * _dpi)),
                    titleCol, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.EndEllipsis);

                // Compact status pill (Free / Owned / Active / Locked price)
                int pillH = (int)Math.Round(16f * _dpi);
                int badgeTextW = MeasureCrispText(g, _badge, FCaption).Width;
                int pillW = Math.Min(Width - 10, Math.Max((int)Math.Round(54f * _dpi), badgeTextW + (int)Math.Round(14f * _dpi)));
                int px = (Width - pillW) / 2;
                int py = Height - pillH - (int)Math.Round(5f * _dpi);
                Color pillBg = _selected
                    ? Color.FromArgb(255, 250, 224, 152)
                    : (_locked ? Color.FromArgb(255, 238, 228, 214) : Color.FromArgb(255, 228, 238, 232));
                Color pillFg = _selected
                    ? Color.FromArgb(255, 146, 84, 14)
                    : (_locked ? Color.FromArgb(255, 134, 96, 56) : Color.FromArgb(255, 42, 118, 76));
                using (GraphicsPath pp = CatIconGenerator.CreateRoundedRect(px, py, pillW, pillH, pillH * 0.5f))
                using (SolidBrush pb = new SolidBrush(pillBg))
                {
                    g.FillPath(pb, pp);
                }
                DrawCrispText(g, _badge, FCaption, new Rectangle(px, py - 1, pillW, pillH + 1), pillFg, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter | TextFormatFlags.NoPadding);
            }
        }

        private sealed class ValueBadge : Control
        {
            private readonly float _dpi;
            private string _valueText;
            public string ValueText { get { return _valueText; } set { _valueText = value; Invalidate(); } }

            public ValueBadge(float dpi, string text)
            {
                _dpi = dpi;
                _valueText = text;
                DoubleBuffered = true;
                BackColor = CardBg;
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);
                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 1.5f, (Height - 1.5f) * 0.5f))
                using (SolidBrush bg = new SolidBrush(SurfaceSubtle))
                {
                    g.FillPath(bg, p);
                }
                DrawCrispText(
                    g, _valueText, FCaptionBold,
                    new Rectangle(0, 0, Width, Height),
                    InkPrimary, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
            }
        }

        // Apple / macOS style Segmented Control
        private sealed class SegmentedBar : Control
        {
            private readonly float _dpi;
            private readonly string[] _items;
            private int _selectedIndex;
            private int _hoverIndex = -1;

            public event Action<int> SelectionChanged;

            public int SelectedIndex
            {
                get { return _selectedIndex; }
                set { if (_selectedIndex != value) { _selectedIndex = value; Invalidate(); } }
            }

            public SegmentedBar(float dpi, string[] items, int selectedIndex)
            {
                _dpi = dpi;
                _items = items;
                _selectedIndex = selectedIndex;
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
                BackColor = CardBg;
            }

            private int HitTest(int mx)
            {
                if (_items == null || _items.Length == 0) return -1;
                float pad = 3f * _dpi;
                float segW = (Width - pad * 2f) / _items.Length;
                int idx = (int)Math.Floor((mx - pad) / Math.Max(1f, segW));
                return (idx >= 0 && idx < _items.Length) ? idx : -1;
            }

            protected override void OnMouseMove(MouseEventArgs e)
            {
                int h = HitTest(e.X);
                if (h != _hoverIndex) { _hoverIndex = h; Invalidate(); }
                base.OnMouseMove(e);
            }

            protected override void OnMouseLeave(EventArgs e)
            {
                if (_hoverIndex != -1) { _hoverIndex = -1; Invalidate(); }
                base.OnMouseLeave(e);
            }

            protected override void OnMouseDown(MouseEventArgs e)
            {
                if (e.Button == MouseButtons.Left)
                {
                    int idx = HitTest(e.X);
                    if (idx >= 0 && idx != _selectedIndex)
                    {
                        _selectedIndex = idx;
                        Invalidate();
                        if (SelectionChanged != null) SelectionChanged(idx);
                    }
                }
                base.OnMouseDown(e);
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                // Recessed pill well
                using (GraphicsPath well = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 1.5f, 9f * _dpi))
                using (SolidBrush wb = new SolidBrush(SurfaceSubtle))
                using (Pen wp = new Pen(Color.FromArgb(255, 232, 235, 242), 1f))
                {
                    g.FillPath(wb, well);
                    g.DrawPath(wp, well);
                }

                if (_items == null || _items.Length == 0) return;
                float pad = 3f * _dpi;
                float segW = (Width - pad * 2f) / _items.Length;
                float segH = Height - pad * 2f;

                for (int i = 0; i < _items.Length; i++)
                {
                    float sx = pad + i * segW;
                    bool sel = (i == _selectedIndex);
                    if (sel)
                    {
                        using (GraphicsPath sh = CatIconGenerator.CreateRoundedRect(sx, pad + 1.2f, segW, segH, 7f * _dpi))
                        using (SolidBrush sb = new SolidBrush(Color.FromArgb(22, 15, 23, 42)))
                            g.FillPath(sb, sh);
                        using (GraphicsPath thumb = CatIconGenerator.CreateRoundedRect(sx, pad, segW, segH - 1f, 7f * _dpi))
                        using (SolidBrush tb = new SolidBrush(Color.White))
                        using (Pen tp = new Pen(Color.FromArgb(255, 226, 229, 236), 1f))
                        {
                            g.FillPath(tb, thumb);
                            g.DrawPath(tp, thumb);
                        }
                    }
                    else if (i == _hoverIndex)
                    {
                        using (GraphicsPath hp = CatIconGenerator.CreateRoundedRect(sx + 1f, pad + 1f, segW - 2f, segH - 2f, 6.5f * _dpi))
                        using (SolidBrush hb = new SolidBrush(Color.FromArgb(255, 248, 249, 252)))
                            g.FillPath(hb, hp);
                    }

                    DrawCrispText(
                        g, _items[i], sel ? FCaptionBold : FCaption,
                        new Rectangle((int)Math.Round(sx + 2f), (int)Math.Round(pad), Math.Max(4, (int)Math.Round(segW - 4f)), Math.Max(4, (int)Math.Round(segH))),
                        sel ? InkPrimary : InkSecondary,
                        TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
                }
            }
        }

        private enum ButtonTone { Primary, Subtle, Outline, AccentSoft, DangerSoft }

        private sealed class DiscoveryEggTile : Control
        {
            private readonly float _dpi;
            private readonly string _eggId;
            private readonly string _title;
            private readonly string _comment;
            private readonly string _hint;
            private bool _unlocked;

            public DiscoveryEggTile(float dpi, string eggId, string title, string comment, string hint, bool unlocked)
            {
                _dpi = dpi;
                _eggId = eggId;
                _title = title;
                _comment = comment;
                _hint = hint;
                _unlocked = unlocked;
                DoubleBuffered = true;
                BackColor = CardBg;
            }

            public void SetUnlocked(bool unlocked)
            {
                if (_unlocked != unlocked)
                {
                    _unlocked = unlocked;
                    Invalidate();
                }
            }

            private Color GetBadgeBg()
            {
                switch (_eggId)
                {
                    case "WindowMagnet": return Color.FromArgb(255, 224, 242, 254);
                    case "WindowPopUp": return Color.FromArgb(255, 220, 252, 231);
                    case "LiquidPancake": return Color.FromArgb(255, 254, 243, 199);
                    case "PaperGameOver": return Color.FromArgb(255, 243, 232, 255);
                    case "FlingBite": return Color.FromArgb(255, 254, 226, 226);
                    case "PortalHop": return Color.FromArgb(255, 224, 231, 255);
                    case "TreatLick": return Color.FromArgb(255, 255, 237, 213);
                    case "LaserHunt": return Color.FromArgb(255, 255, 228, 230);
                    case "CatBoxPlay": return Color.FromArgb(255, 248, 234, 210);
                    case "EdgePeekaboo": return Color.FromArgb(255, 219, 234, 254);
                    case "YarnBallSoccer": return Color.FromArgb(255, 255, 228, 232);
                    case "MidnightCompanion": return Color.FromArgb(255, 232, 228, 252);
                    case "ClipboardCourier": return Color.FromArgb(255, 255, 243, 214);
                    case "GlassBoop": return Color.FromArgb(255, 255, 230, 238);
                    case "FishTugOfWar": return Color.FromArgb(255, 254, 241, 206);
                    case "SpiderRighting": return Color.FromArgb(255, 233, 236, 255);
                    default: return Color.FromArgb(255, 254, 243, 199);
                }
            }

            private Color GetBadgeFg()
            {
                switch (_eggId)
                {
                    case "WindowMagnet": return Color.FromArgb(255, 2, 132, 199);
                    case "WindowPopUp": return Color.FromArgb(255, 22, 163, 74);
                    case "LiquidPancake": return Color.FromArgb(255, 217, 119, 6);
                    case "PaperGameOver": return Color.FromArgb(255, 147, 51, 234);
                    case "FlingBite": return Color.FromArgb(255, 220, 38, 38);
                    case "PortalHop": return Color.FromArgb(255, 79, 70, 229);
                    case "TreatLick": return Color.FromArgb(255, 234, 88, 12);
                    case "LaserHunt": return Color.FromArgb(255, 225, 29, 72);
                    case "CatBoxPlay": return Color.FromArgb(255, 160, 102, 48);
                    case "EdgePeekaboo": return Color.FromArgb(255, 37, 99, 235);
                    case "YarnBallSoccer": return Color.FromArgb(255, 220, 74, 92);
                    case "MidnightCompanion": return Color.FromArgb(255, 180, 122, 34);
                    case "ClipboardCourier": return Color.FromArgb(255, 224, 134, 18);
                    case "GlassBoop": return Color.FromArgb(255, 232, 92, 138);
                    case "FishTugOfWar": return Color.FromArgb(255, 217, 136, 18);
                    case "SpiderRighting": return Color.FromArgb(255, 92, 98, 216);
                    default: return Color.FromArgb(255, 217, 119, 6);
                }
            }

            private void DrawEggGlyph(Graphics g, float cx, float cy, float r)
            {
                Color fg = GetBadgeFg();
                using (Pen pen = new Pen(fg, 1.7f * _dpi) { StartCap = LineCap.Round, EndCap = LineCap.Round, LineJoin = LineJoin.Round })
                using (SolidBrush br = new SolidBrush(fg))
                {
                    if (_eggId == "WindowMagnet")
                    {
                        g.DrawRectangle(pen, cx - r * 0.52f, cy - r * 0.42f, r * 1.04f, r * 0.84f);
                        g.DrawLine(pen, cx - r * 0.52f, cy - r * 0.14f, cx + r * 0.52f, cy - r * 0.14f);
                    }
                    else if (_eggId == "WindowPopUp")
                    {
                        g.DrawLine(pen, cx, cy + r * 0.48f, cx, cy - r * 0.40f);
                        g.DrawLine(pen, cx - r * 0.36f, cy - r * 0.08f, cx, cy - r * 0.44f);
                        g.DrawLine(pen, cx + r * 0.36f, cy - r * 0.08f, cx, cy - r * 0.44f);
                    }
                    else if (_eggId == "LiquidPancake")
                    {
                        g.FillEllipse(br, cx - r * 0.58f, cy - r * 0.10f, r * 1.16f, r * 0.46f);
                        g.FillEllipse(br, cx - r * 0.32f, cy - r * 0.34f, r * 0.64f, r * 0.42f);
                    }
                    else if (_eggId == "PaperGameOver")
                    {
                        PointF[] tri = new PointF[]
                        {
                            new PointF(cx - r * 0.42f, cy - r * 0.36f),
                            new PointF(cx + r * 0.46f, cy - r * 0.10f),
                            new PointF(cx - r * 0.10f, cy + r * 0.44f)
                        };
                        g.DrawPolygon(pen, tri);
                    }
                    else if (_eggId == "FlingBite")
                    {
                        PointF[] bolt = new PointF[]
                        {
                            new PointF(cx + r * 0.12f, cy - r * 0.50f),
                            new PointF(cx - r * 0.28f, cy + r * 0.02f),
                            new PointF(cx + r * 0.06f, cy + r * 0.02f),
                            new PointF(cx - r * 0.14f, cy + r * 0.50f)
                        };
                        g.DrawLines(pen, bolt);
                    }
                    else if (_eggId == "PortalHop")
                    {
                        g.DrawEllipse(pen, cx - r * 0.46f, cy - r * 0.34f, r * 0.92f, r * 0.68f);
                        g.FillEllipse(br, cx - r * 0.18f, cy - r * 0.14f, r * 0.36f, r * 0.28f);
                    }
                    else if (_eggId == "TreatLick")
                    {
                        g.DrawLine(pen, cx - r * 0.42f, cy + r * 0.34f, cx + r * 0.36f, cy - r * 0.36f);
                        g.FillEllipse(br, cx + r * 0.18f, cy - r * 0.46f, r * 0.30f, r * 0.30f);
                    }
                    else if (_eggId == "CatBoxPlay")
                    {
                        // Cozy cat-bed cottage roof with soft arched doorway
                        PointF[] roof = new PointF[]
                        {
                            new PointF(cx - r * 0.62f, cy - r * 0.04f),
                            new PointF(cx, cy - r * 0.54f),
                            new PointF(cx + r * 0.62f, cy - r * 0.04f)
                        };
                        g.DrawLines(pen, roof);
                        g.DrawLine(pen, cx - r * 0.44f, cy - r * 0.14f, cx - r * 0.44f, cy + r * 0.42f);
                        g.DrawLine(pen, cx + r * 0.44f, cy - r * 0.14f, cx + r * 0.44f, cy + r * 0.42f);
                        g.DrawLine(pen, cx - r * 0.46f, cy + r * 0.42f, cx + r * 0.46f, cy + r * 0.42f);
                        g.DrawArc(pen, cx - r * 0.22f, cy + r * 0.04f, r * 0.44f, r * 0.72f, 180f, 180f);
                    }
                    else if (_eggId == "EdgePeekaboo")
                    {
                        // Door/screen vertical rim + peeking cat ear & eye
                        g.DrawLine(pen, cx - r * 0.32f, cy - r * 0.52f, cx - r * 0.32f, cy + r * 0.52f);
                        PointF[] ear = new PointF[]
                        {
                            new PointF(cx - r * 0.24f, cy - r * 0.14f),
                            new PointF(cx + r * 0.14f, cy - r * 0.42f),
                            new PointF(cx + r * 0.14f, cy - r * 0.04f)
                        };
                        g.DrawPolygon(pen, ear);
                        g.DrawArc(pen, cx - r * 0.34f, cy - r * 0.20f, r * 0.78f, r * 0.68f, -85f, 170f);
                        g.FillEllipse(br, cx + r * 0.02f, cy + r * 0.02f, r * 0.22f, r * 0.22f);
                    }
                    else if (_eggId == "YarnBallSoccer")
                    {
                        // Yarn ball with crossed strands + tiny curling tail
                        float ballR = r * 0.44f;
                        g.DrawEllipse(pen, cx - ballR, cy - ballR, ballR * 2f, ballR * 2f);
                        g.DrawArc(pen, cx - ballR * 0.9f, cy - ballR * 0.6f, ballR * 1.8f, ballR * 1.2f, 200f, 140f);
                        g.DrawArc(pen, cx - ballR * 0.7f, cy - ballR * 0.85f, ballR * 1.4f, ballR * 1.7f, -60f, 130f);
                        g.DrawArc(pen, cx + ballR * 0.4f, cy + ballR * 0.25f, r * 0.46f, r * 0.42f, 80f, 155f);
                    }
                    else if (_eggId == "MidnightCompanion")
                    {
                        // Cozy crescent moon + tiny warm lamp star
                        g.FillEllipse(br, cx - r * 0.44f, cy - r * 0.44f, r * 0.88f, r * 0.88f);
                        using (SolidBrush cut = new SolidBrush(GetBadgeBg()))
                        {
                            g.FillEllipse(cut, cx - r * 0.14f, cy - r * 0.56f, r * 0.78f, r * 0.78f);
                        }
                        g.FillEllipse(br, cx + r * 0.20f, cy - r * 0.34f, r * 0.22f, r * 0.22f);
                    }
                    else if (_eggId == "ClipboardCourier")
                    {
                        // Mini warm-golden dried fish carried horizontally in mouth
                        g.FillEllipse(br, cx - r * 0.54f, cy - r * 0.24f, r * 0.80f, r * 0.48f);
                        PointF[] fin = new PointF[]
                        {
                            new PointF(cx - r * 0.18f, cy - r * 0.20f),
                            new PointF(cx - r * 0.04f, cy - r * 0.40f),
                            new PointF(cx + r * 0.10f, cy - r * 0.18f)
                        };
                        g.FillPolygon(br, fin);
                        PointF[] tail = new PointF[]
                        {
                            new PointF(cx + r * 0.20f, cy),
                            new PointF(cx + r * 0.54f, cy - r * 0.28f),
                            new PointF(cx + r * 0.42f, cy),
                            new PointF(cx + r * 0.54f, cy + r * 0.28f)
                        };
                        g.FillPolygon(br, tail);
                        using (SolidBrush eye = new SolidBrush(GetBadgeBg()))
                        {
                            g.FillEllipse(eye, cx - r * 0.36f, cy - r * 0.10f, r * 0.15f, r * 0.15f);
                        }
                    }
                    else if (_eggId == "GlassBoop")
                    {
                        // Rosy plum-blossom toe-bean paw print
                        g.FillEllipse(br, cx - r * 0.32f, cy - r * 0.02f, r * 0.64f, r * 0.42f);
                        g.FillEllipse(br, cx - r * 0.48f, cy - r * 0.24f, r * 0.22f, r * 0.26f);
                        g.FillEllipse(br, cx - r * 0.22f, cy - r * 0.44f, r * 0.22f, r * 0.26f);
                        g.FillEllipse(br, cx + r * 0.02f, cy - r * 0.44f, r * 0.22f, r * 0.26f);
                        g.FillEllipse(br, cx + r * 0.26f, cy - r * 0.24f, r * 0.22f, r * 0.26f);
                    }
                    else if (_eggId == "FishTugOfWar")
                    {
                        // Cute golden fish silhouette with forked tail
                        g.FillEllipse(br, cx - r * 0.50f, cy - r * 0.30f, r * 0.78f, r * 0.60f);
                        PointF[] tail = new PointF[]
                        {
                            new PointF(cx + r * 0.20f, cy),
                            new PointF(cx + r * 0.56f, cy - r * 0.34f),
                            new PointF(cx + r * 0.56f, cy + r * 0.34f)
                        };
                        g.FillPolygon(br, tail);
                        using (SolidBrush eye = new SolidBrush(GetBadgeBg()))
                        {
                            g.FillEllipse(eye, cx - r * 0.32f, cy - r * 0.12f, r * 0.18f, r * 0.18f);
                        }
                    }
                    else if (_eggId == "SpiderRighting")
                    {
                        // Air-righting 180° flip arc + arrowheads
                        g.DrawArc(pen, cx - r * 0.48f, cy - r * 0.48f, r * 0.96f, r * 0.96f, 200f, 165f);
                        g.DrawLine(pen, cx + r * 0.48f, cy + r * 0.04f, cx + r * 0.24f, cy + r * 0.02f);
                        g.DrawLine(pen, cx + r * 0.48f, cy + r * 0.04f, cx + r * 0.42f, cy - r * 0.20f);
                        g.FillEllipse(br, cx - r * 0.14f, cy + r * 0.18f, r * 0.28f, r * 0.28f);
                    }
                    else // LaserHunt
                    {
                        using (SolidBrush halo = new SolidBrush(Color.FromArgb(90, 255, 31, 61)))
                            g.FillEllipse(halo, cx - r * 0.54f, cy - r * 0.54f, r * 1.08f, r * 1.08f);
                        g.FillEllipse(br, cx - r * 0.28f, cy - r * 0.28f, r * 0.56f, r * 0.56f);
                        using (SolidBrush spec = new SolidBrush(Color.FromArgb(245, 255, 245, 246)))
                            g.FillEllipse(spec, cx - r * 0.12f, cy - r * 0.12f, r * 0.24f, r * 0.24f);
                    }
                }
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                Color fill = _unlocked ? Color.FromArgb(255, 255, 249, 235) : Color.FromArgb(255, 243, 245, 249);
                Color border = _unlocked ? Color.FromArgb(255, 240, 206, 134) : Color.FromArgb(255, 226, 230, 238);
                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 1.5f, 10f * _dpi))
                using (SolidBrush sb = new SolidBrush(fill))
                using (Pen pen = new Pen(border, 1f))
                {
                    g.FillPath(sb, p);
                    g.DrawPath(pen, p);
                }

                int badgeSz = (int)Math.Round(34f * _dpi);
                int bx = (int)Math.Round(10f * _dpi);
                int by = (Height - badgeSz) / 2;
                Color bBg = _unlocked ? GetBadgeBg() : Color.FromArgb(255, 230, 233, 240);
                using (SolidBrush bb = new SolidBrush(bBg))
                    g.FillEllipse(bb, bx, by, badgeSz, badgeSz);

                if (_unlocked)
                {
                    DrawEggGlyph(g, bx + badgeSz * 0.5f, by + badgeSz * 0.5f, badgeSz * 0.42f);
                }
                else
                {
                    DrawCrispText(g, "？", FSectionTitle,
                        new Rectangle(bx, by, badgeSz, badgeSz),
                        InkMuted, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
                }

                int textX = bx + badgeSz + (int)Math.Round(9f * _dpi);
                int rightTagW = (int)Math.Round((_unlocked ? 22f : 42f) * _dpi);
                int textW = Math.Max(20, Width - textX - rightTagW - (int)Math.Round(10f * _dpi));

                if (_unlocked)
                {
                    DrawCrispText(g, _title, FBodyBold,
                        new Rectangle(textX, (int)Math.Round(9f * _dpi), textW, (int)Math.Round(20f * _dpi)),
                        InkPrimary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);
                    DrawCrispText(g, _comment, FCaption,
                        new Rectangle(textX, (int)Math.Round(30f * _dpi), Width - textX - (int)Math.Round(10f * _dpi), (int)Math.Round(18f * _dpi)),
                        InkSecondary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);

                    DrawCrispText(g, "✓", FBodyBold,
                        new Rectangle(Width - rightTagW - (int)Math.Round(8f * _dpi), (int)Math.Round(9f * _dpi), rightTagW, (int)Math.Round(20f * _dpi)),
                        Color.FromArgb(255, 21, 128, 61), TextFormatFlags.Right | TextFormatFlags.VerticalCenter);
                }
                else
                {
                    DrawCrispText(g, "？？？", FBodyBold,
                        new Rectangle(textX, (int)Math.Round(9f * _dpi), textW, (int)Math.Round(20f * _dpi)),
                        Color.FromArgb(255, 130, 138, 154), TextFormatFlags.Left | TextFormatFlags.VerticalCenter);
                    DrawCrispText(g, _hint, FCaption,
                        new Rectangle(textX, (int)Math.Round(30f * _dpi), Width - textX - (int)Math.Round(10f * _dpi), (int)Math.Round(18f * _dpi)),
                        InkMuted, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);

                    int pillW = (int)Math.Round(38f * _dpi);
                    int pillH = (int)Math.Round(17f * _dpi);
                    int px = Width - pillW - (int)Math.Round(8f * _dpi);
                    int py = (int)Math.Round(10f * _dpi);
                    using (GraphicsPath pp = CatIconGenerator.CreateRoundedRect(px, py, pillW, pillH, pillH * 0.5f))
                    using (SolidBrush pb = new SolidBrush(Color.FromArgb(255, 232, 235, 242)))
                        g.FillPath(pb, pp);
                    DrawCrispText(g, "+3🐟", FBadge,
                        new Rectangle(px, py, pillW, pillH),
                        Color.FromArgb(255, 118, 126, 142), TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
                }
            }
        }

        private sealed class DemoActionButton : Control
        {
            private readonly float _dpi;
            private readonly string _title;
            private readonly string _hint;
            private bool _hover;
            private bool _pressed;

            public DemoActionButton(float dpi, string title, string hint)
            {
                _dpi = dpi;
                _title = title;
                _hint = hint;
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; _pressed = false; Invalidate(); base.OnMouseLeave(e); }
            protected override void OnMouseDown(MouseEventArgs e) { if (e.Button == MouseButtons.Left) { _pressed = true; Invalidate(); } base.OnMouseDown(e); }
            protected override void OnMouseUp(MouseEventArgs e) { _pressed = false; Invalidate(); base.OnMouseUp(e); }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                Color fill = _pressed ? Color.FromArgb(255, 224, 228, 236) : (_hover ? SurfaceHover : SurfaceSubtle);
                Color border = _hover ? Color.FromArgb(255, 214, 219, 228) : Color.FromArgb(255, 236, 239, 245);

                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 1.5f, 8.5f * _dpi))
                using (SolidBrush b = new SolidBrush(fill))
                using (Pen pen = new Pen(border, 1f))
                {
                    g.FillPath(b, p);
                    g.DrawPath(pen, p);
                }

                int midY = Height / 2;
                DrawCrispText(
                    g, _title, FBodyBold,
                    new Rectangle(6, Math.Max(0, midY - (int)Math.Round(18f * _dpi)), Math.Max(4, Width - 12), (int)Math.Round(18f * _dpi)),
                    InkPrimary, TextFormatFlags.HorizontalCenter | TextFormatFlags.Bottom);
                DrawCrispText(
                    g, _hint, FCaption,
                    new Rectangle(6, midY + (int)Math.Round(1f * _dpi), Math.Max(4, Width - 12), (int)Math.Round(16f * _dpi)),
                    InkMuted, TextFormatFlags.HorizontalCenter | TextFormatFlags.Top);
            }
        }

        private sealed class ModernButton : Control
        {
            private readonly float _dpi;
            private ButtonTone _tone;
            private bool _hover;
            private bool _pressed;

            public ButtonTone Tone
            {
                get { return _tone; }
                set
                {
                    if (_tone != value)
                    {
                        _tone = value;
                        Font = (value == ButtonTone.Primary || value == ButtonTone.AccentSoft || value == ButtonTone.DangerSoft) ? FBodyBold : FBody;
                        Invalidate();
                    }
                }
            }

            public ModernButton(float dpi, string text, ButtonTone tone)
            {
                _dpi = dpi;
                Text = text;
                _tone = tone;
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
                Font = (tone == ButtonTone.Primary || tone == ButtonTone.AccentSoft || tone == ButtonTone.DangerSoft) ? FBodyBold : FBody;
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; _pressed = false; Invalidate(); base.OnMouseLeave(e); }
            protected override void OnMouseDown(MouseEventArgs e) { if (Enabled && e.Button == MouseButtons.Left) { _pressed = true; Invalidate(); } base.OnMouseDown(e); }
            protected override void OnMouseUp(MouseEventArgs e) { _pressed = false; Invalidate(); base.OnMouseUp(e); }
            protected override void OnTextChanged(EventArgs e) { Invalidate(); base.OnTextChanged(e); }
            protected override void OnEnabledChanged(EventArgs e) { Cursor = Enabled ? Native.SystemHandCursor : Cursors.Default; Invalidate(); base.OnEnabledChanged(e); }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                Color fill, border, fg;
                if (!Enabled)
                {
                    fill = Color.FromArgb(255, 245, 246, 249);
                    border = Color.FromArgb(255, 232, 235, 242);
                    fg = Color.FromArgb(255, 168, 174, 186);
                }
                else if (_tone == ButtonTone.Primary)
                {
                    fill = _pressed ? Color.FromArgb(255, 14, 16, 22) : (_hover ? Color.FromArgb(255, 38, 42, 52) : AccentInk);
                    border = fill;
                    fg = Color.White;
                }
                else if (_tone == ButtonTone.AccentSoft)
                {
                    fill = _hover ? Color.FromArgb(255, 253, 238, 212) : AccentAmberSoft;
                    border = Color.FromArgb(255, 245, 206, 142);
                    fg = Color.FromArgb(255, 166, 86, 6);
                }
                else if (_tone == ButtonTone.DangerSoft)
                {
                    fill = _hover ? Color.FromArgb(255, 254, 226, 226) : Color.FromArgb(255, 254, 242, 242);
                    border = Color.FromArgb(255, 252, 165, 165);
                    fg = Color.FromArgb(255, 220, 38, 38);
                }
                else if (_tone == ButtonTone.Outline)
                {
                    fill = _pressed ? SurfaceSubtle : (_hover ? Color.FromArgb(255, 249, 250, 252) : Color.White);
                    border = _hover ? Color.FromArgb(255, 198, 204, 216) : CardBorder;
                    fg = InkPrimary;
                }
                else
                {
                    fill = _pressed ? Color.FromArgb(255, 224, 228, 236) : (_hover ? SurfaceHover : SurfaceSubtle);
                    border = _hover ? Color.FromArgb(255, 214, 219, 228) : Color.FromArgb(255, 236, 239, 245);
                    fg = InkPrimary;
                }

                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 1.5f, 8.5f * _dpi))
                using (SolidBrush b = new SolidBrush(fill))
                using (Pen pen = new Pen(border, 1f))
                {
                    g.FillPath(b, p);
                    g.DrawPath(pen, p);
                }

                DrawCrispText(
                    g, Text, Font,
                    new Rectangle(6, 0, Math.Max(4, Width - 12), Height),
                    fg, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
            }
        }

        private sealed class PersonalityRow : Control
        {
            private readonly float _dpi;
            private readonly string _title;
            private readonly string _badge;
            private readonly string _desc;
            private readonly bool _selected;
            private bool _hover;

            public PersonalityRow(float dpi, string title, string badge, string desc, bool selected)
            {
                _dpi = dpi;
                _title = title;
                _badge = badge;
                _desc = desc;
                _selected = selected;
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; Invalidate(); base.OnMouseLeave(e); }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                Color fill = _selected ? SurfaceSubtle : (_hover ? Color.FromArgb(255, 248, 249, 252) : CardBg);
                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(1f, 1f, Width - 2.5f, Height - 2.5f, 9f * _dpi))
                using (SolidBrush b = new SolidBrush(fill))
                {
                    g.FillPath(b, p);
                    if (_selected)
                    {
                        using (Pen pen = new Pen(AccentInk, 1.4f * _dpi)) g.DrawPath(pen, p);
                    }
                }

                float rOuter = 15f * _dpi;
                float ry = (Height - rOuter) * 0.5f;
                if (_selected)
                {
                    using (SolidBrush rb = new SolidBrush(AccentInk))
                        g.FillEllipse(rb, 13f * _dpi, ry, rOuter, rOuter);
                    float rIn = 5.5f * _dpi;
                    using (SolidBrush wb = new SolidBrush(Color.White))
                        g.FillEllipse(wb, 13f * _dpi + (rOuter - rIn) * 0.5f, ry + (rOuter - rIn) * 0.5f, rIn, rIn);
                }
                else
                {
                    using (Pen rp = new Pen(Color.FromArgb(255, 198, 204, 216), 1.5f * _dpi))
                        g.DrawEllipse(rp, 13f * _dpi, ry, rOuter, rOuter);
                }

                int t1x = (int)Math.Round(37f * _dpi);
                Size t1Sz = MeasureCrispText(g, _title, FBodyBold);
                DrawCrispText(
                    g, _title, FBodyBold,
                    new Rectangle(t1x, 0, t1Sz.Width + 4, Height),
                    InkPrimary, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);

                int descX = t1x + (int)Math.Round(128f * _dpi);
                if (!string.IsNullOrEmpty(_badge))
                {
                    Size bs = MeasureCrispText(g, _badge, FBadge);
                    int bw = bs.Width + (int)Math.Round(12f * _dpi);
                    int bh = (int)Math.Round(18f * _dpi);
                    int bx = t1x + t1Sz.Width + (int)Math.Round(7f * _dpi);
                    int by = (Height - bh) / 2;
                    using (GraphicsPath bp = CatIconGenerator.CreateRoundedRect(bx, by, bw, bh, bh * 0.5f))
                    using (SolidBrush bbg = new SolidBrush(AccentAmberSoft))
                    {
                        g.FillPath(bbg, bp);
                    }
                    DrawCrispText(
                        g, _badge, FBadge,
                        new Rectangle(bx, by, bw, bh),
                        AccentAmber, TextFormatFlags.HorizontalCenter | TextFormatFlags.VerticalCenter);
                    descX = Math.Max(descX, bx + bw + (int)Math.Round(10f * _dpi));
                }

                DrawCrispText(
                    g, _desc, FCaption,
                    new Rectangle(descX, 0, Math.Max(10, Width - descX - (int)Math.Round(14f * _dpi)), Height),
                    InkMuted, TextFormatFlags.Left | TextFormatFlags.VerticalCenter);
            }
        }

        private sealed class ModernToggle : Control
        {
            private bool _checked;
            public event Action<bool> Toggled;

            public ModernToggle(bool initial)
            {
                _checked = initial;
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
            }

            protected override void OnClick(EventArgs e)
            {
                _checked = !_checked;
                Invalidate();
                if (Toggled != null) Toggled(_checked);
                base.OnClick(e);
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                Color track = _checked ? AccentInk : Color.FromArgb(255, 214, 218, 228);
                using (GraphicsPath p = CatIconGenerator.CreateRoundedRect(0.5f, 0.5f, Width - 1.5f, Height - 1.5f, (Height - 1.5f) * 0.5f))
                using (SolidBrush b = new SolidBrush(track))
                    g.FillPath(b, p);

                float pad = Math.Max(2.5f, Height * 0.13f);
                float knob = Height - pad * 2f;
                float kx = _checked ? (Width - knob - pad) : pad;
                using (SolidBrush sh = new SolidBrush(Color.FromArgb(32, 0, 0, 0)))
                    g.FillEllipse(sh, kx, pad + 1f, knob, knob);
                using (SolidBrush kb = new SolidBrush(Color.White))
                    g.FillEllipse(kb, kx, pad, knob, knob);
            }
        }

        private sealed class ModernSlider : Control
        {
            private readonly float _dpi;
            private readonly float _min;
            private readonly float _max;
            private float _value;
            private bool _dragging;
            private bool _hover;

            public event Action<float> ValueChanged;
            public event Action<float> ValueCommitted;

            public float Value
            {
                get { return _value; }
                set
                {
                    float clamped = Math.Max(_min, Math.Min(_max, value));
                    if (Math.Abs(clamped - _value) > 0.001f)
                    {
                        _value = clamped;
                        Invalidate();
                    }
                }
            }

            public ModernSlider(float dpi, float min, float max, float initial)
            {
                _dpi = dpi;
                _min = min;
                _max = max;
                _value = Math.Max(min, Math.Min(max, initial));
                DoubleBuffered = true;
                Cursor = Native.SystemHandCursor;
            }

            private void UpdateFromMouse(int mx)
            {
                float pad = 10f * _dpi;
                float t = (mx - pad) / Math.Max(1f, Width - pad * 2f);
                if (t < 0f) t = 0f;
                if (t > 1f) t = 1f;
                float val = _min + t * (_max - _min);
                val = (float)Math.Round(val * 100f) / 100f;
                if (Math.Abs(val - _value) > 0.001f)
                {
                    _value = val;
                    Invalidate();
                    if (ValueChanged != null) ValueChanged(_value);
                }
            }

            protected override void OnMouseEnter(EventArgs e) { _hover = true; Invalidate(); base.OnMouseEnter(e); }
            protected override void OnMouseLeave(EventArgs e) { _hover = false; Invalidate(); base.OnMouseLeave(e); }

            protected override void OnMouseDown(MouseEventArgs e)
            {
                if (e.Button == MouseButtons.Left)
                {
                    _dragging = true;
                    Capture = true;
                    UpdateFromMouse(e.X);
                    Invalidate();
                }
                base.OnMouseDown(e);
            }

            protected override void OnMouseMove(MouseEventArgs e)
            {
                if (_dragging) UpdateFromMouse(e.X);
                base.OnMouseMove(e);
            }

            protected override void OnMouseUp(MouseEventArgs e)
            {
                if (_dragging)
                {
                    _dragging = false;
                    Capture = false;
                    Invalidate();
                    if (ValueCommitted != null) ValueCommitted(_value);
                }
                base.OnMouseUp(e);
            }

            protected override void OnPaint(PaintEventArgs e)
            {
                Graphics g = e.Graphics;
                g.SmoothingMode = SmoothingMode.HighQuality;
                g.Clear(CardBg);

                float pad = 10f * _dpi;
                float trackH = 4.5f * _dpi;
                float trackY = (Height - trackH) * 0.5f;
                float trackW = Width - pad * 2f;
                float t = (_value - _min) / Math.Max(0.0001f, _max - _min);
                float fillW = trackW * t;

                using (GraphicsPath bg = CatIconGenerator.CreateRoundedRect(pad, trackY, trackW, trackH, trackH * 0.5f))
                using (SolidBrush b = new SolidBrush(Color.FromArgb(255, 224, 228, 236)))
                    g.FillPath(b, bg);

                if (fillW > 2f)
                {
                    using (GraphicsPath fg = CatIconGenerator.CreateRoundedRect(pad, trackY, fillW, trackH, trackH * 0.5f))
                    using (SolidBrush b = new SolidBrush(AccentInk))
                        g.FillPath(b, fg);
                }

                float kx = pad + fillW;
                float kr = (_dragging || _hover) ? (8.5f * _dpi) : (7.6f * _dpi);
                if (_dragging)
                {
                    using (SolidBrush ring = new SolidBrush(Color.FromArgb(26, AccentInk)))
                        g.FillEllipse(ring, kx - kr - 4f * _dpi, Height * 0.5f - kr - 4f * _dpi, (kr + 4f * _dpi) * 2f, (kr + 4f * _dpi) * 2f);
                }
                using (SolidBrush sh = new SolidBrush(Color.FromArgb(36, 15, 23, 42)))
                    g.FillEllipse(sh, kx - kr, Height * 0.5f - kr + 1.5f * _dpi, kr * 2f, kr * 2f);
                using (SolidBrush kb = new SolidBrush(Color.White))
                using (Pen kp = new Pen(_dragging ? AccentInk : Color.FromArgb(255, 198, 204, 216), 1.6f * _dpi))
                {
                    g.FillEllipse(kb, kx - kr, Height * 0.5f - kr, kr * 2f, kr * 2f);
                    g.DrawEllipse(kp, kx - kr, Height * 0.5f - kr, kr * 2f, kr * 2f);
                }
            }
        }
    }
}
