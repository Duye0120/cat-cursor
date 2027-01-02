//! Non-blocking window top-edge anchor tracker built purely on background Z-order snapshots.
//!
//! Mirrors v1 `src/WindowAnchorTracker.cs` and `src/Native.cs` occlusion geometry with zero
//! synchronous `EnumWindows` or DWM IPC calls on the UI thread.

use crate::WindowRect;

/// Minimum window width considered valid to perch on (matches v1 `WindowAnchorTracker.MinWindowWidth`).
pub const MIN_WINDOW_WIDTH: i32 = 220;
/// Minimum window height considered valid to perch on (matches v1 `WindowAnchorTracker.MinWindowHeight`).
pub const MIN_WINDOW_HEIGHT: i32 = 120;
/// Upward drag speed threshold (px/s) that triggers elastic pop-up jump (matches v1 `PopUpSpeedThreshold`).
pub const POP_UP_SPEED_THRESHOLD: f32 = 520.0;
/// Minimum net upward displacement (px) inside the short window to debounce jitter (matches v1 `PopUpMinNetDragPx`).
pub const POP_UP_MIN_NET_DRAG_PX: f32 = 18.0;
/// Horizontal fling speed threshold (px/s) over the short window (matches `cat-brain::WINDOW_FLING_SPEED_THRESHOLD`).
pub const FLING_SPEED_THRESHOLD: f32 = 1650.0;
/// Minimum horizontal net displacement (px) inside the ~120ms short window to trigger fling.
pub const FLING_MIN_NET_DRAG_PX: f32 = 60.0;
/// Short-window duration (s) used to accumulate multi-frame horizontal fling on 144Hz/240Hz displays.
pub const FLING_WINDOW_MAX_DT: f32 = 0.120;
/// Minimum top-edge headroom (px) below `work_area_top` before maximize/top-crush detach (matches v1 `HeadroomCrushLine`).
pub const HEADROOM_CRUSH_LINE: f32 = 22.0;
/// Horizontal landing margin (px) from each window edge (unified with `cat-core::sweep_landing_y`).
pub const LANDING_EDGE_MARGIN: f32 = 20.0;
/// Horizontal padding (px) from each window side edge when clamping the perched cat.
pub const EDGE_PAD: f32 = 38.0;
/// Half-width (px) of the foot contact strip checked for occlusion (matches v1 `24f * scale`).
pub const OCCLUSION_HALF_SPAN: f32 = 24.0;

const MOTION_HISTORY_CAP: usize = 64;
const SHORT_WINDOW_MAX_DT: f32 = 0.095;
const FLING_TRAILING_STILL_MAX_DT: f32 = 0.035;
const SWEEP_EPS: f32 = 2.0;
const OCC_VERTICAL_BELOW_PAD: f32 = 10.0;
const OCC_VERTICAL_ABOVE_PAD: f32 = 12.0;
const MAX_OCCLUSION_INTERVALS: usize = 64;

/// Reason a perched cat detached from its anchor window and entered free fall.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DetachReason {
    /// Target window disappeared from topology (closed, minimized, cloaked) or collapsed below min size.
    ClosedOrMinimized,
    /// Target window's standing strip was covered by higher Z-order windows across 2 distinct snapshots.
    Occluded,
    /// Target window maximized or jammed against the top of the work area (insufficient headroom).
    OutOfBounds,
    /// Explicit manual detach requested by caller/state machine.
    ManualDetach,
}

/// Result of stepping [`WindowAnchorTracker::update`] against the latest async window snapshot.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum AnchorStatus {
    /// No window is currently anchored.
    None,
    /// Cat remains anchored on the window top edge.
    /// When the user drags the window rapidly upward, `pop_up_speed > 0.0` (px/s) signals an elastic pop-up jump.
    Attached {
        anchor_x: f32,
        anchor_y: f32,
        delta_x: f32,
        delta_y: f32,
        pop_up_speed: f32,
    },
    /// Anchor was lost and the cat should detach into gravity free fall.
    DetachedDrop { reason: DetachReason },
}

#[derive(Debug, Clone, Copy, Default)]
struct MotionSample {
    dx: f32,
    dy: f32,
    dt: f32,
}

/// Zero-IPC per-frame window ledge anchor tracker consuming `&[WindowRect]` snapshots
/// ordered top-to-bottom by Z order.
pub struct WindowAnchorTracker {
    attached_hwnd: Option<isize>,
    prev_rect: WindowRect,
    offset_x: f32,
    offset_ratio: f32,
    last_anchor_x: f32,
    last_anchor_y: f32,
    win_vx: f32,
    win_vy: f32,
    history: [MotionSample; MOTION_HISTORY_CAP],
    hist_head: usize,
    hist_count: usize,
    last_fling_vx: f32,
    last_net_drag_x: f32,
    pending_occlusion_version: Option<u64>,
    lost_hwnd_exclusion: Option<(isize, u64)>,
}

impl Default for WindowAnchorTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl WindowAnchorTracker {
    /// Create an unattached anchor tracker.
    pub fn new() -> Self {
        Self {
            attached_hwnd: None,
            prev_rect: WindowRect::default(),
            offset_x: 0.0,
            offset_ratio: 0.5,
            last_anchor_x: 0.0,
            last_anchor_y: 0.0,
            win_vx: 0.0,
            win_vy: 0.0,
            history: [MotionSample::default(); MOTION_HISTORY_CAP],
            hist_head: 0,
            hist_count: 0,
            last_fling_vx: 0.0,
            last_net_drag_x: 0.0,
            pending_occlusion_version: None,
            lost_hwnd_exclusion: None,
        }
    }

    /// Unified landing-candidate eligibility check (matches `cat-core` landing geometry and
    /// excludes stale detached handles).
    pub fn is_valid_landing_candidate(
        rect: &WindowRect,
        work_top: f32,
        excluded_hwnd: Option<isize>,
    ) -> bool {
        if rect.hwnd == 0 || excluded_hwnd == Some(rect.hwnd) {
            return false;
        }
        rect.width() >= MIN_WINDOW_WIDTH
            && rect.height() >= MIN_WINDOW_HEIGHT
            && (rect.top as f32) >= work_top + HEADROOM_CRUSH_LINE
    }

