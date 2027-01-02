//! Pure platform-independent interactive toys, micro-weather particles,
//! late-night warm lamp controller, and special fourth-wall Easter eggs.
//!
//! Zero `windows`, `wgpu`, or OS dependencies — only `glam::Vec2` and `std`.
//! 1:1 aligned with CatCursor v1 physics, timings, strict mutual exclusion,
//! uneaten treat-stick refunds, `auto_big_eggs_enabled` gating, and exact
//! `persistence::EggId` identifiers.
//!
//! Note on `MicroWeather`: the canonical 16-entry `persistence::EggId` enum
//! does **not** include a `MicroWeather` variant, so `MicroWeatherEngine`
//! intentionally emits `ToyEvent::WeatherModeChanged(WeatherMode)` rather
//! than inventing an unregistered Easter egg ID.

use core::f32::consts::PI;

use glam::Vec2;

use crate::animator::{sweep_landing_hit, ScreenRect, WindowTopRect};
use crate::persistence::{EggId, NightGlowMode, WeatherMode, TREAT_STICK_COST};
use crate::pose::CatAction;

// ============================================================================
// Shared constants (1:1 with v1 sources)
// ============================================================================

/// Fish refund returned when a pre-charged uneaten treat stick is cancelled (`2`).
pub const TREAT_REFUND_AMOUNT: u32 = TREAT_STICK_COST;

/// Shared creamy treat stick overlay canvas edge length in pixels (`160×160`).
pub const TREAT_CANVAS_SIZE: f32 = 160.0;
/// Shared default treat stick sleeve tilt in degrees (`42°`).
pub const TREAT_DEFAULT_ROT_DEG: f32 = 42.0;
/// Foot vertical offset from cat anchor center (`pos.y + 32.0 * scale == foot_y`).
const CAT_FOOT_OFFSET_BASE: f32 = 32.0;

/// Default red laser dot offset from system cursor (`(+16, +16)` px).
pub const LASER_OFFSET: Vec2 = Vec2::new(16.0, 16.0);
/// Laser dot minimum padding from screen edges.
pub const LASER_EDGE_PAD: f32 = 14.0;
/// Maximum fading afterimage trail points behind the red laser dot.
pub const LASER_MAX_TRAIL: usize = 4;
/// Maximum trail point age in seconds before fading out completely.
pub const LASER_MAX_TRAIL_AGE: f32 = 0.14;
/// Single-cat laser hunting safe stand-off distance (multiplied by `scale`).
pub const LASER_SINGLE_SAFE_DIST: f32 = 64.0;
/// Dual-cat laser hunting horizontal half-span from dot (multiplied by `scale`).
pub const LASER_DUAL_HALF_SPAN: f32 = 68.0;
/// Dual-cat laser hunting vertical offset below dot (multiplied by `scale`).
pub const LASER_DUAL_Y_OFFSET: f32 = 26.0;
/// In-place bewildered search duration after laser turns off (seconds).
pub const LASER_CONFUSED_DURATION: f32 = 1.4;
/// Auto-off idle timeout for laser pointer (seconds).
pub const LASER_IDLE_TIMEOUT: f32 = 45.0;
/// Continuous laser hunt time required to unlock `EggId::LaserHunt` (seconds).
pub const LASER_EGG_HUNT_TIME: f32 = 1.8;

/// Number of elastic nodes in the trailing yarn-ball tail.
pub const YARN_TAIL_NODES: usize = 4;
/// Auto fade-out trigger time for yarn ball (seconds).
pub const YARN_AUTO_FADE_SEC: f32 = 22.0;
/// Fade-out duration for yarn ball (seconds).
pub const YARN_FADE_DURATION: f32 = 0.90;

/// Dual-cat golden dried fish tug-of-war duration before snapping (seconds).
pub const FISH_TUG_DURATION: f32 = 2.1;
/// Maximum active golden fish crumb particles.
pub const FISH_MAX_CRUMBS: usize = 12;

/// Screen-glass close-up phase timings (seconds, 1:1 with `ScreenGlassForm.cs`).
pub const GLASS_BEAT1_END: f32 = 0.30;
pub const GLASS_PAW_STAMP_TIME: f32 = 0.65;
pub const GLASS_BEAT2_END: f32 = 1.80;
pub const GLASS_RESTORE_CAT_TIME: f32 = 2.28;
pub const GLASS_CAT_SLIDE_END: f32 = 2.65;
pub const GLASS_TOTAL_DURATION: f32 = 3.85;

/// Micro-weather particle capacities & tick interval (~30fps).
pub const WEATHER_MAX_RAIN_DROPS: usize = 18;
pub const WEATHER_MAX_SPLASHES: usize = 16;
pub const WEATHER_MAX_SNOW_FLAKES: usize = 14;
pub const WEATHER_MAX_PAW_PRINTS: usize = 12;
pub const WEATHER_MAX_FIREFLIES: usize = 3;
pub const WEATHER_FRAME_INTERVAL: f32 = 0.033;

/// Warmth level at which auto-fireflies and midnight egg timer activate.
pub const NIGHT_WARMTH_THRESHOLD: f32 = 0.85;
/// Warmth linear transition rate (units per second).
pub const NIGHT_WARMTH_RATE: f32 = 0.75;
/// Dwell duration at high warmth before awarding `EggId::MidnightCompanion`.
pub const NIGHT_MIDNIGHT_EGG_SEC: f32 = 1.5;

const TREAT_IDLE_TIMEOUT: f32 = 25.0;
const TREAT_POP_FADE_DUR: f32 = 0.28;
const TREAT_SINGLE_LICK_SEC: f32 = 3.4;
const TREAT_DUAL_LICK_SEC: f32 = 2.5;
const TREAT_STEADY_MOUSE_SPEED: f32 = 220.0;

/// Shared world-space puree opening coordinate for the creamy treat stick,
/// matching `toy_overlays::render_treat_overlay` geometry 1:1 so cat mouths
/// align directly with the squeezed puree dollop as the sleeve shrinks.
///
/// - `origin`: center of the `160×160` treat canvas in screen/world coordinates
///   (`win_pos + Vec2::splat(TREAT_CANVAS_SIZE * 0.5)`).
/// - `angle_rad`: sleeve tilt angle in radians (default `TREAT_DEFAULT_ROT_DEG.to_radians()`).
/// - `scale`: visual scale multiplier (`1.0` at full size, matches `fade_scale`).
/// - `remaining`: remaining treat fraction in `0.0..=1.0` (`1.0 - progress`).
pub fn treat_tip_position(origin: Vec2, angle_rad: f32, scale: f32, remaining: f32) -> Vec2 {
    let rem = remaining.clamp(0.0, 1.0);
    let p = 1.0 - rem;
    let art_scale = 1.35 * scale.max(0.0);
    let full_len = 58.0f32;
    let tube_len = full_len * (1.0 - p * 0.76);
    let crimp_w = 7.0 + p * 6.0;
    let local_pivot_x = (tube_len + crimp_w * 0.4) * 0.36;
    let cream_scale = if p < 0.85 {
        1.0
    } else {
        (1.0 - (p - 0.85) / 0.15 * 0.75).max(0.25)
    };
    let cream_r = 6.8 * cream_scale;
    let tip_lx = -cream_r * 0.18;
    let sx = (tip_lx - local_pivot_x) * art_scale;
    let (sr, cr) = angle_rad.sin_cos();
    origin + Vec2::new(sx * cr, sx * sr)
}

// ============================================================================
// Internal deterministic PRNG & geometry helpers
// ============================================================================

#[derive(Debug, Clone)]
struct TinyRng(u32);

impl TinyRng {
    const fn new(seed: u32) -> Self {
        Self(if seed == 0 { 0x9E37_79B9 } else { seed })
    }

    fn next_u32(&mut self) -> u32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        x
    }

    fn next_f32(&mut self) -> f32 {
        ((self.next_u32() >> 8) & 0x00FF_FFFF) as f32 / 16_777_216.0
    }

    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

#[inline]
fn rect_width(r: ScreenRect) -> f32 {
    (r.right - r.left).max(0.0)
}

#[inline]
fn rect_height(r: ScreenRect) -> f32 {
    (r.bottom - r.top).max(0.0)
}

#[inline]
fn rect_is_empty(r: ScreenRect) -> bool {
    r.right <= r.left || r.bottom <= r.top
}

#[inline]
fn fallback_rect(r: ScreenRect) -> ScreenRect {
    if rect_is_empty(r) {
        ScreenRect {
            left: 0.0,
            top: 0.0,
            right: 1920.0,
            bottom: 1080.0,
        }
    } else {
        r
    }
}

#[inline]
fn ease_out_back(t: f32) -> f32 {
    let x = t.clamp(0.0, 1.0) - 1.0;
    const C1: f32 = 1.70158;
    const C3: f32 = C1 + 1.0;
    1.0 + C3 * x * x * x + C1 * x * x
}

#[inline]
fn smoothstep01(t: f32) -> f32 {
    let u = t.clamp(0.0, 1.0);
    u * u * (3.0 - 2.0 * u)
}

#[inline]
fn clamp_scale(scale: f32) -> f32 {
    scale.clamp(0.50, 1.50)
}

// ============================================================================
// Public coordinator enums, events, inputs & outputs
// ============================================================================

/// Strictly mutually exclusive active interactive toy / overlay mode.
///
/// `SpiderRightingState` is additionally enforced as mutually exclusive with
/// every non-`None` variant inside [`ToyCoordinator`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum ActiveToyKind {
    #[default]
    None,
    TreatStick,
    LaserPointer,
    YarnBall,
    FishTug,
    ScreenGlass,
}

/// Lightweight sound cue emitted by toy state machines for the platform shell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub enum ToySoundCue {
    Purr,
    Meow { volume: f32 },
}

/// Side-effect events returned by toy operations and `ToyCoordinator::step`.
#[derive(Debug, Clone, PartialEq)]
pub enum ToyEvent {
    /// Change in fish-treat balance (`-2` on opening treat stick, `+2` on uneaten cancel refund).
    FishDelta(i32),
    /// Newly triggered Easter egg using the exact canonical `persistence::EggId`.
    EggDiscovered(EggId),
    /// Immediately soothes anger / retaliation fling cooldown on the given cat slot.
    ForgiveAnger { cat_index: usize },
    /// Requests a transient action override (e.g. `PetPurr`, `PawSwat`, `IdleSit`).
    CatActionOverride {
        cat_index: usize,
        action: CatAction,
        duration: f32,
    },
    /// Emitted whenever the resolved effective micro-weather changes.
    WeatherModeChanged(WeatherMode),
    /// Decoupled audio cue for the platform shell.
    SoundCue(ToySoundCue),
}

/// Per-cat read-only state snapshot passed into toy simulation each frame.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToyCatInput {
    pub pos: Vec2,
    pub vel: Vec2,
    pub scale: f32,
    pub visible: bool,
    pub facing_x: f32,
    pub is_idle_or_sit: bool,
    pub is_busy_override: bool,
    /// True when the cat is owned by an exclusive activity (`quiet_pinned`, carried,
    /// falling, or performing another exclusive life skit) and must NOT be hijacked
    /// by automatic big Easter eggs or toys.
    pub is_exclusive_busy: bool,
    pub work_area: ScreenRect,
}

impl ToyCatInput {
    #[inline]
    pub const fn is_unavailable_for_toy(&self) -> bool {
        !self.visible || self.is_busy_override || self.is_exclusive_busy
    }
}

impl Default for ToyCatInput {
    fn default() -> Self {
        Self {
            pos: Vec2::new(640.0, 540.0),
            vel: Vec2::ZERO,
            scale: 0.78,
            visible: true,
            facing_x: 1.0,
            is_idle_or_sit: true,
            is_busy_override: false,
            is_exclusive_busy: false,
            work_area: ScreenRect {
                left: 0.0,
                top: 0.0,
                right: 1920.0,
                bottom: 1080.0,
            },
        }
    }
}

/// Per-cat kinematic, pose, and visual directives produced by toy simulation.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct ToyCatOutput {
    pub pos: Option<Vec2>,
    pub vel: Option<Vec2>,
    pub target_pos: Option<Vec2>,
    pub yaw_deg: Option<f32>,
    pub pitch_roll_deg: f32,
    pub facing_x: Option<f32>,
    pub desired_action: Option<CatAction>,
    /// Immediate one-shot action consumed directly while in toy mode (e.g. `PawSwat`
    /// on yarn-ball kick or laser swat) instead of queueing into a bypassed Brain.
    pub instant_action: Option<CatAction>,
    pub arc_lift: f32,
    pub land_squash: f32,
    pub walk_phase_delta: f32,
    /// World-space gaze target (`ScreenRect` pixel coordinates), clearly distinguished
    /// from movement intent `target_pos`.
    pub look_target_world: Option<Vec2>,
    pub look_override: Option<Vec2>,
    pub show_umbrella: bool,
    pub hidden_for_glass: bool,
    pub click_through_forced: bool,
    /// Set by spider-cat air-righting once cleanly grounded at `foot_y = pos.y + 32*scale`,
    /// signalling callers to keep the cat grounded without triggering a second fall.
    pub landed_cleanly: bool,
    pub licking_treat: bool,
    pub tongue_progress: f32,
    pub laser_confused_timer: f32,
    pub state_time_offset: f32,
    pub lunge_dir: Vec2,
    pub lunge_amount: f32,
    pub brake_amount: f32,
}

/// Per-frame environment snapshot passed into [`ToyCoordinator::step`].
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct ToyStepContext {
    pub cursor: Vec2,
    pub prev_cursor: Vec2,
    pub mouse_speed_smooth: f32,
    pub left_mouse_down: bool,
    pub any_input_event: bool,
    pub paused: bool,
    pub hidden_for_fullscreen: bool,
    pub work_area: ScreenRect,
    pub local_hour: u8,
    pub local_minute: u8,
    pub cat_box_rect: Option<ScreenRect>,
}

impl Default for ToyStepContext {
    fn default() -> Self {
        Self {
            cursor: Vec2::new(640.0, 480.0),
            prev_cursor: Vec2::new(640.0, 480.0),
            mouse_speed_smooth: 0.0,
            left_mouse_down: false,
            any_input_event: false,
            paused: false,
            hidden_for_fullscreen: false,
            work_area: ScreenRect {
                left: 0.0,
                top: 0.0,
                right: 1920.0,
                bottom: 1080.0,
            },
            local_hour: 12,
            local_minute: 0,
            cat_box_rect: None,
        }
    }
}

/// Consolidated frame output from [`ToyCoordinator::step`].
#[derive(Debug, Clone, Default)]
pub struct ToyStepOutput {
    pub events: Vec<ToyEvent>,
    pub cat_outputs: [ToyCatOutput; 2],
    pub night_warmth: f32,
    pub effective_weather: WeatherMode,
    pub active_toy: ActiveToyKind,
    pub spider_active: bool,
}

// ============================================================================
// 1. Creamy Treat Stick (cost 2 fish, dual-cat slots, refund if uneaten)
// ============================================================================

/// Pure simulation state for the floating creamy cat treat stick.
#[derive(Debug, Clone)]
pub struct TreatStickState {
    pub active: bool,
    pub started_eating: bool,
    /// Becomes `true` on the first valid lick when `ToyEvent::FishDelta(-2)` is emitted.
    pub charged: bool,
    pub pop_fading: bool,
    pub pop_timer: f32,
    /// Lick consumption progress in `0.0..=1.0`.
    pub progress: f32,
    pub idle_timer: f32,
    pub purr_sound_timer: f32,
    /// Screen-space top-left position of the `160×160` treat overlay window.
    pub win_pos: Vec2,
    /// Screen-space position of the squeezed puree opening aimed by cats.
    pub tip_pos: Vec2,
    pub fade_scale: f32,
    pub fade_alpha: f32,
    /// Smooth 3D pink-tongue lick oscillation phase in `0.0..=1.0`.
    pub tongue_phase: f32,
    pub time_sec: f32,
    pub participants: [bool; 2],
    pub licking: [bool; 2],
    pub phase_offsets: [f32; 2],
    egg_awarded: bool,
}

impl Default for TreatStickState {
    fn default() -> Self {
        Self {
            active: false,
            started_eating: false,
            charged: false,
            pop_fading: false,
            pop_timer: 0.0,
            progress: 0.0,
            idle_timer: 0.0,
            purr_sound_timer: 0.0,
            win_pos: Vec2::ZERO,
            tip_pos: Vec2::ZERO,
            fade_scale: 1.0,
            fade_alpha: 1.0,
            tongue_phase: 0.0,
            time_sec: 0.0,
            participants: [false; 2],
            licking: [false; 2],
            phase_offsets: [0.0, 0.12],
            egg_awarded: false,
        }
    }
}

impl TreatStickState {
    /// Fish cost to consume one treat stick (`2`, charged upon first valid lick).
    pub const fn cost() -> u32 {
        TREAT_STICK_COST
    }

    pub fn is_visible(&self) -> bool {
        self.active || self.pop_fading
    }

    fn has_available_cat(cats: &[ToyCatInput]) -> bool {
        cats.iter().take(2).any(|c| !c.is_unavailable_for_toy())
    }

    fn compute_tip_and_window(
        cursor: Vec2,
        work_area: ScreenRect,
        fade_scale: f32,
        progress: f32,
    ) -> (Vec2, Vec2) {
        let mut wx = cursor.x - 8.0;
        let mut wy = cursor.y - 10.0;
        if !rect_is_empty(work_area) {
            if wx + TREAT_CANVAS_SIZE > work_area.right {
                wx = work_area.right - TREAT_CANVAS_SIZE;
            }
            if wy + TREAT_CANVAS_SIZE > work_area.bottom {
                wy = work_area.bottom - TREAT_CANVAS_SIZE;
            }
            if wx < work_area.left {
                wx = work_area.left;
            }
            if wy < work_area.top {
                wy = work_area.top;
            }
        }
        let win = Vec2::new(wx, wy);
        let origin = win + Vec2::splat(TREAT_CANVAS_SIZE * 0.5);
        let tip = treat_tip_position(
            origin,
            TREAT_DEFAULT_ROT_DEG.to_radians(),
            fade_scale.max(0.01),
            1.0 - progress.clamp(0.0, 1.0),
        );
        (win, tip)
    }

    /// Starts feeding only if `fish_balance >= 2` and at least one cat is available.
    ///
    /// Does **not** charge fish upfront — `ToyEvent::FishDelta(-2)` is emitted on the
    /// first valid lick so cancelling an uneaten stick never over-charges or double-refunds.
    /// Emits targeted `ToyEvent::ForgiveAnger` events (callers clear anger only, never `reset_all()`).
    pub fn start(
        &mut self,
        fish_balance: u32,
        cursor: Vec2,
        work_area: ScreenRect,
        cats: &[ToyCatInput],
        events: &mut Vec<ToyEvent>,
    ) -> bool {
        if fish_balance < TREAT_STICK_COST || !Self::has_available_cat(cats) {
            return false;
        }

        self.active = true;
        self.started_eating = false;
        self.charged = false;
        self.pop_fading = false;
        self.pop_timer = 0.0;
        self.progress = 0.0;
        self.idle_timer = 0.0;
        self.purr_sound_timer = 0.0;
        self.fade_scale = 1.0;
        self.fade_alpha = 1.0;
        self.tongue_phase = 0.0;
        self.time_sec = 0.0;
        self.participants = [false; 2];
        self.licking = [false; 2];
        self.phase_offsets = [0.0, 0.12];
        self.egg_awarded = false;

        let (win, tip) = Self::compute_tip_and_window(cursor, work_area, self.fade_scale, self.progress);
        self.win_pos = win;
        self.tip_pos = tip;

        for (i, cat) in cats.iter().take(2).enumerate() {
            if !cat.is_unavailable_for_toy() {
                self.participants[i] = true;
                // Targeted anger forgiveness only; callers must not reset unrelated life state.
                events.push(ToyEvent::ForgiveAnger { cat_index: i });
            }
        }
        true
    }

