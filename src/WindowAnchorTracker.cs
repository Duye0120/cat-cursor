using System;
using System.Drawing;

namespace CatCursorApp
{
    internal enum AnchorUpdateStatus
    {
        None,
        Valid,
        LostInvalid,
        LostOccluded,
        LostDetached,
        LostFlung,
        PoppedUp,
        CrushedFlat
    }

    internal struct AnchorUpdateResult
    {
        public AnchorUpdateStatus Status;
        public Native.RECT WindowRect;
        public Rectangle WorkArea;
        public float TargetX;
        public float TargetY;
        public float MinX;
        public float MaxX;
        public float DeltaX;
        public float DeltaY;
        public float WinVx;
        public float WinVy;
        public float FlingVx;
        public float FlingVy;
        public float SqueezeRatio;
    }

    // Unified per-frame window ledge anchor tracker shared by automatic perch and manual solo standby.
    // Replaces legacy 25-frame polling with continuous DWM/Z-order validation, velocity tracking,
    // cross-monitor work area sync, and three-tier drag/detach/fling detection.
    internal sealed class WindowAnchorTracker
    {
        // 中速拖走踩空阈值 (px/s)
        public const float DetachSpeedThreshold = 900f;
        // 猛甩窗口触发报复彩蛋阈值 (px/s)
        public const float FlingSpeedThreshold = 1650f;
        // 短窗净拖动位移防抖门槛 (px)，防轻抖/DPI 跳变误触
        public const float FlingMinNetDragPx = 60f;
        // 彩蛋冷却秒数，冷却期降级普通踩空
        public const float FlingCooldownSeconds = 14.0f;
        // 单帧瞬移脱钩阈值 (px)，例如 Win+方向键分屏瞬移
        public const float DetachInstantJumpPx = 110f;
        // 向上顶弹速度阈值 (px/s)
        public const float PopUpSpeedThreshold = 520f;
        // 向上顶弹短窗最小净位移防抖 (px)
        public const float PopUpMinNetDragPx = 18f;
        // 已停靠窗口顶边垂直净空三档基准（乘 scale）
        public const float HeadroomNormal = 68f;
        public const float HeadroomCrushLine = 22f;

        private const int MinWindowWidth = 220;
        private const int MinWindowHeight = 120;
        private const float ShortWindowMaxDt = 0.095f;

        private struct MotionSample
        {
            public float Dx;
            public float Dy;
            public float Dt;
        }

        private readonly MotionSample[] _history = new MotionSample[4];
        private int _histHead;
        private int _histCount;
        private int _framesTracked;
        private float _highSpeedHoldTime;
        private long _pendingOcclusionVersion = -1L;

        public bool HasAnchor { get; private set; }
        public IntPtr WindowHandle { get; private set; }
        public Native.RECT CurrentRect { get; private set; }
        public Native.RECT PrevRect { get; private set; }
        public float AnchorOffsetX { get; private set; }
        public float WinVx { get; private set; }
        public float WinVy { get; private set; }
        public Rectangle WorkArea { get; private set; }

        public void Attach(IntPtr hwnd, Native.RECT rect, float initialCatX, float scale, Rectangle workArea)
        {
            if (hwnd == IntPtr.Zero)
            {
                Detach();
                return;
            }

            HasAnchor = true;
            WindowHandle = hwnd;
            CurrentRect = rect;
            PrevRect = rect;
            AnchorOffsetX = initialCatX - rect.Left;
            WinVx = 0f;
            WinVy = 0f;
            WorkArea = workArea;
            _framesTracked = 0;
            _highSpeedHoldTime = 0f;
            _pendingOcclusionVersion = -1L;
            _histHead = 0;
            _histCount = 0;
            Array.Clear(_history, 0, _history.Length);
        }

        public void Detach()
        {
            HasAnchor = false;
            WindowHandle = IntPtr.Zero;
            CurrentRect = new Native.RECT();
            PrevRect = new Native.RECT();
            AnchorOffsetX = 0f;
            WinVx = 0f;
            WinVy = 0f;
            WorkArea = Rectangle.Empty;
            _framesTracked = 0;
            _highSpeedHoldTime = 0f;
            _pendingOcclusionVersion = -1L;
            _histHead = 0;
            _histCount = 0;
            Array.Clear(_history, 0, _history.Length);
        }