    /// Continuous vertical sweep checking whether a falling cat crosses an unoccluded window top edge
    /// between `prev_y` and `next_y`.
    ///
    /// `topology` must be ordered front-to-back (highest Z order first). If a higher Z-order window
    /// covers `(cat_x, rect.top)` (or over half of `[cat_x - half_span, cat_x + half_span]`), that
    /// lower window is skipped. Returns `Some((hwnd, clamped_x, top_y))` for the highest top edge hit.
    pub fn find_landing_window(
        prev_y: f32,
        next_y: f32,
        cat_x: f32,
        half_span: f32,
        work_top: f32,
        topology: &[WindowRect],
    ) -> Option<(isize, f32, f32)> {
        Self::find_landing_window_filtered(prev_y, next_y, cat_x, half_span, work_top, topology, None)
    }

    /// Continuous vertical sweep identical to [`Self::find_landing_window`] with an optional
    /// `excluded_hwnd` filter (prevents re-attaching to a just-detached stale window before the
    /// next background topology snapshot removes it).
    pub fn find_landing_window_filtered(
        prev_y: f32,
        next_y: f32,
        cat_x: f32,
        half_span: f32,
        work_top: f32,
        topology: &[WindowRect],
        excluded_hwnd: Option<isize>,
    ) -> Option<(isize, f32, f32)> {
        if next_y < prev_y {
            return None;
        }

        let mut best: Option<(isize, f32, f32)> = None;

        for (idx, rect) in topology.iter().enumerate() {
            if !Self::is_valid_landing_candidate(rect, work_top, excluded_hwnd) {
                continue;
            }

            let left = rect.left as f32;
            let right = rect.right as f32;
            if cat_x < left + LANDING_EDGE_MARGIN || cat_x > right - LANDING_EDGE_MARGIN {
                continue;
            }

            let top_y = rect.top as f32;
            if top_y < prev_y - SWEEP_EPS || top_y > next_y + SWEEP_EPS {
                continue;
            }

            let (min_x, max_x) = horizontal_clamp_bounds(rect);
            let land_x = cat_x.clamp(min_x, max_x);

            if is_top_edge_strip_occluded_filtered(
                topology,
                idx,
                cat_x,
                top_y,
                half_span,
                excluded_hwnd,
            ) {
                continue;
            }
            if (land_x - cat_x).abs() > 0.5
                && is_top_edge_strip_occluded_filtered(
                    topology,
                    idx,
                    land_x,
                    top_y,
                    half_span,
                    excluded_hwnd,
                )
            {
                continue;
            }

            let take = match best {
                None => true,
                Some((_, _, best_y)) => top_y < best_y,
            };
            if take {
                best = Some((rect.hwnd, land_x, top_y));
            }
        }

        best
    }

    /// Finds a landing point exclusively on `target_hwnd` within `[prev_y, next_y]`,
    /// preserving full Z-order occlusion checks against all higher windows in `topology`.
    ///
    /// Never falls back to another overlapping window (e.g. a rear window with a smaller `top_y`);
    /// returns `None` if `target_hwnd` is missing, excluded, outside tolerance, or occluded.
    #[allow(clippy::too_many_arguments)]
    pub fn find_landing_for_target_hwnd(
        prev_y: f32,
        next_y: f32,
        cat_x: f32,
        half_span: f32,
        work_top: f32,
        topology: &[WindowRect],
        excluded_hwnd: Option<isize>,
        target_hwnd: isize,
    ) -> Option<(isize, f32, f32)> {
        if target_hwnd == 0
            || !prev_y.is_finite()
            || !next_y.is_finite()
            || !cat_x.is_finite()
            || next_y < prev_y - SWEEP_EPS
        {
            return None;
        }

        let (idx, rect) = topology
            .iter()
            .enumerate()
            .find(|(_, r)| r.hwnd == target_hwnd)?;

        if !Self::is_valid_landing_candidate(rect, work_top, excluded_hwnd) {
            return None;
        }

        let left = rect.left as f32;
        let right = rect.right as f32;
        if cat_x < left + LANDING_EDGE_MARGIN || cat_x > right - LANDING_EDGE_MARGIN {
            return None;
        }

        let top_y = rect.top as f32;
        if top_y < prev_y - SWEEP_EPS || top_y > next_y + SWEEP_EPS {
            return None;
        }

        let (min_x, max_x) = horizontal_clamp_bounds(rect);
        let land_x = cat_x.clamp(min_x, max_x);

        if is_top_edge_strip_occluded_filtered(
            topology,
            idx,
            cat_x,
            top_y,
            half_span,
            excluded_hwnd,
        ) {
            return None;
        }
        if (land_x - cat_x).abs() > 0.5
            && is_top_edge_strip_occluded_filtered(
                topology,
                idx,
                land_x,
                top_y,
                half_span,
                excluded_hwnd,
            )
        {
            return None;
        }

        Some((rect.hwnd, land_x, top_y))
    }

    /// Exclude `hwnd` from landing checks until the background topology snapshot advances past
    /// `current_snap_ver`, preventing immediate re-attachment to a stale closed/detached window.
    pub fn exclude_hwnd_until_next_snapshot(&mut self, hwnd: isize, current_snap_ver: u64) {
        if hwnd != 0 {
            self.lost_hwnd_exclusion = Some((hwnd, current_snap_ver));
        }
    }

    /// Read-only query returning the currently excluded stale handle when `current_snap_ver`
    /// still matches the snapshot version at detach time.
    pub fn excluded_hwnd(&self, current_snap_ver: u64) -> Option<isize> {
        match self.lost_hwnd_exclusion {
            Some((hwnd, ver)) if ver == current_snap_ver => Some(hwnd),
            _ => None,
        }
    }