    /// Cancels the treat stick. Refunds `2` fish only if `refund && active && charged && !started_eating`.
    pub fn cancel(&mut self, refund: bool, events: &mut Vec<ToyEvent>) -> bool {
        if !self.active && !self.pop_fading {
            return false;
        }
        let should_refund = refund && self.active && self.charged && !self.started_eating;
        self.active = false;
        self.started_eating = false;
        self.charged = false;
        self.pop_fading = false;
        self.pop_timer = 0.0;
        self.progress = 0.0;
        self.idle_timer = 0.0;
        self.fade_scale = 0.0;
        self.fade_alpha = 0.0;
        self.tongue_phase = 0.0;
        self.participants = [false; 2];
        self.licking = [false; 2];
        self.egg_awarded = false;

        if should_refund {
            events.push(ToyEvent::FishDelta(TREAT_REFUND_AMOUNT as i32));
        }
        should_refund
    }

    /// Steps treat stick progress, dual-cat staggered slot positioning, and tongue lick.
    pub fn step(
        &mut self,
        dt: f32,
        cursor: Vec2,
        mouse_speed_smooth: f32,
        work_area: ScreenRect,
        cats: &[ToyCatInput],
        outputs: &mut [ToyCatOutput; 2],
        events: &mut Vec<ToyEvent>,
    ) {
        let dt = dt.clamp(0.0, 0.1);
        self.time_sec += dt;

        if self.pop_fading {
            self.pop_timer += dt;
            let u = (self.pop_timer / TREAT_POP_FADE_DUR).clamp(0.0, 1.0);
            if u >= 1.0 {
                self.pop_fading = false;
                self.fade_alpha = 0.0;
                self.fade_scale = 0.0;
            } else {
                self.fade_scale = 1.0 - u * u * 0.72;
                self.fade_alpha = 1.0 - u;
                let (win, tip) = Self::compute_tip_and_window(cursor, work_area, self.fade_scale, self.progress);
                self.win_pos = win;
                self.tip_pos = tip;
            }
            return;
        }

        if !self.active {
            return;
        }

        if !self.started_eating {
            self.idle_timer += dt;
            if self.idle_timer >= TREAT_IDLE_TIMEOUT {
                self.cancel(true, events);
                return;
            }
        }

        self.fade_scale = 1.0;
        self.fade_alpha = 1.0;
        let (win, tip) = Self::compute_tip_and_window(cursor, work_area, self.fade_scale, self.progress);
        self.win_pos = win;
        self.tip_pos = tip;

        let dual_vis = cats.len() >= 2
            && !cats[0].is_unavailable_for_toy()
            && !cats[1].is_unavailable_for_toy();
        let mouse_steady = mouse_speed_smooth < TREAT_STEADY_MOUSE_SPEED;
        let mut new_pos = [Vec2::ZERO; 2];
        let mut licking_now = [false; 2];

        self.participants = [false; 2];
        for i in 0..cats.len().min(2) {
            let cat = &cats[i];
            if cat.is_unavailable_for_toy() {
                self.licking[i] = false;
                continue;
            }
            self.participants[i] = true;
            let s = clamp_scale(cat.scale);
            let wa = fallback_rect(if rect_is_empty(cat.work_area) {
                work_area
            } else {
                cat.work_area
            });
            let half_w = 44.0 * s;
            let top_pad = 44.0 * s;
            let bot_pad = 36.0 * s;
            let min_x = wa.left + half_w;
            let max_x = (wa.right - half_w).max(min_x);
            let min_y = wa.top + top_pad;
            let max_y = (wa.bottom - bot_pad).max(min_y);

            // Dual-cat left/right staggered slots (`±32 * scale`, min separation `48 * scale`).
            let tx = if dual_vis {
                let half_span = 32.0 * s;
                let max_center = (max_x - half_span).max(min_x + half_span);
                let center_x = tip.x.clamp(min_x + half_span, max_center);
                let side = if i == 0 { -half_span } else { half_span };
                (center_x + side).clamp(min_x, max_x)
            } else {
                (tip.x - 24.0 * s).clamp(min_x, max_x)
            };
            let ty = (tip.y + 18.0 * s).clamp(min_y, max_y);
            let target = Vec2::new(tx, ty);
            let dist_to_tip = tip.distance(cat.pos);
            let dist = target.distance(cat.pos);

            let can_lick = if dual_vis {
                dist < 14.0 * s || (self.licking[i] && dist < 28.0 * s)
            } else {
                dist_to_tip < 48.0 * s
                    || (self.licking[i] && dist_to_tip < 64.0 * s)
                    || (self.started_eating && dist < 20.0 * s)
            };

            let out = &mut outputs[i];
            out.look_target_world = Some(tip);
            out.look_override = Some(tip);
            if mouse_steady && can_lick {
                let align_alpha = 1.0 - (-10.0 * dt).exp();
                let mut px = (cat.pos.x + (tx - cat.pos.x) * align_alpha).clamp(min_x, max_x);
                let py = (cat.pos.y + (ty - cat.pos.y) * align_alpha).clamp(min_y, max_y);
                if dual_vis && i == 1 && licking_now[0] {
                    let min_sep = 48.0 * s;
                    if (px - new_pos[0].x).abs() < min_sep && (py - new_pos[0].y).abs() < 42.0 * s {
                        px = (new_pos[0].x + min_sep).clamp(min_x, max_x);
                    }
                }
                new_pos[i] = Vec2::new(px, py);
                licking_now[i] = true;
                self.licking[i] = true;
                self.participants[i] = true;

                let dx_tip = tip.x - px;
                out.pos = Some(new_pos[i]);
                out.vel = Some(Vec2::ZERO);
                out.target_pos = Some(target);
                out.yaw_deg = Some((dx_tip / (40.0 * s).max(1.0) * 32.0).clamp(-36.0, 36.0));
                if dx_tip.abs() > 4.0 {
                    out.facing_x = Some(if dx_tip >= 0.0 { 1.0 } else { -1.0 });
                }
                out.desired_action = Some(CatAction::FaceGrooming);
                out.licking_treat = true;
                out.state_time_offset = self.phase_offsets[i];
            } else {
                self.licking[i] = false;
                let spd = (380.0 + dist * 1.9).clamp(380.0, 680.0) * s;
                let dir = (target - cat.pos).normalize_or_zero();
                let v_blend = 1.0 - (-14.0 * dt).exp();
                let vel = cat.vel.lerp(dir * spd, v_blend);
                let next_p = Vec2::new(
                    (cat.pos.x + vel.x * dt).clamp(min_x, max_x),
                    (cat.pos.y + vel.y * dt).clamp(min_y, max_y),
                );
                let step_dist = next_p.distance(cat.pos);
                new_pos[i] = next_p;
                out.pos = Some(next_p);
                out.vel = Some(vel);
                out.target_pos = Some(target);
                out.walk_phase_delta = step_dist * (0.088 / s.max(0.5));
                if dist > 8.0 * s {
                    out.yaw_deg = Some(vel.x.atan2(vel.y).to_degrees());
                    if vel.x.abs() > 15.0 {
                        out.facing_x = Some(if vel.x >= 0.0 { 1.0 } else { -1.0 });
                    }
                }
                out.desired_action = Some(if dist > 52.0 * s {
                    CatAction::Gallop
                } else {
                    CatAction::Walk
                });
            }
        }

        let licking_count = if mouse_steady {
            let primary_close = !dual_vis
                && !cats.is_empty()
                && !cats[0].is_unavailable_for_toy()
                && tip.distance(cats[0].pos) < 48.0 * clamp_scale(cats[0].scale);
            usize::from(self.licking[0] || primary_close) + usize::from(dual_vis && self.licking[1])
        } else {
            0
        };

        if !self.started_eating && mouse_steady && licking_count > 0 {
            self.started_eating = true;
            self.idle_timer = 0.0;
            if !self.charged {
                self.charged = true;
                events.push(ToyEvent::FishDelta(-(TREAT_STICK_COST as i32)));
            }
        }

        if self.started_eating {
            if licking_count > 0 {
                self.idle_timer = 0.0;
                let rate = if licking_count >= 2 {
                    1.0 / TREAT_DUAL_LICK_SEC
                } else {
                    1.0 / TREAT_SINGLE_LICK_SEC
                };
                self.progress = (self.progress + dt * rate).clamp(0.0, 1.0);
                self.tongue_phase = (self.time_sec * 6.5).sin() * 0.5 + 0.5;
                for i in 0..cats.len().min(2) {
                    if outputs[i].licking_treat {
                        outputs[i].tongue_progress =
                            ((self.time_sec + self.phase_offsets[i] * 3.0) * 6.5).sin() * 0.5 + 0.5;
                    }
                }
                self.purr_sound_timer -= dt;
                if self.purr_sound_timer <= 0.0 {
                    events.push(ToyEvent::SoundCue(ToySoundCue::Purr));
                    self.purr_sound_timer = 0.9;
                }

                if self.progress >= 1.0 {
                    self.progress = 1.0;
                    self.active = false;
                    self.started_eating = false;
                    self.charged = false;
                    self.pop_fading = true;
                    self.pop_timer = 0.0;
                    for i in 0..2 {
                        if self.participants[i] {
                            events.push(ToyEvent::CatActionOverride {
                                cat_index: i,
                                action: CatAction::PetPurr,
                                duration: 1.0,
                            });
                            self.participants[i] = false;
                            self.licking[i] = false;
                        }
                    }
                    if !self.egg_awarded {
                        self.egg_awarded = true;
                        events.push(ToyEvent::EggDiscovered(EggId::TreatLick));
                    }
                }
            } else {
                // Once eating has started, auto-stow after 25s idle with NO refund.
                self.idle_timer += dt;
                if self.idle_timer >= TREAT_IDLE_TIMEOUT {
                    self.cancel(false, events);
                }
            }
        }
    }
}

// ============================================================================
// 2. Laser Pointer (offset +16/+16, 4-point trail, 64/68*scale, 1.4s confused)
// ============================================================================

/// Single tapering crimson afterimage sample behind the laser dot.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LaserTrailPoint {
    pub pos: Vec2,
    pub age: f32,
}

/// Pure simulation state for the red laser pointer dot and post-off bewilderment.
#[derive(Debug, Clone)]
pub struct LaserPointerState {
    pub active: bool,
    pub dot_pos: Vec2,
    pub last_mouse_pos: Vec2,
    pub mouse_speed: f32,
    pub idle_time: f32,
    pub hunt_time: f32,
    pub time_sec: f32,
    /// Fixed-capacity 4-point trail ordered newest (`[0]`) to oldest.
    pub trail: [LaserTrailPoint; LASER_MAX_TRAIL],
    pub trail_count: usize,
    pub confused_timer: [f32; 2],
    pub participants: [bool; 2],
    was_hunting: [bool; 2],
    approach_dir: [Vec2; 2],
    bat_cooldown: [f32; 2],
    skid_cooldown: [f32; 2],
    skid_timer: [f32; 2],
    skid_dir: [Vec2; 2],
    skid_speed: [f32; 2],
    run_time: [f32; 2],
    peak_speed: [f32; 2],
    typing_hand: [u8; 2],
    last_cat_pos: [Vec2; 2],
    egg_awarded: bool,
}

impl Default for LaserPointerState {
    fn default() -> Self {
        Self {
            active: false,
            dot_pos: Vec2::ZERO,
            last_mouse_pos: Vec2::ZERO,
            mouse_speed: 0.0,
            idle_time: 0.0,
            hunt_time: 0.0,
            time_sec: 0.0,
            trail: [LaserTrailPoint::default(); LASER_MAX_TRAIL],
            trail_count: 0,
            confused_timer: [0.0; 2],
            participants: [false; 2],
            was_hunting: [false; 2],
            approach_dir: [Vec2::new(-1.0, 0.0), Vec2::new(1.0, 0.0)],
            bat_cooldown: [0.25; 2],
            skid_cooldown: [0.0; 2],
            skid_timer: [0.0; 2],
            skid_dir: [Vec2::ZERO; 2],
            skid_speed: [0.0; 2],
            run_time: [0.0; 2],
            peak_speed: [0.0; 2],
            typing_hand: [0, 1],
            last_cat_pos: [Vec2::new(640.0, 540.0); 2],
            egg_awarded: false,
        }
    }
}

impl LaserPointerState {
    fn clamp_dot(cursor: Vec2, work_area: ScreenRect) -> Vec2 {
        let mut p = cursor + LASER_OFFSET;
        if !rect_is_empty(work_area) {
            p.x = p
                .x
                .clamp(work_area.left + LASER_EDGE_PAD, (work_area.right - LASER_EDGE_PAD).max(work_area.left + LASER_EDGE_PAD));
            p.y = p
                .y
                .clamp(work_area.top + LASER_EDGE_PAD, (work_area.bottom - LASER_EDGE_PAD).max(work_area.top + LASER_EDGE_PAD));
        }
        p
    }

    fn push_trail(&mut self, pos: Vec2) {
        let move_count = self.trail_count.min(LASER_MAX_TRAIL - 1);
        for i in (1..=move_count).rev() {
            self.trail[i] = self.trail[i - 1];
        }
        self.trail[0] = LaserTrailPoint { pos, age: 0.0 };
        if self.trail_count < LASER_MAX_TRAIL {
            self.trail_count += 1;
        }
    }

    /// Computes ideal hunting stand-off slot for `cat_idx` around `dot_pos`.
    /// Single cat: `64 * scale` safe distance.
    /// Dual cats: `±68 * scale` horizontal half-span and `+26 * scale` vertical offset.
    pub fn compute_hunting_slot(
        &self,
        cat_idx: usize,
        dual_visible: bool,
        cat_pos: Vec2,
        scale: f32,
        min_bounds: Vec2,
        max_bounds: Vec2,
    ) -> Vec2 {
        let s = clamp_scale(scale);
        if dual_visible {
            let half_span = LASER_DUAL_HALF_SPAN * s;
            let max_center = (max_bounds.x - half_span).max(min_bounds.x + half_span);
            let center_x = self.dot_pos.x.clamp(min_bounds.x + half_span, max_center);
            let tx = (center_x + if cat_idx == 0 { -half_span } else { half_span })
                .clamp(min_bounds.x, max_bounds.x);
            let ty = (self.dot_pos.y + LASER_DUAL_Y_OFFSET * s).clamp(min_bounds.y, max_bounds.y);
            Vec2::new(tx, ty)
        } else {
            let dir = {
                let raw = Vec2::new(cat_pos.x - self.dot_pos.x, (cat_pos.y - 2.0 * s) - self.dot_pos.y);
                let len = raw.length();
                if len > 10.0 * s {
                    raw / len
                } else {
                    let stored = self.approach_dir[cat_idx.min(1)];
                    if stored.length_squared() > 0.01 {
                        stored
                    } else {
                        Vec2::new(-1.0, 0.0)
                    }
                }
            };
            let safe_offset = LASER_SINGLE_SAFE_DIST * s;
            Vec2::new(
                (self.dot_pos.x + dir.x * safe_offset).clamp(min_bounds.x, max_bounds.x),
                (self.dot_pos.y + dir.y * safe_offset * 0.72 + 10.0 * s)
                    .clamp(min_bounds.y, max_bounds.y),
            )
        }
    }

    pub fn start(&mut self, cursor: Vec2, work_area: ScreenRect, cats: &[ToyCatInput]) {
        let dot = Self::clamp_dot(cursor, work_area);
        self.active = true;
        self.dot_pos = dot;
        self.last_mouse_pos = cursor;
        self.mouse_speed = 0.0;
        self.idle_time = 0.0;
        self.hunt_time = 0.0;
        self.time_sec = 0.0;
        self.trail_count = 0;
        self.push_trail(dot);
        self.egg_awarded = false;

        for i in 0..2 {
            self.confused_timer[i] = 0.0;
            self.bat_cooldown[i] = 0.25;
            self.skid_cooldown[i] = 0.0;
            self.skid_timer[i] = 0.0;
            self.run_time[i] = 0.0;
            self.peak_speed[i] = 0.0;
            if let Some(c) = cats.get(i) {
                self.last_cat_pos[i] = c.pos;
                let avail = !c.is_unavailable_for_toy();
                self.was_hunting[i] = avail;
                self.participants[i] = avail;
            } else {
                self.was_hunting[i] = false;
                self.participants[i] = false;
            }
        }
    }

    /// Turns off the laser dot. When `trigger_confused` is true, hunting cats
    /// enter a `1.4s` bewildered dot-search and unlock `EggId::LaserHunt`.
    pub fn stop(&mut self, trigger_confused: bool, events: &mut Vec<ToyEvent>) {
        if !self.active {
            return;
        }
        self.active = false;
        self.idle_time = 0.0;
        self.mouse_speed = 0.0;
        self.trail_count = 0;
        self.participants = [false; 2];

        let mut entered_confused = false;
        for i in 0..2 {
            self.skid_timer[i] = 0.0;
            self.run_time[i] = 0.0;
            self.peak_speed[i] = 0.0;
            if trigger_confused && self.was_hunting[i] {
                self.confused_timer[i] = LASER_CONFUSED_DURATION;
                self.was_hunting[i] = false;
                entered_confused = true;
            } else {
                self.was_hunting[i] = false;
                self.confused_timer[i] = 0.0;
            }
        }
        if entered_confused && !self.egg_awarded {
            self.egg_awarded = true;
            events.push(ToyEvent::EggDiscovered(EggId::LaserHunt));
        }
    }

    /// Ticks remaining post-laser bewildered search timer when laser is off,
    /// sweeping a world-space gaze target left and right around the cat.
    pub fn step_confused(&mut self, dt: f32, outputs: &mut [ToyCatOutput; 2]) {
        let dt = dt.clamp(0.0, 0.1);
        for i in 0..2 {
            if self.confused_timer[i] > 0.0 {
                self.confused_timer[i] = (self.confused_timer[i] - dt).max(0.0);
                let elapsed = LASER_CONFUSED_DURATION - self.confused_timer[i];
                let base = self.last_cat_pos[i];
                let sweep = (elapsed * 6.2).sin();
                let look_world = Vec2::new(
                    base.x + sweep * 220.0,
                    base.y - 45.0 + (elapsed * 3.1).cos() * 25.0,
                );
                let out = &mut outputs[i];
                out.laser_confused_timer = self.confused_timer[i];
                out.vel = Some(Vec2::ZERO);
                out.desired_action = Some(CatAction::IdleSit);
                out.yaw_deg = Some(sweep * 32.0);
                out.look_target_world = Some(look_world);
                out.look_override = Some(look_world);
            }
        }
    }

