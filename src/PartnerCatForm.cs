using System;
using System.Drawing;
using System.Drawing.Imaging;
using System.Runtime.InteropServices;
using System.Windows.Forms;

namespace CatCursorApp
{
    // =========================================================================
    // Secondary Partner Cat Overlay for Dual-Cat Companion Mode
    // - Shares the parent's GpuSdfRenderer (zero extra GPU devices/VRAM!)
    // - Playfully chases the main cat's tail while running, and cuddles right
    //   beside the main cat when sitting, perching on a window edge, or sleeping!
    // - Supports independent direct on-cat petting (rub mouse on partner -> Purr!)
    // =========================================================================
    internal sealed class PartnerCatForm : Form
    {
        private const int CanvasPx = 220;

        // Persistent zero-copy DIBSection + Graphics
        private IntPtr _screenDc = IntPtr.Zero;
        private IntPtr _memDc = IntPtr.Zero;
        private IntPtr _hDib = IntPtr.Zero;
        private IntPtr _dibBitsPtr = IntPtr.Zero;
        private IntPtr _hOldObj = IntPtr.Zero;
        private Bitmap _frameBmp;
        private Graphics _frameGraphics;

        // Physics & animation state
        private float _x, _y;
        private float _vx, _vy;
        private float _speedSmooth;
        private float _walkPhase;
        private float _yawDeg = -18f;
        private float _targetYawDeg = -18f;
        private float _lookX, _lookY;
        private float _rollAngle, _rollVel;
        private float _stateTime;
        private float _overrideDuration;
        private float _petRubAccum;
        private float _petSoundCooldown;
        private readonly Random _rng = new Random();
        private CatState _queuedReaction = CatState.Idle;
        private float _queuedDuration = 0f;
        private float _queuedRollVel = 0f;
        private float _queuedDelay = 0f;
        private float _stamina = 1.0f;
        private bool _isExhausted;
        private float _sideSign = -1f; // -1 = left of main cat, +1 = right of main cat
        private CatState _state = CatState.Idle;
        private CatState _lastRenderedState = CatState.Idle;
        private Pose3D _blendedPose = Pose3D.Rest();
        private int _lastWinX = int.MinValue, _lastWinY = int.MinValue;
        private double _lastRenderSec = -1.0;
        private bool _forceRender = true;
        private bool _initializedPos = false;
        public bool IsCalm { get; private set; }
        public bool IsCalmOrStationary { get { return _speedSmooth < 45f && _overrideDuration <= 0f && !_isExhausted && _state != CatState.Sleep && _state != CatState.LieDown; } }

        public PartnerCatForm()
        {
            FormBorderStyle = FormBorderStyle.None;
            ShowInTaskbar = false;
            TopMost = true;
            StartPosition = FormStartPosition.Manual;
            Size = new Size(CanvasPx, CanvasPx);
            Location = new Point(-1000, -1000);
            InitPersistentSurface();
        }

        protected override CreateParams CreateParams
        {
            get
            {
                CreateParams cp = base.CreateParams;
                cp.ExStyle |= Native.WS_EX_LAYERED | Native.WS_EX_TRANSPARENT | Native.WS_EX_TOPMOST
                            | Native.WS_EX_TOOLWINDOW | Native.WS_EX_NOACTIVATE;
                return cp;
            }
        }

        protected override bool ShowWithoutActivation { get { return true; } }