    /// Synchronizes and returns the active stale-window exclusion for `current_snap_ver`.
    ///
    /// Keeps excluding `hwnd` while `current_snap_ver` matches the detach snapshot version, and
    /// releases the exclusion once a newer snapshot arrives (or `hwnd` is confirmed absent).
    pub fn active_excluded_hwnd(
        &mut self,
        current_snap_ver: u64,
        topology: &[WindowRect],
    ) -> Option<isize> {
        let (hwnd, recorded_ver) = self.lost_hwnd_exclusion?;
        if current_snap_ver == recorded_ver {
            if topology.iter().any(|r| r.hwnd == hwnd) {
                Some(hwnd)
            } else {
                // Already absent from the current slice, no need to keep excluding.
                self.lost_hwnd_exclusion = None;
                None
            }
        } else {
            // A fresh topology snapshot has arrived; release exclusion.
            self.lost_hwnd_exclusion = None;
            None
        }
    }

    /// Explicitly clears any pending stale-window exclusion.
    pub fn clear_excluded_hwnd(&mut self) {
        self.lost_hwnd_exclusion = None;
    }

    /// Returns `(fling_vx, net_drag_x)` accumulated over the recent `~120ms` horizontal window
    /// when both `|net_drag_x| >= FLING_MIN_NET_DRAG_PX (60px)` and
    /// `|fling_vx| >= FLING_SPEED_THRESHOLD (1650 px/s)` are satisfied; otherwise `(0.0, 0.0)`.
    pub fn recent_horizontal_fling(&self) -> (f32, f32) {
        (self.last_fling_vx, self.last_net_drag_x)
    }

    /// Attach to `hwnd` at horizontal coordinate `cat_x` along `rect`'s top edge,
    /// recording both absolute offset from `rect.left` and proportional offset across `rect.width()`.
    pub fn attach(&mut self, hwnd: isize, cat_x: f32, rect: &WindowRect) {
        if hwnd == 0 || rect.width() <= 0 || rect.height() <= 0 {
            self.detach();
            return;
        }

        let (min_x, max_x) = horizontal_clamp_bounds(rect);
        let clamped_x = cat_x.clamp(min_x, max_x);
        let w = rect.width() as f32;
        let offset_x = clamped_x - rect.left as f32;

        self.attached_hwnd = Some(hwnd);
        self.prev_rect = *rect;
        self.offset_x = offset_x;
        self.offset_ratio = (offset_x / w.max(1.0)).clamp(0.0, 1.0);
        self.last_anchor_x = clamped_x;
        self.last_anchor_y = rect.top as f32;
        self.win_vx = 0.0;
        self.win_vy = 0.0;
        self.history = [MotionSample::default(); MOTION_HISTORY_CAP];
        self.hist_head = 0;
        self.hist_count = 0;
        self.last_fling_vx = 0.0;
        self.last_net_drag_x = 0.0;
        self.pending_occlusion_version = None;
        if matches!(self.lost_hwnd_exclusion, Some((h, _)) if h == hwnd) {
            self.lost_hwnd_exclusion = None;
        }
    }

    /// Detach from the currently anchored window and reset all motion and debounce state.
    ///
    /// Preserves `lost_hwnd_exclusion` so subsequent landing queries on the same snapshot version
    /// will not immediately snap back onto a just-detached stale window.
    pub fn detach(&mut self) {
        self.attached_hwnd = None;
        self.prev_rect = WindowRect::default();
        self.offset_x = 0.0;
        self.offset_ratio = 0.5;
        self.last_anchor_x = 0.0;
        self.last_anchor_y = 0.0;
        self.win_vx = 0.0;
        self.win_vy = 0.0;
        self.history = [MotionSample::default(); MOTION_HISTORY_CAP];
        self.hist_head = 0;
        self.hist_count = 0;
        self.last_fling_vx = 0.0;
        self.last_net_drag_x = 0.0;
        self.pending_occlusion_version = None;
    }

    /// Returns `true` if currently anchored to a window.
    pub fn is_attached(&self) -> bool {
        self.attached_hwnd.is_some()
    }

    /// Returns the currently anchored window handle, if any.
    pub fn attached_hwnd(&self) -> Option<isize> {
        self.attached_hwnd
    }

    /// Advance tracking against the latest background Z-order topology snapshot.
    ///
    /// Occlusion detach requires confirmation across 2 distinct `snapshot_version` values so a
    /// single noisy async snapshot never drops the cat mid-stand.
    pub fn update(
        &mut self,
        dt: f32,
        topology: &[WindowRect],
        work_area_top: f32,
        snapshot_version: u64,
    ) -> AnchorStatus {
        let hwnd = match self.attached_hwnd {
            Some(h) => h,
            None => return AnchorStatus::None,
        };
        let live_rect = topology.iter().find(|r| r.hwnd == hwnd).copied();
        self.update_with_live_rect(dt, topology, live_rect, work_area_top, snapshot_version)
    }

    /// Update the anchor using a real-time single-HWND `live_rect` for smooth 60–240Hz following
    /// and accurate per-frame velocity derivatives, while keeping Z-order occlusion checks purely
    /// on the async `topology` snapshot + 2-version debounce.
    pub fn update_with_live_rect(
        &mut self,
        dt: f32,
        topology: &[WindowRect],
        live_rect: Option<WindowRect>,
        work_area_top: f32,
        snapshot_version: u64,
    ) -> AnchorStatus {
        self.update_with_live_rect_scaled(dt, topology, live_rect, work_area_top, snapshot_version, 1.0)
    }