    pub fn step(
        &mut self,
        dt: f32,
        cursor: Vec2,
        work_area: ScreenRect,
        cats: &[ToyCatInput],
        outputs: &mut [ToyCatOutput; 2],
        events: &mut Vec<ToyEvent>,
    ) {
        if !self.active {
            self.step_confused(dt, outputs);
            return;
        }
        let dt = dt.clamp(0.0, 0.1);
        self.time_sec += dt;

        let move_dist = cursor.distance(self.last_mouse_pos);
        if move_dist > 1.2 {
            self.idle_time = 0.0;
            self.last_mouse_pos = cursor;
        } else {
            self.idle_time += dt;
        }

        let inst_spd = move_dist / dt.max(0.001);
        let s_blend = 1.0 - (-14.0 * dt).exp();
        self.mouse_speed += (inst_spd - self.mouse_speed) * s_blend;

        if self.idle_time >= LASER_IDLE_TIMEOUT {
            self.stop(true, events);
            self.step_confused(0.0, outputs);
            return;
        }

        let next_dot = Self::clamp_dot(cursor, work_area);
        for i in 0..self.trail_count {
            self.trail[i].age += dt;
        }
        while self.trail_count > 0 && self.trail[self.trail_count - 1].age > LASER_MAX_TRAIL_AGE {
            self.trail_count -= 1;
        }
        if next_dot.distance_squared(self.dot_pos) >= 2.25 {
            self.push_trail(next_dot);
        }
        self.dot_pos = next_dot;

        self.hunt_time += dt;
        if self.hunt_time >= LASER_EGG_HUNT_TIME && !self.egg_awarded {
            self.egg_awarded = true;
            events.push(ToyEvent::EggDiscovered(EggId::LaserHunt));
        }

        let dual_vis = cats.len() >= 2
            && !cats[0].is_unavailable_for_toy()
            && !cats[1].is_unavailable_for_toy();

        self.participants = [false; 2];
        let mut next_positions = [Vec2::ZERO; 2];
        for i in 0..cats.len().min(2) {
            let cat = &cats[i];
            if cat.is_unavailable_for_toy() {
                continue;
            }
            self.participants[i] = true;
            self.was_hunting[i] = true;
            self.last_cat_pos[i] = cat.pos;
            let s = clamp_scale(cat.scale);
            let wa = fallback_rect(if rect_is_empty(cat.work_area) {
                work_area
            } else {
                cat.work_area
            });
            let half_w = 44.0 * s;
            let top_pad = 44.0 * s;
            let bot_pad = 36.0 * s;
            let min_b = Vec2::new(wa.left + half_w, wa.top + top_pad);
            let max_b = Vec2::new(
                (wa.right - half_w).max(min_b.x),
                (wa.bottom - bot_pad).max(min_b.y),
            );

            // Cache single-cat approach direction before clamping target.
            let raw_from_dot = Vec2::new(cat.pos.x - self.dot_pos.x, (cat.pos.y - 2.0 * s) - self.dot_pos.y);
            let raw_dist = raw_from_dot.length();
            if raw_dist > 10.0 * s {
                self.approach_dir[i] = raw_from_dot / raw_dist;
            }

            let target = self.compute_hunting_slot(i, dual_vis, cat.pos, s, min_b, max_b);
            let to_target = target - cat.pos;
            let dist = to_target.length();
            let to_dot = Vec2::new(self.dot_pos.x - cat.pos.x, self.dot_pos.y - (cat.pos.y - 2.0 * s));

            if self.bat_cooldown[i] > 0.0 {
                self.bat_cooldown[i] = (self.bat_cooldown[i] - dt).max(0.0);
            }
            if self.skid_cooldown[i] > 0.0 {
                self.skid_cooldown[i] = (self.skid_cooldown[i] - dt).max(0.0);
            }

            let out = &mut outputs[i];
            out.target_pos = Some(target);
            out.look_target_world = Some(self.dot_pos);
            out.look_override = Some(self.dot_pos);

            if self.skid_timer[i] > 0.0 {
                self.skid_timer[i] = (self.skid_timer[i] - dt).max(0.0);
                self.skid_speed[i] *= (-8.5 * dt).exp();
                let vel = self.skid_dir[i] * self.skid_speed[i];
                let pos = Vec2::new(
                    (cat.pos.x + vel.x * dt).clamp(min_b.x, max_b.x),
                    (cat.pos.y + vel.y * dt).clamp(min_b.y, max_b.y),
                );
                next_positions[i] = pos;
                self.last_cat_pos[i] = pos;
                out.pos = Some(pos);
                out.vel = Some(vel);
                out.brake_amount = 0.85;
                out.yaw_deg = Some(to_dot.x.atan2(to_dot.y).to_degrees().clamp(-160.0, 160.0));
                if to_dot.x.abs() > 4.0 {
                    out.facing_x = Some(if to_dot.x >= 0.0 { 1.0 } else { -1.0 });
                }
                out.desired_action = Some(CatAction::BrakeSkid);
                if self.skid_timer[i] <= 0.0 || self.skid_speed[i] < 30.0 * s {
                    self.skid_timer[i] = 0.0;
                    self.run_time[i] = 0.0;
                    self.peak_speed[i] = 0.0;
                }
            } else if dist < 22.0 * s && self.mouse_speed < 220.0 {
                let vel = cat.vel * 0.6;
                next_positions[i] = cat.pos;
                self.run_time[i] = 0.0;
                self.peak_speed[i] = 0.0;
                out.pos = Some(cat.pos);
                out.vel = Some(vel);
                out.yaw_deg = Some((to_dot.x / (36.0 * s).max(1.0) * 42.0).clamp(-48.0, 48.0));
                if to_dot.x.abs() > 4.0 {
                    out.facing_x = Some(if to_dot.x >= 0.0 { 1.0 } else { -1.0 });
                }
                if self.bat_cooldown[i] <= 0.0 {
                    let d_len = to_dot.length();
                    if d_len > 4.0 {
                        out.lunge_dir = to_dot / d_len;
                        out.lunge_amount = (d_len - 14.0 * s).clamp(0.0, 11.0 * s);
                    }
                    self.typing_hand[i] = if self.typing_hand[i] == 0 { 1 } else { 0 };
                    out.desired_action = Some(CatAction::PawSwat);
                    out.instant_action = Some(CatAction::PawSwat);
                    self.bat_cooldown[i] = 0.78;
                } else {
                    out.desired_action = Some(CatAction::IdleStand);
                }
            } else {
                let spd = (480.0 + dist * 2.9).clamp(480.0, 960.0) * s;
                let dir = if dist > 0.001 {
                    to_target / dist
                } else {
                    Vec2::ZERO
                };
                let cur_spd = cat.vel.length();
                if self.skid_cooldown[i] <= 0.0
                    && self.run_time[i] > 0.16
                    && self.peak_speed[i] > 320.0 * s
                    && cur_spd > 180.0 * s
                {
                    let vel_dir = cat.vel / cur_spd;
                    let align_dot = vel_dir.dot(dir);
                    let sharp_reverse = align_dot < -0.35 && dist > 36.0 * s;
                    let sudden_stop_near = self.mouse_speed < 120.0 && dist < 52.0 * s;
                    if sharp_reverse || sudden_stop_near {
                        self.skid_dir[i] = vel_dir;
                        self.skid_speed[i] = (cur_spd * 0.85).clamp(180.0 * s, 640.0 * s);
                        self.skid_timer[i] = if sharp_reverse { 0.19 } else { 0.15 };
                        self.skid_cooldown[i] = 0.65;
                        out.brake_amount = 0.92;
                    }
                }

                if self.skid_timer[i] <= 0.0 {
                    let v_blend = 1.0 - (-18.0 * dt).exp();
                    let vel = cat.vel.lerp(dir * spd, v_blend);
                    let pos = Vec2::new(
                        (cat.pos.x + vel.x * dt).clamp(min_b.x, max_b.x),
                        (cat.pos.y + vel.y * dt).clamp(min_b.y, max_b.y),
                    );
                    let step_dist = pos.distance(cat.pos);
                    let new_spd = vel.length();
                    self.run_time[i] += dt;
                    self.peak_speed[i] = self.peak_speed[i].max(new_spd);
                    next_positions[i] = pos;
                    self.last_cat_pos[i] = pos;
                    out.pos = Some(pos);
                    out.vel = Some(vel);
                    out.walk_phase_delta = step_dist * (0.088 / s.max(0.5));
                    if dist > 8.0 * s {
                        out.yaw_deg = Some(vel.x.atan2(vel.y).to_degrees());
                        if vel.x.abs() > 15.0 {
                            out.facing_x = Some(if vel.x >= 0.0 { 1.0 } else { -1.0 });
                        }
                    }
                    out.desired_action = Some(if dist > 56.0 * s || new_spd > 240.0 * s {
                        CatAction::Gallop
                    } else {
                        CatAction::Walk
                    });
                } else {
                    let vel = self.skid_dir[i] * self.skid_speed[i];
                    let pos = Vec2::new(
                        (cat.pos.x + vel.x * dt).clamp(min_b.x, max_b.x),
                        (cat.pos.y + vel.y * dt).clamp(min_b.y, max_b.y),
                    );
                    next_positions[i] = pos;
                    self.last_cat_pos[i] = pos;
                    out.pos = Some(pos);
                    out.vel = Some(vel);
                    out.desired_action = Some(CatAction::BrakeSkid);
                }
            }
        }

        // Dual-cat anti-overlap repulsion (`min_sep = 86 * scale`).
        if dual_vis {
            let s = clamp_scale(cats[0].scale);
            let wa = fallback_rect(work_area);
            let min_sep = 86.0 * s;
            let diff = next_positions[0] - next_positions[1];
            let d = diff.length();
            if d < min_sep {
                let axis = if d < 1.0 {
                    Vec2::new(-1.0, 0.0)
                } else {
                    diff / d
                };
                let push = ((min_sep - d) * 4.5 * dt).min(220.0 * s * dt);
                let half_w = 44.0 * s;
                let top_pad = 44.0 * s;
                let bot_pad = 36.0 * s;
                let p0 = Vec2::new(
                    (next_positions[0].x + axis.x * push)
                        .clamp(wa.left + half_w, (wa.right - half_w).max(wa.left + half_w)),
                    (next_positions[0].y + axis.y * push)
                        .clamp(wa.top + top_pad, (wa.bottom - bot_pad).max(wa.top + top_pad)),
                );
                let p1 = Vec2::new(
                    (next_positions[1].x - axis.x * push)
                        .clamp(wa.left + half_w, (wa.right - half_w).max(wa.left + half_w)),
                    (next_positions[1].y - axis.y * push)
                        .clamp(wa.top + top_pad, (wa.bottom - bot_pad).max(wa.top + top_pad)),
                );
                outputs[0].pos = Some(p0);
                outputs[1].pos = Some(p1);
            }
        }
    }
}

// ============================================================================
// 3. Physics Yarn Ball (gravity, window bounce, mouse flick, dual-cat soccer)
// ============================================================================

/// Pure 2D rigid-body yarn ball with a 4-node elastic trailing yarn tail.
#[derive(Debug, Clone)]
pub struct YarnBallState {
    pub active: bool,
    pub fading_out: bool,
    pub fade_timer: f32,
    pub elapsed: f32,
    pub pos: Vec2,
    pub vel: Vec2,
    pub angle: f32,
    pub ang_vel: f32,
    /// `0` = warm coral pink, `1` = cream blue.
    pub color_variant: u8,
    pub scale: f32,
    pub alpha: f32,
    pub work_area: ScreenRect,
    pub mouse_kick_cooldown: f32,
    pub bat_cooldown: [f32; 2],
    /// World-space 4-node elastic trailing tail (index `0` nearest ball rim).
    pub tail_nodes: [Vec2; YARN_TAIL_NODES],
    pub tail_initialized: bool,
    pub participants: [bool; 2],
    typing_hand: [u8; 2],
    egg_awarded: bool,
    rng: TinyRng,
}

impl Default for YarnBallState {
    fn default() -> Self {
        Self {
            active: false,
            fading_out: false,
            fade_timer: 0.0,
            elapsed: 0.0,
            pos: Vec2::ZERO,
            vel: Vec2::ZERO,
            angle: 0.0,
            ang_vel: 0.0,
            color_variant: 0,
            scale: 0.78,
            alpha: 0.0,
            work_area: ScreenRect::default(),
            mouse_kick_cooldown: 0.0,
            bat_cooldown: [0.0; 2],
            tail_nodes: [Vec2::ZERO; YARN_TAIL_NODES],
            tail_initialized: false,
            participants: [false; 2],
            typing_hand: [0, 1],
            egg_awarded: false,
            rng: TinyRng::new(0xA91B_2026),
        }
    }
}

impl YarnBallState {
    /// Physical yarn-ball radius matching v1 `YarnBallForm.GetBallRadius`.
    pub fn ball_radius(scale: f32) -> f32 {
        17.5 * clamp_scale(scale)
    }

    fn canvas_size(scale: f32) -> f32 {
        (164.0 * clamp_scale(scale)).ceil().max(120.0)
    }

    pub fn reset_tail(&mut self, pos: Vec2, scale: f32) {
        let s = clamp_scale(scale);
        let r = Self::ball_radius(s);
        let seg_len = 8.5 * s;
        for (i, node) in self.tail_nodes.iter_mut().enumerate() {
            let fi = (i + 1) as f32;
            *node = Vec2::new(pos.x - r * 0.72 - seg_len * fi * 0.85, pos.y + r * 0.35 + fi * 1.5 * s);
        }
        self.tail_initialized = true;
    }

    pub fn start(&mut self, spawn_pos: Vec2, initial_vel: Vec2, work_area: ScreenRect, scale: f32) {
        let s = clamp_scale(scale);
        let wa = fallback_rect(work_area);
        let r = Self::ball_radius(s);
        let p = Vec2::new(
            spawn_pos.x.clamp(wa.left + r + 2.0 * s, (wa.right - r - 2.0 * s).max(wa.left + r)),
            spawn_pos.y.clamp(wa.top + r + 2.0 * s, (wa.bottom - r - 2.0 * s).max(wa.top + r)),
        );
        self.active = true;
        self.fading_out = false;
        self.fade_timer = 0.0;
        self.elapsed = 0.0;
        self.pos = p;
        self.vel = initial_vel;
        self.angle = 0.0;
        self.ang_vel = initial_vel.x / r.max(1.0);
        self.color_variant ^= 1;
        self.scale = s;
        self.alpha = 1.0;
        self.work_area = wa;
        self.mouse_kick_cooldown = 0.0;
        self.bat_cooldown = [0.25; 2];
        self.participants = [true, true];
        self.egg_awarded = false;
        self.reset_tail(p, s);
    }

    /// Requests smooth fade-out or immediate dismissal.
    pub fn stop(&mut self, immediate: bool) {
        if !self.active {
            return;
        }
        if !immediate {
            if !self.fading_out {
                self.fading_out = true;
                self.fade_timer = 0.0;
            }
            return;
        }
        self.active = false;
        self.fading_out = false;
        self.fade_timer = 0.0;
        self.elapsed = 0.0;
        self.alpha = 0.0;
        self.mouse_kick_cooldown = 0.0;
        self.bat_cooldown = [0.0; 2];
        self.participants = [false; 2];
        self.tail_initialized = false;
    }

    fn step_tail(&mut self, floor_y: f32, dt: f32) {
        let s = self.scale;
        let r = Self::ball_radius(s);
        let anchor = Vec2::new(
            self.pos.x - (self.angle * 0.35).cos() * r * 0.78,
            self.pos.y + (self.angle * 0.35).sin() * r * 0.38 + r * 0.25,
        );
        if !self.tail_initialized {
            self.reset_tail(self.pos, s);
        }

        let seg_len = 8.5 * s;
        let grav = 210.0 * s * dt;
        let max_reach = Self::canvas_size(s) * 0.44;
        let max_tail_y = floor_y - 2.0 * s;
        let pull = 1.0 - (-24.0 * dt).exp();
        let mut prev = anchor;

        for (i, node) in self.tail_nodes.iter_mut().enumerate() {
            let flutter = (self.elapsed * 7.5 + (i as f32) * 1.25).sin() * 28.0 * s * dt;
            node.y += grav + flutter * 0.15;

            let mut diff = *node - prev;
            let mut dist = diff.length();
            if dist < 0.001 {
                diff = Vec2::new(-1.0, 0.0);
                dist = 1.0;
            }
            if dist > seg_len {
                let ideal = prev + (diff / dist) * seg_len;
                *node += (ideal - *node) * pull;
                diff = *node - prev;
                dist = diff.length();
                if dist > seg_len * 1.28 {
                    *node = prev + (diff / dist) * (seg_len * 1.28);
                }
            }
            if node.y > max_tail_y {
                node.y = max_tail_y;
            }
            let off = *node - self.pos;
            let od = off.length();
            if od > max_reach {
                *node = self.pos + (off / od) * max_reach;
            }
            prev = *node;
        }
    }