        public void SyncOffsetFromCatX(float catX)
        {
            if (!HasAnchor) return;
            AnchorOffsetX = catX - CurrentRect.Left;
        }

        public static void ComputeHorizontalBounds(
            Native.RECT rect, Rectangle workArea, float scale,
            out float minX, out float maxX)
        {
            int w = rect.Right - rect.Left;
            float catHalfW = 38f * scale;
            float leftPad = Math.Min(56f * scale, w * 0.18f);
            float rightPad = Math.Min(170f * scale, w * 0.35f);
            minX = Math.Max(workArea.Left + catHalfW + 8f, rect.Left + leftPad);
            maxX = Math.Min(workArea.Right - catHalfW - 8f, rect.Right - rightPad);
        }

        public static bool TryFindMagneticCarryLedge(
            float catX,
            float catY,
            float scale,
            Rectangle fallbackWorkArea,
            IntPtr selfHwnd,
            IntPtr partnerHwnd,
            IntPtr settingsHwnd,
            Func<Native.POINT, Rectangle> getWorkArea,
            out IntPtr hitHwnd,
            out Native.RECT hitRect,
            out float hitSnapX,
            out float hitLedgeY,
            out Rectangle hitWorkArea,
            WindowZOrderSnapshot snapshot = null)
        {
            if (snapshot != null)
            {
                return snapshot.TryFindMagneticCarryLedge(
                    catX, catY, scale, getWorkArea,
                    out hitHwnd, out hitRect, out hitSnapX, out hitLedgeY, out hitWorkArea);
            }

            hitHwnd = IntPtr.Zero;
            hitRect = new Native.RECT();
            hitSnapX = catX;
            hitLedgeY = catY;
            hitWorkArea = fallbackWorkArea;

            float bestDy = float.MaxValue;
            float bestSnapX = catX;
            float bestLedgeY = catY;
            IntPtr bestHwnd = IntPtr.Zero;
            Native.RECT bestRect = new Native.RECT();
            Rectangle bestWork = fallbackWorkArea;

            Native.EnumWindows((hwnd, lParam) =>
            {
                if (!Native.IsOpaqueOccluderWindow(hwnd, IntPtr.Zero, selfHwnd, partnerHwnd, settingsHwnd))
                    return true;

                Native.RECT r;
                if (!Native.TryGetVisibleWindowBounds(hwnd, out r))
                    return true;

                int w = r.Right - r.Left;
                int h = r.Bottom - r.Top;
                if (w < MinWindowWidth || h < MinWindowHeight)
                    return true;

                if (catX < r.Left || catX > r.Right)
                    return true;

                Native.POINT pt = new Native.POINT { x = (int)Math.Round(catX), y = r.Top };
                Rectangle winWork = (getWorkArea != null) ? getWorkArea(pt) : fallbackWorkArea;
                if (winWork.IsEmpty)
                    return true;

                int minTop = winWork.Top + (int)(58f * scale + 6f);
                int maxTop = winWork.Bottom - (int)(54f * scale);
                if (r.Top < minTop || r.Top > maxTop)
                    return true;

                float ledgeY = r.Top - 16f * scale;
                if (catY < ledgeY - 50f * scale || catY > ledgeY + 42f * scale)
                    return true;

                float minX, maxX;
                ComputeHorizontalBounds(r, winWork, scale, out minX, out maxX);
                if (maxX <= minX + 12f)
                    return true;

                float snapX = catX;
                if (snapX < minX) snapX = minX;
                else if (snapX > maxX) snapX = maxX;

                if (Native.IsTopEdgeStripOccluded(hwnd, snapX, r.Top, 24f * scale, selfHwnd, partnerHwnd, settingsHwnd))
                    return true;

                float dy = Math.Abs(catY - ledgeY);
                if (dy < bestDy)
                {
                    bestDy = dy;
                    bestHwnd = hwnd;
                    bestRect = r;
                    bestSnapX = snapX;
                    bestLedgeY = ledgeY;
                    bestWork = winWork;
                }
                return true;
            }, IntPtr.Zero);

            if (bestHwnd == IntPtr.Zero) return false;
            hitHwnd = bestHwnd;
            hitRect = bestRect;
            hitSnapX = bestSnapX;
            hitLedgeY = bestLedgeY;
            hitWorkArea = bestWork;
            return true;
        }