    /// Scale-aware variant of [`Self::update_with_live_rect`]: evaluates top crush headroom against
    /// `HEADROOM_CRUSH_LINE * scale` (matching `CatLifeMachine` 1:1 so scaled cats enter liquid
    /// squeeze instead of detaching prematurely).
    pub fn update_with_live_rect_scaled(
        &mut self,
        dt: f32,
        topology: &[WindowRect],
        live_rect: Option<WindowRect>,
        work_area_top: f32,
        snapshot_version: u64,
        scale: f32,
    ) -> AnchorStatus {
        let hwnd = match self.attached_hwnd {
            Some(h) => h,
            None => return AnchorStatus::None,
        };

        let rect = match live_rect {
            Some(r) => r,
            None => {
                self.detach();
                self.exclude_hwnd_until_next_snapshot(hwnd, snapshot_version);
                return AnchorStatus::DetachedDrop {
                    reason: DetachReason::ClosedOrMinimized,
                };
            }
        };
        let topo_idx = topology.iter().position(|r| r.hwnd == hwnd);

        let new_w = rect.width();
        let new_h = rect.height();
        if new_w < MIN_WINDOW_WIDTH || new_h < MIN_WINDOW_HEIGHT {
            self.detach();
            self.exclude_hwnd_until_next_snapshot(hwnd, snapshot_version);
            return AnchorStatus::DetachedDrop {
                reason: DetachReason::ClosedOrMinimized,
            };
        }

        let safe_dt = if dt.is_finite() {
            dt.clamp(0.001, 0.25)
        } else {
            0.016
        };

        let win_dx =
            ((rect.left + rect.right) - (self.prev_rect.left + self.prev_rect.right)) as f32 * 0.5;
        let win_dy = (rect.top - self.prev_rect.top) as f32;
        let inst_vx = win_dx / safe_dt;
        let inst_vy = win_dy / safe_dt;

        // Fast-response EMA matching v1 velocity tracking (both horizontal and vertical).
        let vel_alpha = 1.0 - (-22.0 * safe_dt).exp();
        self.win_vx += (inst_vx - self.win_vx) * vel_alpha;
        if win_dx.abs() < 0.01 {
            let decay = (-28.0 * safe_dt).exp();
            self.win_vx *= decay;
            if self.win_vx.abs() < 1.0 {
                self.win_vx = 0.0;
            }
        }

        self.win_vy += (inst_vy - self.win_vy) * vel_alpha;
        if win_dy.abs() < 0.01 {
            let decay = (-28.0 * safe_dt).exp();
            self.win_vy *= decay;
            if self.win_vy.abs() < 1.0 {
                self.win_vy = 0.0;
            }
        }

        // Push into 64-slot ring buffer covering ~120ms even at 240Hz-500Hz refresh rates.
        self.history[self.hist_head] = MotionSample {
            dx: win_dx,
            dy: win_dy,
            dt: safe_dt,
        };
        self.hist_head = (self.hist_head + 1) % MOTION_HISTORY_CAP;
        if self.hist_count < MOTION_HISTORY_CAP {
            self.hist_count += 1;
        }

        // Short-window (~95ms) upward drag evaluation (suffix sub-windows avoid idle-frame dilution).
        let mut sum_dy = 0.0_f32;
        let mut sum_dt_y = 0.0_f32;
        let mut best_up_drag = (-win_dy).max(0.0);
        let mut best_up_avg_vy = 0.0_f32;
        for i in 0..self.hist_count {
            let slot = (self.hist_head + MOTION_HISTORY_CAP - 1 - i) % MOTION_HISTORY_CAP;
            let sample = self.history[slot];
            if i > 0 && sum_dt_y + sample.dt > SHORT_WINDOW_MAX_DT {
                break;
            }
            sum_dy += sample.dy;
            sum_dt_y += sample.dt;
            if -sum_dy >= POP_UP_MIN_NET_DRAG_PX {
                best_up_drag = best_up_drag.max(-sum_dy);
                let sub_up_vy = -sum_dy / sum_dt_y.max(0.016);
                if sub_up_vy > best_up_avg_vy {
                    best_up_avg_vy = sub_up_vy;
                }
            }
        }
        let avg_vy = sum_dy / sum_dt_y.max(0.016);

        let pop_up_speed = if win_dy < -0.5 || sum_dy < -1.5 {
            let net_up_drag = best_up_drag.max(-sum_dy);
            let up_speed = (-inst_vy).max(-avg_vy).max(best_up_avg_vy).max(-self.win_vy);
            if net_up_drag >= POP_UP_MIN_NET_DRAG_PX && up_speed >= POP_UP_SPEED_THRESHOLD {
                up_speed
            } else {
                0.0
            }
        } else {
            0.0
        };

        // Short-window (~120ms) horizontal fling evaluation for 144Hz/240Hz displays.
        // Trailing stillness > 35ms means the window already came to rest.
        let mut trailing_still_dt = 0.0_f32;
        for i in 0..self.hist_count {
            let slot = (self.hist_head + MOTION_HISTORY_CAP - 1 - i) % MOTION_HISTORY_CAP;
            let sample = self.history[slot];
            if sample.dx.abs() >= 0.5 {
                break;
            }
            trailing_still_dt += sample.dt;
            if trailing_still_dt > FLING_TRAILING_STILL_MAX_DT {
                break;
            }
        }

        let mut fling_vx = 0.0_f32;
        let mut fling_net_dx = 0.0_f32;
        if trailing_still_dt <= FLING_TRAILING_STILL_MAX_DT {
            let mut sum_dx = 0.0_f32;
            let mut sum_dt_x = 0.0_f32;
            for i in 0..self.hist_count {
                let slot = (self.hist_head + MOTION_HISTORY_CAP - 1 - i) % MOTION_HISTORY_CAP;
                let sample = self.history[slot];
                if i > 0 && sum_dt_x + sample.dt > FLING_WINDOW_MAX_DT {
                    break;
                }
                sum_dx += sample.dx;
                sum_dt_x += sample.dt;
                if sum_dx.abs() >= FLING_MIN_NET_DRAG_PX {
                    let sub_avg_vx = sum_dx / sum_dt_x.max(0.016);
                    let cand_vx = if self.win_vx.signum() == sum_dx.signum()
                        && self.win_vx.abs() > sub_avg_vx.abs()
                    {
                        self.win_vx
                    } else {
                        sub_avg_vx
                    };
                    if cand_vx.abs() >= FLING_SPEED_THRESHOLD && cand_vx.abs() > fling_vx.abs() {
                        fling_vx = cand_vx;
                        fling_net_dx = sum_dx;
                    }
                }
            }
        }
        self.last_fling_vx = fling_vx;
        self.last_net_drag_x = fling_net_dx;

        let eff_scale = if scale.is_finite() {
            scale.clamp(0.5, 2.5)
        } else {
            1.0
        };
        let gap = rect.top as f32 - work_area_top;
        if gap < HEADROOM_CRUSH_LINE * eff_scale {
            self.detach();
            self.exclude_hwnd_until_next_snapshot(hwnd, snapshot_version);
            return AnchorStatus::DetachedDrop {
                reason: DetachReason::OutOfBounds,
            };
        }

        let prev_w = self.prev_rect.width() as f32;
        let cur_w = new_w as f32;
        let raw_anchor_x = if (cur_w - prev_w).abs() > 0.5 {
            rect.left as f32 + self.offset_ratio * cur_w
        } else {
            rect.left as f32 + self.offset_x
        };
        let (min_x, max_x) = horizontal_clamp_bounds(&rect);
        let anchor_x = raw_anchor_x.clamp(min_x, max_x);
        let anchor_y = rect.top as f32;

        let delta_x = anchor_x - self.last_anchor_x;
        let delta_y = anchor_y - self.last_anchor_y;

        self.offset_x = anchor_x - rect.left as f32;
        self.offset_ratio = (self.offset_x / cur_w.max(1.0)).clamp(0.0, 1.0);
        self.prev_rect = rect;
        self.last_anchor_x = anchor_x;
        self.last_anchor_y = anchor_y;

        if let Some(idx) = topo_idx {
            if is_top_edge_strip_occluded_filtered(
                topology,
                idx,
                anchor_x,
                anchor_y,
                OCCLUSION_HALF_SPAN,
                None,
            ) {
                match self.pending_occlusion_version {
                    None => {
                        self.pending_occlusion_version = Some(snapshot_version);
                    }
                    Some(prev_ver) if prev_ver == snapshot_version => {}
                    Some(_) => {
                        self.detach();
                        self.exclude_hwnd_until_next_snapshot(hwnd, snapshot_version);
                        return AnchorStatus::DetachedDrop {
                            reason: DetachReason::Occluded,
                        };
                    }
                }
            } else {
                self.pending_occlusion_version = None;
            }
        }

        AnchorStatus::Attached {
            anchor_x,
            anchor_y,
            delta_x,
            delta_y,
            pop_up_speed,
        }
    }
}