        private void InitPersistentSurface()
        {
            _screenDc = Native.GetDC(IntPtr.Zero);
            _memDc = Native.CreateCompatibleDC(_screenDc);
            Native.BITMAPINFO bmi = new Native.BITMAPINFO();
            bmi.bmiHeader.biSize = (uint)Marshal.SizeOf(typeof(Native.BITMAPINFOHEADER));
            bmi.bmiHeader.biWidth = CanvasPx;
            bmi.bmiHeader.biHeight = -CanvasPx; // top-down
            bmi.bmiHeader.biPlanes = 1;
            bmi.bmiHeader.biBitCount = 32;
            bmi.bmiHeader.biCompression = 0; // BI_RGB
            _hDib = Native.CreateDIBSection(_screenDc, ref bmi, 0, out _dibBitsPtr, IntPtr.Zero, 0);
            _hOldObj = Native.SelectObject(_memDc, _hDib);
            _frameBmp = new Bitmap(CanvasPx, CanvasPx, CanvasPx * 4, PixelFormat.Format32bppPArgb, _dibBitsPtr);
            _frameGraphics = Graphics.FromImage(_frameBmp);
        }

        public static CatSkin ResolvePartnerSkin(CatSkin mainSkin, int overrideSkinIndex)
        {
            if (overrideSkinIndex >= 0 && overrideSkinIndex <= (int)CatSkin.DarkTabby)
                return (CatSkin)overrideSkinIndex;
            return (mainSkin == CatSkin.Siamese) ? CatSkin.DarkTabby : CatSkin.Siamese;
        }

        public void ResetNear(float mainX, float mainY, float scale)
        {
            _x = mainX - 58f * scale;
            _y = mainY + 6f * scale;
            _vx = 0f; _vy = 0f;
            _stamina = 1.0f;
            _isExhausted = false;
            _overrideDuration = 0f;
            _initializedPos = true;
            _forceRender = true;
        }

        public void ClearQueuedReaction()
        {
            _queuedDelay = 0f;
            _queuedDuration = 0f;
            _queuedRollVel = 0f;
            _queuedReaction = CatState.Idle;
        }

        public void TriggerReaction(CatState next, float duration, float rollVel)
        {
            if (_state == CatState.SpinAndFall && next != CatState.SpinAndFall) return;
            // Urgent/direct self reactions play immediately; mirrored reactions get natural delay & chance to skip
            if (next == CatState.SpinAndFall || next == CatState.Purr || next == CatState.WakeUp)
            {
                ApplyReactionImmediate(next, duration, rollVel);
                return;
            }
            if (_rng.NextDouble() < 0.15) return;
            _queuedReaction = next;
            _queuedDuration = duration;
            _queuedRollVel = rollVel;
            _queuedDelay = 0.12f + (float)_rng.NextDouble() * 0.24f;
        }

        private void ApplyReactionImmediate(CatState next, float duration, float rollVel)
        {
            _queuedDelay = 0f;
            _state = next;
            _stateTime = 0f;
            _overrideDuration = duration;
            if (next == CatState.Roll) _rollVel = rollVel;
            _forceRender = true;
        }

        public void MarkDirty()
        {
            _forceRender = true;
        }

        public void RaiseTopMost()
        {
            if (IsHandleCreated && Visible)
            {
                Native.SetWindowPos(Handle, Native.HWND_TOPMOST, 0, 0, 0, 0,
                    Native.SWP_NOMOVE | Native.SWP_NOSIZE | Native.SWP_NOACTIVATE);
            }
        }

        private static float Clamp(float v, float lo, float hi) { return v < lo ? lo : (v > hi ? hi : v); }

