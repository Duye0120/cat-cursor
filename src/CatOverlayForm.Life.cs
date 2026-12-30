using System;
using System.Drawing;
using System.Windows.Forms;

namespace CatCursorApp
{
    public partial class CatOverlayForm
    {
        // =====================================================================
        // Wave 4: Living Desktop Companionship
        // - Module 1: Corner Cardboard Cat Box (two-layer, drag/poke, dual huddle)
        // - Module 2: Screen Edge Peek-a-Boo (100% click-through 4-beat surprise)
        // - Module 3: 3-Minute Welcome Back + Gentle Slow Blink
        // =====================================================================

        // Host-shared settings & bed form
        private bool _catBoxEnabled = true;
        private float _catBoxXRatio = 0.80f;
        private CatBedSkin _catBedSkin = CatBedSkin.CloudCushion;
        private CatBedLayout _catBedLayout = CatBedLayout.Auto;
        private readonly System.Collections.Generic.HashSet<CatBedSkin> _unlockedBedSkins = new System.Collections.Generic.HashSet<CatBedSkin>();
        private CatBoxForm _catBoxForm;
        private ContextMenuStrip _catBedMenu;
        private ToolStripMenuItem _miCatBox;
        private bool _boxAttractPending = false;
        private float _boxAttractTimer = 0f;
        private float _boxAttractX = 0f;
        private float _boxAttractY = 0f;

        // Per-cat bed state (0=none, 1=approaching/hopping in, 2=inside bed, 3=cozy settling squeeze)
        private int _boxPhase = 0;
        private int _boxSlotIndex = 0;
        private bool _bedPinnedQuiet = false;
        private float _boxTimer = 0f;
        private float _boxCooldown = 28f;
        private float _boxOffsetX = 0f;
        private float _boxStartX = 0f, _boxStartY = 0f;
        private bool _boxHopStarted = false;
        private bool _boxTeaseExitCooldownInit = false;
        private float _boxPokeHappyTimer = 0f;
        private bool _boxPressPending = false;
        private int _boxPressStartX = 0, _boxPressStartY = 0;
        private int _boxLastTapTick = 0;

        // Host-shared Edge Peek-a-Boo cooldown (both cats share so it stays rare & charming)
        private float _peekabooCooldown = 60f;
        private bool _peekabooCooldownInitialized = false;

        // Per-cat Edge Peek-a-Boo state (0=none, 1=portal dive-in & vanish, 2=peeking, 3=caught/shrunk wait, 4=shy 2nd ear peek, 5=retract & bottom portal pop-out)
        private int _peekPhase = 0;
        private float _peekTimer = 0f;
        private float _peekDuration = 4.5f;
        private int _peekSide = -1; // -1 = left edge, +1 = right edge
        private float _peekY = 400f;
        private float _peekReturnX = 300f;
        private float _peekReturnY = 400f;
        private float _peekRotDeg = 0f;
        private float _peekStartX = 0f, _peekStartY = 0f;
        private bool _peekNeedsRetract = false;
        private float _peekRetractFromX = 0f;
        private bool _peekPortalPopStarted = false;
        private Rectangle _peekWorkArea = Rectangle.Empty;
        private const float PeekPortalDur = 0.38f;
        private const float PeekVanishPause = 0.10f;
        private const float PeekRetractDur = 0.20f;

        // Host-shared 3-minute Welcome Back state
        private float _globalIdleSeconds = 0f;
        private bool _awayPendingWelcome = false;
        private float _welcomeCooldown = 0f;

        // Per-cat Welcome Back state (0=none, 1=stretch wake, 2=trot to mouse safe dist, 3=sit + slow blink + heart)
        private int _welcomePhase = 0;
        private float _welcomeTimer = 0f;
        private float _welcomeTargetX = 0f, _welcomeTargetY = 0f;

        // Per-cat Gentle Slow Blink (~0.95s: 0.25s close -> 0.45s warm hold -> 0.25s open)
        private float _slowBlinkTimer = 0f;
        private float _slowBlinkNextCooldown = 20f;
        private bool _slowBlinkWithHeart = false;
        private const float SlowBlinkDuration = 0.95f;

        // =====================================================================
        // Wave 5: Autonomous Yarn Ball & Cozy Night-Lamp Mode
        // =====================================================================
        // Host-owned Yarn Ball state
        private YarnBallForm _yarnBallForm;
        private ToolStripMenuItem _miYarnBallToggle;
        private bool _yarnActive = false;
        private bool _yarnFadingOut = false;
        private float _yarnElapsed = 0f;
        private float _yarnFadeTimer = 0f;
        private float _yarnX = 0f, _yarnY = 0f;
        private float _yarnVx = 0f, _yarnVy = 0f;
        private float _yarnAngle = 0f;
        private float _yarnAngVel = 0f;
        private int _yarnColorVariant = 0;
        private float _yarnMouseKickCooldown = 0f;
        private Rectangle _yarnWorkArea = Rectangle.Empty;
        private int _pendingYarnCancel = 0;
        private readonly System.Collections.Generic.List<Native.RECT> _yarnRectCache = new System.Collections.Generic.List<Native.RECT>(32);

        // Per-cat Yarn Ball bat state
        private float _yarnBatCooldown = 0f;

        // Host-owned Cozy Night-Lamp state
        private string _nightGlowMode = "auto"; // "auto" | "on" | "off"
        private float _nightWarmth = 0f;
        private float _midnightEggTimer = 0f;
        private float _lastRenderedNightWarmth = 0f;

        private Rectangle GetPrimaryWorkAreaSafe()
        {
            try
            {
                Screen ps = Screen.PrimaryScreen;
                if (ps != null && !ps.WorkingArea.IsEmpty) return ps.WorkingArea;
            }
            catch { }
            return new Rectangle(0, 0, 1920, 1080);
        }

        private float RollBoxCooldown()
        {
            float baseCd;
            if (_personality == CatPersonality.Lazy) baseCd = RollRange(18f, 34f);
            else if (_personality == CatPersonality.Aloof) baseCd = RollRange(24f, 42f);
            else if (_personality == CatPersonality.Chaotic) baseCd = RollRange(30f, 52f);
            else baseCd = RollRange(22f, 45f);
            if (HostRoot._nightWarmth > 0.5f) baseCd *= 0.65f;
            return baseCd;
        }

        private float RollPeekabooCooldown(bool firstTime)
        {
            return firstTime ? RollRange(45f, 85f) : RollRange(90f, 150f);
        }

        private float RollSlowBlinkCooldown()
        {
            if (HostRoot._nightWarmth > 0.5f) return RollRange(10f, 19f);
            return RollRange(15f, 28f);
        }

        private void InitLifeTimers()
        {
            _boxCooldown = RollBoxCooldown();
            _slowBlinkNextCooldown = RollSlowBlinkCooldown();
            if (IsPrimary && !_peekabooCooldownInitialized)
            {
                _peekabooCooldown = RollPeekabooCooldown(true);
                _peekabooCooldownInitialized = true;
            }
        }

        private void TriggerSlowBlink(bool withHeart = false)
        {
            if (_slowBlinkTimer <= 0f)
            {
                _slowBlinkTimer = SlowBlinkDuration;
                _slowBlinkWithHeart = withHeart;
            }
            else if (withHeart)
            {
                _slowBlinkWithHeart = true;
            }
            _slowBlinkNextCooldown = RollSlowBlinkCooldown();
            _forceRender = true;
        }

        private void ApplySlowBlinkToPose(ref Pose3D pose)
        {
            if (_slowBlinkTimer <= 0f || _crushPhase != 0) return;
            float elapsed = SlowBlinkDuration - _slowBlinkTimer;
            float closeAmt;
            if (elapsed < 0.25f)
            {
                float t = elapsed / 0.25f;
                closeAmt = t * t * (3f - 2f * t);
            }
            else if (elapsed < 0.70f)
            {
                closeAmt = 1f;
            }
            else
            {
                float t = Math.Max(0f, Math.Min(1f, (elapsed - 0.70f) / 0.25f));
                closeAmt = 1f - t * t * (3f - 2f * t);
            }
            pose.EyeOpen = Math.Min(pose.EyeOpen, 1f - closeAmt);
            pose.EyeHappy = Math.Max(pose.EyeHappy, closeAmt * 0.38f);
            if (_slowBlinkWithHeart && closeAmt > 0.2f)
            {
                float h = (float)Math.Sin((elapsed / SlowBlinkDuration) * Math.PI) * 0.42f;
                pose.FxHearts = Math.Max(pose.FxHearts, h);
            }
        }

        private void ApplyBoxPokeHappyToPose(ref Pose3D pose, bool includeHeadLift)
        {
            if (_boxPhase != 2 || _boxPokeHappyTimer <= 0f || _crushPhase != 0) return;
            float u = Clamp(1f - (_boxPokeHappyTimer / 0.85f), 0f, 1f);
            float pop = (float)Math.Sin(u * Math.PI);
            if (includeHeadLift)
            {
                pose.HeadY += pop * 4.5f;
                pose.EarLPitch += pop * 0.22f;
                pose.EarRPitch += pop * 0.22f;
            }
            pose.EyeHappy = Math.Max(pose.EyeHappy, 0.9f);
            pose.FxHearts = Math.Max(pose.FxHearts, 0.45f * pop);
        }

        // =====================================================================
        // Module 1: Cozy Cat Bed Coordinator, Dual Slots & Quick Toybox Menu
        // =====================================================================
        private void EnsureCatBoxCreated()
        {
            if (!IsPrimary || _catBoxForm != null) return;
            _catBoxForm = new CatBoxForm();
            _catBoxForm.SetAppearance(_catBedSkin, ResolveBedIsDouble());
            _catBoxForm.BoxDragged = OnCatBoxDragged;
            _catBoxForm.BoxDragFinished = OnCatBoxDragFinished;
            _catBoxForm.BoxClicked = OnCatBoxClicked;
            _catBoxForm.BoxDoubleClicked = WakeAllCatsFromBed;
            _catBoxForm.BoxRightClicked = OnCatBoxRightClicked;
        }

        private void EnsureCatBoxShown()
        {
            if (!IsPrimary || !_catBoxEnabled || _paused || _hiddenForFullscreen) return;
            EnsureCatBoxCreated();
            Rectangle wa = GetPrimaryWorkAreaSafe();
            _catBoxForm.SetAppearance(_catBedSkin, ResolveBedIsDouble());
            _catBoxForm.SetOccupiedCount(GetBedOccupiedCount());
            _catBoxForm.SetClickThrough(_treatActive || _laserActive || _yarnActive || _fishTugActive || _fullClickThrough);
            _catBoxForm.AdvanceAndSync(0f, wa, _catBoxXRatio, _scale, true, _nightWarmth);
            SyncCatBoxZOrder();
        }

        internal int GetBedMaxSlots()
        {
            return ResolveBedIsDouble() ? 2 : 1;
        }

        internal int GetBedOccupiedMask(CatOverlayForm exclude)
        {
            CatOverlayForm root = HostRoot;
            int mask = 0;
            if (root != exclude && (root._boxPhase == 2 || root._boxPhase == 3))
                mask |= (1 << (root._boxSlotIndex == 1 ? 1 : 0));
            CatOverlayForm p = root._partnerCat;
            if (p != null && !p.IsDisposed && p.Visible && p != exclude && (p._boxPhase == 2 || p._boxPhase == 3))
                mask |= (1 << (p._boxSlotIndex == 1 ? 1 : 0));
            return mask;
        }

        internal int GetBedOccupiedCount()
        {
            CatOverlayForm root = HostRoot;
            int c = 0;
            if (root._boxPhase == 2 || root._boxPhase == 3) c++;
            CatOverlayForm p = root._partnerCat;
            if (p != null && !p.IsDisposed && p.Visible && (p._boxPhase == 2 || p._boxPhase == 3)) c++;
            return c;
        }

        internal bool TryFindFreeBedSlot(CatOverlayForm exclude, out int slot)
        {
            int maxSlots = GetBedMaxSlots();
            int occ = GetBedOccupiedMask(exclude);
            for (int i = 0; i < maxSlots; i++)
            {
                if ((occ & (1 << i)) == 0) { slot = i; return true; }
            }
            slot = -1;
            return false;
        }

        internal void GetBedSlotSeat(int slotIndex, Rectangle wa, out float seatX, out float seatY)
        {
            CatOverlayForm root = HostRoot;
            bool isDouble = root.ResolveBedIsDouble();
            int slot = (isDouble && slotIndex == 1) ? 1 : 0;
            CatBoxForm.GetSlotSeat(slot, wa, root._catBoxXRatio, _scale, root._catBedSkin, isDouble, out seatX, out seatY);
        }

        internal bool IsCursorOnBoxedCatHead(Native.POINT cur)
        {
            if (_boxPhase != 2) return false;
            Rectangle wa = GetPrimaryWorkAreaSafe();
            float guardY = CatBoxForm.GetBaseDragGuardY(wa, HostRoot._catBoxXRatio, _scale);
            // Keep lower base drag handle strip 100% exclusive to dragging the cat bed!
            if (cur.y > guardY) return false;
            // Calibrated to WindowPeek loaf posture (HeadY ≈ 34.3 * 0.95 -> screen ~ _catY + 10*scale; ears ~ _catY - 14*scale)
            float hx = _catX;
            float hy = _catY + 6f * _scale;
            float dx = cur.x - hx;
            float dy = cur.y - hy;
            float r = 30f * _scale;
            return (dx * dx + dy * dy) <= (r * r);
        }

        internal bool TryProbeBedMagnetDrop(float catX, float catY, CatOverlayForm cat, Rectangle wa, out int targetSlot, out float seatX, out float seatY)
        {
            targetSlot = -1;
            seatX = 0f;
            seatY = 0f;
            CatOverlayForm root = HostRoot;
            if (!root._catBoxEnabled || root._paused || root._hiddenForFullscreen) return false;
            if (root._treatActive || root._laserActive || root._yarnActive || root._fishTugActive) return false;

            // Cat Bed always lives on the primary monitor working area; never probe against secondary-monitor rects
            Rectangle primaryWa = root.GetPrimaryWorkAreaSafe();
            bool isDouble = root.ResolveBedIsDouble();
            float bx, by;
            CatBoxForm.ComputeBoxGeometry(primaryWa, root._catBoxXRatio, _scale, out bx, out by);
            float bedW = CatBoxForm.GetBedWidth(root._catBedSkin, isDouble, _scale);
            float bedH = CatBoxForm.GetBedBodyHeight(root._catBedSkin, isDouble, _scale);

            if (Math.Abs(catX - bx) > bedW * 0.65f) return false;
            if (catY < (by - bedH) - 64f * _scale || catY > by + 24f * _scale) return false;

            int occ = root.GetBedOccupiedMask(cat);
            int slot = CatBoxForm.PickDropSlot(catX, catY, primaryWa, root._catBoxXRatio, _scale, root._catBedSkin, isDouble, occ);
            if (slot < 0) return false;

            targetSlot = slot;
            CatBoxForm.GetSlotSeat(slot, primaryWa, root._catBoxXRatio, _scale, root._catBedSkin, isDouble, out seatX, out seatY);
            return true;
        }

        internal void PlaceCatIntoBedQuiet(int slot, Rectangle wa)
        {
            CatOverlayForm root = HostRoot;
            Rectangle primaryWa = root.GetPrimaryWorkAreaSafe();
            bool isDouble = root.ResolveBedIsDouble();
            int safeSlot = (isDouble && slot == 1) ? 1 : 0;
            float sx, sy;
            CatBoxForm.GetSlotSeat(safeSlot, primaryWa, root._catBoxXRatio, _scale, root._catBedSkin, isDouble, out sx, out sy);

            _boxPhase = 2;
            _boxSlotIndex = safeSlot;
            _bedPinnedQuiet = true;
            _boxTimer = 0f;
            _boxOffsetX = sx - (primaryWa.Left + primaryWa.Width * root._catBoxXRatio);
            _boxPokeHappyTimer = 0f;
            _boxPressPending = false;
            _carryPhase = 0;
            _carrySnapActive = false;
            _carrySnapHwnd = IntPtr.Zero;
            _carrySnapSettling = false;
            _scruffPending = false;
            _pressOwnedByCat = false;
            _carrySwing = 0f;
            _carrySwingVel = 0f;
            _catVx = 0f;
            _catVy = 0f;
            _pouncePhase = 0;
            _pounceArcLift = 0f;
            _windowAnchor.Detach();
            _selfPlayMode = false;
            _shooPhase = 0;
            _perchPhase = 0;
            _perchTravelMode = 0;
            _overrideDuration = 0f;
            _catX = sx;
            _catY = sy;
            _landSquash = 0.28f;
            _targetYawDeg = isDouble ? (safeSlot == 0 ? 12f : -12f) : 0f;
            _state = CatState.WindowPeek;
            _stateTime = 5.0f;
            _forceRender = true;

            SetClickThrough(true);
            SafeReleaseOwnCapture();

            if (root._catBoxForm != null && !root._catBoxForm.IsDisposed)
            {
                root._catBoxForm.SetMagnetHighlight(false);
                root._catBoxForm.SetOccupiedCount(root.GetBedOccupiedCount());
                root._catBoxForm.TriggerWobble(0.75f, 0.42f);
            }
            root.DiscoverEgg("CatBoxPlay");
            root.SyncCatBoxZOrder();
        }

        internal void ReseatCatsInBed()
        {
            if (!IsPrimary) { _host.ReseatCatsInBed(); return; }
            Rectangle wa = GetPrimaryWorkAreaSafe();
            bool isDouble = ResolveBedIsDouble();
            float bx, by;
            CatBoxForm.ComputeBoxGeometry(wa, _catBoxXRatio, _scale, out bx, out by);

            if (_boxPhase == 2 || _boxPhase == 3)
            {
                if (!isDouble) _boxSlotIndex = 0;
                float sx, sy;
                CatBoxForm.GetSlotSeat(_boxSlotIndex, wa, _catBoxXRatio, _scale, _catBedSkin, isDouble, out sx, out sy);
                _boxOffsetX = sx - bx;
                _catX = sx;
                _catY = sy;
                _forceRender = true;
            }
            if (_partnerCat != null && !_partnerCat.IsDisposed && (_partnerCat._boxPhase == 2 || _partnerCat._boxPhase == 3))
            {
                if (!isDouble) _partnerCat._boxSlotIndex = 0;
                float psx, psy;
                CatBoxForm.GetSlotSeat(_partnerCat._boxSlotIndex, wa, _catBoxXRatio, _partnerCat._scale, _catBedSkin, isDouble, out psx, out psy);
                _partnerCat._boxOffsetX = psx - bx;
                _partnerCat._catX = psx;
                _partnerCat._catY = psy;
                _partnerCat._forceRender = true;
            }
            if (_catBoxForm != null && !_catBoxForm.IsDisposed)
            {
                _catBoxForm.SetOccupiedCount(GetBedOccupiedCount());
            }
        }

        internal void EnforceBedCapacity()
        {
            if (!IsPrimary) { _host.EnforceBedCapacity(); return; }
            if (!_catBoxEnabled || _paused || _hiddenForFullscreen)
            {
                ExitCatBox(true);
                if (_partnerCat != null && !_partnerCat.IsDisposed) _partnerCat.ExitCatBox(true);
                return;
            }

            bool isDouble = ResolveBedIsDouble();
            bool pIn = (_boxPhase == 2 || _boxPhase == 3);
            bool sIn = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.Visible && (_partnerCat._boxPhase == 2 || _partnerCat._boxPhase == 3));

            if (!isDouble && pIn && sIn)
            {
                // Downgrading Double -> Single: keep slot 0 cat safely inside and hop slot 1 cat gently to the floor!
                if (_boxSlotIndex == 1 && _partnerCat._boxSlotIndex == 0)
                {
                    ExitCatBox(true);
                }
                else
                {
                    _partnerCat.ExitCatBox(true);
                    _boxSlotIndex = 0;
                }
            }
            ReseatCatsInBed();
            SyncCatBoxZOrder();
        }

        internal void WakeAllCatsFromBed()
        {
            if (!IsPrimary) { _host.WakeAllCatsFromBed(); return; }
            bool woke = false;
            if (_boxPhase != 0) { ExitCatBox(true); woke = true; }
            if (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat._boxPhase != 0)
            {
                _partnerCat.ExitCatBox(true);
                woke = true;
            }
            if (woke)
            {
                if (_catBoxForm != null && !_catBoxForm.IsDisposed)
                    _catBoxForm.TriggerWobble(0.7f, 0.36f);
                if (_soundEnabled) CatSound.PlayMeow(0.45f, GetActiveMeowWav());
            }
        }

        private void OnCatBoxRightClicked(int screenX, int screenY)
        {
            if (!IsPrimary || IsDisposed || !IsHandleCreated) return;
            try
            {
                BeginInvoke((MethodInvoker)delegate { ShowCatBedMenu(screenX, screenY); });
            }
            catch { }
        }