fn horizontal_clamp_bounds(rect: &WindowRect) -> (f32, f32) {
    let w = rect.width().max(0) as f32;
    let pad = EDGE_PAD.min(w * 0.25);
    let min_x = rect.left as f32 + pad;
    let max_x = rect.right as f32 - pad;
    if min_x <= max_x {
        (min_x, max_x)
    } else {
        let mid = 0.5 * (rect.left as f32 + rect.right as f32);
        (mid, mid)
    }
}

/// Checks whether higher Z-order windows (`&topology[..target_idx]`) cover the center point
/// `(cat_x, top_y)` or more than half of `[cat_x - half_span, cat_x + half_span]`, optionally
/// skipping an `excluded_hwnd` that has already detached/closed in a stale snapshot.
fn is_top_edge_strip_occluded_filtered(
    topology: &[WindowRect],
    target_idx: usize,
    cat_x: f32,
    top_y: f32,
    half_span: f32,
    excluded_hwnd: Option<isize>,
) -> bool {
    let foot_half_w = half_span.max(0.0);
    let strip_l = cat_x - foot_half_w;
    let strip_r = cat_x + foot_half_w;
    let strip_w = strip_r - strip_l;

    let mut intervals = [(0.0_f32, 0.0_f32); MAX_OCCLUSION_INTERVALS];
    let mut count = 0usize;

    for occ in &topology[..target_idx] {
        if occ.width() <= 0 || occ.height() <= 0 || excluded_hwnd == Some(occ.hwnd) {
            continue;
        }
        let occ_top = occ.top as f32;
        let occ_bottom = occ.bottom as f32;
        if occ_top <= top_y + OCC_VERTICAL_BELOW_PAD && occ_bottom >= top_y - OCC_VERTICAL_ABOVE_PAD
        {
            let occ_left = occ.left as f32;
            let occ_right = occ.right as f32;
            if occ_left <= cat_x && occ_right >= cat_x {
                return true;
            }
            if strip_w > 0.1 {
                let ov_l = occ_left.max(strip_l);
                let ov_r = occ_right.min(strip_r);
                if ov_r > ov_l && count < MAX_OCCLUSION_INTERVALS {
                    intervals[count] = (ov_l, ov_r);
                    count += 1;
                }
            }
        }
    }

    if count == 0 || strip_w <= 0.1 {
        return false;
    }

    // Insertion sort intervals by start (zero heap allocation, typically 1-4 entries).
    for i in 1..count {
        let key = intervals[i];
        let mut j = i;
        while j > 0 && intervals[j - 1].0 > key.0 {
            intervals[j] = intervals[j - 1];
            j -= 1;
        }
        intervals[j] = key;
    }

    let mut cur_l = intervals[0].0;
    let mut cur_r = intervals[0].1;
    let mut covered = 0.0_f32;
    for &(start, end) in &intervals[1..count] {
        if start <= cur_r {
            if end > cur_r {
                cur_r = end;
            }
        } else {
            covered += cur_r - cur_l;
            cur_l = start;
            cur_r = end;
        }
    }
    covered += cur_r - cur_l;

    covered > strip_w * 0.5
}

#[cfg(test)]
mod tests {
    use super::*;

    fn win(hwnd: isize, left: i32, top: i32, right: i32, bottom: i32) -> WindowRect {
        WindowRect {
            left,
            top,
            right,
            bottom,
            hwnd,
        }
    }

    #[test]
    fn sweep_hits_highest_unoccluded_window_in_range() {
        let topo = [
            win(1, 100, 420, 600, 800),
            win(2, 100, 400, 600, 800), // Higher top bar encountered first while falling
        ];
        // Window 2's top (400) is above window 1's top (420), so window 1 does not occlude y=400.
        let hit = WindowAnchorTracker::find_landing_window(390.0, 430.0, 300.0, 24.0, 0.0, &topo);
        assert_eq!(hit, Some((2, 300.0, 400.0)));
    }