    pub fn step(
        &mut self,
        dt: f32,
        cursor: Vec2,
        prev_cursor: Vec2,
        mouse_speed_smooth: f32,
        windows: &[WindowTopRect],
        cats: &[ToyCatInput],
        outputs: &mut [ToyCatOutput; 2],
        events: &mut Vec<ToyEvent>,
    ) {
        if !self.active {
            return;
        }
        let dt = dt.clamp(0.0, 0.05);
        self.elapsed += dt;
        if !self.fading_out && self.elapsed >= YARN_AUTO_FADE_SEC {
            self.fading_out = true;
            self.fade_timer = 0.0;
        }

        if self.fading_out {
            self.fade_timer += dt;
            self.alpha = (1.0 - (self.fade_timer / YARN_FADE_DURATION).clamp(0.0, 1.0)).max(0.0);
            if self.alpha <= 0.005 {
                self.stop(true);
                return;
            }
        } else {
            self.alpha = 1.0;
        }

        let wa = fallback_rect(self.work_area);
        self.work_area = wa;
        let s = clamp_scale(self.scale);
        self.scale = s;
        let ball_r = Self::ball_radius(s);
        let floor_y = wa.bottom - ball_r - 2.0 * s;
        let ceil_y = wa.top + ball_r + 2.0 * s;
        let left_x = wa.left + ball_r + 2.0 * s;
        let right_x = wa.right - ball_r - 2.0 * s;

        if self.mouse_kick_cooldown > 0.0 {
            self.mouse_kick_cooldown = (self.mouse_kick_cooldown - dt).max(0.0);
        }

        // Mouse flick kick when sweeping rapidly across the ball.
        let cursor_delta = cursor - prev_cursor;
        let inst_mouse_spd = cursor_delta.length() / dt.max(0.001);
        let cur_mouse_spd = mouse_speed_smooth.max(inst_mouse_spd);
        if !self.fading_out && self.mouse_kick_cooldown <= 0.0 && cur_mouse_spd > 260.0 * s {
            let to_cursor = cursor - self.pos;
            let m_dist = to_cursor.length();
            if m_dist <= ball_r + 24.0 * s {
                let dir = if cursor_delta.length_squared() > 4.0 {
                    cursor_delta.normalize_or_zero()
                } else if m_dist > 1.0 {
                    -to_cursor / m_dist
                } else {
                    Vec2::new(1.0, -0.35).normalize_or_zero()
                };
                let boost = (cur_mouse_spd * 0.65).clamp(340.0 * s, 680.0 * s);
                self.vel.x += dir.x * boost;
                self.vel.y = self.vel.y.min(-120.0 * s) + dir.y * boost * 0.45 - 140.0 * s;
                self.mouse_kick_cooldown = 0.18;
            }
        }

        // 2D rigid-body integration.
        let prev_pos = self.pos;
        self.vel.y += 1650.0 * s * dt;
        let air_drag = (-0.18 * dt).exp();
        self.vel.x = (self.vel.x * air_drag).clamp(-920.0 * s, 920.0 * s);
        self.vel.y = self.vel.y.clamp(-980.0 * s, 980.0 * s);
        self.pos += self.vel * dt;

        // Visible floating window elastic collisions (top edge + left/right borders).
        for w in windows {
            if prev_pos.y + ball_r <= w.top + 2.0
                && self.pos.y + ball_r > w.top
                && self.vel.y > 0.0
                && self.pos.x >= w.left - ball_r * 0.4
                && self.pos.x <= w.right + ball_r * 0.4
            {
                self.pos.y = w.top - ball_r;
                if self.vel.y > 95.0 * s {
                    self.vel.y = -self.vel.y * 0.56;
                } else {
                    self.vel.y = 0.0;
                    self.vel.x *= (-1.35 * dt).exp();
                }
                self.ang_vel = self.vel.x / ball_r.max(1.0);
            } else if self.pos.y + ball_r > w.top + 8.0 && self.pos.y - ball_r < w.bottom - 8.0 {
                if prev_pos.x + ball_r <= w.left + 2.0 && self.pos.x + ball_r > w.left && self.vel.x > 0.0 {
                    self.pos.x = w.left - ball_r;
                    self.vel.x = -self.vel.x.abs() * 0.70;
                } else if prev_pos.x - ball_r >= w.right - 2.0
                    && self.pos.x - ball_r < w.right
                    && self.vel.x < 0.0
                {
                    self.pos.x = w.right + ball_r;
                    self.vel.x = self.vel.x.abs() * 0.70;
                }
            }
        }

        // Work-area walls, ceiling & floor.
        if self.pos.x < left_x {
            self.pos.x = left_x;
            self.vel.x = self.vel.x.abs() * 0.72;
        } else if self.pos.x > right_x {
            self.pos.x = right_x;
            self.vel.x = -self.vel.x.abs() * 0.72;
        }
        if self.pos.y < ceil_y {
            self.pos.y = ceil_y;
            self.vel.y = self.vel.y.abs() * 0.72;
        }

        let mut on_floor = false;
        if self.pos.y >= floor_y {
            self.pos.y = floor_y;
            if self.vel.y > 95.0 * s {
                self.vel.y = -self.vel.y * 0.56;
            } else {
                self.vel.y = 0.0;
                on_floor = true;
                self.vel.x *= (-1.35 * dt).exp();
                if self.vel.x.abs() < 6.0 * s {
                    self.vel.x = 0.0;
                }
            }
        }

        if on_floor {
            self.ang_vel = self.vel.x / ball_r.max(1.0);
        } else {
            let target_spin = self.vel.x / ball_r.max(1.0);
            self.ang_vel += (target_spin - self.ang_vel) * (1.0 - (-2.2 * dt).exp());
        }
        self.angle += self.ang_vel * dt;

        self.step_tail(floor_y, dt);

        // Per-cat sprint, flank, and alternating soccer kicks.
        let dual_vis = cats.len() >= 2
            && !cats[0].is_unavailable_for_toy()
            && !cats[1].is_unavailable_for_toy();

        self.participants = [false; 2];
        let mut next_positions = [Vec2::ZERO; 2];
        for i in 0..cats.len().min(2) {
            let cat = &cats[i];
            if cat.is_unavailable_for_toy() {
                continue;
            }
            self.participants[i] = true;
            let cs = clamp_scale(cat.scale);
            let half_w = 44.0 * cs;
            let top_pad = 44.0 * cs;
            let bot_pad = 36.0 * cs;
            let min_x = wa.left + half_w;
            let max_x = (wa.right - half_w).max(min_x);
            let min_y = wa.top + top_pad;
            let max_y = (wa.bottom - bot_pad).max(min_y);

            if self.bat_cooldown[i] > 0.0 {
                self.bat_cooldown[i] = (self.bat_cooldown[i] - dt).max(0.0);
            }

            let to_ball = Vec2::new(self.pos.x - cat.pos.x, self.pos.y - (cat.pos.y - 6.0 * cs));
            let dist_ball = to_ball.length();

            let mut target = self.pos;
            if dual_vis && self.bat_cooldown[i] > 0.08 {
                let flank_dir = if cat.pos.x <= self.pos.x { -1.0 } else { 1.0 };
                target = Vec2::new(
                    (self.pos.x + flank_dir * 88.0 * cs).clamp(min_x, max_x),
                    (self.pos.y + 10.0 * cs).clamp(min_y, max_y),
                );
            }

            let out = &mut outputs[i];
            out.target_pos = Some(target);
            out.look_target_world = Some(self.pos);
            out.look_override = Some(self.pos);

            if dist_ball <= 42.0 * cs && self.bat_cooldown[i] <= 0.0 && !self.fading_out {
                let mut kick_sign = if to_ball.x.abs() > 6.0 * cs {
                    if to_ball.x >= 0.0 { 1.0 } else { -1.0 }
                } else if cat.facing_x >= 0.0 {
                    1.0
                } else {
                    -1.0
                };
                if self.pos.x < wa.left + 90.0 * cs {
                    kick_sign = 1.0;
                } else if self.pos.x > wa.right - 90.0 * cs {
                    kick_sign = -1.0;
                }

                self.vel.x = kick_sign * self.rng.range(380.0, 620.0) * cs;
                self.vel.y = -self.rng.range(260.0, 420.0) * cs;
                self.ang_vel = self.vel.x / Self::ball_radius(cs).max(1.0);

                if dist_ball > 1.0 {
                    out.lunge_dir = to_ball / dist_ball;
                    out.lunge_amount = (dist_ball * 0.45).min(13.0 * cs);
                }
                self.typing_hand[i] = if self.typing_hand[i] == 0 { 1 } else { 0 };
                out.desired_action = Some(CatAction::PawSwat);
                out.instant_action = Some(CatAction::PawSwat);
                out.brake_amount = 0.72;
                out.vel = Some(cat.vel * 0.35);
                out.pos = Some(cat.pos);
                out.yaw_deg = Some(if kick_sign >= 0.0 { 55.0 } else { -55.0 });
                out.facing_x = Some(kick_sign);
                next_positions[i] = cat.pos;
                self.bat_cooldown[i] = 0.45;
                if !self.egg_awarded {
                    self.egg_awarded = true;
                    events.push(ToyEvent::EggDiscovered(EggId::YarnBallSoccer));
                }
            } else {
                let to_t = Vec2::new(target.x - cat.pos.x, target.y - (cat.pos.y - 6.0 * cs));
                let dist = to_t.length();
                let max_spd = if self.bat_cooldown[i] > 0.08 && dual_vis {
                    290.0 * cs
                } else {
                    (420.0 + dist * 2.5).clamp(420.0, 820.0) * cs
                };
                let dir = if dist > 0.001 { to_t / dist } else { Vec2::ZERO };
                let desired_vel = if dist > 14.0 * cs { dir * max_spd } else { Vec2::ZERO };
                let vel = cat.vel.lerp(desired_vel, 1.0 - (-14.0 * dt).exp());
                let pos = Vec2::new(
                    (cat.pos.x + vel.x * dt).clamp(min_x, max_x),
                    (cat.pos.y + vel.y * dt).clamp(min_y, max_y),
                );
                let step_dist = pos.distance(cat.pos);
                let spd = vel.length();
                next_positions[i] = pos;
                out.pos = Some(pos);
                out.vel = Some(vel);
                out.walk_phase_delta = step_dist * (0.088 / cs.max(0.5));
                if spd > 18.0 * cs {
                    out.yaw_deg = Some(vel.x.atan2(vel.y).to_degrees());
                    if vel.x.abs() > 12.0 {
                        out.facing_x = Some(if vel.x >= 0.0 { 1.0 } else { -1.0 });
                    }
                } else {
                    out.yaw_deg = Some((to_ball.x / (36.0 * cs).max(1.0) * 42.0).clamp(-48.0, 48.0));
                }
                out.desired_action = Some(if spd > 210.0 * cs || dist > 60.0 * cs {
                    CatAction::Gallop
                } else if spd > 35.0 * cs {
                    CatAction::Walk
                } else {
                    CatAction::IdleStand
                });
            }
        }

        // Dual-cat anti-overlap repulsion (`min_sep = 46 * scale`).
        if dual_vis {
            let cs = clamp_scale(cats[0].scale);
            let min_sep = 46.0 * cs;
            let diff = next_positions[0] - next_positions[1];
            let d = diff.length();
            if d < min_sep {
                let axis = if d < 1.0 { Vec2::new(-1.0, 0.0) } else { diff / d };
                let push = ((min_sep - d) * 5.0 * dt).min(220.0 * cs * dt);
                let half_w = 44.0 * cs;
                let top_pad = 44.0 * cs;
                let bot_pad = 36.0 * cs;
                outputs[0].pos = Some(Vec2::new(
                    (next_positions[0].x + axis.x * push)
                        .clamp(wa.left + half_w, (wa.right - half_w).max(wa.left + half_w)),
                    (next_positions[0].y + axis.y * push)
                        .clamp(wa.top + top_pad, (wa.bottom - bot_pad).max(wa.top + top_pad)),
                ));
                outputs[1].pos = Some(Vec2::new(
                    (next_positions[1].x - axis.x * push)
                        .clamp(wa.left + half_w, (wa.right - half_w).max(wa.left + half_w)),
                    (next_positions[1].y - axis.y * push)
                        .clamp(wa.top + top_pad, (wa.bottom - bot_pad).max(wa.top + top_pad)),
                ));
            }
        }
    }
}

// ============================================================================
// 4. Golden Dried Fish Tug-of-War (single chew / dual 2.1s snap & share)
// ============================================================================

/// Visual/physics phase of the golden dried fish tug-of-war.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum FishTugPhase {
    #[default]
    Idle,
    Drop,
    Approach,
    TugOrHold,
    SnapSlide,
    Chew,
}

/// Particle crumb flying off the golden dried fish.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct FishCrumb {
    pub alive: bool,
    pub pos: Vec2,
    pub vel: Vec2,
    pub life: f32,
    pub max_life: f32,
    pub size: f32,
}

/// Pure simulation state for single-cat chewing and dual-cat 2.1s tug-of-war.
#[derive(Debug, Clone)]
pub struct FishTugState {
    pub active: bool,
    pub phase: FishTugPhase,
    pub timer: f32,
    pub is_dual: bool,
    pub left_cat_idx: usize,
    pub right_cat_idx: Option<usize>,
    pub work_area: ScreenRect,
    pub start_pos: Vec2,
    pub fish_pos: Vec2,
    pub floor_y: f32,
    pub fish_rot_deg: f32,
    pub stretch_x: f32,
    pub half_scale: f32,
    pub alpha: f32,
    pub show_spark: bool,
    pub split_visible: bool,
    pub left_half_pos: Vec2,
    pub right_half_pos: Vec2,
    pub left_half_rot_deg: f32,
    pub right_half_rot_deg: f32,
    pub crumbs: [FishCrumb; FISH_MAX_CRUMBS],
    pub cooldown: f32,
    tug_anchor_x: f32,
    crumb_timer: f32,
    egg_awarded: bool,
    rng: TinyRng,
}

impl Default for FishTugState {
    fn default() -> Self {
        let mut rng = TinyRng::new(0xF154_7060);
        let cooldown = rng.range(180.0, 280.0);
        Self {
            active: false,
            phase: FishTugPhase::Idle,
            timer: 0.0,
            is_dual: false,
            left_cat_idx: 0,
            right_cat_idx: None,
            work_area: ScreenRect::default(),
            start_pos: Vec2::ZERO,
            fish_pos: Vec2::ZERO,
            floor_y: 0.0,
            fish_rot_deg: 0.0,
            stretch_x: 1.0,
            half_scale: 1.0,
            alpha: 0.0,
            show_spark: false,
            split_visible: false,
            left_half_pos: Vec2::ZERO,
            right_half_pos: Vec2::ZERO,
            left_half_rot_deg: 0.0,
            right_half_rot_deg: 0.0,
            crumbs: [FishCrumb::default(); FISH_MAX_CRUMBS],
            cooldown,
            tug_anchor_x: 0.0,
            crumb_timer: 0.0,
            egg_awarded: false,
            rng,
        }
    }
}

impl FishTugState {
    fn spawn_crumb(&mut self, pos: Vec2, scale: f32, side_bias: f32) {
        let slot = self
            .crumbs
            .iter()
            .position(|c| !c.alive)
            .unwrap_or_else(|| (self.rng.next_u32() as usize) % FISH_MAX_CRUMBS);
        let r1 = self.rng.next_f32() - 0.5;
        let r2 = self.rng.next_f32();
        self.crumbs[slot] = FishCrumb {
            alive: true,
            pos: Vec2::new(pos.x + r1 * 14.0 * scale, pos.y - 2.0 * scale),
            vel: Vec2::new((side_bias * 26.0 + r1 * 56.0) * scale, (-34.0 - r2 * 48.0) * scale),
            life: 0.0,
            max_life: 0.42 + r2 * 0.25,
            size: (2.2 + r2 * 2.0) * scale,
        };
    }

    fn step_crumbs(&mut self, dt: f32, scale: f32) {
        for c in &mut self.crumbs {
            if !c.alive {
                continue;
            }
            c.life += dt;
            if c.life >= c.max_life {
                c.alive = false;
                continue;
            }
            c.vel.y += 260.0 * scale * dt;
            c.pos += c.vel * dt;
        }
    }

    fn compute_landing_spot(work_area: ScreenRect, cat_box_rect: Option<ScreenRect>, scale: f32) -> Vec2 {
        let margin_x = 112.0 * scale;
        let fy = work_area.bottom - 36.0 * scale;
        let mut fx = work_area.left + rect_width(work_area) * 0.50;
        if let Some(box_r) = cat_box_rect {
            if !rect_is_empty(box_r) {
                let bx = (box_r.left + box_r.right) * 0.5;
                let avoid_half = rect_width(box_r) * 0.5 + 98.0 * scale;
                if (fx - bx).abs() < avoid_half {
                    let left_cand = bx - avoid_half;
                    let right_cand = bx + avoid_half;
                    fx = if left_cand - work_area.left >= work_area.right - right_cand {
                        left_cand
                    } else {
                        right_cand
                    };
                }
            }
        }
        fx = fx.clamp(work_area.left + margin_x, (work_area.right - margin_x).max(work_area.left + margin_x));
        Vec2::new(fx, fy)
    }

    pub fn start(
        &mut self,
        work_area: ScreenRect,
        cat_box_rect: Option<ScreenRect>,
        cats: &[ToyCatInput],
        manual: bool,
    ) -> bool {
        let partner_active = cats.len() >= 2 && cats[1].visible;
        if !manual && !partner_active {
            return false;
        }
        if !manual {
            if cats.len() < 2
                || cats[0].is_unavailable_for_toy()
                || cats[1].is_unavailable_for_toy()
                || !cats[0].is_idle_or_sit
                || !cats[1].is_idle_or_sit
            {
                return false;
            }
        }
        if cats.is_empty() {
            return false;
        }

        let wa = fallback_rect(work_area);
        let s = clamp_scale(cats[0].scale);
        let land = Self::compute_landing_spot(wa, cat_box_rect, s);
        let start_x = (land.x + self.rng.range(-42.0, 42.0) * s)
            .clamp(wa.left + 80.0 * s, (wa.right - 80.0 * s).max(wa.left + 80.0 * s));
        let start_y = wa.top + (rect_height(wa) * 0.22).max(70.0 * s);

        self.active = true;
        self.phase = FishTugPhase::Drop;
        self.timer = 0.0;
        self.is_dual = partner_active;
        if self.is_dual {
            if cats[0].pos.x <= cats[1].pos.x {
                self.left_cat_idx = 0;
                self.right_cat_idx = Some(1);
            } else {
                self.left_cat_idx = 1;
                self.right_cat_idx = Some(0);
            }
        } else {
            self.left_cat_idx = 0;
            self.right_cat_idx = None;
        }

        self.work_area = wa;
        self.start_pos = Vec2::new(start_x, start_y);
        self.fish_pos = self.start_pos;
        self.floor_y = land.y;
        self.tug_anchor_x = land.x;
        self.fish_rot_deg = -14.0;
        self.stretch_x = 1.0;
        self.half_scale = 1.0;
        self.alpha = 1.0;
        self.show_spark = false;
        self.split_visible = false;
        self.left_half_pos = Vec2::new(land.x, land.y - 12.0 * s);
        self.right_half_pos = Vec2::new(land.x, land.y - 12.0 * s);
        self.left_half_rot_deg = 0.0;
        self.right_half_rot_deg = 0.0;
        self.crumbs = [FishCrumb::default(); FISH_MAX_CRUMBS];
        self.crumb_timer = 0.0;
        self.egg_awarded = false;
        self.cooldown = self.rng.range(180.0, 280.0);
        true
    }

    pub fn cancel(&mut self) {
        self.active = false;
        self.phase = FishTugPhase::Idle;
        self.timer = 0.0;
        self.is_dual = false;
        self.right_cat_idx = None;
        self.alpha = 0.0;
        self.show_spark = false;
        self.split_visible = false;
        self.crumbs = [FishCrumb::default(); FISH_MAX_CRUMBS];
    }

    fn move_cat_toward(cat: &ToyCatInput, target: Vec2, dt: f32, min_x: f32, max_x: f32, wa: ScreenRect) -> (Vec2, Vec2, f32) {
        let s = clamp_scale(cat.scale);
        let to_t = target - cat.pos;
        let dist = to_t.length();
        let spd = (420.0 + dist * 2.2).clamp(420.0, 720.0) * s;
        let dir = if dist > 0.001 { to_t / dist } else { Vec2::ZERO };
        let vel = cat.vel.lerp(if dist > 6.0 * s { dir * spd } else { Vec2::ZERO }, 1.0 - (-15.0 * dt).exp());
        let pos = Vec2::new(
            (cat.pos.x + vel.x * dt).clamp(min_x, max_x),
            (cat.pos.y + vel.y * dt).clamp(wa.top + 40.0 * s, (wa.bottom - 34.0 * s).max(wa.top + 40.0 * s)),
        );
        (pos, vel, target.distance(pos))
    }