        internal void ShowCatBedMenu(int screenX, int screenY)
        {
            if (!IsPrimary) { _host.ShowCatBedMenu(screenX, screenY); return; }
            if (IsDisposed || _paused || _hiddenForFullscreen) return;

            if (_catBedMenu != null)
            {
                _catBedMenu.Close();
                _catBedMenu.Dispose();
                _catBedMenu = null;
            }

            ContextMenuStrip menu = new ContextMenuStrip();

            ToolStripMenuItem miTreat = new ToolStripMenuItem(GetFeedTreatLabel(), null, delegate
            {
                ToggleTreatStick();
            });
            miTreat.Font = ModernTrayMenu.BoldFont;
            miTreat.Enabled = _treatActive || (_fishTreats >= TreatStickCost && !_paused && !_hiddenForFullscreen);
            menu.Items.Add(miTreat);

            ToolStripMenuItem miYarn = new ToolStripMenuItem(GetYarnBallLabel(), null, delegate
            {
                ToggleYarnBall();
            });
            miYarn.Enabled = (_yarnActive && !_yarnFadingOut) || (!_paused && !_hiddenForFullscreen);
            menu.Items.Add(miYarn);

            ToolStripMenuItem miLaser = new ToolStripMenuItem(GetLaserLabel(), null, delegate
            {
                ToggleLaserPointer();
            });
            miLaser.Enabled = _laserActive || (!_paused && !_hiddenForFullscreen);
            menu.Items.Add(miLaser);

            ToolStripMenuItem miFishTug = new ToolStripMenuItem(GetFishTugLabel(), null, delegate
            {
                ToggleFishTug();
            });
            miFishTug.Enabled = _fishTugActive || (!_paused && !_hiddenForFullscreen);
            menu.Items.Add(miFishTug);

            ToolStripMenuItem miSpider = new ToolStripMenuItem(T("🕷️ 爬墙翻正", "🕷️ Spider Wall Climb"), null, delegate
            {
                TriggerSpiderRightingFromUi(null);
            });
            miSpider.Enabled = !_paused && !_hiddenForFullscreen && !IsSpiderRightingActive;
            menu.Items.Add(miSpider);

            ToolStripMenuItem miWeather = BuildWeatherSubMenu();
            menu.Items.Add(miWeather);

            menu.Items.Add(new ToolStripSeparator());

            ToolStripMenuItem miSkins = new ToolStripMenuItem(T("🎨 切换猫窝皮肤", "🎨 Switch Cat Bed Skin"));
            for (int i = 0; i < AllBedSkins.Length; i++)
            {
                CatBedSkin sk = AllBedSkins[i];
                bool unlocked = IsBedSkinUnlocked(sk);
                int price = GetBedSkinPrice(sk);
                string label = GetBedSkinDisplayName(sk, _isChinese);
                if (!unlocked)
                {
                    label += "  🔒 " + price + "🐟";
                }
                ToolStripMenuItem item = new ToolStripMenuItem(label, null, delegate
                {
                    if (IsBedSkinUnlocked(sk) || TryUnlockBedSkin(sk))
                    {
                        SetCatBedSkinFromUi(sk);
                        NotifySettingsForm();
                    }
                });
                item.Checked = (sk == _catBedSkin);
                item.Enabled = unlocked || (_fishTreats >= price);
                miSkins.DropDownItems.Add(item);
            }
            menu.Items.Add(miSkins);

            ToolStripMenuItem miLayout = new ToolStripMenuItem(T("🏠 猫窝房型", "🏠 Bed Room Layout"));
            CatBedLayout[] layouts = new CatBedLayout[] { CatBedLayout.Auto, CatBedLayout.Single, CatBedLayout.Double };
            for (int i = 0; i < layouts.Length; i++)
            {
                CatBedLayout ly = layouts[i];
                ToolStripMenuItem item = new ToolStripMenuItem(GetBedLayoutLabel(ly, _isChinese), null, delegate
                {
                    SetCatBedLayoutFromUi(ly);
                    NotifySettingsForm();
                });
                item.Checked = (ly == _catBedLayout);
                miLayout.DropDownItems.Add(item);
            }
            menu.Items.Add(miLayout);

            menu.Items.Add(new ToolStripSeparator());

            bool glassPlaying = IsScreenGlassPlaying();
            ToolStripMenuItem miGlass = new ToolStripMenuItem(GetScreenGlassLabel(), null, delegate
            {
                if (IsScreenGlassPlaying()) CancelScreenGlass();
                else TriggerScreenGlassFromUi(null);
            });
            miGlass.Checked = glassPlaying;
            miGlass.Enabled = glassPlaying || (!_paused && !_hiddenForFullscreen);
            menu.Items.Add(miGlass);

            if (GetBedOccupiedCount() > 0)
            {
                menu.Items.Add(new ToolStripMenuItem(T("🐾 叫猫出窝", "🐾 Wake Cats from Bed"), null, delegate
                {
                    WakeAllCatsFromBed();
                }));
            }

            menu.Items.Add(new ToolStripMenuItem(T("🙈 隐藏猫窝", "🙈 Hide Cat Bed"), null, delegate
            {
                SetCatBoxEnabledFromUi(false);
                NotifySettingsForm();
            }));

            ModernTrayMenu.Apply(menu);
            _catBedMenu = menu;
            menu.Show(new Point(screenX, screenY));
        }

        private void OnCatBoxDragged(float newRatio)
        {
            if (!IsPrimary) return;
            _catBoxXRatio = Clamp(newRatio, 0.04f, 0.96f);
            Rectangle wa = GetPrimaryWorkAreaSafe();
            ReseatCatsInBed();
            if (_catBoxForm != null && !_catBoxForm.IsDisposed)
            {
                _catBoxForm.AdvanceAndSync(0f, wa, _catBoxXRatio, _scale, _catBoxEnabled && !_paused && !_hiddenForFullscreen, _nightWarmth);
            }
        }

        private void OnCatBoxDragFinished(float newRatio)
        {
            if (!IsPrimary) return;
            _catBoxXRatio = Clamp(newRatio, 0.04f, 0.96f);
            ReseatCatsInBed();
            SaveSettings();
            SyncCatBoxZOrder();
        }