    #[test]
    fn sweep_rejects_window_occluded_by_higher_z_order() {
        // Tall foreground window covers center (300, 400) of background window 2.
        let topo_center = [
            win(10, 150, 120, 500, 700),
            win(20, 100, 400, 600, 800),
        ];
        assert_eq!(
            WindowAnchorTracker::find_landing_window(380.0, 420.0, 300.0, 24.0, 0.0, &topo_center),
            None
        );

        // Two flanking foreground windows leave the exact center open, but cover >50% of half_span=24 (48px strip).
        let topo_split = [
            win(11, 200, 100, 298, 700), // covers [276, 298] = 22px
            win(12, 302, 100, 420, 700), // covers [302, 324] = 22px (total 44px > 24px)
            win(20, 100, 400, 600, 800),
        ];
        assert_eq!(
            WindowAnchorTracker::find_landing_window(380.0, 420.0, 300.0, 24.0, 0.0, &topo_split),
            None
        );
    }

    #[test]
    fn sweep_ignores_rising_out_of_range_and_top_clipped() {
        let topo = [
            win(2, 100, 300, 600, 700),
            win(1, 100, 10, 600, 500),  // jammed near top (< HEADROOM_CRUSH_LINE)
        ];
        assert_eq!(
            WindowAnchorTracker::find_landing_window(350.0, 280.0, 300.0, 24.0, 0.0, &topo),
            None
        );
        assert_eq!(
            WindowAnchorTracker::find_landing_window(0.0, 100.0, 300.0, 24.0, 0.0, &topo),
            None
        );
        assert_eq!(
            WindowAnchorTracker::find_landing_window(200.0, 250.0, 300.0, 24.0, 0.0, &topo),
            None
        );
        assert_eq!(
            WindowAnchorTracker::find_landing_window(280.0, 320.0, 300.0, 24.0, 0.0, &topo),
            Some((2, 300.0, 300.0))
        );
    }

    #[test]
    fn attach_tracks_translation_and_detaches_cleanly() {
        let mut tracker = WindowAnchorTracker::new();
        assert!(!tracker.is_attached());
        assert_eq!(tracker.attached_hwnd(), None);
        assert_eq!(tracker.update(0.016, &[], 0.0, 1), AnchorStatus::None);

        let r0 = win(42, 100, 300, 600, 700);
        tracker.attach(42, 250.0, &r0);
        assert!(tracker.is_attached());
        assert_eq!(tracker.attached_hwnd(), Some(42));

        let r1 = win(42, 140, 315, 640, 715);
        assert_eq!(
            tracker.update(0.016, &[r1], 0.0, 1),
            AnchorStatus::Attached {
                anchor_x: 290.0,
                anchor_y: 315.0,
                delta_x: 40.0,
                delta_y: 15.0,
                pop_up_speed: 0.0,
            }
        );

        tracker.detach();
        assert!(!tracker.is_attached());
        assert_eq!(tracker.attached_hwnd(), None);
    }

    #[test]
    fn window_narrowing_clamps_within_top_edge_padding() {
        let mut tracker = WindowAnchorTracker::new();
        let wide = win(7, 100, 300, 900, 700); // width 800
        tracker.attach(7, 860.0, &wide);

        // Shrink from the right down to width 240: valid range is [138, 302].
        let narrow = win(7, 100, 300, 340, 700);
        match tracker.update(0.016, &[narrow], 0.0, 1) {
            AnchorStatus::Attached { anchor_x, .. } => {
                assert!(anchor_x >= 100.0 + EDGE_PAD);
                assert!(anchor_x <= 340.0 - EDGE_PAD);
            }
            other => panic!("expected Attached after narrowing, got {other:?}"),
        }
    }

    #[test]
    fn rapid_upward_drag_reports_pop_up_speed_and_debounces_jitter() {
        let mut tracker = WindowAnchorTracker::new();
        let r0 = win(5, 200, 500, 700, 900);
        tracker.attach(5, 450.0, &r0);

        // Tiny 4px upward jitter (< POP_UP_MIN_NET_DRAG_PX) must NOT trigger pop-up.
        let r_jitter = win(5, 200, 496, 700, 896);
        match tracker.update(0.008, &[r_jitter], 0.0, 1) {
            AnchorStatus::Attached { pop_up_speed, .. } => assert_eq!(pop_up_speed, 0.0),
            other => panic!("expected Attached on jitter, got {other:?}"),
        }

        // Sharp upward yank of 24px in 16ms -> 1500 px/s >= 520 px/s and net >= 18px.
        let r_yank = win(5, 200, 472, 700, 872);
        match tracker.update(0.016, &[r_yank], 0.0, 2) {
            AnchorStatus::Attached {
                anchor_y,
                delta_y,
                pop_up_speed,
                ..
            } => {
                assert_eq!(anchor_y, 472.0);
                assert_eq!(delta_y, -24.0);
                assert!(
                    pop_up_speed >= POP_UP_SPEED_THRESHOLD,
                    "expected pop_up_speed >= {POP_UP_SPEED_THRESHOLD}, got {pop_up_speed}"
                );
            }
            other => panic!("expected Attached with pop_up_speed, got {other:?}"),
        }

        // Downward drop must report pop_up_speed == 0.
        let r_down = win(5, 200, 510, 700, 910);
        match tracker.update(0.016, &[r_down], 0.0, 3) {
            AnchorStatus::Attached { pop_up_speed, .. } => assert_eq!(pop_up_speed, 0.0),
            other => panic!("expected Attached on downward move, got {other:?}"),
        }
    }

    #[test]
    fn multi_frame_upward_drag_accumulates_short_window() {
        let mut tracker = WindowAnchorTracker::new();
        let r0 = win(6, 200, 500, 700, 900);
        tracker.attach(6, 450.0, &r0);

        let r1 = win(6, 200, 490, 700, 890);
        match tracker.update(0.016, &[r1], 0.0, 1) {
            AnchorStatus::Attached { pop_up_speed, .. } => assert_eq!(pop_up_speed, 0.0),
            other => panic!("expected debounced Attached on frame 1, got {other:?}"),
        }

        let r2 = win(6, 200, 480, 700, 880);
        match tracker.update(0.016, &[r2], 0.0, 2) {
            AnchorStatus::Attached { pop_up_speed, .. } => {
                assert!(
                    pop_up_speed >= 620.0,
                    "expected accumulated pop_up_speed >= 620.0, got {pop_up_speed}"
                );
            }
            other => panic!("expected Attached with pop_up_speed on frame 2, got {other:?}"),
        }
    }