        public void UpdateAndRender(
            float dt,
            double nowSec,
            float globalTime,
            Rectangle workArea,
            float mainX, float mainY,
            float mainVx, float mainVy,
            float mainSpeed,
            CatState mainState,
            bool mainPerched,
            bool mainTypingLift,
            float mouseX, float mouseY,
            float mouseMoveDelta,
            float idleSeconds,
            float scale,
            CatSkin partnerSkin,
            bool fatigueEnabled,
            bool soundEnabled,
            bool showBones,
            int typingHand,
            int typingCombo,
            float volumeScalar,
            GpuSdfRenderer gpuSdf,
            CatAccessory accessory = CatAccessory.None)
        {
            if (!Visible || !IsHandleCreated) return;
            if (!_initializedPos) ResetNear(mainX, mainY, scale);

            _stateTime += dt;
            if (_overrideDuration > 0f) _overrideDuration -= dt;
            if (_petSoundCooldown > 0f) _petSoundCooldown -= dt;
            if (_queuedDelay > 0f)
            {
                _queuedDelay -= dt;
                if (_queuedDelay <= 0f)
                {
                    _queuedDelay = 0f;
                    ApplyReactionImmediate(_queuedReaction, _queuedDuration, _queuedRollVel);
                }
            }

            float catHalfW = 38f * scale;
            float catTop = 42f * scale;
            float catBottom = 36f * scale;
            float prevX = _x, prevY = _y;

            // Choose cozy cuddle side beside main cat (flip smoothly if near left/right edge)
            float cuddleGap = (mainState == CatState.Sleep || mainState == CatState.LieDown) ? (44f * scale) : (56f * scale);
            if (_sideSign < 0f && (mainX - cuddleGap - catHalfW < workArea.Left + 8f)) _sideSign = 1f;
            else if (_sideSign > 0f && (mainX + cuddleGap + catHalfW > workArea.Right - 8f)) _sideSign = -1f;

            // Independent direct petting on Partner Cat (strictly within head/body + 14px margin)
            float toMouseX = mouseX - _x;
            float toMouseY = mouseY - (_y - 4f * scale);
            float petRx = 24f * scale + 14f;
            float petRy = 26f * scale + 14f;
            float pnx = toMouseX / petRx;
            float pny = toMouseY / petRy;
            bool cursorOnPartner = (pnx * pnx + pny * pny) <= 1.0f;

            if (cursorOnPartner && _state != CatState.SpinAndFall && _state != CatState.Meow)
            {
                if (mouseMoveDelta > 1.1f && mouseMoveDelta < 75f * scale)
                {
                    _petRubAccum += mouseMoveDelta;
                    if (_petRubAccum >= 56f * scale)
                    {
                        _petRubAccum = 0f;
                        _stamina = Math.Min(1.0f, _stamina + 0.35f);
                        if (_isExhausted && _stamina >= 0.70f) _isExhausted = false;
                        if (_state == CatState.Purr)
                        {
                            _overrideDuration = Math.Max(_overrideDuration, 1.45f);
                        }
                        else
                        {
                            TriggerReaction(CatState.Purr, 1.9f, 0f);
                        }
                        if (soundEnabled && _petSoundCooldown <= 0f)
                        {
                            CatSound.PlayPurr();
                            _petSoundCooldown = 1.9f;
                        }
                    }
                }
                else
                {
                    _petRubAccum = Math.Max(0f, _petRubAccum - dt * 80f * scale);
                }
            }
            else
            {
                _petRubAccum = Math.Max(0f, _petRubAccum - dt * 140f * scale);
            }

            // Compute Partner's goal position:
            // - While Main Cat is running/walking: playfully chase right behind Main Cat's tail!
            // - While Main Cat is perched / typing / resting / sleeping: nestle right beside Main Cat!
            float goalX, goalY;
            if (mainPerched || mainTypingLift)
            {
                goalX = Clamp(mainX + _sideSign * cuddleGap, workArea.Left + catHalfW, workArea.Right - catHalfW);
                float maxY = mainPerched ? Math.Max(workArea.Bottom - catBottom, mainY) : (workArea.Bottom - catBottom);
                goalY = Clamp(mainY, workArea.Top + catTop, maxY);
            }
            else if (mainSpeed > 55f)
            {
                float dirX = mainVx / mainSpeed;
                float dirY = mainVy / mainSpeed;
                float trailDist = 66f * scale;
                // Slight lateral stagger so partner doesn't completely overlap main cat's shadow
                goalX = Clamp(mainX - dirX * trailDist + (-dirY) * 14f * scale * _sideSign, workArea.Left + catHalfW, workArea.Right - catHalfW);
                goalY = Clamp(mainY - dirY * trailDist + dirX * 14f * scale * _sideSign, workArea.Top + catTop, workArea.Bottom - catBottom);
            }
            else
            {
                // Cozy side-by-side seat (recreating the Siamese + Tabby cuddle vibe!)
                float yStagger = (mainState == CatState.Sleep || mainState == CatState.LieDown) ? (4f * scale) : (2f * scale);
                goalX = Clamp(mainX + _sideSign * cuddleGap, workArea.Left + catHalfW, workArea.Right - catHalfW);
                goalY = Clamp(mainY + yStagger, workArea.Top + catTop, workArea.Bottom - catBottom);
            }

            float gx = goalX - _x;
            float gy = goalY - _y;
            float gDist = (float)Math.Sqrt(gx * gx + gy * gy);

            bool busyStationary = (_overrideDuration > 0f) && (
                _state == CatState.Roll || _state == CatState.Purr || _state == CatState.SpinAndFall
                || _state == CatState.Butterfly || _state == CatState.Stretch || _state == CatState.Meow
                || _state == CatState.Typing || _state == CatState.WakeUp
                || _state == CatState.Sleep || _state == CatState.LieDown);
            bool canMove = !_isExhausted && !cursorOnPartner && !busyStationary;
            float arriveDeadzone = (mainSpeed > 55f) ? (16f * scale) : (7f * scale);

            if (canMove && gDist > arriveDeadzone)
            {
                float maxSpeed = Math.Min(1380f, 195f + gDist * 4.4f);
                if (fatigueEnabled && _stamina < 0.28f)
                    maxSpeed *= (0.74f + (_stamina / 0.28f) * 0.26f);

                float desiredVx = (gx / gDist) * maxSpeed;
                float desiredVy = (gy / gDist) * maxSpeed;
                float vBlend = 1f - (float)Math.Exp(-10.5 * dt); // slightly bouncier, trailing one beat behind main cat
                _vx += (desiredVx - _vx) * vBlend;
                _vy += (desiredVy - _vy) * vBlend;
            }
            else
            {
                float brake = (float)Math.Exp(-13.5 * dt);
                _vx *= brake;
                _vy *= brake;
                if (_vx * _vx + _vy * _vy < 16f) { _vx = 0f; _vy = 0f; }
            }

            float clampBottomY = mainPerched ? Math.Max(workArea.Bottom - catBottom, mainY) : (workArea.Bottom - catBottom);
            _x = Clamp(_x + _vx * dt, workArea.Left + catHalfW, workArea.Right - catHalfW);
            _y = Clamp(_y + _vy * dt, workArea.Top + catTop, clampBottomY);

            float step = (float)Math.Sqrt((_x - prevX) * (_x - prevX) + (_y - prevY) * (_y - prevY));
            _speedSmooth += ((step / dt) - _speedSmooth) * (1f - (float)Math.Exp(-14.0 * dt));
            if (step > 0.001f && _speedSmooth > 12f) _walkPhase += step * 0.095f;

            // Fatigue / stamina
            if (!fatigueEnabled)
            {
                _stamina = 1.0f;
                _isExhausted = false;
            }
            else if (_isExhausted)
            {
                _stamina = Math.Min(1.0f, _stamina + dt * 0.22f);
                if (_stamina >= 0.96f)
                {
                    _isExhausted = false;
                    TriggerReaction(CatState.WakeUp, 0.45f, 0f);
                }
            }
            else
            {
                if (_speedSmooth > 410f) _stamina -= dt * 0.090f + step / 11500f;
                else if (_speedSmooth > 65f) _stamina -= dt * 0.026f;
                else _stamina += dt * 0.26f;
                _stamina = Clamp(_stamina, 0f, 1f);
                if (_stamina <= 0f)
                {
                    _isExhausted = true;
                    _state = CatState.Tired;
                    _stateTime = 0f;
                    _forceRender = true;
                }
            }

            // Body yaw & gaze
            float speed = (float)Math.Sqrt(_vx * _vx + _vy * _vy);
            if (speed > 50f)
            {
                _targetYawDeg = (float)(Math.Atan2(_vx, _vy) * 180.0 / Math.PI);
            }
            else if (cursorOnPartner)
            {
                _targetYawDeg = Clamp(toMouseX / Math.Max(50f * scale, 1f) * 12f, -12f, 12f);
            }
            else if (mainState == CatState.Sleep || mainState == CatState.LieDown)
            {
                // Slightly angled toward main cat for a warm cuddle-nap pose
                _targetYawDeg = (_sideSign < 0f) ? 14f : -14f;
            }
            else if (mainPerched)
            {
                _targetYawDeg = 0f;
            }
            else
            {
                _targetYawDeg = (idleSeconds > 4.5f) ? 0f : Clamp(toMouseX / Math.Max(65f * scale, 1f) * 22f, -24f, 24f);
            }

            float yawDiff = ((_targetYawDeg - _yawDeg + 540f) % 360f) - 180f;
            _yawDeg += yawDiff * (1f - (float)Math.Exp(-12.5 * dt));
            if (_yawDeg > 180f) _yawDeg -= 360f;
            if (_yawDeg < -180f) _yawDeg += 360f;

            // Gaze: watch mouse when nearby/moving, or glance affectionately at main cat when cuddling
            float dLookX = 0f, dLookY = 0f;
            if (mainTypingLift)
            {
                dLookX = 0f; dLookY = 0.50f;
            }
            else if (idleSeconds < 4.5f || cursorOnPartner)
            {
                float headY = _y - 14f * scale;
                float range = 76f * scale;
                float bodyComp = (Math.Abs(_yawDeg) < 70f) ? (_yawDeg / 65f) * 0.30f : 0f;
                dLookX = Clamp((mouseX - _x) / range - bodyComp, -1f, 1f);
                dLookY = Clamp((mouseY - headY) / range, -1f, 1f);
            }
            float lookBlend = 1f - (float)Math.Exp(-18.0 * dt);
            _lookX += (dLookX - _lookX) * lookBlend;
            _lookY += (dLookY - _lookY) * lookBlend;

            if (_state == CatState.Roll)
            {
                _rollAngle = (_rollAngle + _rollVel * dt) % 360f;
                _rollVel *= (float)Math.Pow(0.06, dt);
            }

            // Automatic state transitions (mirrors main cat's cozy nap & perch!)
            if (_overrideDuration <= 0f)
            {
                if (_isExhausted) _state = CatState.Tired;
                else if (_speedSmooth > 410f) _state = CatState.Run;
                else if (_speedSmooth > 26f) _state = CatState.Walk;
                else if (mainState == CatState.Sleep) _state = CatState.Sleep;
                else if (mainState == CatState.LieDown)
                {
                    if (_state != CatState.LieDown) { _state = CatState.LieDown; _stateTime = 0f; }
                }
                else if (mainState == CatState.Butterfly)
                {
                    _state = CatState.Butterfly;
                }
                else if (mainState == CatState.WindowPeek)
                {
                    if (_state != CatState.WindowPeek) { _state = CatState.WindowPeek; _stateTime = 0f; }
                }
                else if (mainPerched || mainState == CatState.Sit || idleSeconds > 3.5f) _state = CatState.Sit;
                else _state = CatState.Idle;
            }

            // Evaluate 3D pose (phase-offset globalTime slightly so two cats breathe naturally, never robotic sync!)
            float partnerSpeedNorm = Clamp((_speedSmooth - 25f) / 340f, 0f, 1f);
            Pose3D targetPose = CatRig3D.EvaluateClip(
                _state, _stateTime, globalTime + 0.73f, _walkPhase, _rollAngle,
                _lookX, _lookY,
                false, volumeScalar,
                (typingHand == 0 ? 1 : (typingHand == 1 ? 0 : typingHand)), typingCombo,
                0f, 0f, 0f, partnerSpeedNorm, 0f, 0f);
            float poseAlpha = (_state == CatState.Roll || _state == CatState.Purr || _state == CatState.SpinAndFall)
                ? 1f - (float)Math.Exp(-26.0 * dt)
                : 1f - (float)Math.Exp(-18.0 * dt);
            _blendedPose = Pose3D.Lerp(_blendedPose, targetPose, poseAlpha);

            int winX = (int)Math.Round(_x - CanvasPx * 0.5f);
            int winY = (int)Math.Round(_y - CanvasPx * 0.58f);
            bool moved = (winX != _lastWinX || winY != _lastWinY);
            bool calm = (_state == CatState.Idle || _state == CatState.Sit || _state == CatState.Sleep || _state == CatState.LieDown || _state == CatState.WindowPeek)
                        && _overrideDuration <= 0f && !moved && (idleSeconds > 3.6f || _state == CatState.WindowPeek);
            IsCalm = calm;

            bool gpuAccelerated = (gpuSdf != null && gpuSdf.IsAvailable);
            bool needRender = gpuAccelerated || _forceRender || moved || (_state != _lastRenderedState) || !calm || (nowSec - _lastRenderSec >= 0.033);
            if (needRender)
            {
                _forceRender = false;
                _lastRenderSec = nowSec;
                _lastRenderedState = _state;
                _lastWinX = winX;
                _lastWinY = winY;
                RenderAndPresent(winX, winY, scale, partnerSkin, showBones, gpuSdf, accessory);
            }
        }