    pub fn step(
        &mut self,
        dt: f32,
        auto_big_eggs_enabled: bool,
        cat_box_rect: Option<ScreenRect>,
        cats: &[ToyCatInput],
        outputs: &mut [ToyCatOutput; 2],
        events: &mut Vec<ToyEvent>,
    ) {
        let dt = dt.clamp(0.0, 0.1);
        if !self.active {
            if !auto_big_eggs_enabled || cats.len() < 2 || !cats[0].visible || !cats[1].visible {
                return;
            }
            self.cooldown -= dt;
            if self.cooldown <= 0.0 {
                self.cooldown = self.rng.range(180.0, 280.0);
                let _ = self.start(cats[0].work_area, cat_box_rect, cats, false);
            }
            return;
        }

        if cats.is_empty() || (self.is_dual && cats.len() < 2) {
            self.cancel();
            return;
        }

        let wa = fallback_rect(self.work_area);
        let s = clamp_scale(cats[self.left_cat_idx].scale);
        let min_x = wa.left + 44.0 * s;
        let max_x = (wa.right - 44.0 * s).max(min_x);
        let floor_y = self.floor_y;

        self.timer += dt;
        self.step_crumbs(dt, s);

        let li = self.left_cat_idx;
        let ri = self.right_cat_idx;

        match self.phase {
            FishTugPhase::Idle => {
                self.cancel();
            }
            FishTugPhase::Drop => {
                let u = (self.timer / 0.55).clamp(0.0, 1.0);
                let end_x = self.start_pos.x.clamp(wa.left + 112.0 * s, (wa.right - 112.0 * s).max(wa.left + 112.0 * s));
                let bounce = if u > 0.78 {
                    (((u - 0.78) / 0.22) * PI).sin() * 18.0 * s
                } else {
                    0.0
                };
                self.fish_pos.x = self.start_pos.x + (end_x - self.start_pos.x) * u;
                self.fish_pos.y = self.start_pos.y + (floor_y - 12.0 * s - self.start_pos.y) * (u * u) - bounce;
                self.fish_rot_deg = -18.0 + 18.0 * u + if u > 0.78 { (u * 28.0).sin() * 6.0 } else { 0.0 };
                self.stretch_x = 1.0;
                self.alpha = 1.0;
                self.show_spark = false;
                self.split_visible = false;

                let tl = Vec2::new(if self.is_dual { end_x - 46.0 * s } else { end_x - 18.0 * s }, floor_y - 2.0 * s);
                let (pl, vl, _) = Self::move_cat_toward(&cats[li], tl, dt, min_x, max_x, wa);
                outputs[li].pos = Some(pl);
                outputs[li].vel = Some(vl);
                outputs[li].walk_phase_delta = pl.distance(cats[li].pos) * (0.088 / s.max(0.5));
                outputs[li].look_target_world = Some(self.fish_pos);
                outputs[li].look_override = Some(self.fish_pos);
                outputs[li].desired_action = Some(CatAction::Gallop);
                outputs[li].facing_x = Some(if tl.x >= cats[li].pos.x { 1.0 } else { -1.0 });

                if let Some(r_idx) = ri {
                    let tr = Vec2::new(end_x + 46.0 * s, floor_y - 2.0 * s);
                    let (pr, vr, _) = Self::move_cat_toward(&cats[r_idx], tr, dt, min_x, max_x, wa);
                    outputs[r_idx].pos = Some(pr);
                    outputs[r_idx].vel = Some(vr);
                    outputs[r_idx].walk_phase_delta = pr.distance(cats[r_idx].pos) * (0.088 / s.max(0.5));
                    outputs[r_idx].look_target_world = Some(self.fish_pos);
                    outputs[r_idx].look_override = Some(self.fish_pos);
                    outputs[r_idx].desired_action = Some(CatAction::Gallop);
                    outputs[r_idx].facing_x = Some(if tr.x >= cats[r_idx].pos.x { 1.0 } else { -1.0 });
                }

                if u >= 1.0 {
                    self.fish_pos = Vec2::new(end_x, floor_y - 12.0 * s);
                    self.phase = FishTugPhase::Approach;
                    self.timer = 0.0;
                }
            }
            FishTugPhase::Approach => {
                let tl = Vec2::new(if self.is_dual { self.fish_pos.x - 46.0 * s } else { self.fish_pos.x - 18.0 * s }, floor_y - 2.0 * s);
                let (pl, vl, dl) = Self::move_cat_toward(&cats[li], tl, dt, min_x, max_x, wa);
                outputs[li].pos = Some(pl);
                outputs[li].vel = Some(vl);
                outputs[li].walk_phase_delta = pl.distance(cats[li].pos) * (0.088 / s.max(0.5));
                outputs[li].look_target_world = Some(self.fish_pos);
                outputs[li].look_override = Some(self.fish_pos);
                outputs[li].desired_action = Some(CatAction::Gallop);

                let mut dr = 0.0;
                if let Some(r_idx) = ri {
                    let tr = Vec2::new(self.fish_pos.x + 46.0 * s, floor_y - 2.0 * s);
                    let (pr, vr, d) = Self::move_cat_toward(&cats[r_idx], tr, dt, min_x, max_x, wa);
                    outputs[r_idx].pos = Some(pr);
                    outputs[r_idx].vel = Some(vr);
                    outputs[r_idx].walk_phase_delta = pr.distance(cats[r_idx].pos) * (0.088 / s.max(0.5));
                    outputs[r_idx].look_target_world = Some(self.fish_pos);
                    outputs[r_idx].look_override = Some(self.fish_pos);
                    outputs[r_idx].desired_action = Some(CatAction::Gallop);
                    dr = d;
                }

                self.fish_rot_deg = 0.0;
                if (dl <= 14.0 * s && dr <= 14.0 * s) || self.timer >= 2.2 {
                    self.phase = FishTugPhase::TugOrHold;
                    self.timer = 0.0;
                    self.tug_anchor_x = self.fish_pos.x;
                    outputs[li].vel = Some(Vec2::ZERO);
                    outputs[li].yaw_deg = Some(72.0);
                    outputs[li].facing_x = Some(1.0);
                    if let Some(r_idx) = ri {
                        outputs[r_idx].vel = Some(Vec2::ZERO);
                        outputs[r_idx].yaw_deg = Some(-72.0);
                        outputs[r_idx].facing_x = Some(-1.0);
                    }
                    events.push(ToyEvent::SoundCue(ToySoundCue::Meow { volume: 0.45 }));
                }
            }
            FishTugPhase::TugOrHold => {
                if self.is_dual {
                    let r_idx = ri.unwrap_or(1);
                    let u = (self.timer / FISH_TUG_DURATION).clamp(0.0, 1.0);
                    let freq = 22.0 + 16.0 * u;
                    let jitter = (self.timer * freq).sin() * (4.5 + 4.5 * u) * s;
                    let tug_bias = (self.timer * 4.2).sin() * 14.0 * s;
                    let center_x = (self.tug_anchor_x + tug_bias + jitter * 0.6)
                        .clamp(wa.left + 110.0 * s, (wa.right - 110.0 * s).max(wa.left + 110.0 * s));
                    let fish_y = floor_y - 19.0 * s + (self.timer * freq).sin().abs() * 3.0 * s;

                    self.fish_pos = Vec2::new(center_x, fish_y);
                    self.stretch_x = 1.0 + (0.08 + 0.14 * u) + 0.04 * (self.timer * freq).sin().abs();
                    self.fish_rot_deg = (self.timer * 18.0).sin() * 4.5;
                    self.show_spark = u > 0.25;
                    self.split_visible = false;

                    outputs[li].pos = Some(Vec2::new((center_x - (46.0 + 6.0 * u) * s).clamp(min_x, max_x), floor_y - 2.0 * s));
                    outputs[li].desired_action = Some(CatAction::Walk);
                    outputs[li].walk_phase_delta = dt * 19.0;
                    outputs[li].look_target_world = Some(self.fish_pos);
                    outputs[li].look_override = Some(self.fish_pos);
                    outputs[li].yaw_deg = Some(76.0);
                    outputs[li].facing_x = Some(1.0);

                    outputs[r_idx].pos = Some(Vec2::new((center_x + (46.0 + 6.0 * u) * s).clamp(min_x, max_x), floor_y - 2.0 * s));
                    outputs[r_idx].desired_action = Some(CatAction::Walk);
                    outputs[r_idx].walk_phase_delta = dt * 19.0;
                    outputs[r_idx].look_target_world = Some(self.fish_pos);
                    outputs[r_idx].look_override = Some(self.fish_pos);
                    outputs[r_idx].yaw_deg = Some(-76.0);
                    outputs[r_idx].facing_x = Some(-1.0);

                    if self.timer >= FISH_TUG_DURATION {
                        // SNAP into two halves!
                        self.phase = FishTugPhase::SnapSlide;
                        self.timer = 0.0;
                        self.show_spark = false;
                        self.split_visible = true;
                        self.left_half_pos = Vec2::new(center_x - 18.0 * s, fish_y);
                        self.right_half_pos = Vec2::new(center_x + 18.0 * s, fish_y);
                        for ci in 0..6 {
                            self.spawn_crumb(self.fish_pos, s, if ci % 2 == 0 { -1.0 } else { 1.0 });
                        }
                        events.push(ToyEvent::SoundCue(ToySoundCue::Meow { volume: 0.55 }));
                    }
                } else {
                    // Single-cat proud head wobble holding whole golden fish (`1.0s`).
                    let sway = (self.timer * 9.5).sin();
                    let lx = (self.fish_pos.x - 16.0 * s).clamp(min_x, max_x);
                    outputs[li].pos = Some(Vec2::new(lx, floor_y - 2.0 * s));
                    outputs[li].desired_action = Some(CatAction::IdleSit);
                    outputs[li].yaw_deg = Some(sway * 24.0);
                    self.fish_pos = Vec2::new(lx + 16.0 * s, floor_y - 20.0 * s);
                    self.fish_rot_deg = sway * 9.0;
                    self.stretch_x = 1.0;
                    self.show_spark = false;
                    if self.timer >= 1.0 {
                        self.phase = FishTugPhase::Chew;
                        self.timer = 0.0;
                        self.crumb_timer = 0.0;
                        self.left_half_pos = self.fish_pos;
                        if !self.egg_awarded {
                            self.egg_awarded = true;
                            events.push(ToyEvent::EggDiscovered(EggId::FishTugOfWar));
                        }
                    }
                }
            }
            FishTugPhase::SnapSlide => {
                let r_idx = ri.unwrap_or(1);
                let u = (self.timer / 0.55).clamp(0.0, 1.0);
                let slide_ease = 1.0 - (1.0 - u) * (1.0 - u);
                let hop = 4.0 * u * (1.0 - u) * 24.0 * s;
                let slide_step = (1.0 - u) * 145.0 * s * dt;

                let l_x = (cats[li].pos.x - slide_step).clamp(min_x, max_x);
                let r_x = (cats[r_idx].pos.x + slide_step).clamp(min_x, max_x);
                let y = floor_y - 2.0 * s;

                outputs[li].pos = Some(Vec2::new(l_x, y));
                outputs[li].arc_lift = hop;
                outputs[li].pitch_roll_deg = -18.0 * (u * PI).sin();
                outputs[li].desired_action = Some(CatAction::IdleSit);

                outputs[r_idx].pos = Some(Vec2::new(r_x, y));
                outputs[r_idx].arc_lift = hop;
                outputs[r_idx].pitch_roll_deg = 18.0 * (u * PI).sin();
                outputs[r_idx].desired_action = Some(CatAction::IdleSit);

                self.split_visible = true;
                self.left_half_pos = Vec2::new(l_x + 18.0 * s, y - hop - 16.0 * s);
                self.right_half_pos = Vec2::new(r_x - 18.0 * s, y - hop - 16.0 * s);
                self.left_half_rot_deg = -14.0 * slide_ease;
                self.right_half_rot_deg = 14.0 * slide_ease;
                self.half_scale = 1.0;
                self.alpha = 1.0;

                if u >= 1.0 {
                    outputs[li].arc_lift = 0.0;
                    outputs[li].pitch_roll_deg = 0.0;
                    outputs[li].land_squash = 0.24;
                    outputs[r_idx].arc_lift = 0.0;
                    outputs[r_idx].pitch_roll_deg = 0.0;
                    outputs[r_idx].land_squash = 0.24;
                    self.phase = FishTugPhase::Chew;
                    self.timer = 0.0;
                    self.crumb_timer = 0.0;
                    if !self.egg_awarded {
                        self.egg_awarded = true;
                        events.push(ToyEvent::EggDiscovered(EggId::FishTugOfWar));
                    }
                    events.push(ToyEvent::SoundCue(ToySoundCue::Purr));
                }
            }
            FishTugPhase::Chew => {
                let u = (self.timer / 1.2).clamp(0.0, 1.0);
                let bite_scale = (1.0 - u * 0.88).max(0.08);
                let fade_alpha = if u < 0.72 {
                    1.0
                } else {
                    (1.0 - (u - 0.72) / 0.28).clamp(0.0, 1.0)
                };
                let chew_bob = (self.timer * 18.0).sin() * 2.0 * s;

                self.half_scale = bite_scale;
                self.alpha = fade_alpha;
                self.crumb_timer += dt;
                if self.crumb_timer >= 0.22 && u < 0.82 {
                    self.crumb_timer = 0.0;
                    self.spawn_crumb(self.left_half_pos, s, -0.5);
                    if self.is_dual {
                        self.spawn_crumb(self.right_half_pos, s, 0.5);
                    }
                }

                outputs[li].desired_action = Some(CatAction::FaceGrooming);
                outputs[li].licking_treat = true;
                self.left_half_pos = Vec2::new(cats[li].pos.x + 18.0 * s, floor_y - 16.0 * s + chew_bob);
                if self.is_dual {
                    let r_idx = ri.unwrap_or(1);
                    outputs[r_idx].desired_action = Some(CatAction::FaceGrooming);
                    outputs[r_idx].licking_treat = true;
                    self.right_half_pos = Vec2::new(cats[r_idx].pos.x - 18.0 * s, floor_y - 16.0 * s - chew_bob);
                } else {
                    self.fish_pos = self.left_half_pos;
                }

                if u >= 1.0 {
                    self.cancel();
                    events.push(ToyEvent::CatActionOverride {
                        cat_index: li,
                        action: CatAction::PetPurr,
                        duration: 0.8,
                    });
                    if let Some(r_idx) = ri {
                        events.push(ToyEvent::CatActionOverride {
                            cat_index: r_idx,
                            action: CatAction::PetPurr,
                            duration: 0.8,
                        });
                    }
                }
            }
        }
    }
}

// ============================================================================
// 5. Screen-Glass Boop (breath fog + rosy plum-blossom paw stamp)
// ============================================================================

/// Pure timeline state for the fourth-wall close-up breath fog & paw stamp.
#[derive(Debug, Clone)]
pub struct ScreenGlassState {
    pub active: bool,
    pub cat_idx: usize,
    pub elapsed: f32,
    pub restored_cat: bool,
    pub cat_scale: f32,
    pub cat_offset_y: f32,
    pub cat_alpha: f32,
    pub cat_tilt_deg: f32,
    pub shy_smile: bool,
    pub fog_alpha: f32,
    pub fog_spread: f32,
    pub paw_print_alpha: f32,
    pub paw_print_scale: f32,
    pub paw_slap_alpha: f32,
    pub shake_offset: Vec2,
    pub cooldown: f32,
    pub idle_sec: f32,
    egg_awarded: bool,
    rng: TinyRng,
}

impl Default for ScreenGlassState {
    fn default() -> Self {
        let mut rng = TinyRng::new(0x61A5_5B00);
        let cooldown = rng.range(180.0, 250.0);
        Self {
            active: false,
            cat_idx: 0,
            elapsed: 0.0,
            restored_cat: true,
            cat_scale: 1.0,
            cat_offset_y: 0.0,
            cat_alpha: 0.0,
            cat_tilt_deg: 0.0,
            shy_smile: false,
            fog_alpha: 0.0,
            fog_spread: 1.0,
            paw_print_alpha: 0.0,
            paw_print_scale: 1.0,
            paw_slap_alpha: 0.0,
            shake_offset: Vec2::ZERO,
            cooldown,
            idle_sec: 0.0,
            egg_awarded: false,
            rng,
        }
    }
}

impl ScreenGlassState {
    pub fn start(&mut self, cat_idx: usize) {
        self.active = true;
        self.cat_idx = cat_idx.min(1);
        self.elapsed = 0.0;
        self.restored_cat = false;
        self.egg_awarded = false;
        self.cooldown = self.rng.range(195.0, 300.0);
        self.recompute_visuals(1.0);
    }

    /// Immediately closes the screen-glass close-up and restores the desktop cat.
    pub fn cancel(&mut self) {
        self.active = false;
        self.elapsed = 0.0;
        self.restored_cat = true;
        self.egg_awarded = false;
        self.cat_alpha = 0.0;
        self.fog_alpha = 0.0;
        self.paw_print_alpha = 0.0;
        self.paw_slap_alpha = 0.0;
        self.shake_offset = Vec2::ZERO;
    }

    fn recompute_visuals(&mut self, cat_scale_factor: f32) {
        let t = self.elapsed;
        let unit = (cat_scale_factor / 0.78).clamp(0.76, 1.22);

        if t >= GLASS_PAW_STAMP_TIME && t < GLASS_PAW_STAMP_TIME + 0.14 {
            let sp = (t - GLASS_PAW_STAMP_TIME) / 0.14;
            let decay = (1.0 - sp) * (1.0 - sp);
            self.shake_offset = Vec2::new(
                (sp * PI * 5.0).sin() * 3.8 * unit * decay,
                (sp * PI * 4.0).cos() * 3.2 * unit * decay,
            );
        } else {
            self.shake_offset = Vec2::ZERO;
        }

        if t < GLASS_BEAT1_END {
            let u = (t / GLASS_BEAT1_END).clamp(0.0, 1.0);
            self.cat_scale = 0.56 + 0.44 * ease_out_back(u);
            let e_out = 1.0 - (1.0 - u) * (1.0 - u);
            self.cat_offset_y = (1.0 - e_out) * 52.0 * unit;
            self.cat_alpha = 0.35 + 0.65 * (u * 1.4).min(1.0);
            self.cat_tilt_deg = 0.0;
            self.shy_smile = false;
        } else if t < GLASS_BEAT2_END {
            let bt = t - GLASS_BEAT1_END;
            self.cat_scale = 1.0 + 0.016 * (bt * 4.2).sin();
            self.cat_offset_y = (bt * 2.1).sin() * 1.6 * unit;
            self.cat_alpha = 1.0;
            self.cat_tilt_deg = 0.0;
            self.shy_smile = false;
        } else if t < GLASS_CAT_SLIDE_END {
            let u = ((t - GLASS_BEAT2_END) / (GLASS_CAT_SLIDE_END - GLASS_BEAT2_END)).clamp(0.0, 1.0);
            let e_in = u * u * (2.2 - 1.2 * u);
            self.cat_offset_y = e_in * 340.0 * unit * 0.56;
            self.cat_scale = 1.0 - 0.14 * e_in;
            self.cat_tilt_deg = -6.5 * e_in;
            self.cat_alpha = 1.0 - ((u - 0.25) / 0.75).clamp(0.0, 1.0);
            self.shy_smile = true;
        } else {
            self.cat_alpha = 0.0;
            self.shy_smile = true;
        }

        if t < GLASS_BEAT1_END || t >= GLASS_TOTAL_DURATION {
            self.fog_alpha = 0.0;
            self.fog_spread = 1.0;
        } else if t < 0.72 {
            let u = ((t - GLASS_BEAT1_END) / 0.42).clamp(0.0, 1.0);
            self.fog_alpha = 1.0 - (1.0 - u) * (1.0 - u);
            self.fog_spread = 0.52 + 0.48 * self.fog_alpha;
        } else if t < GLASS_CAT_SLIDE_END {
            self.fog_alpha = 0.88 + 0.12 * ((t - 0.72) * 3.8).sin();
            self.fog_spread = 1.0 + 0.08 * ((t - 0.72) * 2.4).sin();
        } else {
            let u = ((t - GLASS_CAT_SLIDE_END) / (GLASS_TOTAL_DURATION - GLASS_CAT_SLIDE_END)).clamp(0.0, 1.0);
            self.fog_alpha = 0.88 * (1.0 - u) * (1.0 - u * 0.35);
            self.fog_spread = 1.04 + 0.14 * u;
        }

        if t < GLASS_PAW_STAMP_TIME || t >= GLASS_TOTAL_DURATION {
            self.paw_print_alpha = 0.0;
            self.paw_print_scale = 1.0;
            self.paw_slap_alpha = 0.0;
        } else {
            let pt = t - GLASS_PAW_STAMP_TIME;
            self.paw_print_alpha = if pt < 0.06 {
                pt / 0.06
            } else if t < GLASS_CAT_SLIDE_END {
                0.94
            } else {
                let u = ((t - GLASS_CAT_SLIDE_END) / (GLASS_TOTAL_DURATION - GLASS_CAT_SLIDE_END)).clamp(0.0, 1.0);
                0.94 * (1.0 - u) * (1.0 - u * 0.4)
            };
            self.paw_print_scale = if pt < 0.08 {
                0.86 + 0.14 * ease_out_back(pt / 0.08)
            } else {
                1.0
            };
            self.paw_slap_alpha = if t < 1.12 {
                0.90
            } else if t < 1.45 {
                0.90 * (1.0 - (t - 1.12) / 0.33).clamp(0.0, 1.0)
            } else {
                0.0
            };
        }
    }

    pub fn step(
        &mut self,
        dt: f32,
        auto_big_eggs_enabled: bool,
        move_delta: f32,
        any_input_event: bool,
        left_mouse_down: bool,
        cats: &[ToyCatInput],
        outputs: &mut [ToyCatOutput; 2],
        events: &mut Vec<ToyEvent>,
    ) {
        let dt = dt.clamp(0.0, 0.1);
        if self.active {
            self.elapsed += dt;
            let cat_scale = cats.get(self.cat_idx).map_or(0.78, |c| clamp_scale(c.scale));
            self.recompute_visuals(cat_scale);
            if !self.egg_awarded && self.elapsed >= GLASS_PAW_STAMP_TIME {
                self.egg_awarded = true;
                events.push(ToyEvent::EggDiscovered(EggId::GlassBoop));
            }
            if self.elapsed >= GLASS_RESTORE_CAT_TIME {
                self.restored_cat = true;
            }
            if self.elapsed >= GLASS_TOTAL_DURATION {
                self.cancel();
            } else if !self.restored_cat {
                outputs[self.cat_idx].hidden_for_glass = true;
            }
            return;
        }

        if !auto_big_eggs_enabled {
            return;
        }
        if move_delta > 2.5 || any_input_event {
            self.idle_sec = 0.0;
        } else {
            self.idle_sec += dt;
        }
        if self.cooldown > 0.0 {
            self.cooldown -= dt;
            return;
        }
        if self.idle_sec < 2.5 || left_mouse_down {
            return;
        }
        if let Some(chosen) = (0..cats.len().min(2)).find(|&i| {
            let c = &cats[i];
            !c.is_unavailable_for_toy() && c.is_idle_or_sit
        }) {
            self.start(chosen);
            outputs[chosen].hidden_for_glass = true;
        }
    }
}