        public AnchorUpdateResult Update(
            float dt,
            float currentCatX,
            float scale,
            IntPtr selfHwnd,
            IntPtr partnerHwnd,
            IntPtr settingsHwnd,
            Func<Native.POINT, Rectangle> getWorkArea,
            WindowZOrderSnapshot snapshot = null)
        {
            AnchorUpdateResult res = new AnchorUpdateResult();
            if (!HasAnchor || WindowHandle == IntPtr.Zero)
            {
                res.Status = AnchorUpdateStatus.None;
                return res;
            }

            Native.RECT rect;
            if (!Native.TryGetVisibleWindowBounds(WindowHandle, out rect))
            {
                res.Status = AnchorUpdateStatus.LostInvalid;
                res.WinVx = WinVx;
                res.WinVy = WinVy;
                return res;
            }

            int w = rect.Right - rect.Left;
            int h = rect.Bottom - rect.Top;
            if (w < MinWindowWidth || h < MinWindowHeight)
            {
                res.Status = AnchorUpdateStatus.LostInvalid;
                res.WindowRect = rect;
                res.WinVx = WinVx;
                res.WinVy = WinVy;
                return res;
            }

            float safeDt = (dt > 0.001f) ? dt : 0.001f;
            float dx = rect.Left - PrevRect.Left;
            float dy = rect.Top - PrevRect.Top;
            float instVx = dx / safeDt;
            float instVy = dy / safeDt;

            // Fast-response EMA keeps WinVx/WinVy ready for both detach checks and future fling eggs.
            float velAlpha = 1f - (float)Math.Exp(-22.0 * safeDt);
            WinVx += (instVx - WinVx) * velAlpha;
            WinVy += (instVy - WinVy) * velAlpha;
            if (Math.Abs(dx) < 0.01f && Math.Abs(dy) < 0.01f)
            {
                float decay = (float)Math.Exp(-28.0 * safeDt);
                WinVx *= decay;
                WinVy *= decay;
                if (Math.Abs(WinVx) < 1f) WinVx = 0f;
                if (Math.Abs(WinVy) < 1f) WinVy = 0f;
            }

            PrevRect = rect;
            CurrentRect = rect;

            // Push into 4-slot zero-GC ring buffer (~90ms short window) for fling debounce & velocity estimation.
            _history[_histHead].Dx = dx;
            _history[_histHead].Dy = dy;
            _history[_histHead].Dt = safeDt;
            _histHead = (_histHead + 1) & 3;
            if (_histCount < 4) _histCount++;

            float sumDx = 0f, sumDy = 0f, sumDt = 0f;
            float peakFrameSpeed = 0f;
            int movedSamples = 0;
            for (int i = 0; i < _histCount; i++)
            {
                int idx = (_histHead - 1 - i) & 3;
                MotionSample ms = _history[idx];
                if (i > 0 && sumDt + ms.Dt > ShortWindowMaxDt) break;
                sumDx += ms.Dx;
                sumDy += ms.Dy;
                sumDt += ms.Dt;
                float frameDist = (float)Math.Sqrt(ms.Dx * ms.Dx + ms.Dy * ms.Dy);
                float frameSpd = frameDist / Math.Max(ms.Dt, 0.004f);
                if (frameSpd > peakFrameSpeed) peakFrameSpeed = frameSpd;
                if (Math.Abs(ms.Dx) > 0.5f || Math.Abs(ms.Dy) > 0.5f) movedSamples++;
            }
            float denom = Math.Max(sumDt, 0.016f);
            float netDrag = (float)Math.Sqrt(sumDx * sumDx + sumDy * sumDy);
            float avgSpeed = netDrag / denom;
            float flingVx = sumDx / denom;
            float flingVy = sumDy / denom;
            float instDist = (float)Math.Sqrt(dx * dx + dy * dy);
            float instSpeed = instDist / safeDt;

            Native.POINT anchorPt = new Native.POINT
            {
                x = (int)Math.Round(rect.Left + AnchorOffsetX),
                y = rect.Top
            };
            Rectangle winWorkArea = (getWorkArea != null) ? getWorkArea(anchorPt) : WorkArea;
            if (winWorkArea.IsEmpty)
            {
                res.Status = AnchorUpdateStatus.LostInvalid;
                res.WindowRect = rect;
                res.DeltaX = dx;
                res.DeltaY = dy;
                res.WinVx = WinVx;
                res.WinVy = WinVy;
                res.FlingVx = flingVx;
                res.FlingVy = flingVy;
                return res;
            }
            WorkArea = winWorkArea;

            res.WindowRect = rect;
            res.WorkArea = winWorkArea;
            res.DeltaX = dx;
            res.DeltaY = dy;
            res.WinVx = WinVx;
            res.WinVy = WinVy;
            res.FlingVx = flingVx;
            res.FlingVy = flingVy;

            // Compute horizontal bounds & vertical top gap for the three-tier headroom rule (only in docked Update).
            int maxTop = winWorkArea.Bottom - (int)(54f * scale);
            if (rect.Top > maxTop)
            {
                _highSpeedHoldTime = 0f;
                res.Status = AnchorUpdateStatus.LostInvalid;
                return res;
            }

            float minX, maxX;
            ComputeHorizontalBounds(rect, winWorkArea, scale, out minX, out maxX);
            if (maxX <= minX + 12f)
            {
                _highSpeedHoldTime = 0f;
                res.Status = AnchorUpdateStatus.LostInvalid;
                return res;
            }

            float targetX = rect.Left + AnchorOffsetX;
            if (targetX < minX) targetX = minX;
            else if (targetX > maxX) targetX = maxX;
            float targetY = rect.Top - 16f * scale;
            AnchorOffsetX = targetX - rect.Left;

            res.MinX = minX;
            res.MaxX = maxX;
            res.TargetX = targetX;
            res.TargetY = targetY;

            float gap = rect.Top - winWorkArea.Top;
            bool inCrushZone = (gap < HeadroomCrushLine * scale);
            bool inSqueezeZone = (!inCrushZone && gap < HeadroomNormal * scale);

            // Tier 1: Extreme crush zone (gap < 22 * scale, including maximize or jamming window into top screen rim).
            if (inCrushZone)
            {
                _highSpeedHoldTime = 0f;
                if (IsOccludedWithFreshRecheck(snapshot, WindowHandle, targetX, rect.Top, 24f * scale, selfHwnd, partnerHwnd, settingsHwnd))
                {
                    res.Status = AnchorUpdateStatus.LostOccluded;
                    return res;
                }
                res.SqueezeRatio = 1f;
                res.Status = AnchorUpdateStatus.CrushedFlat;
                return res;
            }

            // Evaluate upward lift protection (~49 deg natural drag cone) / fling / detach.
            // Upward dragging NEVER detaches/pops off the window anchor (prevents window overtaking the cat mid-air!).
            bool skipDetachChecks = false;
            if (_framesTracked >= 1)
            {
                bool isUpwardLift = (sumDy < -1.5f || dy < -0.5f)
                    && (Math.Abs(sumDx) <= Math.Max(Math.Abs(sumDy), 1f) * 1.15f)
                    && (currentCatX >= rect.Left - 16f * scale && currentCatX <= rect.Right + 16f * scale);
                if (isUpwardLift)
                {
                    _highSpeedHoldTime = 0f;
                    skipDetachChecks = true;
                }

                if (!skipDetachChecks)
                {
                    bool isPureDownwardDrop = (sumDy > 0f)
                        && (Math.Abs(sumDx) < sumDy * 0.45f)
                        && (currentCatX >= rect.Left + 26f * scale && currentCatX <= rect.Right - 26f * scale);
                    // Single-frame large horizontal yank out from under the cat's feet detaches immediately
                    // instead of waiting in the fling hold buffer (avoids snapping back if window stops next frame).
                    if (Math.Abs(dx) > DetachInstantJumpPx
                        && (currentCatX < rect.Left - 8f * scale || currentCatX > rect.Right + 8f * scale))
                    {
                        _highSpeedHoldTime = 0f;
                        res.Status = AnchorUpdateStatus.LostDetached;
                        return res;
                    }
                    float smoothSpeed = (float)Math.Sqrt(WinVx * WinVx + WinVy * WinVy);
                    if (!isPureDownwardDrop
                        && movedSamples >= 2
                        && netDrag >= FlingMinNetDragPx
                        && (avgSpeed >= FlingSpeedThreshold || peakFrameSpeed >= FlingSpeedThreshold || smoothSpeed >= FlingSpeedThreshold))
                    {
                        _highSpeedHoldTime = 0f;
                        res.Status = AnchorUpdateStatus.LostFlung;
                        return res;
                    }

                    bool mediumDetach = (instDist > DetachInstantJumpPx)
                        || (movedSamples >= 2 && netDrag >= 32f && avgSpeed > DetachSpeedThreshold && smoothSpeed > DetachSpeedThreshold * 0.85f);
                    if (mediumDetach)
                    {
                        bool looksLikeFling = !isPureDownwardDrop
                            && Math.Max(instSpeed, peakFrameSpeed) >= FlingSpeedThreshold * 0.85f;
                        if (looksLikeFling && (netDrag < FlingMinNetDragPx || movedSamples < 2) && _highSpeedHoldTime < 0.055f)
                        {
                            _highSpeedHoldTime += safeDt;
                        }
                        else
                        {
                            _highSpeedHoldTime = 0f;
                            res.Status = AnchorUpdateStatus.LostDetached;
                            return res;
                        }
                    }
                    else
                    {
                        _highSpeedHoldTime = 0f;
                    }
                }
            }

            _framesTracked++;

            if (IsOccludedWithFreshRecheck(snapshot, WindowHandle, targetX, rect.Top, 24f * scale, selfHwnd, partnerHwnd, settingsHwnd))
            {
                res.Status = AnchorUpdateStatus.LostOccluded;
                return res;
            }

            if (inSqueezeZone)
            {
                float ratio = (HeadroomNormal * scale - gap) / Math.Max(1f, (HeadroomNormal - HeadroomCrushLine) * scale);
                res.SqueezeRatio = ratio < 0f ? 0f : (ratio > 1f ? 1f : ratio);
            }
            else
            {
                res.SqueezeRatio = 0f;
            }

            res.Status = AnchorUpdateStatus.Valid;
            return res;
        }