        private void OnCatBoxClicked(int screenX, int screenY)
        {
            if (!IsPrimary || !_catBoxEnabled || _paused || _hiddenForFullscreen || _treatActive || _laserActive || _yarnActive || _fishTugActive) return;
            EnsureCatBoxCreated();
            Rectangle wa = GetPrimaryWorkAreaSafe();

            bool pIn = (_boxPhase == 2 || _boxPhase == 3);
            bool sIn = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.Visible && (_partnerCat._boxPhase == 2 || _partnerCat._boxPhase == 3));
            if (pIn || sIn)
            {
                bool darkPaw = (sIn && !pIn) ? (_partnerCat._skin == CatSkin.DarkTabby) : (_skin == CatSkin.DarkTabby);
                bool upperPerch = false;
                if (_catBedSkin == CatBedSkin.CatTree)
                {
                    if (!ResolveBedIsDouble())
                    {
                        upperPerch = true;
                    }
                    else
                    {
                        bool has0 = (pIn && _boxSlotIndex == 0) || (sIn && _partnerCat._boxSlotIndex == 0);
                        bool has1 = (pIn && _boxSlotIndex == 1) || (sIn && _partnerCat._boxSlotIndex == 1);
                        if (has0 && !has1) upperPerch = true;
                        else if (has1 && !has0) upperPerch = false;
                        else
                        {
                            float bx, by;
                            CatBoxForm.ComputeBoxGeometry(wa, _catBoxXRatio, _scale, out bx, out by);
                            upperPerch = (screenY <= by - 86f * _scale);
                        }
                    }
                }
                _catBoxForm.TriggerWobble(1.0f, 0.45f);
                _catBoxForm.TriggerPawSwipe(screenX, screenY, wa, darkPaw, upperPerch);
                if (pIn)
                {
                    _boxPokeHappyTimer = 0.85f;
                    _boxTimer = 0f;
                    _forceRender = true;
                    if (_soundEnabled)
                    {
                        if (_rng.NextDouble() < 0.5) CatSound.PlayPurr();
                        else CatSound.PlayMeow(0.45f, GetActiveMeowWav());
                    }
                }
                if (sIn)
                {
                    _partnerCat._boxPokeHappyTimer = 0.85f;
                    _partnerCat._boxTimer = 0f;
                    _partnerCat._forceRender = true;
                    if (!pIn && _soundEnabled) CatSound.PlayPurr();
                }
                DiscoverEgg("CatBoxPlay");
            }
            else
            {
                // Empty bed poke: gentle double-shake & attract any nearby idle ground cat (< 420 * _scale)
                _catBoxForm.TriggerWobble(0.75f, 0.52f);
                float bx, by;
                CatBoxForm.ComputeBoxGeometry(wa, _catBoxXRatio, _scale, out bx, out by);
                _boxAttractPending = true;
                _boxAttractTimer = 6.0f;
                _boxAttractX = bx;
                _boxAttractY = by;
            }
        }

        internal void SyncCatBoxZOrder()
        {
            if (!IsPrimary) return;

            uint flags = Native.SWP_NOMOVE | Native.SWP_NOSIZE | Native.SWP_NOACTIVATE;
            bool boxVisible = _catBoxForm != null && !_catBoxForm.IsDisposed && _catBoxForm.Visible && _catBoxForm.IsHandleCreated
                && _catBoxForm.FrontForm != null && !_catBoxForm.FrontForm.IsDisposed && _catBoxForm.FrontForm.IsHandleCreated;

            // Strict layering: [backForm -> boxCats -> frontForm -> freeCats (respecting _topCat)] -> yarnBall -> treatForm / laserDotForm
            if (boxVisible)
            {
                CatBoxFrontForm front = _catBoxForm.FrontForm;
                bool pVisible = !IsDisposed && Visible && IsHandleCreated;
                bool sVisible = (_partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.Visible && _partnerCat.IsHandleCreated);
                bool pBoxed = pVisible && (_boxPhase == 2 || _boxPhase == 3);
                bool sBoxed = sVisible && (_partnerCat._boxPhase == 2 || _partnerCat._boxPhase == 3);
                bool pUpperTree = pBoxed && (_catBedSkin == CatBedSkin.CatTree) && (_boxSlotIndex == 0);
                bool sUpperTree = sBoxed && (_catBedSkin == CatBedSkin.CatTree) && (_partnerCat._boxSlotIndex == 0);
                bool pBehindFront = pBoxed && !pUpperTree;
                bool sBehindFront = sBoxed && !sUpperTree;

                Native.SetWindowPos(_catBoxForm.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                if (pBehindFront && sBehindFront)
                {
                    if (_topCat == _partnerCat)
                    {
                        Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                        Native.SetWindowPos(_partnerCat.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                    }
                    else
                    {
                        Native.SetWindowPos(_partnerCat.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                        Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                    }
                }
                else if (pBehindFront)
                {
                    Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                }
                else if (sBehindFront)
                {
                    Native.SetWindowPos(_partnerCat.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                }

                Native.SetWindowPos(front.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);

                // CatTree 2F lookout platform sits completely above frontForm (never occluded!)
                if (pUpperTree && sUpperTree)
                {
                    if (_topCat == _partnerCat)
                    {
                        Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                        Native.SetWindowPos(_partnerCat.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                    }
                    else
                    {
                        Native.SetWindowPos(_partnerCat.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                        Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                    }
                }
                else if (pUpperTree)
                {
                    Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                }
                else if (sUpperTree)
                {
                    Native.SetWindowPos(_partnerCat.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                }

                bool pFree = pVisible && !pBoxed;
                bool sFree = sVisible && !sBoxed;
                if (pFree && sFree)
                {
                    if (_topCat == _partnerCat)
                    {
                        Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                        Native.SetWindowPos(_partnerCat.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                    }
                    else
                    {
                        Native.SetWindowPos(_partnerCat.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                        Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                    }
                }
                else if (pFree)
                {
                    Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                }
                else if (sFree)
                {
                    Native.SetWindowPos(_partnerCat.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
                }
            }

            // Always keep active toys above cats regardless of whether the cat box is visible
            if (_yarnBallForm != null && !_yarnBallForm.IsDisposed && _yarnBallForm.Visible && _yarnBallForm.IsHandleCreated)
                Native.SetWindowPos(_yarnBallForm.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
            if (_fishTugForm != null && !_fishTugForm.IsDisposed && _fishTugForm.Visible && _fishTugForm.IsHandleCreated)
                Native.SetWindowPos(_fishTugForm.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
            if (_treatStickForm != null && !_treatStickForm.IsDisposed && _treatStickForm.Visible && _treatStickForm.IsHandleCreated)
                Native.SetWindowPos(_treatStickForm.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
            if (_laserDotForm != null && !_laserDotForm.IsDisposed && _laserDotForm.Visible && _laserDotForm.IsHandleCreated)
                Native.SetWindowPos(_laserDotForm.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0, flags);
            if (_weatherOverlayForm != null && !_weatherOverlayForm.IsDisposed && _weatherOverlayForm.Visible && _weatherOverlayForm.IsHandleCreated)
            {
                IntPtr insertAfter = (!IsDisposed && IsHandleCreated) ? Handle : Native.HWND_TOPMOST;
                Native.SetWindowPos(_weatherOverlayForm.Handle, insertAfter, 0, 0, 0, 0, flags);
            }
        }

        private void UpdateCatBoxCoordinator(float dt, Native.POINT cur, bool partnerActive, CatOverlayForm partner)
        {
            if (!IsPrimary) return;
            bool shouldShow = _catBoxEnabled && !_paused && !_hiddenForFullscreen;
            if (!shouldShow)
            {
                _boxAttractPending = false;
                if (_catBoxForm != null && !_catBoxForm.IsDisposed) _catBoxForm.HideBoth();
                return;
            }

            EnsureCatBoxCreated();
            _catBoxForm.SetAppearance(_catBedSkin, ResolveBedIsDouble());
            _catBoxForm.SetOccupiedCount(GetBedOccupiedCount());
            _catBoxForm.SetClickThrough(_treatActive || _laserActive || _yarnActive || _fishTugActive || _fullClickThrough);
            Rectangle wa = GetPrimaryWorkAreaSafe();
            _catBoxForm.AdvanceAndSync(dt, wa, _catBoxXRatio, _scale, true, _nightWarmth);

            if (_boxAttractPending)
            {
                _boxAttractTimer -= dt;
                if (_boxAttractTimer <= 0f)
                {
                    _boxAttractPending = false;
                }
                else
                {
                    float bx, by;
                    CatBoxForm.ComputeBoxGeometry(wa, _catBoxXRatio, _scale, out bx, out by);
                    float maxDist = 420f * _scale;
                    CatOverlayForm candidate = null;
                    float bestD = maxDist;
                    if (CanEnterCatBox(this, wa) && _boxPhase == 0)
                    {
                        float d = (float)Math.Sqrt((_catX - bx) * (_catX - bx) + (_catY - (by - 32f * _scale)) * (_catY - (by - 32f * _scale)));
                        if (d < bestD) { bestD = d; candidate = this; }
                    }
                    if (partnerActive && CanEnterCatBox(partner, wa) && partner._boxPhase == 0)
                    {
                        float d = (float)Math.Sqrt((partner._catX - bx) * (partner._catX - bx) + (partner._catY - (by - 32f * _scale)) * (partner._catY - (by - 32f * _scale)));
                        if (d < bestD) { bestD = d; candidate = partner; }
                    }
                    if (candidate != null)
                    {
                        _boxAttractPending = false;
                        candidate.BeginEnterCatBox(wa);
                    }
                }
            }
        }

        private bool CanEnterCatBox(CatOverlayForm cat, Rectangle boxWorkArea)
        {
            if (cat == null || cat.IsDisposed || !cat.Visible) return false;
            if (!HostRoot._catBoxEnabled || HostRoot._paused || HostRoot._hiddenForFullscreen) return false;
            if (HostRoot._treatActive || HostRoot._treatPopFading || HostRoot._laserActive || HostRoot._yarnActive || HostRoot._fishTugActive || HostRoot._socialSkitKind != 0) return false;
            if (HostRoot.IsScreenGlassActive || cat._screenGlassActive || cat._spiderActive) return false;
            if (cat._boxPhase != 0 || cat._peekPhase != 0 || cat._welcomePhase != 0) return false;
            if (cat._carryPhase != 0 || cat._crushPhase != 0 || cat._flingPhase != 0 || cat._shooPhase != 0) return false;
            if (cat._selfPlayMode || cat._perchPhase != 0 || cat._perchTravelMode != 0 || cat._pouncePhase != 0 || cat._carrySnapSettling) return false;
            if (cat._state == CatState.Typing || cat._state == CatState.SpinAndFall || cat._state == CatState.Roll || cat._state == CatState.Purr || cat._state == CatState.Meow) return false;
            if (cat._overrideDuration > 0f || cat._imeAvoidActive) return false;
            // Ensure a bed slot is available for the active room layout
            int freeSlot;
            if (!HostRoot.TryFindFreeBedSlot(cat, out freeSlot)) return false;
            CatOverlayForm p = HostRoot._partnerCat;
            if (cat._boxPhase == 0 && (HostRoot._boxPhase == 3 || (p != null && !p.IsDisposed && p._boxPhase == 3))) return false;
            return true;
        }

        private void BeginEnterCatBox(Rectangle wa)
        {
            int targetSlot;
            if (!HostRoot.TryFindFreeBedSlot(this, out targetSlot)) return;
            _boxSlotIndex = targetSlot;
            _bedPinnedQuiet = false;
            _boxPhase = 1;
            _boxTimer = 0f;
            _boxHopStarted = false;
            _boxStartX = _catX;
            _boxStartY = _catY;
            _pounceArcLift = 0f;
            _isChasing = false;
            _settlingCircle = false;
            _state = CatState.Walk;
            _stateTime = 0f;
            _forceRender = true;
        }

        internal void ExitCatBox(bool hopForward)
        {
            if (_boxPhase == 0) return;
            Rectangle wa = GetPrimaryWorkAreaSafe();
            float bx, by;
            CatBoxForm.ComputeBoxGeometry(wa, HostRoot._catBoxXRatio, _scale, out bx, out by);
            bool wasInside = (_boxPhase == 2 || _boxPhase == 3);
            _boxPhase = 0;
            _boxSlotIndex = 0;
            _bedPinnedQuiet = false;
            _boxPressPending = false;
            _boxTimer = 0f;
            _boxOffsetX = 0f;
            _boxPokeHappyTimer = 0f;
            _boxCooldown = RollBoxCooldown();
            _pounceArcLift = 0f;
            if (wasInside)
            {
                if (hopForward)
                {
                    float side = (_catX <= bx) ? -1f : 1f;
                    _catX = Clamp(bx + side * (CatBoxForm.GetBedWidth(HostRoot._catBedSkin, HostRoot.ResolveBedIsDouble(), _scale) * 0.52f + 22f * _scale), wa.Left + 38f * _scale, wa.Right - 38f * _scale);
                    _catY = Clamp(by - 40f * _scale, wa.Top + 42f * _scale, wa.Bottom - 36f * _scale);
                    _landSquash = 0.25f;
                }
                else
                {
                    _catY = Math.Min(_catY, wa.Bottom - 36f * _scale);
                }
                if (HostRoot._catBoxForm != null && !HostRoot._catBoxForm.IsDisposed)
                {
                    HostRoot._catBoxForm.SetOccupiedCount(HostRoot.GetBedOccupiedCount());
                }
                HostRoot.SyncCatBoxZOrder();
            }
            _forceRender = true;
        }

        // Returns true when CatBed owns the cat's position/state this frame.
        private bool StepCatBox(float dt, Native.POINT cur, float moveDelta, CatOverlayForm sibling, Rectangle primaryWa)
        {
            if (!HostRoot._catBoxEnabled || HostRoot._paused || HostRoot._hiddenForFullscreen
                || HostRoot._treatActive || HostRoot._laserActive || HostRoot._yarnActive || HostRoot._fishTugActive)
            {
                if (_boxPhase != 0) ExitCatBox(true);
                return false;
            }

            if (_boxPokeHappyTimer > 0f) _boxPokeHappyTimer = Math.Max(0f, _boxPokeHappyTimer - dt);

            float bx, by;
            CatBoxForm.ComputeBoxGeometry(primaryWa, HostRoot._catBoxXRatio, _scale, out bx, out by);
            bool isDouble = HostRoot.ResolveBedIsDouble();
            float seatX, seatY;
            GetBedSlotSeat(_boxSlotIndex, primaryWa, out seatX, out seatY);

            if (_boxPhase == 0)
            {
                if (_boxCooldown > 0f) _boxCooldown -= dt;
                if (_boxCooldown <= 0f && CanEnterCatBox(this, primaryWa)
                    && (_state == CatState.Idle || _state == CatState.Sit || _state == CatState.LieDown)
                    && _idleSeconds > 3.5f)
                {
                    float d = (float)Math.Sqrt((_catX - bx) * (_catX - bx) + (_catY - seatY) * (_catY - seatY));
                    if (d < 680f * _scale)
                    {
                        BeginEnterCatBox(primaryWa);
                    }
                    else
                    {
                        _boxCooldown = RollBoxCooldown();
                    }
                }
                return false;
            }

            if (_boxPhase == 1)
            {
                // Make sure our reserved slot wasn't taken while walking over
                int occOther = HostRoot.GetBedOccupiedMask(this);
                int maxSlots = HostRoot.GetBedMaxSlots();
                if (_boxSlotIndex >= maxSlots || (occOther & (1 << _boxSlotIndex)) != 0)
                {
                    int alt;
                    if (HostRoot.TryFindFreeBedSlot(this, out alt))
                    {
                        _boxSlotIndex = alt;
                        GetBedSlotSeat(_boxSlotIndex, primaryWa, out seatX, out seatY);
                    }
                    else
                    {
                        ExitCatBox(false);
                        return false;
                    }
                }

                // Approach the bed and do a playful hop onto our assigned slot!
                if (!_boxHopStarted)
                {
                    float approachX = seatX;
                    float approachY = by - 36f * _scale;
                    float dx = approachX - _catX;
                    float dy = approachY - _catY;
                    float d = (float)Math.Sqrt(dx * dx + dy * dy);
                    if (d <= 48f * _scale)
                    {
                        _boxHopStarted = true;
                        _boxTimer = 0f;
                        _boxStartX = _catX;
                        _boxStartY = _catY;
                        _state = CatState.PounceLeap;
                        _stateTime = 0f;
                    }
                    else
                    {
                        float spd = 155f * _scale;
                        float step = Math.Min(d, spd * dt);
                        _catX += (dx / d) * step;
                        _catY += (dy / d) * step;
                        _targetYawDeg = (dx >= 0f) ? 55f : -55f;
                        _walkPhase += dt * 7.5f;
                        _state = CatState.Walk;
                    }
                    return true;
                }
                else
                {
                    _boxTimer += dt;
                    float dur = 0.44f;
                    float u = Clamp(_boxTimer / dur, 0f, 1f);
                    float arcH = (HostRoot._catBedSkin == CatBedSkin.CatTree && _boxSlotIndex == 0) ? 72f * _scale : 44f * _scale;
                    _catX = _boxStartX + (seatX - _boxStartX) * u;
                    _catY = _boxStartY + (seatY - _boxStartY) * u;
                    _pounceArcLift = 4f * u * (1f - u) * arcH;
                    _state = CatState.PounceLeap;
                    if (u >= 1f)
                    {
                        _pounceArcLift = 0f;
                        _boxPhase = 2;
                        _boxTimer = 0f;
                        _boxOffsetX = seatX - bx;
                        _catX = seatX;
                        _catY = seatY;
                        _landSquash = 0.26f;
                        _state = CatState.WindowPeek;
                        _stateTime = 5.0f;
                        if (HostRoot._catBoxForm != null && !HostRoot._catBoxForm.IsDisposed)
                        {
                            HostRoot._catBoxForm.SetOccupiedCount(HostRoot.GetBedOccupiedCount());
                            bool sibInBed = (sibling != null && !sibling.IsDisposed && sibling.Visible && sibling._boxPhase == 2);
                            if (sibInBed) HostRoot._catBoxForm.TriggerBulge(0.65f);
                            else HostRoot._catBoxForm.TriggerWobble(0.65f, 0.38f);
                        }
                        HostRoot.SyncCatBoxZOrder();
                    }
                    return true;
                }
            }

            if (_boxPhase == 3)
            {
                _boxPhase = 2;
                _boxTimer = 0f;
            }

            if (_boxPhase == 2)
            {
                _boxTimer += dt;
                _catX = seatX;
                _catY = seatY;
                _boxOffsetX = seatX - bx;
                _pounceArcLift = 0f;

                // QUIET-PIN IRON LAW: cats manually placed into the bed stay peacefully tucked in
                // and NEVER leave on mouse movement, hovering nearby, or auto-nap timeout!
                if (!_bedPinnedQuiet)
                {
                    float dxM = cur.x - _catX;
                    float dyM = cur.y - (_catY - 10f * _scale);
                    float distM = (float)Math.Sqrt(dxM * dxM + dyM * dyM);
                    if (_boxTimer > 3.0f && !_boxTeaseExitCooldownInit && moveDelta > 16f && _mouseSpeedSmooth > 680f && distM < 85f * _scale)
                    {
                        _boxTeaseExitCooldownInit = true;
                        ExitCatBox(true);
                        _boxTeaseExitCooldownInit = false;
                        return false;
                    }

                    if (_boxTimer > 42f && _personality != CatPersonality.Lazy)
                    {
                        ExitCatBox(true);
                        return false;
                    }
                }

                float defaultYaw = isDouble ? (_boxSlotIndex == 0 ? 14f : -14f) : 0f;
                float boxImm = GetMusicVibeImmersion(cur.x, cur.y);
                float targetBoxYaw = Clamp(defaultYaw + (cur.x - _catX) * 0.045f, -24f, 24f);
                _targetYawDeg = targetBoxYaw + (defaultYaw - targetBoxYaw) * boxImm;
                float boxLookKeep = 1f - boxImm;
                _lookTargetX = Clamp((cur.x - _catX) / 260f, -1f, 1f) * boxLookKeep;
                _lookTargetY = Clamp((cur.y - (_catY + 6f * _scale)) / 240f, -0.7f, 0.7f) * boxLookKeep;
                if (_boxPokeHappyTimer > 0f)
                {
                    if (_state != CatState.WindowPeek)
                    {
                        _state = CatState.WindowPeek;
                        _stateTime = 5.0f;
                    }
                }
                else if (_boxTimer >= 18f)
                {
                    if (_state == CatState.Sleep)
                    {
                        // Stay curled peacefully asleep
                    }
                    else if (_state == CatState.LieDown)
                    {
                        if (_stateTime >= 1.6f)
                        {
                            _state = CatState.Sleep;
                            _stateTime = 0f;
                        }
                    }
                    else
                    {
                        // Start past midpoint so LieDown never pops upward toward Sit (HeadY=50.5)
                        _state = CatState.LieDown;
                        _stateTime = 0.85f;
                    }
                }
                else
                {
                    if (_state != CatState.WindowPeek)
                    {
                        _state = CatState.WindowPeek;
                        _stateTime = 5.0f;
                    }
                }
                return true;
            }

            return false;
        }

        // =====================================================================
        // Module 2: Screen Edge Peek-a-Boo (Spatial Cat Portal + 100% click-through)
        // =====================================================================
        internal void CancelPeekaboo(bool clampToSafe)
        {
            if (_peekPhase == 0) return;
            _peekPhase = 0;
            _peekTimer = 0f;
            _peekRotDeg = 0f;
            _pounceArcLift = 0f;
            _peekNeedsRetract = false;
            _peekPortalPopStarted = false;
            if (clampToSafe)
            {
                Rectangle wa = Rectangle.Empty;
                if (!_peekWorkArea.IsEmpty)
                {
                    Point c = new Point(_peekWorkArea.Left + _peekWorkArea.Width / 2, _peekWorkArea.Top + _peekWorkArea.Height / 2);
                    Screen[] screens = Screen.AllScreens;
                    for (int i = 0; i < screens.Length; i++)
                    {
                        if (screens[i].WorkingArea.Contains(c))
                        {
                            wa = screens[i].WorkingArea;
                            break;
                        }
                    }
                }
                if (wa.IsEmpty) wa = GetPrimaryWorkAreaSafe();
                _catX = Clamp(_catX, wa.Left + 44f * _scale, wa.Right - 44f * _scale);
                _catY = Clamp(_catY, wa.Top + 44f * _scale, wa.Bottom - 40f * _scale);
            }
            _peekWorkArea = Rectangle.Empty;
            _forceRender = true;
        }

        private bool CanStartPeekaboo(CatOverlayForm cat)
        {
            if (cat == null || cat.IsDisposed || !cat.Visible) return false;
            if (HostRoot._paused || HostRoot._hiddenForFullscreen || HostRoot._treatActive || HostRoot._treatPopFading || HostRoot._laserActive || HostRoot._yarnActive || HostRoot._fishTugActive || HostRoot._socialSkitKind != 0) return false;
            if (HostRoot.IsScreenGlassActive || cat._screenGlassActive || cat._spiderActive) return false;
            if (cat._peekPhase != 0 || cat._boxPhase != 0 || cat._welcomePhase != 0) return false;
            if (cat._carryPhase != 0 || cat._crushPhase != 0 || cat._flingPhase != 0 || cat._shooPhase != 0) return false;
            if (cat._selfPlayMode || cat._perchPhase != 0 || cat._perchTravelMode != 0 || cat._pouncePhase != 0 || cat._carrySnapSettling) return false;
            if (cat._overrideDuration > 0f || cat._imeAvoidActive) return false;
            if (cat._clipCarryTimer > 0f) return false;
            if (cat._state != CatState.Idle && cat._state != CatState.Sit) return false;
            return true;
        }

        private void ComputePeekReturnSpot(Rectangle wa, out float rx, out float ry)
        {
            float marginX = 76f * _scale;
            ry = wa.Bottom - 44f * _scale;
            CatOverlayForm root = HostRoot;
            Rectangle pwa = root.GetPrimaryWorkAreaSafe();
            bool bedVisible = root._catBoxEnabled
                              && root._catBoxForm != null
                              && !root._catBoxForm.IsDisposed
                              && root._catBoxForm.Visible
                              && wa.IntersectsWith(pwa);
            if (bedVisible)
            {
                float bx, by;
                CatBoxForm.ComputeBoxGeometry(pwa, root._catBoxXRatio, _scale, out bx, out by);
                float halfBed = CatBoxForm.GetBedWidth(root._catBedSkin, root.ResolveBedIsDouble(), _scale) * 0.5f;
                float gap = 58f * _scale;
                float leftRoom = bx - halfBed - wa.Left;
                float rightRoom = wa.Right - (bx + halfBed);
                if (leftRoom >= rightRoom && leftRoom > marginX + gap * 0.5f)
                {
                    rx = bx - halfBed - gap;
                }
                else
                {
                    rx = bx + halfBed + gap;
                }
                rx = Clamp(rx, wa.Left + marginX, wa.Right - marginX);
                if (Math.Abs(rx - bx) < halfBed + 36f * _scale)
                {
                    rx = (leftRoom >= rightRoom) ? (wa.Left + marginX) : (wa.Right - marginX);
                }
            }
            else
            {
                rx = Clamp(wa.Left + wa.Width * RollRange(0.24f, 0.76f), wa.Left + 88f * _scale, wa.Right - 88f * _scale);
            }
        }

        private void UpdatePeekabooCoordinator(float dt, Native.POINT cur, bool partnerActive, CatOverlayForm partner)
        {
            if (!IsPrimary) return;
            if (!_peekabooCooldownInitialized)
            {
                _peekabooCooldown = RollPeekabooCooldown(true);
                _peekabooCooldownInitialized = true;
            }
            if (_paused || _hiddenForFullscreen || _treatActive || _laserActive || _yarnActive || _fishTugActive || IsScreenGlassActive || IsSpiderRightingActive) return;

            bool anyPeeking = (_peekPhase != 0) || (partnerActive && partner._peekPhase != 0);
            if (anyPeeking) return;

            if (_peekabooCooldown > 0f)
            {
                _peekabooCooldown -= dt;
                return;
            }

            CatOverlayForm chosen = null;
            if (CanStartPeekaboo(this)) chosen = this;
            else if (partnerActive && CanStartPeekaboo(partner)) chosen = partner;
            if (chosen == null) return;

            _peekabooCooldown = RollPeekabooCooldown(false);
            Rectangle wa = GetWorkAreaFast(cur);
            chosen.StartPeekaboo(wa);
        }

        private void StartPeekaboo(Rectangle wa)
        {
            if (wa.IsEmpty) wa = GetPrimaryWorkAreaSafe();
            _peekWorkArea = wa;
            _peekSide = (_rng.NextDouble() < 0.5) ? -1 : 1;
            _peekY = wa.Top + wa.Height * RollRange(0.30f, 0.68f);
            _peekDuration = RollRange(3.5f, 6.0f);
            _peekStartX = _catX;
            _peekStartY = _catY;
            ComputePeekReturnSpot(wa, out _peekReturnX, out _peekReturnY);
            _peekPhase = 1;
            _peekTimer = 0f;
            _peekRotDeg = 0f;
            _peekNeedsRetract = false;
            _peekPortalPopStarted = false;
            _pounceArcLift = 0f;
            _isChasing = false;
            _settlingCircle = false;
            _catVx = 0f;
            _catVy = 0f;
            _state = CatState.Sit;
            _stateTime = 0f;
            SetClickThrough(true);
            _forceRender = true;
        }

        private bool StepPeekaboo(float dt, Native.POINT cur)
        {
            if (_peekPhase == 0) return false;
            if (HostRoot._paused || HostRoot._hiddenForFullscreen || HostRoot._treatActive || HostRoot._laserActive || HostRoot._yarnActive || HostRoot._fishTugActive || HostRoot.IsScreenGlassActive || _crushPhase != 0)
            {
                CancelPeekaboo(true);
                return false;
            }

            Rectangle wa = _peekWorkArea.IsEmpty ? GetWorkAreaFast(cur) : _peekWorkArea;
            if ((_tickCount % 30) == 0 && !_peekWorkArea.IsEmpty)
            {
                Point c = new Point(_peekWorkArea.Left + _peekWorkArea.Width / 2, _peekWorkArea.Top + _peekWorkArea.Height / 2);
                bool valid = false;
                Screen[] screens = Screen.AllScreens;
                for (int i = 0; i < screens.Length; i++)
                {
                    if (screens[i].WorkingArea.Contains(c)) { valid = true; break; }
                }
                if (!valid)
                {
                    CancelPeekaboo(true);
                    return false;
                }
            }
            float hiddenX = (_peekSide < 0) ? (wa.Left - 54f * _scale) : (wa.Right + 54f * _scale);
            float peekOutX = (_peekSide < 0) ? (wa.Left + 6f * _scale) : (wa.Right - 6f * _scale);
            float shyPeekX = (_peekSide < 0) ? (wa.Left - 14f * _scale) : (wa.Right + 14f * _scale);
            float targetRot = (_peekSide < 0) ? 82f : -82f;

            _peekTimer += dt;
            if (_peekPhase == 1)
            {
                // Phase 1 (~0.38s portal dive-in + 0.10s brief vanish): no cross-screen dashing!
                _catX = _peekStartX;
                _catY = _peekStartY;
                _peekRotDeg = 0f;
                _pounceArcLift = 0f;
                _state = CatState.Sit;
                if (_peekTimer >= PeekPortalDur + PeekVanishPause)
                {
                    _peekPhase = 2;
                    _peekTimer = 0f;
                    _catX = hiddenX;
                    _catY = _peekY;
                    _peekRotDeg = targetRot * 0.65f;
                    _state = CatState.Sit;
                    _stateTime = 0f;
                }
                return true;
            }
            if (_peekPhase == 2)
            {
                // Phase 2 (3.5~6.0s): ease out ears, eyes & paws peeking sideways, eyes tracking cursor
                float inU = Clamp(_peekTimer / 0.32f, 0f, 1f);
                float e = 1f - (1f - inU) * (1f - inU);
                _catX = hiddenX + (peekOutX - hiddenX) * e;
                _catY = _peekY;
                _peekRotDeg = targetRot * (0.65f + 0.35f * e);
                _targetYawDeg = (_peekSide < 0) ? 20f : -20f;
                _lookTargetX = Clamp((cur.x - _catX) / 280f, -1f, 1f);
                _lookTargetY = Clamp((cur.y - _catY) / 260f, -0.8f, 0.8f);
                _state = CatState.Sit;

                // Caught by user moving cursor near!
                float dx = cur.x - _catX;
                float dy = cur.y - _catY;
                float dist = (float)Math.Sqrt(dx * dx + dy * dy);
                if (_peekTimer > 0.28f && dist <= 145f * _scale)
                {
                    HostRoot.DiscoverEgg("EdgePeekaboo");
                    _peekPhase = 3;
                    _peekTimer = 0f;
                    _peekStartX = _catX;
                    return true;
                }

                if (_peekTimer >= _peekDuration)
                {
                    // Unnoticed: gently tuck back into edge, then pop out through bottom spatial portal!
                    _peekPhase = 5;
                    _peekTimer = 0f;
                    _peekNeedsRetract = true;
                    _peekRetractFromX = _catX;
                    _peekPortalPopStarted = false;
                }
                return true;
            }
            if (_peekPhase == 3)
            {
                // Phase 3: whoosh back off-screen (0.22s), hide 0.70s, shift vertically ±55*scale inside safe mid-band
                if (_peekTimer < 0.22f)
                {
                    float u = _peekTimer / 0.22f;
                    _catX = _peekStartX + (hiddenX - _peekStartX) * u;
                    _peekRotDeg = targetRot;
                }
                else
                {
                    _catX = hiddenX;
                    _peekRotDeg = targetRot;
                }
                if (_peekTimer >= 0.92f)
                {
                    float shift = (_rng.NextDouble() < 0.5 ? -1f : 1f) * 55f * _scale;
                    float minY = wa.Top + wa.Height * 0.30f;
                    float maxY = wa.Top + wa.Height * 0.68f;
                    _peekY = Clamp(_peekY + shift, minY, maxY);
                    _peekPhase = 4;
                    _peekTimer = 0f;
                }
                return true;
            }
            if (_peekPhase == 4)
            {
                // Phase 4: shyly peek half an ear for ~1.0s, then pop back via bottom spatial portal
                float outU = (_peekTimer < 0.20f) ? (_peekTimer / 0.20f) : ((_peekTimer > 0.82f) ? Math.Max(0f, 1f - (_peekTimer - 0.82f) / 0.18f) : 1f);
                _catX = hiddenX + (shyPeekX - hiddenX) * outU;
                _catY = _peekY;
                _peekRotDeg = targetRot;
                _lookTargetX = Clamp((cur.x - _catX) / 280f, -1f, 1f);
                _lookTargetY = Clamp((cur.y - _catY) / 260f, -0.8f, 0.8f);
                if (_peekTimer >= 1.0f)
                {
                    _peekPhase = 5;
                    _peekTimer = 0f;
                    _peekNeedsRetract = false;
                    _peekPortalPopStarted = false;
                }
                return true;
            }
            if (_peekPhase == 5)
            {
                // Optional brief tuck-back off the screen edge when timing out from Phase 2
                if (_peekNeedsRetract)
                {
                    float ru = Clamp(_peekTimer / PeekRetractDur, 0f, 1f);
                    _catX = _peekRetractFromX + (hiddenX - _peekRetractFromX) * ru;
                    _catY = _peekY;
                    _peekRotDeg = targetRot;
                    if (_peekTimer >= PeekRetractDur)
                    {
                        _peekNeedsRetract = false;
                        _peekTimer = 0f;
                    }
                    else
                    {
                        return true;
                    }
                }

                // Teleport directly to safe bottom spot (beside cat bed if visible) and pop out of spatial portal!
                if (!_peekPortalPopStarted)
                {
                    _peekPortalPopStarted = true;
                    ComputePeekReturnSpot(wa, out _peekReturnX, out _peekReturnY);
                    _catX = _peekReturnX;
                    _catY = _peekReturnY;
                    _peekRotDeg = 0f;
                    _pounceArcLift = 0f;
                    _targetYawDeg = 0f;
                    _state = CatState.Sit;
                    _stateTime = 0f;
                }

                _catX = _peekReturnX;
                _catY = _peekReturnY;
                _peekRotDeg = 0f;
                _pounceArcLift = 0f;
                _state = CatState.Sit;

                if (_peekTimer >= PeekPortalDur)
                {
                    _peekPhase = 0;
                    _peekTimer = 0f;
                    _peekPortalPopStarted = false;
                    _peekRotDeg = 0f;
                    _pounceArcLift = 0f;
                    _landSquash = 0.24f;
                    _state = CatState.Sit;
                    _stateTime = 0f;
                    _forceRender = true;
                }
                return true;
            }
            return false;
        }

        private bool TryComputePeekPortalVisualState(out bool portalActive, out float portalOpen, out float catSinkY, out bool catVisible)
        {
            portalActive = false;
            portalOpen = 0f;
            catSinkY = 0f;
            catVisible = true;
            if (_peekPhase == 1)
            {
                if (_peekTimer >= PeekPortalDur)
                {
                    // Brief 0.10s vanish pause before peeking out from screen edge
                    portalActive = false;
                    portalOpen = 0f;
                    catVisible = false;
                    catSinkY = 92f * _scale;
                    return true;
                }
                portalActive = true;
                float u = Clamp(_peekTimer / PeekPortalDur, 0f, 1f);
                if (u < 0.22f) portalOpen = Math.Max(0f, EaseOutBack(u / 0.22f));
                else if (u <= 0.80f) portalOpen = 1f;
                else portalOpen = Clamp((1f - u) / 0.20f, 0f, 1f);
                catVisible = (u < 0.80f);
                float sinkP = (u <= 0.22f) ? 0f : Clamp((u - 0.22f) / 0.58f, 0f, 1f);
                catSinkY = sinkP * sinkP * 92f * _scale;
                return true;
            }
            if (_peekPhase == 5 && !_peekNeedsRetract && _peekPortalPopStarted)
            {
                portalActive = true;
                float u = Clamp(_peekTimer / PeekPortalDur, 0f, 1f);
                if (u < 0.20f) portalOpen = Math.Max(0f, EaseOutBack(u / 0.20f));
                else if (u <= 0.78f) portalOpen = 1f;
                else portalOpen = Clamp((1f - u) / 0.22f, 0f, 1f);
                catVisible = (u >= 0.20f);
                float riseP = (u <= 0.20f) ? 0f : Clamp((u - 0.20f) / 0.58f, 0f, 1f);
                float easeOut = 1f - (1f - riseP) * (1f - riseP);
                catSinkY = (1f - easeOut) * 92f * _scale;
                return true;
            }
            return false;
        }

        // =====================================================================
        // Module 3: 3-Minute Welcome Back & Gentle Slow Blink
        // =====================================================================
        private void UpdateWelcomeBackCoordinator(float dt, Native.POINT cur, float moveDelta, bool anyInputEvent)
        {
            if (!IsPrimary) return;
            if (_welcomeCooldown > 0f) _welcomeCooldown = Math.Max(0f, _welcomeCooldown - dt);

            bool active = (moveDelta > 3f) || anyInputEvent;
            if (active)
            {
                if (_awayPendingWelcome && _welcomeCooldown <= 0f && !_paused && !_hiddenForFullscreen
                    && !_treatActive && !_laserActive && !_yarnActive && !_fishTugActive && !IsSpiderRightingActive && _crushPhase == 0)
                {
                    _awayPendingWelcome = false;
                    _welcomeCooldown = 180f;
                    if (!(_boxPhase != 0 && _bedPinnedQuiet))
                    {
                        StartWelcomeBack(cur);
                    }
                }
                _globalIdleSeconds = 0f;
            }
            else if (!_paused && !_hiddenForFullscreen)
            {
                _globalIdleSeconds += dt;
                if (_globalIdleSeconds >= 180.0f && _welcomeCooldown <= 0f)
                {
                    _awayPendingWelcome = true;
                }
            }
        }

        private void StartWelcomeBack(Native.POINT cur)
        {
            if (_boxPhase != 0 && _bedPinnedQuiet) return;
            if (_boxPhase != 0) ExitCatBox(true);
            if (_peekPhase != 0) CancelPeekaboo(true);
            if (_selfPlayMode) ExitSelfPlayMode(false);
            if (_shooPhase != 0) RecallFromCorner(false);
            if (_perchPhase != 0)
            {
                _perchPhase = 0;
                _perchTravelMode = 0;
                _windowAnchor.Detach();
            }
            _welcomePhase = 1;
            _welcomeTimer = 0f;
            _welcomeTargetX = cur.x;
            _welcomeTargetY = cur.y;
            _state = CatState.Stretch;
            _stateTime = 0f;
            _overrideDuration = 1.05f;
            _forceRender = true;
        }

        private void CancelWelcomeBack()
        {
            if (_welcomePhase == 0) return;
            _welcomePhase = 0;
            _welcomeTimer = 0f;
        }

        private bool StepWelcomeBack(float dt, Native.POINT cur, Rectangle wa)
        {
            if (_welcomePhase == 0) return false;
            if (HostRoot._paused || HostRoot._hiddenForFullscreen || HostRoot._treatActive || HostRoot._laserActive || HostRoot._yarnActive || HostRoot._fishTugActive || _spiderActive
                || _carryPhase != 0 || _crushPhase != 0 || _flingPhase != 0)
            {
                CancelWelcomeBack();
                return false;
            }

            _welcomeTimer += dt;
            if (_welcomePhase == 1)
            {
                // Beat 1 (~1.05s): perk ears & big welcoming stretch
                _state = CatState.Stretch;
                _lookTargetX = Clamp((cur.x - _catX) / 260f, -1f, 1f);
                _lookTargetY = Clamp((cur.y - _catY) / 240f, -0.7f, 0.7f);
                if (_welcomeTimer >= 1.05f)
                {
                    _welcomePhase = 2;
                    _welcomeTimer = 0f;
                    _welcomeTargetX = cur.x;
                    _welcomeTargetY = cur.y;
                }
                return true;
            }
            if (_welcomePhase == 2)
            {
                // Beat 2 (up to ~1.8s): light happy trot toward cursor, stopping ~115*scale away
                float dx = cur.x - _catX;
                float dy = cur.y - _catY;
                float dist = (float)Math.Sqrt(dx * dx + dy * dy);
                float stopDist = 115f * _scale;
                if (dist <= stopDist || _welcomeTimer >= 1.8f)
                {
                    _welcomePhase = 3;
                    _welcomeTimer = 0f;
                    _state = CatState.Sit;
                    _stateTime = 0f;
                    TriggerSlowBlink(true);
                    return true;
                }
                float spd = Math.Min(210f * _scale, (dist - stopDist) * 3.0f + 75f * _scale);
                float step = Math.Min(dist - stopDist, spd * dt);
                _catX = Clamp(_catX + (dx / dist) * step, wa.Left + 38f * _scale, wa.Right - 38f * _scale);
                _catY = Clamp(_catY + (dy / dist) * step, wa.Top + 42f * _scale, wa.Bottom - 36f * _scale);
                _targetYawDeg = Clamp((dx >= 0f ? 42f : -42f), -65f, 65f);
                _walkPhase += dt * 9.0f;
                _state = CatState.Walk;
                return true;
            }
            if (_welcomePhase == 3)
            {
                // Beat 3 (~1.35s): sit, slow blink & soft heart
                _state = CatState.Sit;
                _lookTargetX = Clamp((cur.x - _catX) / 260f, -1f, 1f);
                _lookTargetY = Clamp((cur.y - _catY) / 240f, -0.7f, 0.7f);
                _targetYawDeg = Clamp((cur.x - _catX) * 0.08f, -24f, 24f);
                if (_welcomeTimer >= 1.35f)
                {
                    _welcomePhase = 0;
                    _welcomeTimer = 0f;
                    _idleSeconds = 1.5f;
                    return false;
                }
                return true;
            }
            return false;
        }

        private void StepSlowBlinkTimers(float dt)
        {
            if (_slowBlinkTimer > 0f)
            {
                _slowBlinkTimer = Math.Max(0f, _slowBlinkTimer - dt);
                if (_slowBlinkTimer <= 0f) _slowBlinkWithHeart = false;
                _forceRender = true;
            }
            else if (_crushPhase == 0 && _peekPhase == 0 && _carryPhase == 0 && _flingPhase == 0
                     && (_state == CatState.Sit || _state == CatState.Idle || _boxPhase == 2))
            {
                _slowBlinkNextCooldown -= dt;
                if (_slowBlinkNextCooldown <= 0f)
                {
                    TriggerSlowBlink(false);
                }
            }
        }

        // =====================================================================
        // Wave 5 Module 1: Autonomous Yarn Ball (2D rigid body + SharedSnapshot collision + dual-cat soccer)
        // =====================================================================
        internal bool ToggleYarnBall()
        {
            if (!IsPrimary) return _host.ToggleYarnBall();
            if (_yarnActive && !_yarnFadingOut)
            {
                StopYarnBall(false);
                return true;
            }
            if (_paused || _hiddenForFullscreen) return false;

            // Strict 3-way mutual exclusion: treat <-> laser <-> yarn ball
            if (_treatActive || _treatPopFading)
            {
                CancelTreatStick(!_treatStartedEating);
            }
            if (_laserActive)
            {
                StopLaserPointer(false);
            }
            CancelSocialSkit();
            CancelClipCourier();
            CancelScreenGlass();
            CancelFishTug();
            CancelSpiderRightingAll(true);

            Rectangle wa = GetWorkAreaFast(new Native.POINT { x = (int)Math.Round(_catX), y = (int)Math.Round(_catY) });
            if (wa.IsEmpty) wa = GetPrimaryWorkAreaSafe();
            _yarnWorkArea = wa;

            float ballR = YarnBallForm.GetBallRadius(_scale);
            _yarnColorVariant = (_yarnColorVariant + 1) & 1;
            _yarnX = wa.Left + wa.Width * RollRange(0.32f, 0.68f);
            _yarnY = wa.Top + Math.Max(ballR + 18f * _scale, wa.Height * RollRange(0.18f, 0.30f));
            float dir = (_rng.NextDouble() < 0.5) ? -1f : 1f;
            _yarnVx = dir * RollRange(180f, 320f) * _scale;
            _yarnVy = -RollRange(80f, 180f) * _scale;
            _yarnAngle = 0f;
            _yarnAngVel = _yarnVx / Math.Max(ballR, 1f);
            _yarnElapsed = 0f;
            _yarnFadingOut = false;
            _yarnFadeTimer = 0f;
            _yarnMouseKickCooldown = 0f;
            _yarnActive = true;
            System.Threading.Interlocked.Exchange(ref _pendingYarnCancel, 0);

            if (_yarnBallForm == null || _yarnBallForm.IsDisposed)
            {
                _yarnBallForm = new YarnBallForm();
            }
            _yarnBallForm.ResetTailAt(_yarnX, _yarnY, _scale, _yarnColorVariant);
            float floorY = wa.Bottom - ballR - 2f * _scale;
            _yarnBallForm.UpdateBall(_yarnX, _yarnY, _yarnAngle, floorY, _scale, 1f, 0.016f);

            InterruptForYarnBall(this);
            if (_dualCatEnabled && _partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.Visible)
            {
                InterruptForYarnBall(_partnerCat);
            }
            SyncCatBoxZOrder();
            RefreshFishUi(false);
            return true;
        }

        private void InterruptForYarnBall(CatOverlayForm cat)
        {
            if (cat == null || cat.IsDisposed) return;
            cat._scruffPending = false;
            cat._boxPressPending = false;
            cat._pressOwnedByCat = false;
            cat.ClearPendingCatPress();
            cat.SafeReleaseOwnCapture();
            cat.SetClickThrough(true);
            if (HostRoot._catBoxForm != null && !HostRoot._catBoxForm.IsDisposed) HostRoot._catBoxForm.SetMagnetHighlight(false);

            // Never interrupt active paper-flatten revive or active drag; it joins as soon as free
            if (cat._crushPhase != 0 || cat._carryPhase == 1) return;

            bool wasHigh = (cat._perchPhase != 0 || cat._perchTravelMode != 0 || cat._windowAnchor.HasAnchor);
            cat._shooPhase = 0;
            cat._selfPlayMode = false;
            cat._perchPhase = 0;
            cat._perchTravelMode = 0;
            cat._perchTravelTargetWindow = false;
            cat.ExitCatBox(true);
            cat.CancelPeekaboo(true);
            cat.CancelWelcomeBack();
            cat._pouncePhase = 0;
            cat._pounceArcLift = wasHigh ? 10f * cat._scale : 0f;
            cat._skidPhase = 0;
            cat._carryPhase = 0;
            cat._carrySnapActive = false;
            cat._carrySnapSettling = false;
            cat._imeAvoidActive = false;
            cat._imeAvoidHoldTimer = 0f;
            cat._demoSleepPending = false;
            cat._moodIgnoreTimer = 0f;
            cat._idleSeconds = 0f;
            cat._overrideDuration = 0f;
            cat._hasLockedWorkArea = false;
            cat._treatParticipant = false;
            cat._treatLickingNow = false;
            cat._laserConfusedTimer = 0f;
            cat._laserWasHunting = false;
            if (cat._flingPhase != 0)
            {
                cat._flingPhase = 0;
                cat._flingTimer = 0f;
                cat._flingPostPassThrough = false;
            }
            if (cat._windowAnchor.HasAnchor)
            {
                cat._windowAnchor.Detach();
                cat._anchorHopY = 0f;
                cat._anchorHopVy = 0f;
                cat._prevAnchorWinUpSpeed = 0f;
            }

            cat._yarnBatCooldown = 0.25f;
            cat._isExhausted = false;
            cat._stamina = 1.0f;
            cat._isChasing = true;
            cat._state = wasHigh ? CatState.PounceLeap : CatState.Run;
            cat._stateTime = 0f;
            cat._forceRender = true;
        }

        internal void StopYarnBall(bool immediate)
        {
            if (!IsPrimary)
            {
                _host.StopYarnBall(immediate);
                return;
            }
            if (!_yarnActive)
            {
                if (immediate && _yarnBallForm != null && !_yarnBallForm.IsDisposed) _yarnBallForm.HideImmediate();
                return;
            }

            if (!immediate)
            {
                if (!_yarnFadingOut)
                {
                    _yarnFadingOut = true;
                    _yarnFadeTimer = 0f;
                    RefreshFishUi(false);
                }
                return;
            }

            _yarnActive = false;
            _yarnFadingOut = false;
            _yarnFadeTimer = 0f;
            _yarnElapsed = 0f;
            _yarnMouseKickCooldown = 0f;
            System.Threading.Interlocked.Exchange(ref _pendingYarnCancel, 0);

            if (_yarnBallForm != null && !_yarnBallForm.IsDisposed)
            {
                _yarnBallForm.HideImmediate();
            }

            _isChasing = false;
            _yarnBatCooldown = 0f;
            if (_partnerCat != null && !_partnerCat.IsDisposed)
            {
                _partnerCat._isChasing = false;
                _partnerCat._yarnBatCooldown = 0f;
            }
            SyncCatBoxZOrder();
            RefreshFishUi(false);
        }

        private void UpdateYarnBallCoordinator(float dt, double nowSec, Native.POINT cur, float moveDelta)
        {
            if (!IsPrimary || !_yarnActive) return;

            _yarnElapsed += dt;
            if (!_yarnFadingOut && _yarnElapsed >= 22.0f)
            {
                _yarnFadingOut = true;
                _yarnFadeTimer = 0f;
            }

            float alpha = 1f;
            if (_yarnFadingOut)
            {
                _yarnFadeTimer += dt;
                alpha = 1f - Clamp(_yarnFadeTimer / 0.90f, 0f, 1f);
                if (alpha <= 0.005f)
                {
                    StopYarnBall(true);
                    return;
                }
            }

            Rectangle wa = _yarnWorkArea;
            if (wa.IsEmpty)
            {
                wa = GetPrimaryWorkAreaSafe();
                _yarnWorkArea = wa;
            }
            else if ((_tickCount % 60) == 0)
            {
                Point c = new Point(wa.Left + wa.Width / 2, wa.Top + wa.Height / 2);
                bool valid = false;
                Screen[] screens = Screen.AllScreens;
                for (int i = 0; i < screens.Length; i++)
                {
                    if (screens[i].WorkingArea.Contains(c)) { valid = true; break; }
                }
                if (!valid)
                {
                    wa = GetPrimaryWorkAreaSafe();
                    _yarnWorkArea = wa;
                }
            }

            float s = _scale;
            float ballR = YarnBallForm.GetBallRadius(s);
            float floorY = wa.Bottom - ballR - 2f * s;
            float ceilY = wa.Top + ballR + 2f * s;
            float leftX = wa.Left + ballR + 2f * s;
            float rightX = wa.Right - ballR - 2f * s;

            if (_yarnMouseKickCooldown > 0f) _yarnMouseKickCooldown = Math.Max(0f, _yarnMouseKickCooldown - dt);

            // Mouse flick kick: fast cursor swipe right across the yarn ball!
            float instMouseSpd = moveDelta / Math.Max(dt, 0.001f);
            float curMouseSpd = Math.Max(_mouseSpeedSmooth, instMouseSpd);
            if (!_yarnFadingOut && _yarnMouseKickCooldown <= 0f && curMouseSpd > 260f * s)
            {
                float mdx = cur.x - _yarnX;
                float mdy = cur.y - _yarnY;
                float mDist = (float)Math.Sqrt(mdx * mdx + mdy * mdy);
                if (mDist <= ballR + 24f * s)
                {
                    float mvx = cur.x - _targetX;
                    float mvy = cur.y - _targetY;
                    float mLen = (float)Math.Sqrt(mvx * mvx + mvy * mvy);
                    float kx, ky;
                    if (mLen > 2f) { kx = mvx / mLen; ky = mvy / mLen; }
                    else if (mDist > 1f) { kx = -mdx / mDist; ky = -mdy / mDist; }
                    else { kx = 1f; ky = -0.35f; }
                    float boost = Clamp(curMouseSpd * 0.65f, 340f * s, 680f * s);
                    _yarnVx += kx * boost;
                    _yarnVy = Math.Min(_yarnVy, -120f * s) + ky * boost * 0.45f - 140f * s;
                    _yarnMouseKickCooldown = 0.18f;
                }
            }

            // 2D Rigid-body integration
            float prevX = _yarnX;
            float prevY = _yarnY;
            _yarnVy += 1650f * s * dt;
            float airDrag = (float)Math.Exp(-0.18 * dt);
            _yarnVx *= airDrag;
            _yarnVx = Clamp(_yarnVx, -920f * s, 920f * s);
            _yarnVy = Clamp(_yarnVy, -980f * s, 980f * s);
            _yarnX += _yarnVx * dt;
            _yarnY += _yarnVy * dt;

            // Zero-IPC window collision using existing SharedSnapshot cache!
            SharedSnapshot.Refresh(nowSec, false, PrimaryHwnd, PartnerHwnd, SharedSettingsHwnd);
            IntPtr boxBack = (_catBoxForm != null && !_catBoxForm.IsDisposed && _catBoxForm.IsHandleCreated) ? _catBoxForm.Handle : IntPtr.Zero;
            IntPtr boxFront = (_catBoxForm != null && !_catBoxForm.IsDisposed && _catBoxForm.FrontForm != null && _catBoxForm.FrontForm.IsHandleCreated) ? _catBoxForm.FrontForm.Handle : IntPtr.Zero;
            IntPtr yarnHwnd = (_yarnBallForm != null && !_yarnBallForm.IsDisposed && _yarnBallForm.IsHandleCreated) ? _yarnBallForm.Handle : IntPtr.Zero;
            SharedSnapshot.CopyCollidableRects(wa, _yarnRectCache, boxBack, boxFront, yarnHwnd);

            for (int i = 0; i < _yarnRectCache.Count; i++)
            {
                Native.RECT r = _yarnRectCache[i];
                // Top titlebar bounce only when descending from above
                if (prevY + ballR <= r.Top + 2f && _yarnY + ballR > r.Top && _yarnVy > 0f && _yarnX >= r.Left - ballR * 0.4f && _yarnX <= r.Right + ballR * 0.4f)
                {
                    _yarnY = r.Top - ballR;
                    if (_yarnVy > 95f * s) _yarnVy = -_yarnVy * 0.56f;
                    else
                    {
                        _yarnVy = 0f;
                        _yarnVx *= (float)Math.Exp(-1.35 * dt);
                    }
                    _yarnAngVel = _yarnVx / Math.Max(ballR, 1f);
                }
                else if (_yarnY + ballR > r.Top + 8f && _yarnY - ballR < r.Bottom - 8f)
                {
                    // Left border bounce only when entering from outside left
                    if (prevX + ballR <= r.Left + 2f && _yarnX + ballR > r.Left && _yarnVx > 0f)
                    {
                        _yarnX = r.Left - ballR;
                        _yarnVx = -Math.Abs(_yarnVx) * 0.70f;
                    }
                    // Right border bounce only when entering from outside right
                    else if (prevX - ballR >= r.Right - 2f && _yarnX - ballR < r.Right && _yarnVx < 0f)
                    {
                        _yarnX = r.Right + ballR;
                        _yarnVx = Math.Abs(_yarnVx) * 0.70f;
                    }
                }
            }

            // Active work-area walls & floor
            if (_yarnX < leftX)
            {
                _yarnX = leftX;
                _yarnVx = Math.Abs(_yarnVx) * 0.72f;
            }
            else if (_yarnX > rightX)
            {
                _yarnX = rightX;
                _yarnVx = -Math.Abs(_yarnVx) * 0.72f;
            }
            if (_yarnY < ceilY)
            {
                _yarnY = ceilY;
                _yarnVy = Math.Abs(_yarnVy) * 0.72f;
            }
            bool onFloor = false;
            if (_yarnY >= floorY)
            {
                _yarnY = floorY;
                if (_yarnVy > 95f * s)
                {
                    _yarnVy = -_yarnVy * 0.56f;
                }
                else
                {
                    _yarnVy = 0f;
                    onFloor = true;
                    _yarnVx *= (float)Math.Exp(-1.35 * dt);
                    if (Math.Abs(_yarnVx) < 6f * s) _yarnVx = 0f;
                }
            }

            if (onFloor)
            {
                _yarnAngVel = _yarnVx / Math.Max(ballR, 1f);
            }
            else
            {
                float targetSpin = _yarnVx / Math.Max(ballR, 1f);
                _yarnAngVel += (targetSpin - _yarnAngVel) * (1f - (float)Math.Exp(-2.2 * dt));
            }
            _yarnAngle += _yarnAngVel * dt;

            if (_yarnBallForm == null || _yarnBallForm.IsDisposed)
            {
                _yarnBallForm = new YarnBallForm();
                _yarnBallForm.ResetTailAt(_yarnX, _yarnY, s, _yarnColorVariant);
            }
            _yarnBallForm.UpdateBall(_yarnX, _yarnY, _yarnAngle, floorY, s, alpha, dt);
        }

        private void StepYarnBallCatChase(float dt, Rectangle workArea, CatOverlayForm sibling, float catHalfW, float catTop, float catBottom)
        {
            if (_windowAnchor.HasAnchor || _perchPhase != 0 || _perchTravelMode != 0 || _selfPlayMode || _shooPhase != 0 || _carryPhase != 0 || _carrySnapSettling || _flingPhase != 0)
            {
                InterruptForYarnBall(this);
            }

            bool dualVis = (sibling != null && sibling.Visible && sibling._crushPhase == 0 && sibling._carryPhase == 0);
            Rectangle hostYarnWa = HostRoot._yarnWorkArea;
            Rectangle wa = hostYarnWa.IsEmpty ? workArea : hostYarnWa;
            float minX = wa.Left + catHalfW;
            float maxX = Math.Max(minX, wa.Right - catHalfW);
            float minY = wa.Top + catTop;
            float maxY = Math.Max(minY, wa.Bottom - catBottom);

            float bx = HostRoot._yarnX;
            float by = HostRoot._yarnY;
            float dxBall = bx - _catX;
            float dyBall = by - (_catY - 6f * _scale);
            float distBall = (float)Math.Sqrt(dxBall * dxBall + dyBall * dyBall);

            _idleSeconds = 0f;
            if (_yarnBatCooldown > 0f) _yarnBatCooldown = Math.Max(0f, _yarnBatCooldown - dt);
            if (_pouncePhase == 0 && _pounceArcLift > 0f)
            {
                _pounceArcLift = Math.Max(0f, _pounceArcLift - dt * 110f * _scale);
            }

            // Dual-cat soccer spacing: cooling-down kicker flanks slightly so the sibling intercepts cleanly!
            float tx = bx;
            float ty = by;
            if (dualVis && _yarnBatCooldown > 0.08f)
            {
                float flankDir = (_catX <= bx) ? -1f : 1f;
                tx = Clamp(bx + flankDir * 88f * _scale, minX, maxX);
                ty = Clamp(by + 10f * _scale, minY, maxY);
            }

            if (distBall <= 42f * _scale && _yarnBatCooldown <= 0f && !HostRoot._yarnFadingOut)
            {
                // Swat the yarn ball away in a snappy soccer kick!
                float kickSign;
                if (Math.Abs(dxBall) > 6f * _scale) kickSign = (dxBall >= 0f) ? 1f : -1f;
                else kickSign = (_facingX >= 0f) ? 1f : -1f;

                // Keep kicking toward screen interior if ball is already pinned near a wall
                if (bx < wa.Left + 90f * _scale) kickSign = 1f;
                else if (bx > wa.Right - 90f * _scale) kickSign = -1f;

                HostRoot._yarnVx = kickSign * RollRange(380f, 620f) * _scale;
                HostRoot._yarnVy = -RollRange(260f, 420f) * _scale;
                HostRoot._yarnAngVel = HostRoot._yarnVx / Math.Max(YarnBallForm.GetBallRadius(_scale), 1f);

                if (distBall > 1f)
                {
                    _lungeDirX = dxBall / distBall;
                    _lungeDirY = dyBall / distBall;
                    _lungeAmount = Math.Min(13f * _scale, distBall * 0.45f);
                }
                CatState pawState = (_typingHand == 0) ? CatState.LeftPaw : CatState.RightPaw;
                _typingHand = (_typingHand == 0) ? 1 : 0;
                TriggerState(pawState, 0.28f);
                _brakeAmount = 0.72f;
                _yarnBatCooldown = 0.45f;
                _catVx *= 0.35f;
                _catVy *= 0.35f;
                _targetYawDeg = (kickSign >= 0f) ? 55f : -55f;
                _facingX = kickSign;
                HostRoot.DiscoverEgg("YarnBallSoccer");
            }
            else
            {
                float dx = tx - _catX;
                float dy = ty - (_catY - 6f * _scale);
                float dist = (float)Math.Sqrt(dx * dx + dy * dy);
                float maxSpd = (_yarnBatCooldown > 0.08f && dualVis) ? (290f * _scale) : Clamp(420f + dist * 2.5f, 420f, 820f) * _scale;
                float nx = (dist > 0.001f) ? (dx / dist) : 0f;
                float ny = (dist > 0.001f) ? (dy / dist) : 0f;
                float vBlend = 1f - (float)Math.Exp(-14.0 * dt);
                float desiredVx = (dist > 14f * _scale) ? (nx * maxSpd) : 0f;
                float desiredVy = (dist > 14f * _scale) ? (ny * maxSpd) : 0f;
                _catVx += (desiredVx - _catVx) * vBlend;
                _catVy += (desiredVy - _catVy) * vBlend;
                _catX = Clamp(_catX + _catVx * dt, minX, maxX);
                _catY = Clamp(_catY + _catVy * dt, minY, maxY);

                float spd = (float)Math.Sqrt(_catVx * _catVx + _catVy * _catVy);
                if (spd > 18f * _scale)
                {
                    _targetYawDeg = (float)(Math.Atan2(_catVx, _catVy) * 180.0 / Math.PI);
                    if (Math.Abs(_catVx) > 12f) _facingX = (_catVx >= 0f) ? 1f : -1f;
                }
                else
                {
                    _targetYawDeg = Clamp(dxBall / Math.Max(36f * _scale, 1f) * 42f, -48f, 48f);
                }

                if (_overrideDuration <= 0f)
                {
                    _state = (spd > 210f * _scale || dist > 60f * _scale) ? CatState.Run : ((spd > 35f * _scale) ? CatState.Walk : CatState.Idle);
                }
            }

            // Dual-cat anti-overlap repulsion (>= 46 * _scale)
            if (dualVis)
            {
                float sdx = _catX - sibling._catX;
                float sdy = _catY - sibling._catY;
                float sDist = (float)Math.Sqrt(sdx * sdx + sdy * sdy);
                float minSep = 46f * _scale;
                if (sDist < minSep)
                {
                    float ux, uy;
                    if (sDist < 1f) { ux = IsPrimary ? -1f : 1f; uy = 0f; }
                    else { ux = sdx / sDist; uy = sdy / sDist; }
                    float push = Math.Min((minSep - sDist) * 5.0f * dt, 220f * _scale * dt);
                    _catX = Clamp(_catX + ux * push, minX, maxX);
                    _catY = Clamp(_catY + uy * push, minY, maxY);
                }
            }
        }

        // =====================================================================
        // Wave 5 Module 2: Cozy Night-Lamp Mode (auto 21:30-05:30 / on / off)
        // =====================================================================
        private static string NormalizeNightGlowMode(string mode)
        {
            if (string.Equals(mode, "on", StringComparison.OrdinalIgnoreCase)) return "on";
            if (string.Equals(mode, "off", StringComparison.OrdinalIgnoreCase)) return "off";
            return "auto";
        }

        private bool IsNightGlowTargetOn(DateTime now)
        {
            if (string.Equals(_nightGlowMode, "on", StringComparison.OrdinalIgnoreCase)) return true;
            if (string.Equals(_nightGlowMode, "off", StringComparison.OrdinalIgnoreCase)) return false;
            int h = now.Hour;
            int m = now.Minute;
            return (h > 21 || (h == 21 && m >= 30) || h < 5 || (h == 5 && m < 30));
        }

        private void UpdateNightGlowCoordinator(float dt)
        {
            if (!IsPrimary) return;
            float target = IsNightGlowTargetOn(DateTime.Now) ? 1f : 0f;
            float maxStep = 0.75f * dt;
            if (_nightWarmth < target) _nightWarmth = Math.Min(target, _nightWarmth + maxStep);
            else if (_nightWarmth > target) _nightWarmth = Math.Max(target, _nightWarmth - maxStep);

            if (_nightWarmth >= 0.85f && !_paused && !_hiddenForFullscreen)
            {
                _midnightEggTimer += dt;
                if (_midnightEggTimer >= 1.5f)
                {
                    DiscoverEgg("MidnightCompanion");
                }
            }
            else
            {
                _midnightEggTimer = 0f;
            }
        }

        private void ApplyNightWarmthToPose(ref Pose3D pose)
        {
            pose.NightWarmth = HostRoot._nightWarmth;
        }

        // =====================================================================
        // Wave 6 Module 2: Zero-Permission Music Vibe Companion
        // =====================================================================
        private bool _musicVibeEnabled = true;
        private MusicOutputWatcher _musicWatcher;
        private bool _musicVibeActive = false;
        private float _musicSoundAboveTimer = 0f;
        private float _musicSilenceTimer = 0f;
        private float _musicEnergy = 0f;
        private float _musicFade = 0f;
        private float _musicBeatPhase = 0f;

        // Per-cat subtle floating note (single slot; interval 2.5~4.0s > lifetime 1.75s)
        private float _musicNoteTimer = 1.6f;
        private float _musicNoteAge = 0f;
        private const float MusicNoteDuration = 1.75f;
        private bool _musicNoteActive = false;
        private int _musicNoteGlyph = 0; // 0 = eighth note, 1 = beamed pair
        private float _musicNoteSide = 1f;
        private bool _musicNoteGold = false;

        internal bool MusicVibeEnabled { get { return HostRoot._musicVibeEnabled; } }

        internal void SetMusicVibeEnabledFromUi(bool v)
        {
            if (!IsPrimary) { _host.SetMusicVibeEnabledFromUi(v); return; }
            _musicVibeEnabled = v;
            if (_musicWatcher != null) _musicWatcher.Enabled = v;
            if (!v)
            {
                _musicVibeActive = false;
                _musicSoundAboveTimer = 0f;
                _musicSilenceTimer = 0f;
                _musicEnergy = 0f;
                _musicFade = 0f;
                _musicNoteActive = false;
                if (_partnerCat != null && !_partnerCat.IsDisposed) _partnerCat._musicNoteActive = false;
            }
            _forceRender = true;
            if (_partnerCat != null && !_partnerCat.IsDisposed)
            {
                _partnerCat.SyncConfigFromHost();
                _partnerCat._forceRender = true;
            }
            SaveSettings();
        }

        private void UpdateMusicVibeCoordinator(float dt)
        {
            if (!IsPrimary) return;
            if (!_musicVibeEnabled || _paused || _hiddenForFullscreen || _musicWatcher == null)
            {
                _musicSoundAboveTimer = 0f;
                _musicSilenceTimer = 0f;
                _musicVibeActive = false;
                _musicEnergy = 0f;
                _musicFade = Math.Max(0f, _musicFade - dt * 1.8f);
                return;
            }

            float peak = _musicWatcher.CurrentPeak;
            if (peak > 0.015f)
            {
                _musicSoundAboveTimer += dt;
                _musicSilenceTimer = 0f;
                if (!_musicVibeActive && _musicSoundAboveTimer >= 2.5f)
                {
                    _musicVibeActive = true;
                }
            }
            else if (peak <= 0.012f)
            {
                _musicSilenceTimer += dt;
                _musicSoundAboveTimer = Math.Max(0f, _musicSoundAboveTimer - dt * 0.5f);
                if (_musicVibeActive && _musicSilenceTimer >= 2.0f)
                {
                    _musicVibeActive = false;
                }
            }
            else
            {
                _musicSilenceTimer = 0f;
            }

            float targetFade = _musicVibeActive ? 1f : 0f;
            float fadeRate = _musicVibeActive ? 2.2f : 0.9f;
            _musicFade += (targetFade - _musicFade) * (1f - (float)Math.Exp(-fadeRate * dt));
            if (!_musicVibeActive && _musicFade < 0.005f) _musicFade = 0f;

            float normPeak = Clamp((peak - 0.01f) / 0.35f, 0f, 1f);
            float eRate = (normPeak > _musicEnergy) ? 10.0f : 3.2f;
            _musicEnergy += (normPeak - _musicEnergy) * (1f - (float)Math.Exp(-eRate * dt));

            if (_musicFade > 0.005f)
            {
                // Steady gentle angular speed; audio energy only modulates motion amplitude, never phase speed.
                _musicBeatPhase += 4.8f * dt;
                if (_musicBeatPhase > 628.318f) _musicBeatPhase -= 628.318f;
            }
        }

        private bool IsMusicVibeEligible()
        {
            if (!HostRoot._musicVibeEnabled || HostRoot._musicFade <= 0.01f) return false;
            if (HostRoot._paused || HostRoot._hiddenForFullscreen) return false;
            if (HostRoot._treatActive || HostRoot._laserActive || HostRoot._yarnActive || HostRoot._fishTugActive || HostRoot._socialSkitKind != 0) return false;
            if (_peekPhase != 0 || _welcomePhase != 0 || _carryPhase != 0 || _crushPhase != 0 || _flingPhase != 0 || _shooPhase != 0 || _perchTravelMode != 0 || _screenGlassActive || _spiderActive) return false;
            if (_overrideDuration > 0f || _typingGazeTimer > 0f || _isChasing || _catSpeedSmooth >= 18f) return false;
            if (_boxPhase == 2) return _state == CatState.WindowPeek;
            if (_boxPhase != 0) return false;
            return _state == CatState.Idle || _state == CatState.Sit || _state == CatState.WindowPeek;
        }

        private bool IsMusicVibeImmersed(Native.POINT cur)
        {
            return IsMusicVibeImmersed((float)cur.x, (float)cur.y);
        }

        private bool IsMusicVibeImmersed(float mx, float my)
        {
            if (!IsMusicVibeEligible() || HostRoot._musicFade <= 0.25f) return false;
            if (_boxPokeHappyTimer > 0f || _laserConfusedTimer > 0f || _imeAvoidActive) return false;
            if (_clipCarryTimer > 0f || _clipSpitTimer > 0f) return false;
            if (_pressOwnedByCat || _scruffPending || _boxPressPending) return false;
            if (IsCursorInPetZone(mx, my)) return false;
            float dx = mx - _catX;
            float dy = my - (_catY - 4f * _scale);
            float minDist = 72f * _scale;
            return (dx * dx + dy * dy) > (minDist * minDist);
        }

        private float GetMusicVibeImmersion(float mx, float my)
        {
            if (!IsMusicVibeImmersed(mx, my)) return 0f;
            return Clamp((HostRoot._musicFade - 0.25f) / 0.35f, 0f, 1f);
        }

        private void ApplyMusicVibeToPose(ref Pose3D pose, float imm, bool includeDeltas)
        {
            if (!IsMusicVibeEligible()) return;
            float fade = HostRoot._musicFade;
            float amt = fade * (0.45f + 0.55f * HostRoot._musicEnergy);
            float beatPhase = HostRoot._musicBeatPhase;
            float beat = (float)Math.Sin(beatPhase);
            float sway = (float)Math.Sin(beatPhase * 0.5f);
            float nodUnit = 0.5f + 0.5f * beat;
            float nod = nodUnit * (0.20f + 0.80f * nodUnit);

            if (includeDeltas)
            {
                // Pure rotational/ear/tail bobbing: NEVER alters HeadY or RootY so cat never clips bed roof!
                pose.HeadPitch += nod * 0.090f * amt;
                pose.HeadRoll += sway * 0.045f * amt;
                float earBounce = nod * 0.10f * amt;
                pose.EarLPitch += earBounce;
                pose.EarRPitch += earBounce * 0.88f;
            }
            pose.TailWave = Math.Max(pose.TailWave, 0.22f * amt);
            pose.TailPhase = beatPhase * 0.5f;

            if (imm > 0f)
            {
                if (includeDeltas)
                {
                    float keep = 1f - imm;
                    pose.EyeLookX *= keep;
                    pose.EyeLookY *= keep;
                    pose.HeadYaw *= keep;
                }
                else if (imm >= 0.999f)
                {
                    pose.EyeLookX = 0f;
                    pose.EyeLookY = 0f;
                    pose.HeadYaw = 0f;
                }
                float targetHappy = 0.81f + 0.03f * sway;
                pose.EyeHappy = Math.Max(pose.EyeHappy, targetHappy * imm);
                pose.EyeOpen = Math.Min(pose.EyeOpen, 1f - 0.84f * (imm * imm));
            }
        }

        private void StepMusicNote(float dt)
        {
            if (_musicNoteActive)
            {
                _musicNoteAge += dt;
                if (_musicNoteAge >= MusicNoteDuration)
                {
                    _musicNoteActive = false;
                    _musicNoteAge = 0f;
                }
            }

            if (IsMusicVibeEligible() && HostRoot._musicVibeActive)
            {
                _musicNoteTimer -= dt;
                if (_musicNoteTimer <= 0f)
                {
                    _musicNoteActive = true;
                    _musicNoteAge = 0f;
                    _musicNoteGlyph = (_rng.Next(2) == 0) ? 0 : 1;
                    _musicNoteSide = (_rng.Next(2) == 0) ? -1f : 1f;
                    _musicNoteGold = (_accessory == CatAccessory.Headphones);
                    _musicNoteTimer = RollRange(2.5f, 4.0f);
                    _forceRender = true;
                }
            }
            else if (_musicNoteTimer < 1.2f)
            {
                _musicNoteTimer = RollRange(1.2f, 2.2f);
            }
        }

        private static void DrawMusicNoteOverlay(Graphics g, float cx, float cy, float scale, float age, float dur, int glyph, float side, bool gold)
        {
            if (g == null || dur <= 0.01f) return;
            float u = Clamp(age / dur, 0f, 1f);
            float alpha;
            if (u < 0.16f) alpha = u / 0.16f;
            else if (u > 0.62f) alpha = Clamp((1f - u) / 0.38f, 0f, 1f);
            else alpha = 1f;
            if (alpha <= 0.02f) return;

            float nx = cx + side * (22f + u * 8f) * scale + (float)Math.Sin(u * Math.PI * 2.2) * 3.8f * scale;
            float ny = cy - (34f + u * 26f) * scale;
            float r = Math.Max(2.2f, 3.3f * scale);

            Color fill = gold
                ? Color.FromArgb((int)(218f * alpha), 245, 192, 72)
                : Color.FromArgb((int)(205f * alpha), 116, 174, 240);
            Color glow = gold
                ? Color.FromArgb((int)(96f * alpha), 255, 224, 130)
                : Color.FromArgb((int)(84f * alpha), 212, 236, 255);
            float strokeW = Math.Max(1.3f, 1.8f * scale);

            g.SmoothingMode = System.Drawing.Drawing2D.SmoothingMode.AntiAlias;
            using (SolidBrush glBr = new SolidBrush(glow))
            using (SolidBrush flBr = new SolidBrush(fill))
            using (Pen stemPen = new Pen(fill, strokeW))
            using (Pen glowPen = new Pen(glow, strokeW + 2.0f))
            {
                stemPen.StartCap = System.Drawing.Drawing2D.LineCap.Round;
                stemPen.EndCap = System.Drawing.Drawing2D.LineCap.Round;
                glowPen.StartCap = System.Drawing.Drawing2D.LineCap.Round;
                glowPen.EndCap = System.Drawing.Drawing2D.LineCap.Round;

                if (glyph == 0)
                {
                    // Single eighth note
                    g.FillEllipse(glBr, nx - r - 1.5f, ny - r * 0.78f - 1.5f, (r + 1.5f) * 2f, (r * 0.78f + 1.5f) * 2f);
                    g.DrawLine(glowPen, nx + r * 0.72f, ny - r * 0.1f, nx + r * 0.72f, ny - r * 3.1f);
                    g.FillEllipse(flBr, nx - r, ny - r * 0.78f, r * 2f, r * 1.56f);
                    g.DrawLine(stemPen, nx + r * 0.72f, ny - r * 0.1f, nx + r * 0.72f, ny - r * 3.1f);
                    g.DrawBezier(stemPen,
                        nx + r * 0.72f, ny - r * 3.1f,
                        nx + r * 2.3f, ny - r * 2.6f,
                        nx + r * 2.5f, ny - r * 1.5f,
                        nx + r * 1.5f, ny - r * 1.0f);
                }
                else
                {
                    // Beamed pair of eighth notes
                    float x1 = nx - r * 1.3f;
                    float x2 = nx + r * 1.3f;
                    float y1 = ny + r * 0.25f;
                    float y2 = ny - r * 0.25f;
                    float top1 = y1 - r * 2.8f;
                    float top2 = y2 - r * 2.8f;

                    g.DrawLine(glowPen, x1 + r * 0.68f, top1, x2 + r * 0.68f, top2);
                    g.FillEllipse(flBr, x1 - r * 0.88f, y1 - r * 0.68f, r * 1.76f, r * 1.36f);
                    g.FillEllipse(flBr, x2 - r * 0.88f, y2 - r * 0.68f, r * 1.76f, r * 1.36f);
                    g.DrawLine(stemPen, x1 + r * 0.68f, y1 - r * 0.1f, x1 + r * 0.68f, top1);
                    g.DrawLine(stemPen, x2 + r * 0.68f, y2 - r * 0.1f, x2 + r * 0.68f, top2);
                    using (Pen beamPen = new Pen(fill, Math.Max(1.8f, 2.5f * scale)))
                    {
                        beamPen.StartCap = System.Drawing.Drawing2D.LineCap.Round;
                        beamPen.EndCap = System.Drawing.Drawing2D.LineCap.Round;
                        g.DrawLine(beamPen, x1 + r * 0.68f, top1, x2 + r * 0.68f, top2);
                    }
                }
            }
        }

        // =====================================================================
        // Wave 6 Module 3: Ctrl+C -> Ctrl+V Courier (ZERO Clipboard API access!)
        // =====================================================================
        private int _pendingClipCopy = 0;
        private int _pendingClipPaste = 0;
        private float _clipEventDebounce = 0f;
        private ClipParcelForm _clipParcelForm;

        // Per-cat carry state
        private float _clipCarryTimer = 0f;
        private float _clipCarryAge = 0f;
        private float _clipTrotTimer = 0f;
        private float _clipTrotTargetX = 0f;
        private float _clipTrotTargetY = 0f;
        private float _clipSpitTimer = 0f;
        private float _clipEarPerkTimer = 0f;

        private bool IsCatEligibleForClipCarry(CatOverlayForm cat)
        {
            if (cat == null || cat.IsDisposed || !cat.Visible) return false;
            if (cat._screenGlassActive || cat._peekPhase != 0 || cat._welcomePhase != 0) return false;
            if (cat._carryPhase != 0 || cat._crushPhase != 0 || cat._flingPhase != 0 || cat._shooPhase == 1) return false;
            if (cat._state == CatState.Sleep || cat._state == CatState.LieDown) return false;
            return true;
        }

        private void ClearClipCarry()
        {
            if (_clipCarryTimer > 0f || _clipTrotTimer > 0f || _clipSpitTimer > 0f || _clipEarPerkTimer > 0f)
            {
                _clipCarryTimer = 0f;
                _clipCarryAge = 0f;
                _clipTrotTimer = 0f;
                _clipSpitTimer = 0f;
                _clipEarPerkTimer = 0f;
                _blendedPose.MouthFish = 0f;
                _forceRender = true;
            }
        }

        private void CancelClipCourier()
        {
            if (!IsPrimary) { _host.CancelClipCourier(); return; }
            System.Threading.Interlocked.Exchange(ref _pendingClipCopy, 0);
            System.Threading.Interlocked.Exchange(ref _pendingClipPaste, 0);
            ClearClipCarry();
            if (_partnerCat != null && !_partnerCat.IsDisposed) _partnerCat.ClearClipCarry();
            if (_clipParcelForm != null && !_clipParcelForm.IsDisposed) _clipParcelForm.HideImmediate();
        }

        private void UpdateClipCourierCoordinator(float dt, Native.POINT cur, bool partnerActive, CatOverlayForm partner)
        {
            if (!IsPrimary) return;
            if (_clipEventDebounce > 0f) _clipEventDebounce = Math.Max(0f, _clipEventDebounce - dt);

            int copyEv = System.Threading.Interlocked.Exchange(ref _pendingClipCopy, 0);
            int pasteEv = System.Threading.Interlocked.Exchange(ref _pendingClipPaste, 0);

            if (_paused || _hiddenForFullscreen || _treatActive || _laserActive || _yarnActive || _fishTugActive || IsScreenGlassActive || IsSpiderRightingActive)
            {
                if (_clipCarryTimer > 0f || (partnerActive && partner._clipCarryTimer > 0f) || (_clipParcelForm != null && _clipParcelForm.IsActive))
                {
                    CancelClipCourier();
                }
                return;
            }

            if (copyEv != 0 && _clipEventDebounce <= 0f)
            {
                _clipEventDebounce = 0.22f;
                HandleClipCopyEvent(cur, partnerActive, partner);
            }
            if (pasteEv != 0)
            {
                HandleClipPasteEvent(cur, partnerActive, partner);
            }

            if (_clipParcelForm != null && !_clipParcelForm.IsDisposed && _clipParcelForm.IsActive)
            {
                _clipParcelForm.Advance(dt);
            }
        }

        private void HandleClipCopyEvent(Native.POINT cur, bool partnerActive, CatOverlayForm partner)
        {
            CatOverlayForm chosen = null;
            if (_clipCarryTimer > 0f && IsCatEligibleForClipCarry(this)) chosen = this;
            else if (partnerActive && partner._clipCarryTimer > 0f && IsCatEligibleForClipCarry(partner)) chosen = partner;
            else
            {
                bool pOk = IsCatEligibleForClipCarry(this);
                bool sOk = partnerActive && IsCatEligibleForClipCarry(partner);
                if (pOk && sOk)
                {
                    float pd = (this._catX - cur.x) * (this._catX - cur.x) + (this._catY - cur.y) * (this._catY - cur.y);
                    float sd = (partner._catX - cur.x) * (partner._catX - cur.x) + (partner._catY - cur.y) * (partner._catY - cur.y);
                    chosen = (sd < pd) ? partner : this;
                }
                else if (pOk) chosen = this;
                else if (sOk) chosen = partner;
            }
            if (chosen == null) return;

            chosen._clipCarryTimer = 14.0f;
            chosen._clipCarryAge = 0f;
            chosen._clipSpitTimer = 0f;
            chosen._clipEarPerkTimer = 0.35f;
            chosen._forceRender = true;

            // Only trot toward mouse if peacefully idle on the desktop floor; perched or boxed cats stay put proudly!
            bool onGroundIdle = (chosen._boxPhase == 0 && chosen._perchPhase == 0 && !chosen._selfPlayMode && chosen._shooPhase == 0
                                 && chosen._carryPhase == 0 && (chosen._state == CatState.Idle || chosen._state == CatState.Sit || chosen._state == CatState.Walk));
            if (onGroundIdle)
            {
                Rectangle wa = GetWorkAreaFast(cur);
                float side = (chosen._catX >= cur.x) ? 1f : -1f;
                float stopDist = 105f * chosen._scale;
                chosen._clipTrotTargetX = Clamp(cur.x + side * stopDist, wa.Left + 44f * chosen._scale, wa.Right - 44f * chosen._scale);
                chosen._clipTrotTargetY = Clamp(cur.y + 18f * chosen._scale, wa.Top + 44f * chosen._scale, wa.Bottom - 40f * chosen._scale);
                float dx = chosen._clipTrotTargetX - chosen._catX;
                float dy = chosen._clipTrotTargetY - chosen._catY;
                if (dx * dx + dy * dy > 36f * 36f * chosen._scale * chosen._scale)
                {
                    chosen._clipTrotTimer = 1.6f;
                }
            }
        }

        private void HandleClipPasteEvent(Native.POINT cur, bool partnerActive, CatOverlayForm partner)
        {
            CatOverlayForm carrier = null;
            if (_clipCarryTimer > 0f) carrier = this;
            else if (partnerActive && partner._clipCarryTimer > 0f) carrier = partner;
            if (carrier == null) return;

            PointF mouthOff = CatSdfRenderer.GetMouthScreenOffset(carrier._skin, carrier._blendedPose, carrier._yawDeg, carrier._scale);
            float sx = carrier._catX + mouthOff.X;
            float sy = carrier._catY - carrier._pounceArcLift + mouthOff.Y;

            // Prefer active OS typing caret (non-blocking snapshot), fallback to mouse pointer
            float tx = cur.x;
            float ty = cur.y;
            CaretTracker ct = SharedCaret;
            if (ct != null)
            {
                float cx, cy;
                long ageMs;
                if (ct.TryGetCaret(out cx, out cy, out ageMs) && ageMs <= 4500L)
                {
                    tx = cx;
                    ty = cy;
                }
            }

            carrier._clipCarryTimer = 0f;
            carrier._clipCarryAge = 0f;
            carrier._clipTrotTimer = 0f;
            carrier._clipSpitTimer = 0.25f;
            Pose3D bp = carrier._blendedPose;
            bp.MouthFish = 0f;
            carrier._blendedPose = bp;
            carrier._forceRender = true;

            if (_clipParcelForm == null || _clipParcelForm.IsDisposed)
            {
                _clipParcelForm = new ClipParcelForm();
            }
            _clipParcelForm.Launch(sx, sy, tx, ty, carrier._scale);
            if (_clipParcelForm.IsHandleCreated)
            {
                Native.SetWindowPos(_clipParcelForm.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0,
                    Native.SWP_NOMOVE | Native.SWP_NOSIZE | Native.SWP_NOACTIVATE);
            }
            HostRoot.DiscoverEgg("ClipboardCourier");
        }

        private void StepClipCourier(float dt, Rectangle wa)
        {
            if (_clipEarPerkTimer > 0f) _clipEarPerkTimer = Math.Max(0f, _clipEarPerkTimer - dt);
            if (_clipSpitTimer > 0f) _clipSpitTimer = Math.Max(0f, _clipSpitTimer - dt);
            if (_clipCarryTimer <= 0f)
            {
                _clipTrotTimer = 0f;
                return;
            }

            _clipCarryAge += dt;
            _clipCarryTimer -= dt;
            if (_clipCarryTimer <= 0f)
            {
                ClearClipCarry();
                return;
            }

            if (_clipTrotTimer > 0f)
            {
                bool stillFree = (_boxPhase == 0 && _perchPhase == 0 && !_selfPlayMode && _shooPhase == 0 && _carryPhase == 0 && _peekPhase == 0 && _crushPhase == 0 && _flingPhase == 0);
                if (!stillFree)
                {
                    _clipTrotTimer = 0f;
                }
                else
                {
                    _clipTrotTimer -= dt;
                    float dx = _clipTrotTargetX - _catX;
                    float dy = _clipTrotTargetY - _catY;
                    float dist = (float)Math.Sqrt(dx * dx + dy * dy);
                    if (dist <= 10f * _scale || _clipTrotTimer <= 0f)
                    {
                        _clipTrotTimer = 0f;
                        _catVx = 0f;
                        _catVy = 0f;
                        _state = CatState.Sit;
                    }
                    else
                    {
                        Rectangle trotWa = wa;
                        try
                        {
                            Rectangle targetWa = Screen.FromPoint(new Point((int)Math.Round(_clipTrotTargetX), (int)Math.Round(_clipTrotTargetY))).WorkingArea;
                            if (!targetWa.IsEmpty) trotWa = targetWa;
                        }
                        catch { }
                        float spd = Math.Min(230f * _scale, dist * 3.2f + 80f * _scale);
                        float step = Math.Min(dist, spd * dt);
                        _catX = Clamp(_catX + (dx / dist) * step, trotWa.Left + 38f * _scale, trotWa.Right - 38f * _scale);
                        _catY = Clamp(_catY + (dy / dist) * step, trotWa.Top + 42f * _scale, trotWa.Bottom - 36f * _scale);
                        _targetYawDeg = Clamp((dx >= 0f ? 42f : -42f), -65f, 65f);
                        _walkPhase += dt * 9.5f;
                        _state = CatState.Walk;
                    }
                }
            }
        }

        private void ApplyClipCourierToPose(ref Pose3D pose, bool includeDeltas)
        {
            if (includeDeltas && _clipEarPerkTimer > 0f)
            {
                float p = Clamp(_clipEarPerkTimer / 0.35f, 0f, 1f);
                pose.EarLPitch += p * 0.24f;
                pose.EarRPitch += p * 0.24f;
            }
            if (_clipCarryTimer > 0f)
            {
                float popIn = 1f;
                if (_clipCarryAge < 0.18f)
                {
                    float u = Clamp(_clipCarryAge / 0.18f, 0f, 1f);
                    float c1 = 1.70158f;
                    float c3 = c1 + 1f;
                    float um = u - 1f;
                    popIn = Clamp(1f + c3 * um * um * um + c1 * um * um, 0f, 1f);
                }
                float retract = (_clipCarryTimer < 0.6f) ? Clamp(_clipCarryTimer / 0.6f, 0f, 1f) : 1f;
                float mouthFish = Clamp(popIn * retract, 0f, 1f);
                pose.MouthFish = Math.Max(pose.MouthFish, mouthFish);
                pose.MouthOpen = Math.Max(pose.MouthOpen, 0.24f * mouthFish);
                if (_boxPhase == 2 || _perchPhase != 0)
                {
                    // Steady proud hold without distracting head wobble; soft happy eyes only.
                    pose.EyeHappy = Math.Max(pose.EyeHappy, 0.34f);
                }
            }
            if (_clipSpitTimer > 0f)
            {
                float u = 1f - Clamp(_clipSpitTimer / 0.25f, 0f, 1f);
                float flick = (float)Math.Sin(u * Math.PI);
                if (includeDeltas)
                {
                    pose.HeadPitch -= flick * 0.22f;
                }
                pose.MouthOpen = Math.Max(pose.MouthOpen, flick * 0.45f);
                pose.EyeHappy = Math.Max(pose.EyeHappy, 0.65f * flick);
            }
        }

        private static void DrawWave6CatOverlays(
            Graphics g, float cx, float cy, float scale, float globalTime,
            bool hasNote, float noteAge, float noteDur, int noteGlyph, float noteSide, bool noteGold,
            bool hasUmbrella)
        {
            if (hasNote)
            {
                DrawMusicNoteOverlay(g, cx, cy, scale, noteAge, noteDur, noteGlyph, noteSide, noteGold);
            }
            if (hasUmbrella)
            {
                WeatherOverlayForm.DrawMiniUmbrella(g, cx, cy, scale, globalTime);
            }
        }

        // =====================================================================
        // Wave 6 Module 4: Breaking the Fourth Wall (Press-to-Screen Glass)
        // =====================================================================
        private ScreenGlassForm _screenGlassForm;
        private bool _screenGlassActive = false;
        private CatOverlayForm _screenGlassCat = null;
        private bool _screenGlassRestoredCat = false;
        private bool _screenGlassEggAwarded = false;
        private float _screenGlassCooldown = 195f;
        private bool _screenGlassCooldownInit = false;
        private float _screenGlassIdleSec = 0f;

        internal bool IsScreenGlassActive
        {
            get { return HostRoot._screenGlassForm != null && !HostRoot._screenGlassForm.IsDisposed && HostRoot._screenGlassForm.IsActive; }
        }

        internal bool IsScreenGlassPlaying()
        {
            return IsScreenGlassActive
                || HostRoot._screenGlassActive
                || (HostRoot._partnerCat != null && !HostRoot._partnerCat.IsDisposed && HostRoot._partnerCat._screenGlassActive);
        }

        private float RollScreenGlassCooldown(bool firstTime)
        {
            return firstTime ? RollRange(180f, 250f) : RollRange(195f, 300f);
        }

        private bool CanStartScreenGlass(CatOverlayForm cat, bool manual)
        {
            if (cat == null || cat.IsDisposed) return false;
            if (!manual && !cat.Visible) return false;
            if (HostRoot._paused || HostRoot._hiddenForFullscreen) return false;
            if (HostRoot.IsScreenGlassActive) return false;
            if (!manual)
            {
                if (HostRoot._treatActive || HostRoot._treatPopFading || HostRoot._laserActive || HostRoot._yarnActive || HostRoot._fishTugActive || HostRoot._socialSkitKind != 0) return false;
                if (cat._boxPhase != 0 || cat._peekPhase != 0 || cat._welcomePhase != 0 || cat._carryPhase != 0 || cat._crushPhase != 0 || cat._flingPhase != 0 || cat._shooPhase != 0 || cat._spiderActive) return false;
                if (cat._selfPlayMode || cat._perchPhase != 0 || cat._perchTravelMode != 0 || cat._pouncePhase != 0 || cat._carrySnapSettling) return false;
                if (cat._overrideDuration > 0f || cat._imeAvoidActive || cat._clipCarryTimer > 0f) return false;
                if (cat._state != CatState.Idle && cat._state != CatState.Sit) return false;
            }
            return true;
        }

        internal void TriggerScreenGlassFromUi(CatOverlayForm preferredCat)
        {
            if (!IsPrimary) { _host.TriggerScreenGlassFromUi(preferredCat ?? this); return; }
            if (_paused || _hiddenForFullscreen) return;

            // Stop active toys so the close-up feels clean and unobstructed
            if (_treatActive || _treatPopFading) CancelTreatStick(!_treatStartedEating);
            if (_laserActive) StopLaserPointer(false);
            if (_yarnActive) StopYarnBall(true);
            CancelFishTug();
            CancelSpiderRightingAll(true);
            CancelSocialSkit();
            CancelClipCourier();
            if (IsScreenGlassActive) CancelScreenGlass();

            CatOverlayForm chosen = preferredCat;
            if (chosen == null || chosen.IsDisposed || (!chosen.IsPrimary && (!_dualCatEnabled || !chosen.Visible)))
            {
                chosen = this;
            }
            StartScreenGlass(chosen);
        }

        private void StartScreenGlass(CatOverlayForm cat)
        {
            if (cat == null || cat.IsDisposed) return;
            cat.CancelPeekaboo(true);
            cat.CancelWelcomeBack();
            cat.ExitCatBox(true);
            if (cat._selfPlayMode) cat.ExitSelfPlayMode(false);
            if (cat._shooPhase != 0) cat.RecallFromCorner(false);
            if (cat._perchPhase != 0)
            {
                cat._perchPhase = 0;
                cat._windowAnchor.Detach();
            }
            cat._perchTravelMode = 0;
            cat.ClearClipCarry();
            cat._carryPhase = 0;
            cat._crushPhase = 0;
            cat._flingPhase = 0;
            cat.SetClickThrough(true);
            cat.SafeReleaseOwnCapture();

            Rectangle wa = cat.GetWorkAreaFast(new Native.POINT { x = (int)Math.Round(cat._catX), y = (int)Math.Round(cat._catY) });
            if (wa.IsEmpty) wa = GetPrimaryWorkAreaSafe();

            if (_screenGlassForm == null || _screenGlassForm.IsDisposed)
            {
                _screenGlassForm = new ScreenGlassForm();
            }

            _screenGlassCat = cat;
            _screenGlassRestoredCat = false;
            _screenGlassEggAwarded = false;
            _screenGlassCooldown = RollScreenGlassCooldown(false);
            cat._screenGlassActive = true;
            cat.Hide();
            if (SharedGpu != null) SharedGpu.ResetSlot(cat.SlotIndex);

            Bitmap customFrame = null;
            if (cat._customSkin != null && cat._customSkin.Fallback != null
                && cat._customSkin.Fallback.Frames != null && cat._customSkin.Fallback.Frames.Length > 0)
            {
                customFrame = cat._customSkin.Fallback.Frames[0];
            }
            _screenGlassForm.StartShow(wa, cat._catX, cat._scale, cat._skin, cat._accessory, _nightWarmth, customFrame);
            if (_screenGlassForm.IsHandleCreated)
            {
                Native.SetWindowPos(_screenGlassForm.Handle, Native.HWND_TOPMOST, 0, 0, 0, 0,
                    Native.SWP_NOMOVE | Native.SWP_NOSIZE | Native.SWP_NOACTIVATE);
            }
            RefreshScreenGlassMenuItem();
        }

        internal void CancelScreenGlass()
        {
            if (!IsPrimary) { _host.CancelScreenGlass(); return; }
            if (_screenGlassForm != null && !_screenGlassForm.IsDisposed)
            {
                _screenGlassForm.HideImmediate();
            }
            RestoreScreenGlassCat();
            RefreshScreenGlassMenuItem();
        }

        private void RestoreScreenGlassCat()
        {
            CatOverlayForm cat = _screenGlassCat;
            _screenGlassCat = null;
            _screenGlassRestoredCat = true;
            _screenGlassEggAwarded = false;
            if (cat == null || cat.IsDisposed) return;

            cat._screenGlassActive = false;
            bool shouldShow = !_paused && !_hiddenForFullscreen && (cat.IsPrimary || _dualCatEnabled);
            if (shouldShow)
            {
                Rectangle wa = cat.GetWorkAreaFast(new Native.POINT { x = (int)Math.Round(cat._catX), y = (int)Math.Round(cat._catY) });
                if (wa.IsEmpty) wa = GetPrimaryWorkAreaSafe();
                cat._catX = Clamp(cat._catX, wa.Left + 52f * cat._scale, wa.Right - 52f * cat._scale);
                cat._catY = Clamp(cat._catY, wa.Top + 52f * cat._scale, wa.Bottom - 44f * cat._scale);
                cat._state = CatState.Sit;
                cat._stateTime = 0f;
                cat._forceRender = true;
                if (!cat.Visible) cat.Show();
                EnsureCatOnTop(cat, true);
                SyncCatBoxZOrder();
            }
        }

        private void UpdateScreenGlassCoordinator(float dt, Native.POINT cur, float moveDelta, bool anyInputEvent, bool partnerActive, CatOverlayForm partner)
        {
            if (!IsPrimary) return;
            if (!_screenGlassCooldownInit)
            {
                _screenGlassCooldown = RollScreenGlassCooldown(true);
                _screenGlassCooldownInit = true;
            }

            if (IsScreenGlassActive)
            {
                if (_paused || _hiddenForFullscreen || _treatActive || _laserActive || _yarnActive || _fishTugActive)
                {
                    CancelScreenGlass();
                    return;
                }
                _screenGlassForm.Advance(dt);
                if (!_screenGlassEggAwarded && _screenGlassForm.Elapsed >= ScreenGlassForm.PawStampTime)
                {
                    _screenGlassEggAwarded = true;
                    DiscoverEgg("GlassBoop");
                }
                if (!_screenGlassForm.IsActive)
                {
                    RestoreScreenGlassCat();
                    RefreshScreenGlassMenuItem();
                }
                else if (!_screenGlassRestoredCat && _screenGlassForm.Elapsed >= ScreenGlassForm.RestoreCatTime)
                {
                    // Restore desktop cat gracefully right as the shy close-up slips below the glass!
                    RestoreScreenGlassCat();
                }
                return;
            }

            if (_screenGlassCat != null)
            {
                RestoreScreenGlassCat();
            }

            if (_paused || _hiddenForFullscreen || _treatActive || _laserActive || _yarnActive || _fishTugActive || IsSpiderRightingActive) return;
            if (!_autoBigEggsEnabled) return;

            if (moveDelta > 2.5f || anyInputEvent) _screenGlassIdleSec = 0f;
            else _screenGlassIdleSec += dt;

            if (_screenGlassCooldown > 0f)
            {
                _screenGlassCooldown -= dt;
                return;
            }

            if (_screenGlassIdleSec < 2.5f || _leftDown) return;

            CatOverlayForm chosen = null;
            if (CanStartScreenGlass(this, false)) chosen = this;
            else if (partnerActive && CanStartScreenGlass(partner, false)) chosen = partner;
            if (chosen == null) return;

            StartScreenGlass(chosen);
        }

        // =====================================================================
        // Wave 7 Module 1: Golden Dried Fish Tug-of-War (Single & Dual Cat)
        // =====================================================================
        private FishTugForm _fishTugForm;
        private ToolStripMenuItem _miFishTugToggle;
        private ToolStripMenuItem _miSpiderToggle;
        private bool _fishTugActive = false;
        private bool _fishTugIsDual = false;
        private int _fishTugPhase = 0; // 0=none, 1=drop arc, 2=cats sprint, 3=tug/showoff, 4=snap tumble, 5=chew halves/whole
        private float _fishTugTimer = 0f;
        private float _fishTugStartX = 0f, _fishTugStartY = 0f;
        private float _fishTugX = 0f, _fishTugY = 0f;
        private float _fishTugFloorY = 0f;
        private float _fishTugCrumbTimer = 0f;
        private float _fishTugLeftX = 0f, _fishTugLeftY = 0f;
        private float _fishTugRightX = 0f, _fishTugRightY = 0f;
        private Rectangle _fishTugWorkArea = Rectangle.Empty;
        private int _pendingFishTugCancel = 0;
        private float _fishTugCooldown = 210f;
        private bool _fishTugCooldownInit = false;
        private bool _fishTugEggAwarded = false;
        private CatOverlayForm _fishTugLeftCat = null;
        private CatOverlayForm _fishTugRightCat = null;

        internal bool IsFishTugActive { get { return HostRoot._fishTugActive; } }

        private string GetFishTugLabel()
        {
            if (IsFishTugActive) return T("⏹ 收起大鱼干", "⏹ Put Away Fish");
            return T("🐟 扔条大鱼干", "🐟 Toss Golden Fish");
        }

        private float RollFishTugCooldown()
        {
            return RollRange(180f, 280f);
        }

        internal bool ToggleFishTug()
        {
            if (!IsPrimary) return _host.ToggleFishTug();
            if (_fishTugActive)
            {
                CancelFishTug();
                return true;
            }
            if (_paused || _hiddenForFullscreen) return false;
            return StartFishTug(true);
        }

        private void ComputeFishLandingSpot(Rectangle wa, out float fx, out float fy)
        {
            float marginX = 112f * _scale;
            fy = wa.Bottom - 36f * _scale;
            fx = wa.Left + wa.Width * 0.50f;
            Rectangle pwa = GetPrimaryWorkAreaSafe();
            bool bedVisible = _catBoxEnabled && _catBoxForm != null && !_catBoxForm.IsDisposed && _catBoxForm.Visible && wa.IntersectsWith(pwa);
            if (bedVisible)
            {
                float bx, by;
                CatBoxForm.ComputeBoxGeometry(pwa, _catBoxXRatio, _scale, out bx, out by);
                float avoidHalf = CatBoxForm.GetBedWidth(_catBedSkin, ResolveBedIsDouble(), _scale) * 0.5f + 98f * _scale;
                if (Math.Abs(fx - bx) < avoidHalf)
                {
                    float leftCand = bx - avoidHalf;
                    float rightCand = bx + avoidHalf;
                    if (leftCand - wa.Left >= wa.Right - rightCand)
                        fx = leftCand;
                    else
                        fx = rightCand;
                }
            }
            fx = Clamp(fx, wa.Left + marginX, wa.Right - marginX);
        }

        private bool StartFishTug(bool manual)
        {
            if (!IsPrimary) return false;
            if (_paused || _hiddenForFullscreen) return false;

            if (manual)
            {
                if (_treatActive || _treatPopFading) CancelTreatStick(!_treatStartedEating);
                if (_laserActive) StopLaserPointer(false);
                if (_yarnActive) StopYarnBall(true);
                CancelSocialSkit();
                CancelClipCourier();
                CancelScreenGlass();
                CancelSpiderRightingAll(true);
            }
            else
            {
                if (_treatActive || _treatPopFading || _laserActive || _yarnActive || IsScreenGlassActive || IsSpiderRightingActive || _socialSkitKind != 0)
                    return false;
            }

            bool partnerActive = _dualCatEnabled && _partnerCat != null && !_partnerCat.IsDisposed && _partnerCat.Visible;
            if (!manual && !partnerActive) return false;

            if (!manual)
            {
                if (!CanStartFishTugCat(this) || !CanStartFishTugCat(_partnerCat)) return false;
            }

            Rectangle wa = GetWorkAreaFast(new Native.POINT { x = (int)Math.Round(_catX), y = (int)Math.Round(_catY) });
            if (wa.IsEmpty) wa = GetPrimaryWorkAreaSafe();
            _fishTugWorkArea = wa;

            float landX, landY;
            ComputeFishLandingSpot(wa, out landX, out landY);
            _fishTugStartX = Clamp(landX + RollRange(-42f, 42f) * _scale, wa.Left + 80f * _scale, wa.Right - 80f * _scale);
            _fishTugStartY = wa.Top + Math.Max(70f * _scale, wa.Height * 0.22f);
            _fishTugX = _fishTugStartX;
            _fishTugY = _fishTugStartY;
            _fishTugFloorY = landY;
            _fishTugLeftX = landX;
            _fishTugLeftY = landY - 12f * _scale;
            _fishTugRightX = landX;
            _fishTugRightY = landY - 12f * _scale;

            _fishTugIsDual = partnerActive;
            if (_fishTugIsDual)
            {
                if (_catX <= _partnerCat._catX)
                {
                    _fishTugLeftCat = this;
                    _fishTugRightCat = _partnerCat;
                }
                else
                {
                    _fishTugLeftCat = _partnerCat;
                    _fishTugRightCat = this;
                }
            }
            else
            {
                _fishTugLeftCat = this;
                _fishTugRightCat = null;
            }

            InterruptForFishTug(_fishTugLeftCat);
            if (_fishTugRightCat != null) InterruptForFishTug(_fishTugRightCat);

            if (_fishTugForm == null || _fishTugForm.IsDisposed) _fishTugForm = new FishTugForm();
            _fishTugForm.ResetCrumbs();

            _fishTugActive = true;
            _fishTugPhase = 1;
            _fishTugTimer = 0f;
            _fishTugCrumbTimer = 0f;
            _fishTugEggAwarded = false;
            _fishTugCooldown = RollFishTugCooldown();
            System.Threading.Interlocked.Exchange(ref _pendingFishTugCancel, 0);

            _fishTugForm.RenderWhole(_fishTugX, _fishTugY, _fishTugFloorY, _scale, -14f, 1f, 1f, false, _globalTime, true);
            SyncCatBoxZOrder();
            RefreshFishUi(false);
            return true;
        }

        private bool CanStartFishTugCat(CatOverlayForm cat)
        {
            if (cat == null || cat.IsDisposed || !cat.Visible) return false;
            if (cat._boxPhase != 0 || cat._peekPhase != 0 || cat._welcomePhase != 0 || cat._carryPhase != 0 || cat._crushPhase != 0 || cat._flingPhase != 0 || cat._shooPhase != 0 || cat._spiderActive || cat._screenGlassActive) return false;
            if (cat._selfPlayMode || cat._perchPhase != 0 || cat._perchTravelMode != 0 || cat._pouncePhase != 0 || cat._carrySnapSettling || cat._overrideDuration > 0f || cat._clipCarryTimer > 0f) return false;
            return (cat._state == CatState.Idle || cat._state == CatState.Sit);
        }

        private void InterruptForFishTug(CatOverlayForm cat)
        {
            if (cat == null || cat.IsDisposed) return;
            cat._scruffPending = false;
            cat._boxPressPending = false;
            cat._pressOwnedByCat = false;
            cat.ClearPendingCatPress();
            cat.SafeReleaseOwnCapture();
            cat.SetClickThrough(true);
            cat.ExitCatBox(true);
            cat.CancelPeekaboo(true);
            cat.CancelWelcomeBack();
            cat.ClearClipCarry();
            if (cat._selfPlayMode) cat.ExitSelfPlayMode(false);
            if (cat._shooPhase != 0) cat.RecallFromCorner(false);
            if (cat._perchPhase != 0) { cat._perchPhase = 0; cat._windowAnchor.Detach(); }
            cat._perchTravelMode = 0;
            cat._carryPhase = 0;
            cat._carrySnapActive = false;
            cat._carrySnapSettling = false;
            cat._flingPhase = 0;
            cat._pouncePhase = 0;
            cat._pounceArcLift = 0f;
            cat._skidPhase = 0;
            cat._imeAvoidActive = false;
            cat._imeAvoidHoldTimer = 0f;
            cat._isExhausted = false;
            cat._stamina = 1.0f;
            cat._overrideDuration = 0f;
            cat._isChasing = false;
            cat._catVx = 0f;
            cat._catVy = 0f;
            cat._state = CatState.Run;
            cat._stateTime = 0f;
            cat._forceRender = true;
        }

        internal void CancelFishTug()
        {
            if (!IsPrimary) { _host.CancelFishTug(); return; }
            bool wasActive = _fishTugActive;
            CatOverlayForm leftCat = _fishTugLeftCat;
            CatOverlayForm rightCat = _fishTugRightCat;
            _fishTugActive = false;
            _fishTugPhase = 0;
            _fishTugTimer = 0f;
            _fishTugIsDual = false;
            _fishTugLeftCat = null;
            _fishTugRightCat = null;
            System.Threading.Interlocked.Exchange(ref _pendingFishTugCancel, 0);

            if (_fishTugForm != null && !_fishTugForm.IsDisposed) _fishTugForm.HideImmediate();
            if (wasActive)
            {
                _peekRotDeg = 0f;
                _pounceArcLift = 0f;
                _catVx = 0f; _catVy = 0f;
                if (_crushPhase == 0 && _carryPhase == 0) { _state = CatState.Sit; _stateTime = 0f; }
                _forceRender = true;
                if (_partnerCat != null && !_partnerCat.IsDisposed)
                {
                    _partnerCat._peekRotDeg = 0f;
                    _partnerCat._pounceArcLift = 0f;
                    if (_partnerCat._crushPhase == 0 && _partnerCat._carryPhase == 0)
                    {
                        _partnerCat._catVx = 0f; _partnerCat._catVy = 0f;
                        _partnerCat._state = CatState.Sit; _partnerCat._stateTime = 0f;
                    }
                    _partnerCat._forceRender = true;
                }
                if (leftCat != null && !leftCat.IsDisposed && leftCat != this && leftCat != _partnerCat)
                {
                    leftCat._peekRotDeg = 0f;
                    leftCat._pounceArcLift = 0f;
                    leftCat._forceRender = true;
                }
                if (rightCat != null && !rightCat.IsDisposed && rightCat != this && rightCat != _partnerCat)
                {
                    rightCat._peekRotDeg = 0f;
                    rightCat._pounceArcLift = 0f;
                    rightCat._forceRender = true;
                }
                SyncCatBoxZOrder();
                RefreshFishUi(false);
            }
        }

        private void UpdateFishTugCoordinator(float dt, bool partnerActive, CatOverlayForm partner)
        {
            if (!IsPrimary) return;
            if (!_fishTugCooldownInit)
            {
                _fishTugCooldown = RollFishTugCooldown();
                _fishTugCooldownInit = true;
            }

            if (System.Threading.Interlocked.Exchange(ref _pendingFishTugCancel, 0) != 0 && _fishTugActive)
            {
                CancelFishTug();
                return;
            }

            if (!_fishTugActive)
            {
                if (_paused || _hiddenForFullscreen || !partnerActive || _treatActive || _laserActive || _yarnActive || IsScreenGlassActive || IsSpiderRightingActive || _socialSkitKind != 0)
                    return;
                if (!_autoBigEggsEnabled) return;
                _fishTugCooldown -= dt;
                if (_fishTugCooldown <= 0f)
                {
                    _fishTugCooldown = RollFishTugCooldown();
                    if (CanStartFishTugCat(this) && CanStartFishTugCat(partner))
                    {
                        StartFishTug(false);
                    }
                }
                return;
            }

            if (_paused || _hiddenForFullscreen || _treatActive || _laserActive || _yarnActive || IsScreenGlassActive || IsSpiderRightingActive)
            {
                CancelFishTug();
                return;
            }

            if (_fishTugIsDual && (!partnerActive || _fishTugLeftCat == null || _fishTugRightCat == null || _fishTugLeftCat.IsDisposed || _fishTugRightCat.IsDisposed))
            {
                CancelFishTug();
                return;
            }

            Rectangle wa = _fishTugWorkArea.IsEmpty ? GetPrimaryWorkAreaSafe() : _fishTugWorkArea;
            float s = _scale;
            float minX = wa.Left + 44f * s;
            float maxX = Math.Max(minX, wa.Right - 44f * s);
            float floorY = _fishTugFloorY;

            _fishTugTimer += dt;
            if (_fishTugForm == null || _fishTugForm.IsDisposed) _fishTugForm = new FishTugForm();
            _fishTugForm.StepCrumbs(dt, s);

            if (_fishTugPhase == 1)
            {
                // Beat 1: Golden fish falls in a playful arc to work-area floor center (0.55s)
                float u = Clamp(_fishTugTimer / 0.55f, 0f, 1f);
                float endX = Clamp(_fishTugStartX, wa.Left + 112f * s, wa.Right - 112f * s);
                _fishTugX = _fishTugStartX + (endX - _fishTugStartX) * u;
                float gravityDrop = u * u;
                float bounce = (u > 0.78f) ? ((float)Math.Sin(((u - 0.78f) / 0.22f) * Math.PI) * 18f * s) : 0f;
                _fishTugY = _fishTugStartY + (floorY - 12f * s - _fishTugStartY) * gravityDrop - bounce;
                _fishTugLeftX = _fishTugX;
                _fishTugRightX = _fishTugX;
                float rot = -18f + 18f * u + ((u > 0.78f) ? (float)Math.Sin(u * 28f) * 6f : 0f);
                _fishTugForm.RenderWhole(_fishTugX, _fishTugY, floorY, s, rot, 1f, 1f, false, _globalTime, true);

                // Cats immediately start sprinting toward the falling fish!
                MoveCatTowardFish(_fishTugLeftCat, _fishTugIsDual ? (endX - 46f * s) : (endX - 18f * s), floorY - 2f * s, dt, minX, maxX, wa);
                if (_fishTugRightCat != null)
                    MoveCatTowardFish(_fishTugRightCat, endX + 46f * s, floorY - 2f * s, dt, minX, maxX, wa);

                if (u >= 1f)
                {
                    _fishTugX = endX;
                    _fishTugY = floorY - 12f * s;
                    _fishTugPhase = 2;
                    _fishTugTimer = 0f;
                }
            }
            else if (_fishTugPhase == 2)
            {
                // Beat 2: Finish sprinting into tug/pickup positions
                float tLX = _fishTugIsDual ? (_fishTugX - 46f * s) : (_fishTugX - 18f * s);
                float tRX = _fishTugX + 46f * s;
                float dL = MoveCatTowardFish(_fishTugLeftCat, tLX, floorY - 2f * s, dt, minX, maxX, wa);
                float dR = (_fishTugRightCat != null) ? MoveCatTowardFish(_fishTugRightCat, tRX, floorY - 2f * s, dt, minX, maxX, wa) : 0f;
                _fishTugForm.RenderWhole(_fishTugX, _fishTugY, floorY, s, 0f, 1f, 1f, false, _globalTime, true);

                bool arrived = (dL <= 14f * s && dR <= 14f * s) || (_fishTugTimer >= 2.2f);
                if (arrived)
                {
                    _fishTugPhase = 3;
                    _fishTugTimer = 0f;
                    _fishTugLeftX = _fishTugX;
                    if (_fishTugLeftCat != null) { _fishTugLeftCat._catVx = 0f; _fishTugLeftCat._catVy = 0f; _fishTugLeftCat._targetYawDeg = 72f; _fishTugLeftCat._facingX = 1f; }
                    if (_fishTugRightCat != null) { _fishTugRightCat._catVx = 0f; _fishTugRightCat._catVy = 0f; _fishTugRightCat._targetYawDeg = -72f; _fishTugRightCat._facingX = -1f; }
                    if (_soundEnabled) CatSound.PlayMeow(0.45f, GetActiveMeowWav());
                }
            }
            else if (_fishTugPhase == 3)
            {
                if (_fishTugIsDual)
                {
                    // Beat 3 (Dual): 2.1s high-energy tug-of-war!
                    float u = Clamp(_fishTugTimer / 2.1f, 0f, 1f);
                    float freq = 22f + 16f * u;
                    float jitter = (float)Math.Sin(_fishTugTimer * freq) * (4.5f + 4.5f * u) * s;
                    float tugBias = (float)Math.Sin(_fishTugTimer * 4.2f) * 14f * s;
                    float centerFishX = Clamp(_fishTugLeftX + tugBias + jitter * 0.6f, wa.Left + 110f * s, wa.Right - 110f * s);
                    float fishY = floorY - 19f * s + (float)Math.Abs(Math.Sin(_fishTugTimer * freq)) * 3.0f * s;
                    float stretch = 1.0f + (0.08f + 0.14f * u) + 0.04f * (float)Math.Abs(Math.Sin(_fishTugTimer * freq));
                    float fishRot = (float)Math.Sin(_fishTugTimer * 18f) * 4.5f;

                    _fishTugLeftCat._catX = Clamp(centerFishX - (46f + 6f * u) * s, minX, maxX);
                    _fishTugLeftCat._catY = floorY - 2f * s;
                    _fishTugLeftCat._state = CatState.Walk;
                    _fishTugLeftCat._walkPhase += dt * 19f;
                    _fishTugLeftCat._targetYawDeg = 76f;
                    _fishTugLeftCat._facingX = 1f;

                    _fishTugRightCat._catX = Clamp(centerFishX + (46f + 6f * u) * s, minX, maxX);
                    _fishTugRightCat._catY = floorY - 2f * s;
                    _fishTugRightCat._state = CatState.Walk;
                    _fishTugRightCat._walkPhase += dt * 19f;
                    _fishTugRightCat._targetYawDeg = -76f;
                    _fishTugRightCat._facingX = -1f;

                    _fishTugX = centerFishX;
                    _fishTugY = fishY;
                    _fishTugForm.RenderWhole(centerFishX, fishY, floorY, s, fishRot, stretch, 1f, u > 0.25f, _globalTime, true);

                    if (_fishTugTimer >= 2.1f)
                    {
                        // SNAP! ("啪！")
                        _fishTugPhase = 4;
                        _fishTugTimer = 0f;
                        _fishTugLeftX = centerFishX - 18f * s;
                        _fishTugRightX = centerFishX + 18f * s;
                        _fishTugLeftY = fishY;
                        _fishTugRightY = fishY;
                        for (int ci = 0; ci < 6; ci++)
                            _fishTugForm.SpawnCrumb(centerFishX, fishY, s, (ci % 2 == 0) ? -1f : 1f);
                        if (_soundEnabled) CatSound.PlayMeow(0.55f, GetActiveMeowWav());
                    }
                }
                else
                {
                    // Beat 3 (Single): 1.0s proud head wobble holding whole golden fish!
                    float sway = (float)Math.Sin(_fishTugTimer * 9.5f);
                    _fishTugLeftCat._catX = Clamp(_fishTugX - 16f * s, minX, maxX);
                    _fishTugLeftCat._catY = floorY - 2f * s;
                    _fishTugLeftCat._state = CatState.Sit;
                    _fishTugLeftCat._targetYawDeg = sway * 24f;
                    _fishTugForm.RenderWhole(_fishTugLeftCat._catX + 16f * s, floorY - 20f * s, floorY, s, sway * 9f, 1f, 1f, false, _globalTime, true);

                    if (_fishTugTimer >= 1.0f)
                    {
                        _fishTugPhase = 5;
                        _fishTugTimer = 0f;
                        _fishTugCrumbTimer = 0f;
                        if (!_fishTugEggAwarded) { _fishTugEggAwarded = true; DiscoverEgg("FishTugOfWar"); }
                    }
                }
            }
            else if (_fishTugPhase == 4)
            {
                // Beat 4 (Dual only): ~0.55s lighthearted backward slide/hop clamped strictly inside work area!
                float u = Clamp(_fishTugTimer / 0.55f, 0f, 1f);
                float slideEase = 1f - (1f - u) * (1f - u);
                float hop = 4f * u * (1f - u) * 24f * s;
                float slideStep = (1f - u) * 145f * s * dt;

                _fishTugLeftCat._catX = Clamp(_fishTugLeftCat._catX - slideStep, minX, maxX);
                _fishTugLeftCat._catY = floorY - 2f * s;
                _fishTugLeftCat._pounceArcLift = hop;
                _fishTugLeftCat._peekRotDeg = -18f * (float)Math.Sin(u * Math.PI);
                _fishTugLeftCat._state = CatState.Sit;

                _fishTugRightCat._catX = Clamp(_fishTugRightCat._catX + slideStep, minX, maxX);
                _fishTugRightCat._catY = floorY - 2f * s;
                _fishTugRightCat._pounceArcLift = hop;
                _fishTugRightCat._peekRotDeg = 18f * (float)Math.Sin(u * Math.PI);
                _fishTugRightCat._state = CatState.Sit;

                _fishTugLeftX = _fishTugLeftCat._catX + 18f * s;
                _fishTugLeftY = _fishTugLeftCat._catY - hop - 16f * s;
                _fishTugRightX = _fishTugRightCat._catX - 18f * s;
                _fishTugRightY = _fishTugRightCat._catY - hop - 16f * s;

                _fishTugForm.RenderSplitHalves(
                    _fishTugLeftX, _fishTugLeftY, -14f * slideEase,
                    _fishTugRightX, _fishTugRightY, 14f * slideEase,
                    s, 1.0f, 1.0f, true);

                if (u >= 1f)
                {
                    _fishTugLeftCat._pounceArcLift = 0f;
                    _fishTugLeftCat._peekRotDeg = 0f;
                    _fishTugLeftCat._landSquash = 0.24f;
                    _fishTugRightCat._pounceArcLift = 0f;
                    _fishTugRightCat._peekRotDeg = 0f;
                    _fishTugRightCat._landSquash = 0.24f;
                    _fishTugPhase = 5;
                    _fishTugTimer = 0f;
                    _fishTugCrumbTimer = 0f;
                    if (!_fishTugEggAwarded) { _fishTugEggAwarded = true; DiscoverEgg("FishTugOfWar"); }
                    if (_soundEnabled) CatSound.PlayPurr();
                }
            }
            else if (_fishTugPhase == 5)
            {
                // Beat 5: 1.2s happy squinting chew shrinking bite-by-bite with crumbs & tiny hearts!
                float u = Clamp(_fishTugTimer / 1.2f, 0f, 1f);
                float biteScale = Math.Max(0.08f, 1.0f - u * 0.88f);
                float fadeAlpha = (u < 0.72f) ? 1f : Clamp(1f - (u - 0.72f) / 0.28f, 0f, 1f);
                float chewBob = (float)Math.Sin(_fishTugTimer * 18f) * 2.0f * s;

                _fishTugCrumbTimer += dt;
                if (_fishTugCrumbTimer >= 0.22f && u < 0.82f)
                {
                    _fishTugCrumbTimer = 0f;
                    _fishTugForm.SpawnCrumb(_fishTugLeftX, _fishTugLeftY, s, -0.5f);
                    if (_fishTugIsDual) _fishTugForm.SpawnCrumb(_fishTugRightX, _fishTugRightY, s, 0.5f);
                }

                if (_fishTugIsDual)
                {
                    _fishTugLeftCat._state = CatState.LickTreat;
                    _fishTugRightCat._state = CatState.LickTreat;
                    _fishTugLeftX = _fishTugLeftCat._catX + 18f * s;
                    _fishTugLeftY = _fishTugLeftCat._catY - 15f * s + chewBob;
                    _fishTugRightX = _fishTugRightCat._catX - 18f * s;
                    _fishTugRightY = _fishTugRightCat._catY - 15f * s - chewBob;
                    _fishTugForm.RenderSplitHalves(
                        _fishTugLeftX, _fishTugLeftY, -4f + chewBob * 2f,
                        _fishTugRightX, _fishTugRightY, 4f - chewBob * 2f,
                        s, biteScale, fadeAlpha, true);
                }
                else
                {
                    _fishTugLeftCat._state = CatState.LickTreat;
                    _fishTugLeftX = _fishTugLeftCat._catX + 16f * s;
                    _fishTugLeftY = _fishTugLeftCat._catY - 16f * s + chewBob;
                    _fishTugForm.RenderWhole(_fishTugLeftX, _fishTugLeftY, floorY, s * biteScale, chewBob * 2f, 1f, fadeAlpha, false, _globalTime, true);
                }

                if (u >= 1f)
                {
                    CancelFishTug();
                }
            }
        }

        private static float MoveCatTowardFish(CatOverlayForm cat, float tx, float ty, float dt, float minX, float maxX, Rectangle wa)
        {
            if (cat == null || cat.IsDisposed) return 0f;
            float dx = tx - cat._catX;
            float dy = ty - cat._catY;
            float d = (float)Math.Sqrt(dx * dx + dy * dy);
            if (d <= 6f * cat._scale)
            {
                cat._catVx = 0f; cat._catVy = 0f;
                cat._state = CatState.Sit;
                cat._targetYawDeg = (dx >= 0f) ? 62f : -62f;
                return d;
            }
            float spd = Math.Min(480f * cat._scale, Math.Max(220f * cat._scale, d * 4.5f));
            float step = Math.Min(d, spd * dt);
            cat._catX = Clamp(cat._catX + (dx / d) * step, minX, maxX);
            cat._catY = Clamp(cat._catY + (dy / d) * step, wa.Top + 44f * cat._scale, wa.Bottom - 36f * cat._scale);
            cat._walkPhase += dt * 15f;
            cat._targetYawDeg = (dx >= 0f) ? 68f : -68f;
            cat._facingX = (dx >= 0f) ? 1f : -1f;
            cat._state = (d > 48f * cat._scale) ? CatState.Run : CatState.Walk;
            return d - step;
        }

        private void ApplyFishTugPose(ref Pose3D pose)
        {
            if (!HostRoot._fishTugActive) return;
            int ph = HostRoot._fishTugPhase;
            if (ph == 3 && HostRoot._fishTugIsDual)
            {
                // Rump raised pulling backward!
                float pull = 0.5f + 0.5f * (float)Math.Sin(_globalTime * 20.0);
                pose.RootPitch = -0.20f - 0.08f * pull;
                pose.PelvisY += 4.5f + 2.0f * pull;
                pose.EyeHappy = Math.Max(pose.EyeHappy, 0.25f);
                pose.EarLPitch += 0.22f;
                pose.EarRPitch += 0.22f;
            }
            else if (ph == 5)
            {
                pose.EyeOpen = Math.Min(pose.EyeOpen, 0.16f);
                pose.EyeHappy = Math.Max(pose.EyeHappy, 0.96f);
                pose.FxHearts = Math.Max(pose.FxHearts, 0.65f);
            }
        }

        // =====================================================================
        // Wave 7 Module 2: Minimalist Desktop Micro-Weather
        // =====================================================================
        private string _weatherMode = "off"; // "off" | "rain" | "snow" | "firefly" | "auto"
        private WeatherOverlayForm _weatherOverlayForm;
        private ToolStripMenuItem _miWeatherSub;
        private ToolStripMenuItem[] _miWeatherItems;
        private float _snowPawDistAccum = 0f;
        private float _snowPrevX = 0f, _snowPrevY = 0f;
        private bool _snowPrevInit = false;
        private float _snowHopCooldown = 14f;
        private float _fireflyReachCooldown = 10f;

        internal string WeatherMode { get { return HostRoot._weatherMode; } }

        private static string NormalizeWeatherMode(string mode)
        {
            if (string.Equals(mode, "rain", StringComparison.OrdinalIgnoreCase)) return "rain";
            if (string.Equals(mode, "snow", StringComparison.OrdinalIgnoreCase)) return "snow";
            if (string.Equals(mode, "firefly", StringComparison.OrdinalIgnoreCase)) return "firefly";
            if (string.Equals(mode, "auto", StringComparison.OrdinalIgnoreCase)) return "auto";
            return "off";
        }

        internal string GetEffectiveWeatherMode()
        {
            string m = HostRoot._weatherMode;
            if (m == "auto")
            {
                return (HostRoot._nightWarmth >= 0.85f) ? "firefly" : "off";
            }
            return m;
        }

        private string GetWeatherModeLabel(string mode)
        {
            switch (mode)
            {
                case "rain": return T("☔ 小雨打伞", "☔ Light Rain");
                case "snow": return T("❄️ 轻雪留印", "❄️ Gentle Snow");
                case "firefly": return T("✨ 角落萤火", "✨ Fireflies");
                case "auto": return T("🌙 自动（深夜萤火）", "🌙 Auto (Night Fireflies)");
                default: return T("关（零打扰）", "Off (Quiet)");
            }
        }

        private ToolStripMenuItem BuildWeatherSubMenu()
        {
            ToolStripMenuItem sub = new ToolStripMenuItem(T("☔ 桌面微气候", "☔ Desktop Weather"));
            string[] modes = new string[] { "off", "rain", "snow", "firefly", "auto" };
            for (int i = 0; i < modes.Length; i++)
            {
                string m = modes[i];
                ToolStripMenuItem item = new ToolStripMenuItem(GetWeatherModeLabel(m), null, delegate
                {
                    SetWeatherModeFromUi(m);
                    NotifySettingsForm();
                });
                item.Checked = string.Equals(_weatherMode, m, StringComparison.OrdinalIgnoreCase);
                sub.DropDownItems.Add(item);
            }
            return sub;
        }

        internal void SetWeatherModeFromUi(string mode)
        {
            if (!IsPrimary) { _host.SetWeatherModeFromUi(mode); return; }
            _weatherMode = NormalizeWeatherMode(mode);
            string eff = GetEffectiveWeatherMode();
            if (eff == "off" && _weatherOverlayForm != null && !_weatherOverlayForm.IsDisposed)
            {
                _weatherOverlayForm.HideImmediate();
            }
            UpdateWeatherTrayChecks();
            _forceRender = true;
            if (_partnerCat != null && !_partnerCat.IsDisposed) _partnerCat._forceRender = true;
            SaveSettings();
        }

        private void UpdateWeatherTrayChecks()
        {
            if (_miWeatherItems == null) return;
            string[] modes = new string[] { "off", "rain", "snow", "firefly", "auto" };
            for (int i = 0; i < _miWeatherItems.Length && i < modes.Length; i++)
            {
                if (_miWeatherItems[i] != null)
                {
                    _miWeatherItems[i].Checked = string.Equals(_weatherMode, modes[i], StringComparison.OrdinalIgnoreCase);
                }
            }
        }

        private bool ShouldShowRainUmbrella()
        {
            if (HostRoot._paused || HostRoot._hiddenForFullscreen) return false;
            if (HostRoot.GetEffectiveWeatherMode() != "rain") return false;
            if (_boxPhase != 0 || _peekPhase != 0 || _spiderActive || _screenGlassActive) return false;
            if (_carryPhase != 0 || _crushPhase != 0 || _flingPhase != 0) return false;
            if (HostRoot._treatActive || HostRoot._laserActive || HostRoot._yarnActive || HostRoot._fishTugActive) return false;
            return true;
        }

        private void UpdateWeatherCoordinator(float dt)
        {
            if (!IsPrimary) return;
            string eff = GetEffectiveWeatherMode();
            if (_paused || _hiddenForFullscreen || eff == "off")
            {
                if (_weatherOverlayForm != null && !_weatherOverlayForm.IsDisposed && _weatherOverlayForm.Visible)
                {
                    _weatherOverlayForm.HideImmediate();
                }
                return;
            }

            if (_weatherOverlayForm == null || _weatherOverlayForm.IsDisposed)
            {
                _weatherOverlayForm = new WeatherOverlayForm();
            }
            Rectangle wa = GetPrimaryWorkAreaSafe();
            IntPtr boxBack = (_catBoxForm != null && !_catBoxForm.IsDisposed && _catBoxForm.IsHandleCreated) ? _catBoxForm.Handle : IntPtr.Zero;
            IntPtr boxFront = (_catBoxForm != null && !_catBoxForm.IsDisposed && _catBoxForm.FrontForm != null && _catBoxForm.FrontForm.IsHandleCreated) ? _catBoxForm.FrontForm.Handle : IntPtr.Zero;
            IntPtr weatherHwnd = _weatherOverlayForm.IsHandleCreated ? _weatherOverlayForm.Handle : IntPtr.Zero;
            bool wasVisible = _weatherOverlayForm.Visible;
            _weatherOverlayForm.Advance(dt, eff, wa, SharedSnapshot, boxBack, boxFront, weatherHwnd, true);
            if (!wasVisible && _weatherOverlayForm.Visible) SyncCatBoxZOrder();
        }

        private void StepWeatherCatReactions(float dt, Rectangle wa)
        {
            string eff = HostRoot.GetEffectiveWeatherMode();
            if (eff == "off" || HostRoot._paused || HostRoot._hiddenForFullscreen) { _snowPrevInit = false; return; }

            if (eff == "snow")
            {
                bool onGroundOrRim = (_boxPhase == 0 && _carryPhase == 0 && _flingPhase == 0 && _crushPhase == 0
                                      && _peekPhase == 0 && !_spiderActive && !_screenGlassActive);
                if (onGroundOrRim)
                {
                    if (_snowPrevInit)
                    {
                        float dx = _catX - _snowPrevX;
                        float dy = _catY - _snowPrevY;
                        float d = (float)Math.Sqrt(dx * dx + dy * dy);
                        if (d < 80f * _scale) _snowPawDistAccum += d;
                        if (_snowPawDistAccum >= 32f * _scale && HostRoot._weatherOverlayForm != null && !HostRoot._weatherOverlayForm.IsDisposed)
                        {
                            _snowPawDistAccum = 0f;
                            HostRoot._weatherOverlayForm.AddPawPrint(_catX, _catY + 24f * _scale, _scale);
                        }
                    }
                    _snowPrevX = _catX;
                    _snowPrevY = _catY;
                    _snowPrevInit = true;

                    // Occasional cute little upward hop trying to catch a snowflake while calmly idle on ground
                    if (_perchPhase == 0 && !_selfPlayMode && _shooPhase == 0 && !HostRoot._fishTugActive && !HostRoot._treatActive && !HostRoot._laserActive && !HostRoot._yarnActive
                        && (_state == CatState.Idle || _state == CatState.Sit) && _overrideDuration <= 0f)
                    {
                        _snowHopCooldown -= dt;
                        if (_snowHopCooldown <= 0f)
                        {
                            _snowHopCooldown = RollRange(14f, 24f);
                            _pounceArcLift = 16f * _scale;
                            _lookTargetY = -0.78f;
                            TriggerState(CatState.BothPaws, 0.42f);
                        }
                    }
                }
                else
                {
                    _snowPrevInit = false;
                }
            }
            else if (eff == "firefly")
            {
                _snowPrevInit = false;
                if (_boxPhase == 0 && _perchPhase == 0 && !_selfPlayMode && _shooPhase == 0 && _carryPhase == 0 && _crushPhase == 0
                    && _peekPhase == 0 && !_spiderActive && !_screenGlassActive && !HostRoot._fishTugActive && !HostRoot._treatActive && !HostRoot._laserActive && !HostRoot._yarnActive
                    && (_state == CatState.Idle || _state == CatState.Sit) && _overrideDuration <= 0f)
                {
                    _fireflyReachCooldown -= dt;
                    if (_fireflyReachCooldown <= 0f && HostRoot._weatherOverlayForm != null && !HostRoot._weatherOverlayForm.IsDisposed)
                    {
                        float fx, fy;
                        if (HostRoot._weatherOverlayForm.TryGetNearestFirefly(_catX, _catY, 175f * _scale, out fx, out fy))
                        {
                            _fireflyReachCooldown = RollRange(9f, 16f);
                            _targetYawDeg = (fx >= _catX) ? 45f : -45f;
                            _lookTargetX = Clamp((fx - _catX) / 140f, -1f, 1f);
                            _lookTargetY = Clamp((fy - _catY) / 140f, -0.8f, 0.8f);
                            TriggerState((fx >= _catX) ? CatState.RightPaw : CatState.LeftPaw, 0.48f);
                        }
                        else
                        {
                            _fireflyReachCooldown = 2.0f;
                        }
                    }
                }
            }
            else
            {
                _snowPrevInit = false;
            }
        }

        // =====================================================================
        // Wave 7 Module 3: Anti-Gravity Spider-Cat Wall Climb & 180° Air-Righting
        // =====================================================================
        private float _spiderCooldown = 240f;
        private bool _spiderCooldownInit = false;

        // Per-cat spider-cat state
        private bool _spiderActive = false;
        private int _spiderPhase = 0; // 0=none, 1=reach wall, 2=vertical climb, 3=ceiling walk, 4=freefall righting, 5=landed lick
        private float _spiderTimer = 0f;
        private int _spiderSide = -1; // -1=left wall, +1=right wall
        private float _spiderStartX = 0f, _spiderStartY = 0f;
        private float _spiderWallX = 0f, _spiderWallStartY = 0f, _spiderCeilY = 0f, _spiderCeilStartX = 0f;
        private float _spiderFallVy = 0f;
        private Rectangle _spiderWorkArea = Rectangle.Empty;
        private int _pendingSpiderCancel = 0;

        internal bool IsSpiderRightingActive
        {
            get
            {
                CatOverlayForm root = HostRoot;
                if (root._spiderActive) return true;
                if (root._partnerCat != null && !root._partnerCat.IsDisposed && root._partnerCat._spiderActive) return true;
                return false;
            }
        }

        private float RollSpiderCooldown()
        {
            return RollRange(240f, 360f);
        }

        internal void TriggerSpiderRightingFromUi(CatOverlayForm preferredCat)
        {
            if (!IsPrimary) { _host.TriggerSpiderRightingFromUi(preferredCat ?? this); return; }
            if (_paused || _hiddenForFullscreen) return;

            // Strict mutual exclusion with all toys & full-screen easter eggs
            if (_treatActive || _treatPopFading) CancelTreatStick(!_treatStartedEating);
            if (_laserActive) StopLaserPointer(false);
            if (_yarnActive) StopYarnBall(true);
            CancelFishTug();
            CancelSocialSkit();
            CancelClipCourier();
            CancelScreenGlass();
            CancelSpiderRightingAll(true);

            CatOverlayForm chosen = preferredCat;
            if (chosen == null || chosen.IsDisposed || (!chosen.IsPrimary && (!_dualCatEnabled || !chosen.Visible)))
            {
                chosen = this;
            }
            Rectangle wa = chosen.GetWorkAreaFast(new Native.POINT { x = (int)Math.Round(chosen._catX), y = (int)Math.Round(chosen._catY) });
            if (wa.IsEmpty) wa = GetPrimaryWorkAreaSafe();
            chosen.StartSpiderRighting(wa);
            _spiderCooldown = RollSpiderCooldown();
        }

        internal void CancelSpiderRightingAll(bool clampToSafe)
        {
            if (!IsPrimary) { _host.CancelSpiderRightingAll(clampToSafe); return; }
            CancelSpiderRighting(clampToSafe);
            if (_partnerCat != null && !_partnerCat.IsDisposed) _partnerCat.CancelSpiderRighting(clampToSafe);
        }

        internal void CancelSpiderRighting(bool clampToSafe)
        {
            if (!_spiderActive) return;
            _spiderActive = false;
            _spiderPhase = 0;
            _spiderTimer = 0f;
            _spiderFallVy = 0f;
            _peekRotDeg = 0f;
            if (clampToSafe)
            {
                Rectangle wa = _spiderWorkArea.IsEmpty ? GetPrimaryWorkAreaSafe() : _spiderWorkArea;
                _catX = Clamp(_catX, wa.Left + 44f * _scale, wa.Right - 44f * _scale);
                _catY = Clamp(_catY, wa.Top + 44f * _scale, wa.Bottom - 36f * _scale);
            }
            _spiderWorkArea = Rectangle.Empty;
            _catVx = 0f;
            _catVy = 0f;
            _forceRender = true;
        }

        private bool CanStartSpiderAuto(CatOverlayForm cat)
        {
            if (cat == null || cat.IsDisposed || !cat.Visible) return false;
            if (cat._boxPhase != 0 || cat._peekPhase != 0 || cat._welcomePhase != 0 || cat._carryPhase != 0 || cat._crushPhase != 0 || cat._flingPhase != 0 || cat._shooPhase != 0 || cat._spiderActive || cat._screenGlassActive) return false;
            if (cat._selfPlayMode || cat._perchPhase != 0 || cat._perchTravelMode != 0 || cat._pouncePhase != 0 || cat._carrySnapSettling || cat._overrideDuration > 0f || cat._clipCarryTimer > 0f) return false;
            return (cat._state == CatState.Idle || cat._state == CatState.Sit);
        }

        private void StartSpiderRighting(Rectangle wa)
        {
            if (wa.IsEmpty) wa = GetPrimaryWorkAreaSafe();
            CancelPeekaboo(true);
            CancelWelcomeBack();
            ExitCatBox(true);
            ClearClipCarry();
            if (_selfPlayMode) ExitSelfPlayMode(false);
            if (_shooPhase != 0) RecallFromCorner(false);
            if (_perchPhase != 0) { _perchPhase = 0; _windowAnchor.Detach(); }
            _perchTravelMode = 0;
            _carryPhase = 0;
            _flingPhase = 0;
            _pounceArcLift = 0f;
            _catVx = 0f;
            _catVy = 0f;
            _isChasing = false;
            _overrideDuration = 0f;
            SetClickThrough(true);
            SafeReleaseOwnCapture();

            _spiderWorkArea = wa;
            _spiderSide = (_catX <= wa.Left + wa.Width * 0.5f) ? -1 : 1;
            _spiderStartX = _catX;
            _spiderStartY = _catY;
            _spiderWallX = (_spiderSide < 0) ? (wa.Left + 34f * _scale) : (wa.Right - 34f * _scale);
            _spiderWallStartY = Clamp(_catY, wa.Top + wa.Height * 0.45f, wa.Bottom - 44f * _scale);
            _spiderCeilY = wa.Top + 34f * _scale;
            // Avoid top-right close button zone when walking inward along ceiling
            _spiderCeilStartX = (_spiderSide < 0) ? (wa.Left + 52f * _scale) : (wa.Right - 108f * _scale);
            _spiderFallVy = 0f;
            _spiderPhase = 1;
            _spiderTimer = 0f;
            _spiderActive = true;
            _peekRotDeg = 0f;
            _state = CatState.Run;
            _stateTime = 0f;
            _forceRender = true;
        }

        private void UpdateSpiderCoordinator(float dt, bool partnerActive, CatOverlayForm partner)
        {
            if (!IsPrimary) return;
            if (!_spiderCooldownInit)
            {
                _spiderCooldown = RollSpiderCooldown();
                _spiderCooldownInit = true;
            }
            if (System.Threading.Interlocked.Exchange(ref _pendingSpiderCancel, 0) != 0 && IsSpiderRightingActive)
            {
                CancelSpiderRightingAll(true);
                return;
            }
            if (_paused || _hiddenForFullscreen || _treatActive || _laserActive || _yarnActive || _fishTugActive || IsScreenGlassActive)
            {
                if (IsSpiderRightingActive) CancelSpiderRightingAll(true);
                return;
            }
            if (IsSpiderRightingActive) return;
            if (!_autoBigEggsEnabled) return;

            _spiderCooldown -= dt;
            if (_spiderCooldown <= 0f)
            {
                CatOverlayForm chosen = null;
                if (CanStartSpiderAuto(this)) chosen = this;
                else if (partnerActive && CanStartSpiderAuto(partner)) chosen = partner;
                if (chosen != null)
                {
                    _spiderCooldown = RollSpiderCooldown();
                    Rectangle wa = chosen.GetWorkAreaFast(new Native.POINT { x = (int)Math.Round(chosen._catX), y = (int)Math.Round(chosen._catY) });
                    chosen.StartSpiderRighting(wa);
                }
            }
        }

        private bool StepSpiderRighting(float dt, Native.POINT cur)
        {
            if (!_spiderActive) return false;
            if (HostRoot._paused || HostRoot._hiddenForFullscreen || HostRoot._treatActive || HostRoot._laserActive || HostRoot._yarnActive || HostRoot._fishTugActive || HostRoot.IsScreenGlassActive || _crushPhase != 0)
            {
                CancelSpiderRighting(true);
                return false;
            }

            Rectangle wa = _spiderWorkArea.IsEmpty ? GetPrimaryWorkAreaSafe() : _spiderWorkArea;
            float s = _scale;
            _spiderTimer += dt;
            SetClickThrough(true); // ALWAYS 100% click-through during spider-cat!

            if (_spiderPhase == 1)
            {
                // Beat 1 (~0.35s): Reach selected side wall mid-lower band
                float u = Clamp(_spiderTimer / 0.35f, 0f, 1f);
                float e = u * u * (3f - 2f * u);
                _catX = _spiderStartX + (_spiderWallX - _spiderStartX) * e;
                _catY = _spiderStartY + (_spiderWallStartY - _spiderStartY) * e;
                _peekRotDeg = 0f;
                _targetYawDeg = (_spiderSide < 0) ? -72f : 72f;
                _walkPhase += dt * 14f;
                _state = CatState.Run;
                if (u >= 1f)
                {
                    _spiderPhase = 2;
                    _spiderTimer = 0f;
                }
                return true;
            }
            if (_spiderPhase == 2)
            {
                // Beat 2 (~1.10s): Rotate +90° (left wall) / -90° (right wall) & climb straight up!
                float u = Clamp(_spiderTimer / 1.10f, 0f, 1f);
                float wallRot = (_spiderSide < 0) ? 90f : -90f;
                float rotBlend = Clamp(u / 0.16f, 0f, 1f);
                _peekRotDeg = wallRot * rotBlend;
                _catX = _spiderWallX;
                _catY = _spiderWallStartY + (_spiderCeilY - _spiderWallStartY) * u;
                _targetYawDeg = 0f;
                _walkPhase += dt * 13f;
                _state = CatState.Walk;
                if (u >= 1f)
                {
                    _spiderPhase = 3;
                    _spiderTimer = 0f;
                    _spiderCeilStartX = (_spiderSide < 0) ? (wa.Left + 52f * s) : (wa.Right - 108f * s);
                    _catX = _spiderCeilStartX;
                }
                return true;
            }
            if (_spiderPhase == 3)
            {
                // Beat 3 (~1.50s): Rotate to 180° upside-down along ceiling, walk ~140*s inward, glance down at mouse!
                float u = Clamp(_spiderTimer / 1.50f, 0f, 1f);
                float startRot = (_spiderSide < 0) ? 90f : 270f;
                float rotBlend = Clamp(u / 0.18f, 0f, 1f);
                _peekRotDeg = startRot + (180f - startRot) * rotBlend;

                float walkSpan = 140f * s;
                float targetX = (_spiderSide < 0) ? (_spiderCeilStartX + walkSpan) : (_spiderCeilStartX - walkSpan);
                targetX = Clamp(targetX, wa.Left + 62f * s, wa.Right - 110f * s);
                _catX = _spiderCeilStartX + (targetX - _spiderCeilStartX) * u;
                _catY = _spiderCeilY;
                _targetYawDeg = (_spiderSide < 0) ? -55f : 55f;
                _lookTargetX = Clamp((cur.x - _catX) / 260f, -1f, 1f);
                _lookTargetY = -0.65f; // looks "down" relative to upside-down head
                _walkPhase += dt * 9.5f;
                _state = CatState.Walk;

                if (u >= 1f)
                {
                    _spiderPhase = 4;
                    _spiderTimer = 0f;
                    _spiderFallVy = 0f;
                }
                return true;
            }
            if (_spiderPhase == 4)
            {
                // Beat 4: Slip off ceiling -> 180° -> 0° feline air-righting reflex -> swept landing check!
                float prevY = _catY;
                _spiderFallVy += 1520f * s * dt;
                _catY += _spiderFallVy * dt;

                // Air-righting reflex during the first ~0.32s of fall
                float rightU = Clamp(_spiderTimer / 0.32f, 0f, 1f);
                float rightEase = rightU * rightU * (3f - 2f * rightU);
                _peekRotDeg = 180f * (1f - rightEase);
                _targetYawDeg = 0f;
                _state = CatState.Falling;

                float landY;
                IntPtr landHwnd;
                SharedSnapshot.Refresh(SharedClock.Elapsed.TotalSeconds, false, PrimaryHwnd, PartnerHwnd, SharedSettingsHwnd);
                SharedSnapshot.FindDropLedgeBelow(_catX, prevY, wa, IntPtr.Zero, s, out landY, out landHwnd);
                if (_catY >= landY)
                {
                    _catY = landY;
                    _peekRotDeg = 0f;
                    _spiderFallVy = 0f;
                    _landSquash = 0.34f;
                    _spiderPhase = 5;
                    _spiderTimer = 0f;
                    _state = CatState.Sit;
                    _stateTime = 0f;
                    if (landHwnd != IntPtr.Zero)
                    {
                        Native.RECT lr;
                        if (Native.TryGetVisibleWindowBounds(landHwnd, out lr))
                        {
                            _windowAnchor.Attach(landHwnd, lr, _catX, s, wa);
                            _perchPhase = 2;
                            _perchX = _catX;
                            _perchY = landY;
                        }
                    }
                    HostRoot.DiscoverEgg("SpiderRighting");
                }
                return true;
            }
            if (_spiderPhase == 5)
            {
                // Brief poised calm recovery after landing (0.80s)
                _peekRotDeg = 0f;
                _state = CatState.Sit;
                if (_spiderTimer >= 0.80f)
                {
                    _spiderActive = false;
                    _spiderPhase = 0;
                    _spiderTimer = 0f;
                    _spiderWorkArea = Rectangle.Empty;
                    _forceRender = true;
                    return false;
                }
                return true;
            }
            return false;
        }
    }
}