// ============================================================================
// 6. Spider-Cat Wall Climb & 180-degree Air-Righting Reflex
// ============================================================================

/// Active phase of the spider-cat wall-climb stunt.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum SpiderPhase {
    #[default]
    Idle,
    ToWall,
    ClimbWall,
    CeilWalk,
    AirRightingFall,
    Recover,
}

/// Pure simulation state for climbing the side wall, walking upside-down,
/// and executing the 180-degree feline air-righting landing reflex.
#[derive(Debug, Clone)]
pub struct SpiderRightingState {
    pub active: bool,
    pub cat_idx: usize,
    pub phase: SpiderPhase,
    pub timer: f32,
    /// `-1` = left wall, `+1` = right wall.
    pub side: i8,
    pub work_area: ScreenRect,
    pub start_pos: Vec2,
    pub wall_x: f32,
    pub wall_start_y: f32,
    pub ceil_y: f32,
    pub ceil_start_x: f32,
    pub fall_vy: f32,
    pub cat_pos: Vec2,
    pub rot_deg: f32,
    /// Set to `true` once `AirRightingFall` lands cleanly on the work-area floor or window bar.
    pub landed_cleanly: bool,
    pub cooldown: f32,
    egg_awarded: bool,
    rng: TinyRng,
}

impl Default for SpiderRightingState {
    fn default() -> Self {
        let mut rng = TinyRng::new(0x591D_E2C4);
        let cooldown = rng.range(240.0, 360.0);
        Self {
            active: false,
            cat_idx: 0,
            phase: SpiderPhase::Idle,
            timer: 0.0,
            side: -1,
            work_area: ScreenRect::default(),
            start_pos: Vec2::ZERO,
            wall_x: 0.0,
            wall_start_y: 0.0,
            ceil_y: 0.0,
            ceil_start_x: 0.0,
            fall_vy: 0.0,
            cat_pos: Vec2::ZERO,
            rot_deg: 0.0,
            landed_cleanly: false,
            cooldown,
            egg_awarded: false,
            rng,
        }
    }
}

impl SpiderRightingState {
    pub fn start(&mut self, cat_idx: usize, cat: &ToyCatInput, work_area: ScreenRect) {
        let wa = fallback_rect(if rect_is_empty(work_area) {
            cat.work_area
        } else {
            work_area
        });
        let s = clamp_scale(cat.scale);
        let side: i8 = if cat.pos.x <= wa.left + rect_width(wa) * 0.5 {
            -1
        } else {
            1
        };

        self.active = true;
        self.cat_idx = cat_idx.min(1);
        self.phase = SpiderPhase::ToWall;
        self.timer = 0.0;
        self.side = side;
        self.work_area = wa;
        self.start_pos = cat.pos;
        self.wall_x = if side < 0 {
            wa.left + 34.0 * s
        } else {
            wa.right - 34.0 * s
        };
        self.wall_start_y = cat
            .pos
            .y
            .clamp(wa.top + rect_height(wa) * 0.45, (wa.bottom - 44.0 * s).max(wa.top + 44.0 * s));
        self.ceil_y = wa.top + 34.0 * s;
        self.ceil_start_x = if side < 0 {
            wa.left + 52.0 * s
        } else {
            wa.right - 108.0 * s
        };
        self.fall_vy = 0.0;
        self.cat_pos = cat.pos;
        self.rot_deg = 0.0;
        self.landed_cleanly = false;
        self.egg_awarded = false;
        self.cooldown = self.rng.range(240.0, 360.0);
    }

    pub fn cancel(&mut self, clamp_to_safe: bool, cat_scale: f32) -> Option<Vec2> {
        if !self.active {
            return None;
        }
        let wa = fallback_rect(self.work_area);
        let s = clamp_scale(cat_scale);
        let safe_pos = if clamp_to_safe {
            Some(Vec2::new(
                self.cat_pos
                    .x
                    .clamp(wa.left + 44.0 * s, (wa.right - 44.0 * s).max(wa.left + 44.0 * s)),
                self.cat_pos.y.clamp(
                    wa.top + 44.0 * s,
                    (wa.bottom - CAT_FOOT_OFFSET_BASE * s).max(wa.top + 44.0 * s),
                ),
            ))
        } else {
            None
        };
        self.active = false;
        self.phase = SpiderPhase::Idle;
        self.timer = 0.0;
        self.fall_vy = 0.0;
        self.rot_deg = 0.0;
        safe_pos
    }

    pub fn step(
        &mut self,
        dt: f32,
        auto_big_eggs_enabled: bool,
        cursor: Vec2,
        windows: &[WindowTopRect],
        cats: &[ToyCatInput],
        outputs: &mut [ToyCatOutput; 2],
        events: &mut Vec<ToyEvent>,
    ) {
        let dt = dt.clamp(0.0, 0.1);
        if !self.active {
            if !auto_big_eggs_enabled {
                return;
            }
            self.cooldown -= dt;
            if self.cooldown <= 0.0 {
                if let Some(chosen) = (0..cats.len().min(2)).find(|&i| {
                    let c = &cats[i];
                    !c.is_unavailable_for_toy() && c.is_idle_or_sit
                }) {
                    self.start(chosen, &cats[chosen], cats[chosen].work_area);
                } else {
                    self.cooldown = 15.0;
                }
            }
            return;
        }

        let wa = fallback_rect(self.work_area);
        let s = cats.get(self.cat_idx).map_or(0.78, |c| clamp_scale(c.scale));
        let out = &mut outputs[self.cat_idx];
        self.timer += dt;
        out.click_through_forced = true;

        match self.phase {
            SpiderPhase::Idle => {
                self.active = false;
            }
            SpiderPhase::ToWall => {
                let prev = self.cat_pos;
                let u = (self.timer / 0.35).clamp(0.0, 1.0);
                let e = smoothstep01(u);
                self.cat_pos = self.start_pos.lerp(Vec2::new(self.wall_x, self.wall_start_y), e);
                self.rot_deg = 0.0;
                out.pos = Some(self.cat_pos);
                out.pitch_roll_deg = 0.0;
                out.yaw_deg = Some(if self.side < 0 { -72.0 } else { 72.0 });
                out.walk_phase_delta = (dt * 14.0).max(self.cat_pos.distance(prev) * (0.088 / s.max(0.5)));
                out.desired_action = Some(CatAction::Gallop);
                if u >= 1.0 {
                    self.phase = SpiderPhase::ClimbWall;
                    self.timer = 0.0;
                }
            }
            SpiderPhase::ClimbWall => {
                let u = (self.timer / 1.10).clamp(0.0, 1.0);
                // Under unified `-body_rot_deg.to_radians()` (clockwise in screen space):
                // - Left wall (`side < 0`): rot = +90 deg & yaw = -75 deg presses paws onto left wall (-X) with head climbing upward (+Y).
                // - Right wall (`side > 0`): rot = -90 deg & yaw = +75 deg presses paws onto right wall (+X) with head climbing upward (+Y).
                let wall_rot = if self.side < 0 { 90.0 } else { -90.0 };
                let rot_blend = (u / 0.16).clamp(0.0, 1.0);
                self.rot_deg = wall_rot * rot_blend;
                self.cat_pos = Vec2::new(
                    self.wall_x,
                    self.wall_start_y + (self.ceil_y - self.wall_start_y) * u,
                );
                out.pos = Some(self.cat_pos);
                out.pitch_roll_deg = self.rot_deg;
                out.yaw_deg = Some(if self.side < 0 { -75.0 } else { 75.0 });
                out.walk_phase_delta = dt * 13.0;
                out.desired_action = Some(CatAction::Walk);
                if u >= 1.0 {
                    self.phase = SpiderPhase::CeilWalk;
                    self.timer = 0.0;
                    self.cat_pos.x = self.ceil_start_x;
                }
            }
            SpiderPhase::CeilWalk => {
                let u = (self.timer / 1.50).clamp(0.0, 1.0);
                let start_rot = if self.side < 0 { 90.0 } else { 270.0 };
                let rot_blend = (u / 0.18).clamp(0.0, 1.0);
                self.rot_deg = start_rot + (180.0 - start_rot) * rot_blend;
                let span = 140.0 * s;
                let raw_target_x = if self.side < 0 {
                    self.ceil_start_x + span
                } else {
                    self.ceil_start_x - span
                };
                let target_x = raw_target_x
                    .clamp(wa.left + 62.0 * s, (wa.right - 110.0 * s).max(wa.left + 62.0 * s));
                self.cat_pos = Vec2::new(
                    self.ceil_start_x + (target_x - self.ceil_start_x) * u,
                    self.ceil_y,
                );
                out.pos = Some(self.cat_pos);
                out.pitch_roll_deg = self.rot_deg;
                out.yaw_deg = Some(if self.side < 0 { -55.0 } else { 55.0 });
                out.look_target_world = Some(cursor);
                out.look_override = Some(cursor);
                out.walk_phase_delta = dt * 9.5;
                out.desired_action = Some(CatAction::Walk);
                if u >= 1.0 {
                    self.phase = SpiderPhase::AirRightingFall;
                    self.timer = 0.0;
                    self.fall_vy = 0.0;
                }
            }
            SpiderPhase::AirRightingFall => {
                let prev_y = self.cat_pos.y;
                self.fall_vy += 1520.0 * s * dt;
                let next_y = self.cat_pos.y + self.fall_vy * dt;
                let right_ease = smoothstep01(self.timer / 0.32);
                self.rot_deg = 180.0 * (1.0 - right_ease);

                // Unified foot contact geometry: `foot_y = pos.y + 32.0 * scale`.
                let foot_offset = CAT_FOOT_OFFSET_BASE * s;
                let floor_foot_y = wa.bottom;
                if let Some(hit) = sweep_landing_hit(
                    self.cat_pos.x,
                    prev_y + foot_offset,
                    next_y + foot_offset,
                    floor_foot_y,
                    wa.top,
                    windows,
                ) {
                    self.cat_pos.y = hit.top_y - foot_offset;
                    self.rot_deg = 0.0;
                    self.fall_vy = 0.0;
                    self.landed_cleanly = true;
                    out.pos = Some(self.cat_pos);
                    out.vel = Some(Vec2::ZERO);
                    out.pitch_roll_deg = 0.0;
                    out.land_squash = 0.34;
                    out.landed_cleanly = true;
                    out.desired_action = Some(CatAction::IdleSit);
                    self.phase = SpiderPhase::Recover;
                    self.timer = 0.0;
                    if !self.egg_awarded {
                        self.egg_awarded = true;
                        events.push(ToyEvent::EggDiscovered(EggId::SpiderRighting));
                    }
                } else {
                    self.cat_pos.y = next_y;
                    out.pos = Some(self.cat_pos);
                    out.pitch_roll_deg = self.rot_deg;
                    out.yaw_deg = Some(0.0);
                    out.desired_action = Some(CatAction::Falling);
                }
            }
            SpiderPhase::Recover => {
                self.rot_deg = 0.0;
                self.landed_cleanly = true;
                out.pos = Some(self.cat_pos);
                out.vel = Some(Vec2::ZERO);
                out.pitch_roll_deg = 0.0;
                out.landed_cleanly = true;
                out.desired_action = Some(CatAction::IdleSit);
                if self.timer >= 0.80 {
                    self.active = false;
                    self.phase = SpiderPhase::Idle;
                    self.timer = 0.0;
                }
            }
        }
    }
}