    #[test]
    fn closed_minimized_and_maximized_detach() {
        let mut tracker = WindowAnchorTracker::new();
        let r0 = win(9, 200, 400, 700, 800);
        tracker.attach(9, 450.0, &r0);

        // Missing from topology => closed or minimized.
        assert_eq!(
            tracker.update(0.016, &[], 0.0, 1),
            AnchorStatus::DetachedDrop {
                reason: DetachReason::ClosedOrMinimized,
            }
        );
        assert!(!tracker.is_attached());

        // Collapsed below minimum dimensions => closed or minimized.
        tracker.attach(9, 450.0, &r0);
        let tiny = win(9, 200, 400, 300, 450);
        assert_eq!(
            tracker.update(0.016, &[tiny], 0.0, 2),
            AnchorStatus::DetachedDrop {
                reason: DetachReason::ClosedOrMinimized,
            }
        );

        // Maximized / jammed near work area top => OutOfBounds.
        tracker.attach(9, 450.0, &r0);
        let maxed = win(9, 0, 0, 1920, 1040);
        assert_eq!(
            tracker.update(0.016, &[maxed], 0.0, 3),
            AnchorStatus::DetachedDrop {
                reason: DetachReason::OutOfBounds,
            }
        );
    }

    #[test]
    fn occlusion_requires_two_distinct_snapshot_versions() {
        let mut tracker = WindowAnchorTracker::new();
        let target = win(2, 100, 400, 700, 800);
        let blocker = win(1, 200, 150, 600, 750);
        tracker.attach(2, 400.0, &target);

        let occluded = [blocker, target];

        // First occluded snapshot version: debounce keeps cat attached.
        assert!(matches!(
            tracker.update(0.016, &occluded, 0.0, 10),
            AnchorStatus::Attached { .. }
        ));
        assert!(tracker.is_attached());

        // Repeated frame with the exact same snapshot version: still attached.
        assert!(matches!(
            tracker.update(0.016, &occluded, 0.0, 10),
            AnchorStatus::Attached { .. }
        ));
        assert!(tracker.is_attached());

        // Clear on version 11: resets pending debounce.
        assert!(matches!(
            tracker.update(0.016, &[target], 0.0, 11),
            AnchorStatus::Attached { .. }
        ));

        // Occluded again on version 12: starts fresh debounce, still attached.
        assert!(matches!(
            tracker.update(0.016, &occluded, 0.0, 12),
            AnchorStatus::Attached { .. }
        ));

        // Confirmed on a second distinct version (13): detach as Occluded.
        assert_eq!(
            tracker.update(0.016, &occluded, 0.0, 13),
            AnchorStatus::DetachedDrop {
                reason: DetachReason::Occluded,
            }
        );
        assert!(!tracker.is_attached());
    }

    #[test]
    fn high_refresh_144hz_short_window_horizontal_fling_triggers_cleanly() {
        let mut tracker = WindowAnchorTracker::new();
        let dt = 1.0 / 144.0;
        let mut x = 200;
        let r0 = win(50, x, 400, x + 500, 800);
        tracker.attach(50, 450.0, &r0);

        // 10 idle frames first (simulate resting perched cat before sudden fling).
        for _ in 0..10 {
            let r = win(50, x, 400, x + 500, 800);
            assert!(matches!(
                tracker.update(dt, &[r], 0.0, 1),
                AnchorStatus::Attached { .. }
            ));
            assert_eq!(tracker.recent_horizontal_fling(), (0.0, 0.0));
        }

        // Slow long drag (5px/frame = 720 px/s over 16 frames = 80px) must NOT trigger fling.
        for _ in 0..16 {
            x += 5;
            let r = win(50, x, 400, x + 500, 800);
            let _ = tracker.update(dt, &[r], 0.0, 1);
            assert_eq!(tracker.recent_horizontal_fling(), (0.0, 0.0));
        }

        // Come to rest briefly (> 35ms), then fling right at 14px/frame (~2016 px/s) across 5 frames (70px in 34.7ms).
        for _ in 0..8 {
            let r = win(50, x, 400, x + 500, 800);
            let _ = tracker.update(dt, &[r], 0.0, 1);
        }

        for step in 1..=5 {
            x += 14;
            let r = win(50, x, 400, x + 500, 800);
            let _ = tracker.update(dt, &[r], 0.0, 1);
            let (vx, net_dx) = tracker.recent_horizontal_fling();
            if step < 5 {
                // 4 * 14 = 56px < 60px -> not yet triggered.
                assert_eq!((vx, net_dx), (0.0, 0.0));
            } else {
                // 5 * 14 = 70px >= 60px and speed ~2016 px/s >= 1650 px/s!
                assert!(
                    vx >= FLING_SPEED_THRESHOLD,
                    "expected right fling_vx >= {FLING_SPEED_THRESHOLD}, got {vx}"
                );
                assert!(
                    net_dx >= FLING_MIN_NET_DRAG_PX,
                    "expected right net_drag_x >= {FLING_MIN_NET_DRAG_PX}, got {net_dx}"
                );
            }
        }

        // Also test leftward fling on 240Hz (10px/frame = 2400 px/s across 6 frames = -60px in 25ms).
        let dt_240 = 1.0 / 240.0;
        let r_reset = win(51, 800, 400, 1300, 800);
        tracker.attach(51, 1050.0, &r_reset);
        let mut lx = 800;
        for _ in 0..6 {
            lx -= 10;
            let r = win(51, lx, 400, lx + 500, 800);
            let _ = tracker.update(dt_240, &[r], 0.0, 2);
        }
        let (lvx, ldx) = tracker.recent_horizontal_fling();
        assert!(
            lvx <= -FLING_SPEED_THRESHOLD,
            "expected left fling_vx <= -{FLING_SPEED_THRESHOLD}, got {lvx}"
        );
        assert!(
            ldx <= -FLING_MIN_NET_DRAG_PX,
            "expected left net_drag_x <= -{FLING_MIN_NET_DRAG_PX}, got {ldx}"
        );

        // Once the window stops moving for > 35ms, fling resets cleanly to (0, 0).
        for _ in 0..10 {
            let r = win(51, lx, 400, lx + 500, 800);
            let _ = tracker.update(dt_240, &[r], 0.0, 2);
        }
        assert_eq!(tracker.recent_horizontal_fling(), (0.0, 0.0));
    }