        private void RenderAndPresent(int winX, int winY, float scale, CatSkin partnerSkin, bool showBones, GpuSdfRenderer gpuSdf, CatAccessory accessory)
        {
            bool gpuOk = (gpuSdf != null && gpuSdf.IsAvailable) && gpuSdf.RenderToBuffer(
                _dibBitsPtr, CanvasPx * 4, _frameGraphics,
                CanvasPx * 0.5f, CanvasPx * 0.58f,
                scale, partnerSkin, _blendedPose, _yawDeg, showBones, accessory);
            if (!gpuOk)
            {
                CatSdfRenderer.RenderToBuffer(
                    _dibBitsPtr, CanvasPx, CanvasPx, CanvasPx * 4, _frameGraphics,
                    CanvasPx * 0.5f, CanvasPx * 0.58f,
                    scale, partnerSkin, _blendedPose, _yawDeg, showBones, accessory);
            }

            Native.SIZE size = new Native.SIZE { cx = CanvasPx, cy = CanvasPx };
            Native.POINT pointSource = new Native.POINT { x = 0, y = 0 };
            Native.POINT topPos = new Native.POINT { x = winX, y = winY };
            Native.BLENDFUNCTION blend = new Native.BLENDFUNCTION
            {
                BlendOp = Native.AC_SRC_OVER,
                BlendFlags = 0,
                SourceConstantAlpha = 255,
                AlphaFormat = Native.AC_SRC_ALPHA
            };
            Native.UpdateLayeredWindow(Handle, _screenDc, ref topPos, ref size, _memDc, ref pointSource, 0, ref blend, Native.ULW_ALPHA);
        }

        protected override void Dispose(bool disposing)
        {
            if (disposing)
            {
                if (_frameGraphics != null) { _frameGraphics.Dispose(); _frameGraphics = null; }
                if (_frameBmp != null) { _frameBmp.Dispose(); _frameBmp = null; }
            }
            if (_memDc != IntPtr.Zero)
            {
                if (_hOldObj != IntPtr.Zero) Native.SelectObject(_memDc, _hOldObj);
                if (_hDib != IntPtr.Zero) Native.DeleteObject(_hDib);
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