// ============================================================================
// 7. Micro-Weather Particle Engine (Rain + Umbrella, Snow + Prints, Firefly)
// ============================================================================

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RainDrop {
    pub pos: Vec2,
    pub vel: Vec2,
    pub len: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct RainSplash {
    pub alive: bool,
    pub pos: Vec2,
    pub life: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SnowFlake {
    pub pos: Vec2,
    pub vy: f32,
    pub radius: f32,
    pub drift_phase: f32,
    pub alpha: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct SnowPawPrint {
    pub alive: bool,
    /// Work-area-local position of the plum-blossom print.
    pub pos: Vec2,
    pub scale: f32,
    pub rot_deg: f32,
    pub life: f32,
}

#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct Firefly {
    pub anchor: Vec2,
    pub pos: Vec2,
    pub phase: f32,
    pub speed: f32,
    pub radius: f32,
}

/// Ultra-light micro-weather particle engine (`Off | Auto | Rain | Snow | Firefly`).
///
/// Uses fixed-size arrays (zero heap churn) and throttles stepping to ~30fps (`0.033s`).
#[derive(Debug, Clone)]
pub struct MicroWeatherEngine {
    pub mode: WeatherMode,
    effective_mode: WeatherMode,
    pub rain: [RainDrop; WEATHER_MAX_RAIN_DROPS],
    pub splashes: [RainSplash; WEATHER_MAX_SPLASHES],
    pub snow: [SnowFlake; WEATHER_MAX_SNOW_FLAKES],
    pub paw_prints: [SnowPawPrint; WEATHER_MAX_PAW_PRINTS],
    pub fireflies: [Firefly; WEATHER_MAX_FIREFLIES],
    initialized: bool,
    frame_accum: f32,
    pub clock_sec: f32,
    paw_write_idx: usize,
    snow_prev_pos: [Option<Vec2>; 2],
    snow_dist_accum: [f32; 2],
    work_area: ScreenRect,
    rng: TinyRng,
}

impl Default for MicroWeatherEngine {
    fn default() -> Self {
        Self {
            mode: WeatherMode::Off,
            effective_mode: WeatherMode::Off,
            rain: [RainDrop::default(); WEATHER_MAX_RAIN_DROPS],
            splashes: [RainSplash::default(); WEATHER_MAX_SPLASHES],
            snow: [SnowFlake::default(); WEATHER_MAX_SNOW_FLAKES],
            paw_prints: [SnowPawPrint::default(); WEATHER_MAX_PAW_PRINTS],
            fireflies: [Firefly::default(); WEATHER_MAX_FIREFLIES],
            initialized: false,
            frame_accum: 0.0,
            clock_sec: 0.0,
            paw_write_idx: 0,
            snow_prev_pos: [None; 2],
            snow_dist_accum: [0.0; 2],
            work_area: ScreenRect::default(),
            rng: TinyRng::new(0x005A_3C91),
        }
    }
}

impl MicroWeatherEngine {
    pub fn set_mode(&mut self, mode: WeatherMode) {
        self.mode = mode;
    }

    /// Resolves `Auto` -> `Firefly` when `night_warmth >= 0.85`, otherwise `Off`.
    pub fn resolve_effective_mode(&self, night_warmth: f32) -> WeatherMode {
        match self.mode {
            WeatherMode::Auto => {
                if night_warmth >= NIGHT_WARMTH_THRESHOLD {
                    WeatherMode::Firefly
                } else {
                    WeatherMode::Off
                }
            }
            other => other,
        }
    }

    pub fn effective_mode(&self) -> WeatherMode {
        self.effective_mode
    }

    /// Returns the active screen/virtual-desktop work area tracked by the weather engine.
    pub fn work_area(&self) -> ScreenRect {
        self.work_area
    }

    /// Returns true if a cat should open its cute 3D mini umbrella right now.
    pub fn should_show_umbrella(
        &self,
        night_warmth: f32,
        paused: bool,
        hidden_for_fullscreen: bool,
        cat_busy: bool,
        any_toy_or_stunt_active: bool,
    ) -> bool {
        !paused
            && !hidden_for_fullscreen
            && !cat_busy
            && !any_toy_or_stunt_active
            && self.resolve_effective_mode(night_warmth) == WeatherMode::Rain
    }

    fn reset_rain_drop(&mut self, idx: usize, start_y: f32, fw: f32) {
        self.rain[idx] = RainDrop {
            pos: Vec2::new(self.rng.next_f32() * fw.max(200.0), start_y),
            vel: Vec2::new(-42.0 - self.rng.next_f32() * 22.0, 390.0 + self.rng.next_f32() * 160.0),
            len: 14.0 + self.rng.next_f32() * 10.0,
            alpha: 0.28 + self.rng.next_f32() * 0.24,
        };
    }

    fn init_particles(&mut self, eff: WeatherMode, wa: ScreenRect) {
        self.initialized = true;
        self.work_area = wa;
        self.splashes = [RainSplash::default(); WEATHER_MAX_SPLASHES];
        self.paw_prints = [SnowPawPrint::default(); WEATHER_MAX_PAW_PRINTS];
        self.paw_write_idx = 0;

        let fw = rect_width(wa).max(200.0);
        let fh = rect_height(wa).max(200.0);

        match eff {
            WeatherMode::Rain => {
                for i in 0..WEATHER_MAX_RAIN_DROPS {
                    let y = self.rng.next_f32() * fh;
                    self.reset_rain_drop(i, y, fw);
                }
            }
            WeatherMode::Snow => {
                for flake in &mut self.snow {
                    *flake = SnowFlake {
                        pos: Vec2::new(self.rng.next_f32() * fw, self.rng.next_f32() * fh),
                        vy: 28.0 + self.rng.next_f32() * 24.0,
                        radius: 2.0 + self.rng.next_f32() * 2.4,
                        drift_phase: self.rng.next_f32() * 6.283,
                        alpha: 0.48 + self.rng.next_f32() * 0.34,
                    };
                }
            }
            WeatherMode::Firefly => {
                let anchors = [
                    Vec2::new(fw * 0.16, fh * 0.76),
                    Vec2::new(fw * 0.72, fh * 0.82),
                    Vec2::new(fw * 0.87, fh * 0.68),
                ];
                for (i, ff) in self.fireflies.iter_mut().enumerate() {
                    let a = anchors[i];
                    *ff = Firefly {
                        anchor: a,
                        pos: a,
                        phase: (i as f32) * 2.15 + self.rng.next_f32() * 0.8,
                        speed: 0.55 + self.rng.next_f32() * 0.35,
                        radius: 3.0 + self.rng.next_f32() * 1.4,
                    };
                }
            }
            WeatherMode::Off | WeatherMode::Auto => {}
        }
    }

    fn spawn_splash(&mut self, pos: Vec2) {
        for sp in &mut self.splashes {
            if !sp.alive {
                *sp = RainSplash {
                    alive: true,
                    pos,
                    life: 0.0,
                };
                return;
            }
        }
    }

    /// Appends a plum-blossom snow paw print in screen coordinates into the 12-slot ring pool.
    pub fn add_paw_print(&mut self, screen_pos: Vec2, scale: f32) {
        if self.effective_mode != WeatherMode::Snow {
            return;
        }
        let fw = rect_width(self.work_area);
        let fh = rect_height(self.work_area);
        if fw <= 0.0 || fh <= 0.0 {
            return;
        }
        let local = screen_pos - Vec2::new(self.work_area.left, self.work_area.top);
        if local.x < 4.0 || local.y < 4.0 || local.x > fw - 4.0 || local.y > fh - 4.0 {
            return;
        }
        self.paw_prints[self.paw_write_idx] = SnowPawPrint {
            alive: true,
            pos: local,
            scale: scale.clamp(0.55, 1.50),
            rot_deg: (self.rng.next_f32() - 0.5) * 32.0,
            life: 0.0,
        };
        self.paw_write_idx = (self.paw_write_idx + 1) % WEATHER_MAX_PAW_PRINTS;
    }

    /// Finds the nearest firefly lantern in screen/world coordinates within `max_dist`.
    pub fn nearest_firefly(&self, screen_pos: Vec2, max_dist: f32) -> Option<Vec2> {
        if self.effective_mode != WeatherMode::Firefly || !self.initialized || max_dist <= 0.0 {
            return None;
        }
        let origin = Vec2::new(self.work_area.left, self.work_area.top);
        let mut best_d2 = max_dist * max_dist;
        let mut best = None;
        for ff in &self.fireflies {
            let world = origin + ff.pos;
            let d2 = world.distance_squared(screen_pos);
            if d2 < best_d2 {
                best_d2 = d2;
                best = Some(world);
            }
        }
        best
    }

    pub fn step(
        &mut self,
        dt: f32,
        night_warmth: f32,
        paused: bool,
        hidden_for_fullscreen: bool,
        work_area: ScreenRect,
        windows: &[WindowTopRect],
        cats: &[ToyCatInput],
        events: &mut Vec<ToyEvent>,
    ) {
        let next_eff = if paused || hidden_for_fullscreen || rect_is_empty(work_area) {
            WeatherMode::Off
        } else {
            self.resolve_effective_mode(night_warmth)
        };

        if next_eff != self.effective_mode {
            self.effective_mode = next_eff;
            events.push(ToyEvent::WeatherModeChanged(next_eff));
            if next_eff == WeatherMode::Off {
                self.frame_accum = 0.0;
                self.snow_prev_pos = [None; 2];
                return;
            }
            self.init_particles(next_eff, work_area);
            self.frame_accum = WEATHER_FRAME_INTERVAL;
        } else if next_eff == WeatherMode::Off {
            return;
        }

        let size_changed = (rect_width(self.work_area) - rect_width(work_area)).abs() > 0.5
            || (rect_height(self.work_area) - rect_height(work_area)).abs() > 0.5;
        let origin_changed = (self.work_area.left - work_area.left).abs() > 0.5
            || (self.work_area.top - work_area.top).abs() > 0.5;
        if size_changed || !self.initialized {
            self.init_particles(next_eff, work_area);
            self.frame_accum = WEATHER_FRAME_INTERVAL;
        } else if origin_changed {
            // Cross-monitor switch with identical resolution: keep particles continuous while
            // updating the world origin so `nearest_firefly` and rain-window hits stay exact.
            self.work_area = work_area;
        }

        // Accumulate snow paw prints from grounded cat walking displacement.
        if next_eff == WeatherMode::Snow {
            for (i, cat) in cats.iter().take(2).enumerate() {
                if !cat.visible || cat.is_busy_override {
                    self.snow_prev_pos[i] = None;
                    continue;
                }
                let s = clamp_scale(cat.scale);
                if let Some(prev) = self.snow_prev_pos[i] {
                    let d = cat.pos.distance(prev);
                    if d < 80.0 * s {
                        self.snow_dist_accum[i] += d;
                    }
                    if self.snow_dist_accum[i] >= 32.0 * s {
                        self.snow_dist_accum[i] = 0.0;
                        self.add_paw_print(Vec2::new(cat.pos.x, cat.pos.y + 24.0 * s), s);
                    }
                }
                self.snow_prev_pos[i] = Some(cat.pos);
            }
        }

        self.frame_accum += dt.clamp(0.0, 0.1);
        if self.frame_accum < WEATHER_FRAME_INTERVAL {
            return;
        }
        let step_dt = self.frame_accum.min(0.08);
        self.frame_accum = 0.0;
        self.clock_sec += step_dt;

        let fw = rect_width(work_area);
        let fh = rect_height(work_area);

        match next_eff {
            WeatherMode::Rain => {
                for i in 0..WEATHER_MAX_RAIN_DROPS {
                    let prev_y = self.rain[i].pos.y;
                    let vel = self.rain[i].vel;
                    self.rain[i].pos += vel * step_dt;

                    let mut hit = false;
                    let mut hit_y = self.rain[i].pos.y;
                    if self.rain[i].pos.y >= fh - 2.0 {
                        hit = true;
                        hit_y = fh - 2.0;
                    } else if !windows.is_empty() {
                        let sx = work_area.left + self.rain[i].pos.x;
                        let s_prev_y = work_area.top + prev_y;
                        let s_cur_y = work_area.top + self.rain[i].pos.y;
                        for w in windows {
                            if sx >= w.left + 6.0
                                && sx <= w.right - 6.0
                                && s_prev_y <= w.top + 2.0
                                && s_cur_y >= w.top
                            {
                                hit = true;
                                hit_y = w.top - work_area.top;
                                break;
                            }
                        }
                    }

                    if hit {
                        let x = self.rain[i].pos.x;
                        self.spawn_splash(Vec2::new(x, hit_y));
                        let start_y = -self.rng.next_f32() * 60.0 - 16.0;
                        self.reset_rain_drop(i, start_y, fw);
                    } else if self.rain[i].pos.x < -24.0 {
                        self.rain[i].pos.x = fw + self.rng.next_f32() * 18.0;
                    }
                }
                for sp in &mut self.splashes {
                    if sp.alive {
                        sp.life += step_dt;
                        if sp.life >= 0.25 {
                            sp.alive = false;
                        }
                    }
                }
            }
            WeatherMode::Snow => {
                for flake in &mut self.snow {
                    flake.drift_phase += step_dt * 1.45;
                    flake.pos.x += flake.drift_phase.sin() * 18.0 * step_dt;
                    flake.pos.y += flake.vy * step_dt;
                    if flake.pos.y > fh + 6.0 {
                        flake.pos.y = -6.0 - self.rng.next_f32() * 24.0;
                        flake.pos.x = self.rng.next_f32() * fw;
                    }
                    if flake.pos.x < -8.0 {
                        flake.pos.x += fw + 16.0;
                    } else if flake.pos.x > fw + 8.0 {
                        flake.pos.x -= fw + 16.0;
                    }
                }
                for pp in &mut self.paw_prints {
                    if pp.alive {
                        pp.life += step_dt;
                        if pp.life >= 3.0 {
                            pp.alive = false;
                        }
                    }
                }
            }
            WeatherMode::Firefly => {
                for ff in &mut self.fireflies {
                    ff.phase += step_dt * ff.speed;
                    let p = ff.phase;
                    ff.pos.x = (ff.anchor.x + (p * 1.1).sin() * 58.0 + (p * 0.45).cos() * 24.0)
                        .clamp(28.0, (fw - 28.0).max(28.0));
                    ff.pos.y = (ff.anchor.y + (p * 0.85).cos() * 26.0 + (p * 1.55).sin() * 10.0)
                        .clamp(fh * 0.48, (fh - 26.0).max(fh * 0.48));
                }
            }
            WeatherMode::Off | WeatherMode::Auto => {}
        }
    }
}

// ============================================================================
// 8. Late-Night Warm Lamp Controller (`Auto` 22:00..=05:59 / `On` / `Off`)
// ============================================================================

/// Smooth late-night warm ambient controller driving `night_warmth` in `0.0..=1.0`.
#[derive(Debug, Clone, Default)]
pub struct NightWarmthController {
    pub mode: NightGlowMode,
    /// Smoothed warm lamp intensity in `0.0..=1.0`.
    pub night_warmth: f32,
    midnight_egg_timer: f32,
    egg_awarded: bool,
}

impl NightWarmthController {
    pub fn set_mode(&mut self, mode: NightGlowMode) {
        self.mode = mode;
    }

    /// Returns whether the target lamp state is ON for the given local hour (`0..=23`).
    /// `Auto` mode spans `22:00..=05:59`.
    pub fn is_target_on(&self, local_hour: u8, _local_minute: u8) -> bool {
        match self.mode {
            NightGlowMode::On => true,
            NightGlowMode::Off => false,
            NightGlowMode::Auto => local_hour >= 22 || local_hour < 6,
        }
    }

    pub fn step(
        &mut self,
        dt: f32,
        local_hour: u8,
        local_minute: u8,
        paused: bool,
        hidden_for_fullscreen: bool,
        events: &mut Vec<ToyEvent>,
    ) -> f32 {
        let dt = dt.clamp(0.0, 0.1);
        let target = if self.is_target_on(local_hour, local_minute) {
            1.0
        } else {
            0.0
        };
        let max_step = NIGHT_WARMTH_RATE * dt;
        if self.night_warmth < target {
            self.night_warmth = (self.night_warmth + max_step).min(target);
        } else if self.night_warmth > target {
            self.night_warmth = (self.night_warmth - max_step).max(target);
        }

        if self.night_warmth >= NIGHT_WARMTH_THRESHOLD && !paused && !hidden_for_fullscreen {
            self.midnight_egg_timer += dt;
            if self.midnight_egg_timer >= NIGHT_MIDNIGHT_EGG_SEC && !self.egg_awarded {
                self.egg_awarded = true;
                events.push(ToyEvent::EggDiscovered(EggId::MidnightCompanion));
            }
        } else {
            self.midnight_egg_timer = 0.0;
            self.egg_awarded = false;
        }
        self.night_warmth
    }
}

// ============================================================================
// 9. Strictly Mutually Exclusive Coordinator
// ============================================================================

/// Master coordinator enforcing strict mutual exclusion across all interactive
/// toys and fourth-wall stunts, uneaten treat-stick refunds, `auto_big_eggs_enabled`
/// gating, micro-weather, and late-night warmth.
#[derive(Debug, Clone)]
pub struct ToyCoordinator {
    pub treat: TreatStickState,
    pub laser: LaserPointerState,
    pub yarn: YarnBallState,
    pub fish_tug: FishTugState,
    pub screen_glass: ScreenGlassState,
    pub spider: SpiderRightingState,
    pub weather: MicroWeatherEngine,
    pub night: NightWarmthController,
    /// Gate for automatic random triggering of big Easter eggs (`FishTug`, `ScreenGlass`,
    /// `SpiderRighting`). Defaults strictly to `false`; manual triggers always bypass it.
    pub auto_big_eggs_enabled: bool,
}

impl Default for ToyCoordinator {
    fn default() -> Self {
        Self::new()
    }
}

impl ToyCoordinator {
    pub fn new() -> Self {
        Self {
            treat: TreatStickState::default(),
            laser: LaserPointerState::default(),
            yarn: YarnBallState::default(),
            fish_tug: FishTugState::default(),
            screen_glass: ScreenGlassState::default(),
            spider: SpiderRightingState::default(),
            weather: MicroWeatherEngine::default(),
            night: NightWarmthController::default(),
            auto_big_eggs_enabled: false,
        }
    }

    /// Returns the currently active mutually exclusive toy kind (`None` if idle or only spider-cat).
    pub fn active_toy(&self) -> ActiveToyKind {
        if self.treat.active {
            ActiveToyKind::TreatStick
        } else if self.laser.active {
            ActiveToyKind::LaserPointer
        } else if self.yarn.active {
            ActiveToyKind::YarnBall
        } else if self.fish_tug.active {
            ActiveToyKind::FishTug
        } else if self.screen_glass.active {
            ActiveToyKind::ScreenGlass
        } else {
            ActiveToyKind::None
        }
    }

    /// True if spider-cat wall-climb stunt is currently active.
    pub fn is_spider_active(&self) -> bool {
        self.spider.active
    }

    /// True if any toy or full-screen stunt is currently owning the cats.
    pub fn is_any_exclusive_active(&self) -> bool {
        self.active_toy() != ActiveToyKind::None || self.spider.active
    }

    /// True ONLY if `cat_index` is actually participating in the currently active toy or stunt.
    ///
    /// Single-cat stunts (`ScreenGlass`, `SpiderRighting`) and single-cat `FishTug` return `false`
    /// for the non-participating cat so its `InCatBed` / `CornerShoo` / idle state stays untouched.
    pub fn is_cat_participating(&self, cat_index: usize) -> bool {
        if cat_index >= 2 {
            return false;
        }
        if self.screen_glass.active {
            return self.screen_glass.cat_idx == cat_index;
        }
        if self.spider.active {
            return self.spider.cat_idx == cat_index;
        }
        if self.fish_tug.active {
            return self.fish_tug.left_cat_idx == cat_index
                || self.fish_tug.right_cat_idx == Some(cat_index);
        }
        if self.treat.active {
            return self.treat.participants[cat_index];
        }
        if self.laser.active {
            return self.laser.participants[cat_index];
        }
        if self.yarn.active {
            return self.yarn.participants[cat_index];
        }
        false
    }

    /// Immediately cancels the active toy or stunt without emitting a fish refund
    /// (used when a delayed first-lick balance check rejects insufficient fish).
    pub fn cancel_active(&mut self) {
        let mut discard = Vec::new();
        self.treat.cancel(false, &mut discard);
        self.laser.stop(false, &mut discard);
        self.yarn.stop(true);
        self.fish_tug.cancel();
        self.screen_glass.cancel();
        let _ = self.spider.cancel(true, 0.78);
    }

    /// Cleanly cancels every active toy and stunt (`Esc` or fullscreen hide).
    /// Automatically emits `ToyEvent::FishDelta(+2)` if an uneaten treat stick is cancelled.
    pub fn cancel_all(&mut self, events: &mut Vec<ToyEvent>) {
        self.treat.cancel(true, events);
        self.laser.stop(false, events);
        self.yarn.stop(true);
        self.fish_tug.cancel();
        self.screen_glass.cancel();
        let _ = self.spider.cancel(true, 0.78);
    }

    fn cancel_others_except(&mut self, keep: ActiveToyKind, keep_spider: bool, events: &mut Vec<ToyEvent>) {
        if keep != ActiveToyKind::TreatStick && self.treat.is_visible() {
            self.treat.cancel(true, events);
        }
        if keep != ActiveToyKind::LaserPointer && self.laser.active {
            self.laser.stop(false, events);
        }
        if keep != ActiveToyKind::YarnBall && self.yarn.active {
            self.yarn.stop(true);
        }
        if keep != ActiveToyKind::FishTug && self.fish_tug.active {
            self.fish_tug.cancel();
        }
        if keep != ActiveToyKind::ScreenGlass && self.screen_glass.active {
            self.screen_glass.cancel();
        }
        if !keep_spider && self.spider.active {
            let _ = self.spider.cancel(true, 0.78);
        }
    }

    /// Starts feeding a creamy treat stick after verifying `fish_balance >= 2` and at least
    /// one available participant cat. Fish are charged only on the first valid lick.
    pub fn start_treat_stick(
        &mut self,
        fish_balance: u32,
        cursor: Vec2,
        work_area: ScreenRect,
        cats: &[ToyCatInput],
        events: &mut Vec<ToyEvent>,
    ) -> bool {
        if fish_balance < TREAT_STICK_COST || !TreatStickState::has_available_cat(cats) {
            return false;
        }
        if self.treat.is_visible() {
            self.treat.cancel(true, events);
        }
        self.cancel_others_except(ActiveToyKind::TreatStick, false, events);
        self.treat.start(fish_balance, cursor, work_area, cats, events)
    }

    /// Starts the red laser pointer (auto-cancels old toy and refunds uneaten treat stick).
    pub fn start_laser_pointer(
        &mut self,
        cursor: Vec2,
        work_area: ScreenRect,
        cats: &[ToyCatInput],
        events: &mut Vec<ToyEvent>,
    ) {
        self.cancel_others_except(ActiveToyKind::LaserPointer, false, events);
        self.laser.start(cursor, work_area, cats);
    }

    /// Stops the red laser pointer with optional `1.4s` bewildered search.
    pub fn stop_laser_pointer(&mut self, trigger_confused: bool, events: &mut Vec<ToyEvent>) {
        self.laser.stop(trigger_confused, events);
    }

    /// Spawns a bouncy physics yarn ball (auto-cancels old toy and refunds uneaten treat stick).
    pub fn start_yarn_ball(
        &mut self,
        spawn_pos: Vec2,
        initial_vel: Vec2,
        work_area: ScreenRect,
        scale: f32,
        events: &mut Vec<ToyEvent>,
    ) {
        self.cancel_others_except(ActiveToyKind::YarnBall, false, events);
        self.yarn.start(spawn_pos, initial_vel, work_area, scale);
    }

    /// Manually starts golden dried fish tug-of-war (bypasses `auto_big_eggs_enabled`).
    pub fn start_fish_tug_manual(
        &mut self,
        work_area: ScreenRect,
        cat_box_rect: Option<ScreenRect>,
        cats: &[ToyCatInput],
        events: &mut Vec<ToyEvent>,
    ) -> bool {
        self.cancel_others_except(ActiveToyKind::FishTug, false, events);
        self.fish_tug.start(work_area, cat_box_rect, cats, true)
    }

    /// Manually starts screen-glass close-up boop (bypasses `auto_big_eggs_enabled`).
    pub fn start_screen_glass_manual(&mut self, cat_idx: usize, events: &mut Vec<ToyEvent>) {
        self.cancel_others_except(ActiveToyKind::ScreenGlass, false, events);
        self.screen_glass.start(cat_idx);
    }

    /// Manually starts spider-cat wall climb & 180-degree air-righting (bypasses `auto_big_eggs_enabled`).
    pub fn start_spider_righting_manual(
        &mut self,
        cat_idx: usize,
        cats: &[ToyCatInput],
        work_area: ScreenRect,
        events: &mut Vec<ToyEvent>,
    ) -> bool {
        let Some(cat) = cats.get(cat_idx.min(1)) else {
            return false;
        };
        self.cancel_others_except(ActiveToyKind::None, true, events);
        self.spider.start(cat_idx, cat, work_area);
        true
    }

    /// Advances all active toys, stunts, micro-weather, and late-night warmth for one frame.
    pub fn step(
        &mut self,
        dt: f32,
        ctx: &ToyStepContext,
        cats: &[ToyCatInput],
        windows: &[WindowTopRect],
    ) -> ToyStepOutput {
        let mut out = ToyStepOutput::default();

        if ctx.paused || ctx.hidden_for_fullscreen {
            self.cancel_all(&mut out.events);
            out.night_warmth = self.night.step(
                dt,
                ctx.local_hour,
                ctx.local_minute,
                true,
                true,
                &mut out.events,
            );
            self.weather.step(
                dt,
                out.night_warmth,
                true,
                true,
                ctx.work_area,
                windows,
                cats,
                &mut out.events,
            );
            out.effective_weather = self.weather.effective_mode();
            out.active_toy = ActiveToyKind::None;
            out.spider_active = false;
            return out;
        }

        // 1. Late-night ambient warmth (`Auto` 22:00..=05:59).
        out.night_warmth = self.night.step(
            dt,
            ctx.local_hour,
            ctx.local_minute,
            false,
            false,
            &mut out.events,
        );

        // 2. Micro-weather particle engine (`Off | Auto | Rain | Snow | Firefly`).
        self.weather.step(
            dt,
            out.night_warmth,
            false,
            false,
            ctx.work_area,
            windows,
            cats,
            &mut out.events,
        );
        out.effective_weather = self.weather.effective_mode();

        // 3. Step active mutually exclusive toy or stunt.
        let move_delta = ctx.cursor.distance(ctx.prev_cursor);
        if self.treat.is_visible() {
            self.treat.step(
                dt,
                ctx.cursor,
                ctx.mouse_speed_smooth,
                ctx.work_area,
                cats,
                &mut out.cat_outputs,
                &mut out.events,
            );
        } else if self.laser.active {
            self.laser.step(
                dt,
                ctx.cursor,
                ctx.work_area,
                cats,
                &mut out.cat_outputs,
                &mut out.events,
            );
        } else if self.yarn.active {
            self.yarn.step(
                dt,
                ctx.cursor,
                ctx.prev_cursor,
                ctx.mouse_speed_smooth,
                windows,
                cats,
                &mut out.cat_outputs,
                &mut out.events,
            );
        } else if self.fish_tug.active {
            self.fish_tug.step(
                dt,
                self.auto_big_eggs_enabled,
                ctx.cat_box_rect,
                cats,
                &mut out.cat_outputs,
                &mut out.events,
            );
        } else if self.screen_glass.active {
            self.screen_glass.step(
                dt,
                self.auto_big_eggs_enabled,
                move_delta,
                ctx.any_input_event,
                ctx.left_mouse_down,
                cats,
                &mut out.cat_outputs,
                &mut out.events,
            );
        } else if self.spider.active {
            self.spider.step(
                dt,
                self.auto_big_eggs_enabled,
                ctx.cursor,
                windows,
                cats,
                &mut out.cat_outputs,
                &mut out.events,
            );
        } else {
            // Tick residual post-laser bewildered search timer if active.
            self.laser.step_confused(dt, &mut out.cat_outputs);

            // Auto-triggered big Easter eggs (strictly gated by `auto_big_eggs_enabled`!).
            if self.auto_big_eggs_enabled {
                self.screen_glass.step(
                    dt,
                    true,
                    move_delta,
                    ctx.any_input_event,
                    ctx.left_mouse_down,
                    cats,
                    &mut out.cat_outputs,
                    &mut out.events,
                );
                if !self.screen_glass.active {
                    self.fish_tug.step(
                        dt,
                        true,
                        ctx.cat_box_rect,
                        cats,
                        &mut out.cat_outputs,
                        &mut out.events,
                    );
                }
                if !self.screen_glass.active && !self.fish_tug.active {
                    self.spider.step(
                        dt,
                        true,
                        ctx.cursor,
                        windows,
                        cats,
                        &mut out.cat_outputs,
                        &mut out.events,
                    );
                }
            }
        }

        // 4. Umbrella flag & ambient firefly gaze for free cats.
        let any_active = self.is_any_exclusive_active();
        for (i, cat) in cats.iter().take(2).enumerate() {
            out.cat_outputs[i].show_umbrella = self.weather.should_show_umbrella(
                out.night_warmth,
                false,
                false,
                cat.is_busy_override || cat.is_exclusive_busy,
                any_active,
            );
            if !any_active
                && out.effective_weather == WeatherMode::Firefly
                && !cat.is_unavailable_for_toy()
                && out.cat_outputs[i].look_target_world.is_none()
            {
                let max_d = 320.0 * clamp_scale(cat.scale);
                if let Some(ff_world) = self.weather.nearest_firefly(cat.pos, max_d) {
                    out.cat_outputs[i].look_target_world = Some(ff_world);
                }
            }
        }

        out.active_toy = self.active_toy();
        out.spider_active = self.spider.active;
        out
    }
}

// ============================================================================
// Unit Tests
// ============================================================================

#[cfg(test)]
mod tests {
    use super::*;

    fn test_area() -> ScreenRect {
        ScreenRect {
            left: 0.0,
            top: 0.0,
            right: 1280.0,
            bottom: 720.0,
        }
    }

    fn test_cats(dual: bool) -> Vec<ToyCatInput> {
        let mut cats = vec![ToyCatInput {
            pos: Vec2::new(400.0, 680.0),
            vel: Vec2::ZERO,
            scale: 1.0,
            visible: true,
            facing_x: 1.0,
            is_idle_or_sit: true,
            is_busy_override: false,
            is_exclusive_busy: false,
            work_area: test_area(),
        }];
        if dual {
            cats.push(ToyCatInput {
                pos: Vec2::new(560.0, 680.0),
                vel: Vec2::ZERO,
                scale: 1.0,
                visible: true,
                facing_x: -1.0,
                is_idle_or_sit: true,
                is_busy_override: false,
                is_exclusive_busy: false,
                work_area: test_area(),
            });
        }
        cats
    }

    #[test]
    fn five_way_mutual_exclusion_and_first_lick_treat_billing() {
        let mut coord = ToyCoordinator::new();
        let cats = test_cats(true);
        let wa = test_area();
        let mut events = Vec::new();

        // Insufficient fish cannot start treat stick.
        assert!(!coord.start_treat_stick(1, Vec2::new(500.0, 500.0), wa, &cats, &mut events));
        assert_eq!(coord.active_toy(), ActiveToyKind::None);
        assert!(events.is_empty());

        // No available participant cat cannot start treat stick.
        let mut all_busy = test_cats(true);
        all_busy[0].is_exclusive_busy = true;
        all_busy[1].is_exclusive_busy = true;
        assert!(!coord.start_treat_stick(5, Vec2::new(500.0, 500.0), wa, &all_busy, &mut events));
        assert_eq!(coord.active_toy(), ActiveToyKind::None);
        assert!(events.is_empty());

        // Start treat stick -> forgives anger ONLY, does NOT charge fish before first lick!
        assert!(coord.start_treat_stick(5, Vec2::new(500.0, 500.0), wa, &cats, &mut events));
        assert_eq!(coord.active_toy(), ActiveToyKind::TreatStick);
        assert!(!coord.treat.charged);
        assert!(!events.iter().any(|e| matches!(e, ToyEvent::FishDelta(_))));
        assert!(events.contains(&ToyEvent::ForgiveAnger { cat_index: 0 }));
        assert!(events.contains(&ToyEvent::ForgiveAnger { cat_index: 1 }));

        // Opening laser pointer cancels uneaten treat stick with ZERO fish delta (no double refund / no charge!).
        events.clear();
        coord.start_laser_pointer(Vec2::new(600.0, 400.0), wa, &cats, &mut events);
        assert_eq!(coord.active_toy(), ActiveToyKind::LaserPointer);
        assert!(!coord.treat.active);
        assert!(events.is_empty());

        // Opening yarn ball cancels laser pointer.
        events.clear();
        coord.start_yarn_ball(Vec2::new(400.0, 300.0), Vec2::ZERO, wa, 1.0, &mut events);
        assert_eq!(coord.active_toy(), ActiveToyKind::YarnBall);
        assert!(!coord.laser.active);

        // Opening fish tug cancels yarn ball.
        events.clear();
        assert!(coord.start_fish_tug_manual(wa, None, &cats, &mut events));
        assert_eq!(coord.active_toy(), ActiveToyKind::FishTug);
        assert!(!coord.yarn.active);

        // Opening screen glass cancels fish tug.
        events.clear();
        coord.start_screen_glass_manual(0, &mut events);
        assert_eq!(coord.active_toy(), ActiveToyKind::ScreenGlass);
        assert!(!coord.fish_tug.active);

        // Opening spider righting cancels screen glass.
        events.clear();
        assert!(coord.start_spider_righting_manual(0, &cats, wa, &mut events));
        assert_eq!(coord.active_toy(), ActiveToyKind::None);
        assert!(coord.is_spider_active());
        assert!(!coord.screen_glass.active);

        // Re-open treat stick, place cat right at the puree tip -> charges -2 ONCE on first lick!
        events.clear();
        let cursor = Vec2::new(500.0, 500.0);
        assert!(coord.start_treat_stick(5, cursor, wa, &cats, &mut events));
        assert!(!coord.is_spider_active());
        let tip = coord.treat.tip_pos;
        let expected_origin = coord.treat.win_pos + Vec2::splat(TREAT_CANVAS_SIZE * 0.5);
        assert_eq!(
            tip,
            treat_tip_position(expected_origin, TREAT_DEFAULT_ROT_DEG.to_radians(), 1.0, 1.0)
        );
        let mut near_cats = test_cats(false);
        near_cats[0].pos = tip + Vec2::new(-20.0, 16.0);
        let ctx = ToyStepContext {
            cursor,
            prev_cursor: cursor,
            mouse_speed_smooth: 0.0,
            work_area: wa,
            ..Default::default()
        };
        let out1 = coord.step(0.05, &ctx, &near_cats, &[]);
        assert!(coord.treat.started_eating);
        assert!(coord.treat.charged);
        assert_eq!(
            out1.events.iter().filter(|e| **e == ToyEvent::FishDelta(-2)).count(),
            1,
            "first valid lick must emit FishDelta(-2) exactly once"
        );
        // Subsequent licks never charge again!
        let out2 = coord.step(0.05, &ctx, &near_cats, &[]);
        assert!(!out2.events.iter().any(|e| matches!(e, ToyEvent::FishDelta(_))));

        // Cancelling after eating started emits NO refund and NO duplicate charge!
        events.clear();
        coord.cancel_all(&mut events);
        assert_eq!(coord.active_toy(), ActiveToyKind::None);
        assert!(!events.iter().any(|e| matches!(e, ToyEvent::FishDelta(_))));
    }

    #[test]
    fn laser_offsets_spacing_trail_and_confused_duration() {
        let mut laser = LaserPointerState::default();
        let wa = test_area();
        let cats = test_cats(true);
        let cursor = Vec2::new(500.0, 400.0);
        laser.start(cursor, wa, &cats);

        assert_eq!(laser.dot_pos, Vec2::new(516.0, 416.0));
        assert_eq!(laser.trail_count, 1);

        let min_b = Vec2::new(44.0, 44.0);
        let max_b = Vec2::new(1236.0, 684.0);

        // Single-cat hunting safe distance: 64 * scale.
        let single_slot = laser.compute_hunting_slot(0, false, Vec2::new(300.0, 416.0), 1.0, min_b, max_b);
        assert!((single_slot.x - (516.0 - 64.0)).abs() < 1.0);

        // Dual-cat hunting spacing: +-68 * scale and +26 * scale Y offset.
        let left_slot = laser.compute_hunting_slot(0, true, cats[0].pos, 1.0, min_b, max_b);
        let right_slot = laser.compute_hunting_slot(1, true, cats[1].pos, 1.0, min_b, max_b);
        assert!((left_slot.x - (516.0 - 68.0)).abs() < 0.01);
        assert!((right_slot.x - (516.0 + 68.0)).abs() < 0.01);
        assert!((left_slot.y - (416.0 + 26.0)).abs() < 0.01);
        assert!((right_slot.y - (416.0 + 26.0)).abs() < 0.01);

        // Push more than 4 moves -> trail remains strictly capped at 4.
        let mut outputs = [ToyCatOutput::default(); 2];
        let mut events = Vec::new();
        for step in 1..=6 {
            let next_cur = Vec2::new(500.0 + (step as f32) * 20.0, 400.0);
            laser.step(0.016, next_cur, wa, &cats, &mut outputs, &mut events);
        }
        assert_eq!(laser.trail_count, LASER_MAX_TRAIL);

        // Stopping triggers 1.4s confused search, LaserHunt egg, and world-space gaze sweep.
        laser.stop(true, &mut events);
        assert!(!laser.active);
        assert!((laser.confused_timer[0] - 1.4).abs() < 0.001);
        assert!((laser.confused_timer[1] - 1.4).abs() < 0.001);
        assert!(events.contains(&ToyEvent::EggDiscovered(EggId::LaserHunt)));

        let mut confused_out = [ToyCatOutput::default(); 2];
        laser.step_confused(0.25, &mut confused_out);
        let look_w = confused_out[0]
            .look_target_world
            .expect("confused laser search must emit world-space gaze target");
        assert!(look_w.x > 100.0 && look_w.y > 100.0, "expected world coords, got {look_w:?}");
    }

    #[test]
    fn yarn_ball_window_bounce_and_cat_kick() {
        let mut yarn = YarnBallState::default();
        let wa = test_area();
        let window = WindowTopRect {
            hwnd: 77,
            left: 200.0,
            top: 400.0,
            right: 700.0,
            bottom: 600.0,
        };
        let r = YarnBallState::ball_radius(1.0);
        // Drop ball right above floating window top edge.
        yarn.start(Vec2::new(400.0, 400.0 - r - 2.0), Vec2::new(0.0, 260.0), wa, 1.0);
        let mut outputs = [ToyCatOutput::default(); 2];
        let mut events = Vec::new();
        yarn.step(0.04, Vec2::ZERO, Vec2::ZERO, 0.0, &[window], &[], &mut outputs, &mut events);
        // Should bounce upward cleanly off window top edge.
        assert!(yarn.vel.y < 0.0);
        assert!(yarn.pos.y <= window.top - r + 0.01);

        // Cat right next to ball kicks it with instant_action = PawSwat (not queued to Brain!).
        let mut cats = test_cats(false);
        cats[0].pos = yarn.pos + Vec2::new(-18.0, 6.0);
        yarn.bat_cooldown[0] = 0.0;
        events.clear();
        yarn.step(0.016, Vec2::ZERO, Vec2::ZERO, 0.0, &[], &cats, &mut outputs, &mut events);
        assert!(yarn.bat_cooldown[0] > 0.40);
        assert!(yarn.vel.x.abs() >= 380.0);
        assert_eq!(outputs[0].instant_action, Some(CatAction::PawSwat));
        assert!(!events.iter().any(|e| matches!(e, ToyEvent::CatActionOverride { .. })));
        assert!(events.contains(&ToyEvent::EggDiscovered(EggId::YarnBallSoccer)));
    }

    #[test]
    fn dual_fish_tug_snaps_at_2_1_seconds() {
        let mut tug = FishTugState::default();
        let wa = test_area();
        let mut cats = test_cats(true);
        assert!(tug.start(wa, None, &cats, true));
        // Skip straight to TugOrHold with cats facing each other.
        tug.phase = FishTugPhase::TugOrHold;
        tug.timer = 0.0;
        tug.tug_anchor_x = 640.0;
        cats[0].pos = Vec2::new(594.0, tug.floor_y - 2.0);
        cats[1].pos = Vec2::new(686.0, tug.floor_y - 2.0);

        let mut outputs = [ToyCatOutput::default(); 2];
        let mut events = Vec::new();
        // Just before 2.1s -> still tugging (step in 0.05s frames matching dt clamp).
        for _ in 0..40 {
            tug.step(0.05, false, None, &cats, &mut outputs, &mut events);
        }
        assert_eq!(tug.phase, FishTugPhase::TugOrHold);
        assert!(tug.show_spark);
        // Crossing 2.1s -> snaps into split halves!
        for _ in 0..3 {
            tug.step(0.05, false, None, &cats, &mut outputs, &mut events);
        }
        assert_eq!(tug.phase, FishTugPhase::SnapSlide);
        assert!(tug.split_visible);
        assert!(tug.crumbs.iter().any(|c| c.alive));
    }

    #[test]
    fn auto_big_eggs_gate_blocks_auto_but_allows_manual() {
        let mut coord = ToyCoordinator::new();
        assert!(!coord.auto_big_eggs_enabled);

        // Zero out all random cooldowns and keep mouse idle for a long time.
        coord.screen_glass.cooldown = 0.0;
        coord.screen_glass.idle_sec = 10.0;
        coord.fish_tug.cooldown = 0.0;
        coord.spider.cooldown = 0.0;

        let cats = test_cats(true);
        let ctx = ToyStepContext {
            cursor: Vec2::new(100.0, 100.0),
            prev_cursor: Vec2::new(100.0, 100.0),
            work_area: test_area(),
            local_hour: 14,
            ..Default::default()
        };

        let out = coord.step(0.1, &ctx, &cats, &[]);
        assert_eq!(out.active_toy, ActiveToyKind::None);
        assert!(!out.spider_active);

        // Manual triggers still succeed regardless of auto_big_eggs_enabled == false.
        let mut events = Vec::new();
        coord.start_screen_glass_manual(0, &mut events);
        assert_eq!(coord.active_toy(), ActiveToyKind::ScreenGlass);
        coord.screen_glass.cancel();

        assert!(coord.start_fish_tug_manual(test_area(), None, &cats, &mut events));
        assert_eq!(coord.active_toy(), ActiveToyKind::FishTug);
        coord.fish_tug.cancel();

        assert!(coord.start_spider_righting_manual(0, &cats, test_area(), &mut events));
        assert!(coord.is_spider_active());
    }

    #[test]
    fn night_warmth_schedule_and_weather_auto_firefly() {
        let mut night = NightWarmthController::default();
        assert!(night.is_target_on(22, 0));
        assert!(night.is_target_on(5, 59));
        assert!(!night.is_target_on(6, 0));
        assert!(!night.is_target_on(21, 59));

        let mut events = Vec::new();
        for _ in 0..40 {
            night.step(0.1, 23, 0, false, false, &mut events);
        }
        assert!((night.night_warmth - 1.0).abs() < 0.001);
        assert!(events.contains(&ToyEvent::EggDiscovered(EggId::MidnightCompanion)));

        let mut weather = MicroWeatherEngine::default();
        weather.set_mode(WeatherMode::Auto);
        assert_eq!(weather.resolve_effective_mode(0.5), WeatherMode::Off);
        assert_eq!(weather.resolve_effective_mode(0.9), WeatherMode::Firefly);

        // Multi-monitor shift with identical dimensions updates world origin for nearest_firefly!
        let mon1 = ScreenRect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };
        let mon2 = ScreenRect { left: 1920.0, top: 0.0, right: 3840.0, bottom: 1080.0 };
        let mut ev = Vec::new();
        weather.step(0.05, 1.0, false, false, mon1, &[], &[], &mut ev);
        weather.step(0.05, 1.0, false, false, mon2, &[], &[], &mut ev);
        assert_eq!(weather.work_area(), mon2);
        let probe = Vec2::new(1920.0 + weather.fireflies[0].pos.x, weather.fireflies[0].pos.y);
        let found = weather.nearest_firefly(probe, 50.0).expect("firefly on monitor 2");
        assert!(found.x >= 1920.0, "expected firefly in monitor 2 world space, got {found:?}");
    }

    #[test]
    fn spider_landing_aligns_foot_to_floor_and_marks_landed_cleanly() {
        let wa = test_area();
        let cats = test_cats(false);
        let mut spider = SpiderRightingState::default();
        spider.start(0, &cats[0], wa);
        spider.phase = SpiderPhase::AirRightingFall;
        spider.cat_pos = Vec2::new(300.0, 400.0);
        spider.fall_vy = 0.0;
        let mut outputs = [ToyCatOutput::default(); 2];
        let mut events = Vec::new();
        for _ in 0..80 {
            outputs = [ToyCatOutput::default(); 2];
            spider.step(0.02, false, Vec2::ZERO, &[], &cats, &mut outputs, &mut events);
            if spider.phase == SpiderPhase::Recover {
                break;
            }
        }
        assert_eq!(spider.phase, SpiderPhase::Recover);
        assert!(spider.landed_cleanly);
        assert!(outputs[0].landed_cleanly);
        assert!(
            (spider.cat_pos.y + 32.0 - wa.bottom).abs() < 0.01,
            "foot_y must equal wa.bottom: pos.y={}, wa.bottom={}",
            spider.cat_pos.y,
            wa.bottom
        );
    }

    #[test]
    fn auto_big_eggs_never_hijack_exclusive_busy_cats() {
        let mut coord = ToyCoordinator::new();
        coord.auto_big_eggs_enabled = true;
        coord.screen_glass.cooldown = 0.0;
        coord.screen_glass.idle_sec = 10.0;
        coord.fish_tug.cooldown = 0.0;
        coord.spider.cooldown = 0.0;

        let mut cats = test_cats(true);
        cats[0].is_exclusive_busy = true;
        cats[1].is_exclusive_busy = true;
        let ctx = ToyStepContext {
            cursor: Vec2::new(100.0, 100.0),
            prev_cursor: Vec2::new(100.0, 100.0),
            work_area: test_area(),
            local_hour: 14,
            ..Default::default()
        };
        let out = coord.step(0.1, &ctx, &cats, &[]);
        assert_eq!(out.active_toy, ActiveToyKind::None);
        assert!(!out.spider_active);
    }

    #[test]
    fn is_cat_participating_isolates_single_cat_glass_and_spider_stunts() {
        let mut coord = ToyCoordinator::new();
        let mut cats = test_cats(true);
        // Cat 1 is quietly in cat bed (unavailable), Cat 0 is free & idle.
        cats[1].is_busy_override = true;
        cats[1].is_exclusive_busy = true;

        let mut events = Vec::new();
        coord.start_screen_glass_manual(0, &mut events);
        assert!(coord.is_any_exclusive_active());
        assert!(coord.is_cat_participating(0));
        assert!(
            !coord.is_cat_participating(1),
            "ScreenGlass on cat 0 must NOT mark cat 1 as participating"
        );

        coord.cancel_active();
        assert!(!coord.is_any_exclusive_active());
        assert!(!coord.is_cat_participating(0));
        assert!(!coord.is_cat_participating(1));

        assert!(coord.start_spider_righting_manual(0, &cats, test_area(), &mut events));
        assert!(coord.is_any_exclusive_active());
        assert!(coord.is_cat_participating(0));
        assert!(
            !coord.is_cat_participating(1),
            "SpiderRighting on cat 0 must NOT mark cat 1 as participating"
        );
    }
}