    #[test]
    fn lost_hwnd_exclusion_blocks_stale_reattach_until_next_snapshot() {
        let mut tracker = WindowAnchorTracker::new();
        let top_win = win(100, 200, 300, 700, 700);
        let lower_win = win(200, 200, 360, 700, 760);
        let stale_topo = [top_win, lower_win];

        tracker.attach(100, 450.0, &top_win);

        // Live single-HWND query returns None (window just closed), while stale snapshot v7 still contains hwnd 100.
        assert_eq!(
            tracker.update_with_live_rect(0.016, &stale_topo, None, 0.0, 7),
            AnchorStatus::DetachedDrop {
                reason: DetachReason::ClosedOrMinimized,
            }
        );
        assert_eq!(tracker.excluded_hwnd(7), Some(100));
        assert_eq!(tracker.active_excluded_hwnd(7, &stale_topo), Some(100));

        // On stale snapshot v7, filtered landing excludes hwnd 100 and does NOT let ghost 100 occlude lower_win 200.
        let excluded = tracker.active_excluded_hwnd(7, &stale_topo);
        assert_eq!(
            WindowAnchorTracker::find_landing_window_filtered(
                280.0,
                320.0,
                450.0,
                OCCLUSION_HALF_SPAN,
                0.0,
                &stale_topo,
                excluded,
            ),
            None
        );
        assert_eq!(
            WindowAnchorTracker::find_landing_window_filtered(
                340.0,
                380.0,
                450.0,
                OCCLUSION_HALF_SPAN,
                0.0,
                &stale_topo,
                excluded,
            ),
            Some((200, 450.0, 360.0))
        );

        // Next snapshot v8 arrives with hwnd 100 removed -> exclusion releases cleanly.
        let fresh_topo = [lower_win];
        assert_eq!(tracker.active_excluded_hwnd(8, &fresh_topo), None);
        assert_eq!(tracker.excluded_hwnd(8), None);

        // Explicit API check + unified 20px edge margin matching cat-core.
        tracker.exclude_hwnd_until_next_snapshot(200, 8);
        assert_eq!(tracker.excluded_hwnd(8), Some(200));
        assert_eq!(tracker.excluded_hwnd(9), None);
        assert_eq!(
            WindowAnchorTracker::find_landing_window(
                340.0,
                380.0,
                210.0, // within 20px of left edge 200 -> rejected like cat-core::sweep_landing_y
                OCCLUSION_HALF_SPAN,
                0.0,
                &fresh_topo,
            ),
            None
        );
        assert_eq!(
            WindowAnchorTracker::find_landing_window(
                340.0,
                380.0,
                225.0,
                OCCLUSION_HALF_SPAN,
                0.0,
                &fresh_topo,
            ),
            Some((200, 238.0, 360.0))
        );
    }

    #[test]
    fn scaled_headroom_20px_at_0_78_scale_stays_attached_instead_of_premature_oob() {
        let mut tracker = WindowAnchorTracker::new();
        let initial = win(301, 200, 120, 700, 520);
        tracker.attach(301, 450.0, &initial);

        // At scale 0.78, crush line is 22.0 * 0.78 = 17.16px, so 20px headroom must stay Attached!
        let squeezed = win(301, 200, 20, 700, 420);
        let status_squeezed = tracker.update_with_live_rect_scaled(
            0.016,
            &[squeezed],
            Some(squeezed),
            0.0,
            2,
            0.78,
        );
        assert!(
            matches!(status_squeezed, AnchorStatus::Attached { anchor_y, .. } if (anchor_y - 20.0).abs() < 0.01),
            "20px headroom at scale=0.78 must stay attached for liquid squeeze, got {status_squeezed:?}"
        );

        // Dropping below 17.16px (e.g. 16px) triggers OutOfBounds crush detach.
        let crushed = win(301, 200, 16, 700, 416);
        let status_crushed = tracker.update_with_live_rect_scaled(
            0.016,
            &[crushed],
            Some(crushed),
            0.0,
            3,
            0.78,
        );
        assert_eq!(
            status_crushed,
            AnchorStatus::DetachedDrop {
                reason: DetachReason::OutOfBounds,
            }
        );
    }

    #[test]
    fn find_landing_for_target_hwnd_hits_target_without_snapping_to_higher_rear_window_and_checks_occlusion() {
        // Foreground target window A at top=300, rear horizontally overlapping window B at top=280.
        // Generic `find_landing_window_filtered` picks min top_y (B=280), whereas targeted arrival
        // MUST land strictly on A (300) and never snap onto B.
        let win_a = win(0xA001, 300, 300, 800, 700);
        let win_b = win(0xB002, 250, 280, 850, 720);
        let topo_ab = [win_a, win_b];

        assert_eq!(
            WindowAnchorTracker::find_landing_window_filtered(
                272.0,
                328.0,
                550.0,
                OCCLUSION_HALF_SPAN,
                0.0,
                &topo_ab,
                None,
            ),
            Some((win_b.hwnd, 550.0, 280.0)),
            "control check: generic sweep picks smaller top_y (B)"
        );
        assert_eq!(
            WindowAnchorTracker::find_landing_for_target_hwnd(
                272.0,
                328.0,
                550.0,
                OCCLUSION_HALF_SPAN,
                0.0,
                &topo_ab,
                None,
                win_a.hwnd,
            ),
            Some((win_a.hwnd, 550.0, 300.0)),
            "targeted arrival MUST hit foreground target A and never snap to rear window B"
        );

        // When a higher Z-order window C covers A's top edge at x=550, targeted arrival returns None
        // (and does NOT fall back to B).
        let win_c_occluder = win(0xC003, 450, 200, 650, 500);
        let topo_cab = [win_c_occluder, win_a, win_b];
        assert_eq!(
            WindowAnchorTracker::find_landing_for_target_hwnd(
                272.0,
                328.0,
                550.0,
                OCCLUSION_HALF_SPAN,
                0.0,
                &topo_cab,
                None,
                win_a.hwnd,
            ),
            None,
            "occluded target A must return None instead of snapping through to A or B"
        );
    }
}