        private bool IsOccludedWithFreshRecheck(
            WindowZOrderSnapshot snapshot,
            IntPtr targetHwnd, float targetX, int topY, float footHalfW,
            IntPtr selfHwnd, IntPtr partnerHwnd, IntPtr settingsHwnd)
        {
            if (snapshot == null)
            {
                _pendingOcclusionVersion = -1L;
                return Native.IsTopEdgeStripOccluded(targetHwnd, targetX, topY, footHalfW, selfHwnd, partnerHwnd, settingsHwnd);
            }
            if (!snapshot.IsTopEdgeStripOccluded(targetHwnd, targetX, topY, footHalfW))
            {
                _pendingOcclusionVersion = -1L;
                return false;
            }
            long currentVersion = snapshot.CompletedVersion;
            if (_pendingOcclusionVersion < 0L)
            {
                // First occlusion hit: record version, trigger one async background refresh, wait for next version.
                _pendingOcclusionVersion = currentVersion;
                snapshot.ForceRefreshCurrent(selfHwnd, partnerHwnd, settingsHwnd);
                return false;
            }
            if (currentVersion == _pendingOcclusionVersion)
            {
                return false;
            }
            // Background refresh finished (new CompletedVersion) and window edge is still occluded.
            _pendingOcclusionVersion = -1L;
            return true;
        }
    }
}
