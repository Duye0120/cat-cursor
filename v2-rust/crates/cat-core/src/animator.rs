//! Runtime cat locomotion, safe anti-occlusion cursor tracking, pendulum carry physics,
//! gravity free-fall with continuous sweep landing, and randomized micro-life rhythms.

use core::f32::consts::{PI, TAU};

use glam::{Vec2, Vec3};

use crate::personality::CatPersonality;
use crate::pose::{evaluate_rig, sample_action_pose_ext, AudioVibeInput, CatAction, PoseParams};
use crate::rig::{CatRig3D, TailPhysics};
use crate::skin::{CatAccessory, CatSkin};

/// Work area bounds in virtual screen pixels.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct ScreenRect {
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

impl ScreenRect {
    pub fn clamp_point(&self, p: Vec2, margin: f32) -> Vec2 {
        Vec2::new(
            p.x.clamp(self.left + margin, (self.right - margin).max(self.left + margin)),
            p.y.clamp(self.top + margin, (self.bottom - margin).max(self.top + margin)),
        )
    }
}

/// Minimum floating window width eligible for cat landing/perching (px).
pub const LANDING_WIN_MIN_WIDTH: f32 = 220.0;
/// Minimum floating window height eligible for cat landing/perching (px).
pub const LANDING_WIN_MIN_HEIGHT: f32 = 120.0;
/// Top-edge clearance from work-area top below which maximized/top-pinned windows are skipped (px).
pub const LANDING_WIN_TOP_MARGIN: f32 = 22.0;

/// Top-to-bottom Z-ordered visible desktop window rect used for continuous sweep landing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct WindowTopRect {
    pub hwnd: isize,
    pub left: f32,
    pub top: f32,
    pub right: f32,
    pub bottom: f32,
}

/// Exact floating window top-bar hit returned by continuous gravity sweep landing.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct LandingHit {
    pub hwnd: isize,
    pub x: f32,
    pub top_y: f32,
}

/// High-level motion command sent from `cat-brain` to `cat-core`.
#[derive(Debug, Clone, Copy)]
pub struct MotionCommand {
    pub desired_action: CatAction,
    pub follow_target: Option<Vec2>,
    /// True when the cat is actively previewing a manual action from the tray.
    pub manual_preview: bool,
    pub audio_vibe: AudioVibeInput,
    /// Typing hand (`0=left, 1=right, 2=both stamp, 3=backspace scratch`) or social tap role.
    pub typing_hand: u8,
    /// Soft horizontal separation push vector (px/s) from dual-cat coordinator.
    pub separation_push: Vec2,
    /// Gaze override toward a carried partner cat or world-space target.
    pub look_override: Option<Vec2>,
    /// Optional safe target anchor when sliding out of an IME/caret exclusion box.
    pub ime_avoid_target: Option<Vec2>,
    /// Target mouth_fish amount (`0.0..=1.0`), smoothly interpolated onto the rig.
    pub target_mouth_fish: f32,
    /// FollowMode speed multiplier (defaults to `1.0`).
    pub follow_speed_mult: f32,
    /// FollowMode acceleration multiplier (defaults to `1.0`).
    pub follow_accel_mult: f32,
    /// FollowMode anti-occlusion safe-distance multiplier (defaults to `1.0`).
    pub follow_safe_dist_mult: f32,
    /// Optional explicit gait phase advance (radians) for externally-driven positions
    /// (autonomous roam, fish tug-of-war, spider wall climb) so limbs step without sliding.
    pub walk_phase_override_delta: Option<f32>,
}

impl Default for MotionCommand {
    fn default() -> Self {
        Self {
            desired_action: CatAction::IdleSit,
            follow_target: None,
            manual_preview: false,
            audio_vibe: AudioVibeInput::default(),
            typing_hand: 0,
            separation_push: Vec2::ZERO,
            look_override: None,
            ime_avoid_target: None,
            target_mouth_fish: 0.0,
            follow_speed_mult: 1.0,
            follow_accel_mult: 1.0,
            follow_safe_dist_mult: 1.0,
            walk_phase_override_delta: None,
        }
    }
}

/// Deterministic tiny PRNG (xorshift32) so cat-core stays zero-dependency.
struct TinyRng(u32);

impl TinyRng {
    fn new(seed: u32) -> Self {
        Self(seed.max(0x9E37_79B9))
    }
    fn next_f32(&mut self) -> f32 {
        let mut x = self.0;
        x ^= x << 13;
        x ^= x >> 17;
        x ^= x << 5;
        self.0 = x;
        (x as f32) / (u32::MAX as f32)
    }
    fn range(&mut self, lo: f32, hi: f32) -> f32 {
        lo + (hi - lo) * self.next_f32()
    }
}

fn sweep_landing_classified(
    x: f32,
    prev_y: f32,
    next_y: f32,
    floor_y: f32,
    work_area_top: f32,
    windows_top_to_bottom: &[WindowTopRect],
) -> Option<(LandingHit, bool)> {
    if next_y < prev_y {
        return None;
    }
    let mut best_win: Option<LandingHit> = None;

    // 1. Check floating window top edges in top-to-bottom Z order with strict filtering:
    //    ignore tiny popups (width < 220 or height < 120), top-pinned bars (top < wa_top + 22),
    //    and any spot occluded by a higher-Z window.
    for (idx, w) in windows_top_to_bottom.iter().enumerate() {
        let win_w = w.right - w.left;
        let win_h = w.bottom - w.top;
        if win_w < LANDING_WIN_MIN_WIDTH
            || win_h < LANDING_WIN_MIN_HEIGHT
            || w.top < work_area_top + LANDING_WIN_TOP_MARGIN
        {
            continue;
        }
        if x < w.left + 20.0 || x > w.right - 20.0 {
            continue;
        }
        if w.top > floor_y + 2.0 {
            continue;
        }
        // Only land on visible top edges crossed during [prev_y, next_y]
        if w.top >= prev_y - 2.0 && w.top <= next_y + 2.0 {
            // Verify this edge spot is not occluded by any higher-Z window (regardless of size)
            let occluded = windows_top_to_bottom[..idx].iter().any(|above| {
                x >= above.left && x <= above.right && w.top >= above.top && w.top <= above.bottom
            });
            if !occluded {
                let candidate = LandingHit {
                    hwnd: w.hwnd,
                    x,
                    top_y: w.top,
                };
                best_win = Some(match best_win {
                    Some(prev) if prev.top_y <= candidate.top_y => prev,
                    _ => candidate,
                });
            }
        }
    }

    if let Some(hit) = best_win {
        if hit.top_y <= floor_y {
            return Some((hit, true));
        }
    }

    // 2. Fall back to the monitor work area bottom floor (`hwnd = 0`).
    if next_y >= floor_y {
        return Some((
            LandingHit {
                hwnd: 0,
                x,
                top_y: floor_y,
            },
            false,
        ));
    }
    None
}

/// Pure geometric continuous sweep landing against Z-ordered visible window top bars
/// (strictly filtering `< 220px` wide, `< 120px` tall, `< work_area_top + 22px` top-pinned,
/// and higher-Z occluded bars) or monitor floor (`hwnd = 0`).
pub fn sweep_landing_hit(
    x: f32,
    prev_y: f32,
    next_y: f32,
    floor_y: f32,
    work_area_top: f32,
    windows_top_to_bottom: &[WindowTopRect],
) -> Option<LandingHit> {
    sweep_landing_classified(x, prev_y, next_y, floor_y, work_area_top, windows_top_to_bottom)
        .map(|(hit, _)| hit)
}

/// Legacy wrapper returning only the landing Y coordinate (`work_area_top = 0.0`).
pub fn sweep_landing_y(
    x: f32,
    prev_y: f32,
    next_y: f32,
    floor_y: f32,
    windows_top_to_bottom: &[WindowTopRect],
) -> Option<f32> {
    sweep_landing_hit(x, prev_y, next_y, floor_y, 0.0, windows_top_to_bottom).map(|h| h.top_y)
}

/// Pure helper applying Stage B visual FX (liquid mochi puddle melt + attached ears,
/// jelly duang rebound, night desk-lamp warmth, and spatial portal) to any `CatRig3D`.
pub fn apply_rig_fx(
    rig: &mut CatRig3D,
    liquid_melt: f32,
    night_warmth: f32,
    portal_open: f32,
    cat_sink: f32,
) {
    let sq = liquid_melt.clamp(0.0, 1.0);
    rig.liquid_melt = sq;
    rig.night_warmth = night_warmth.clamp(0.0, 1.0);
    rig.portal_open = portal_open.clamp(0.0, 1.15);
    rig.cat_sink = cat_sink.max(0.0);
    if sq > 0.01 {
        // 1:1 v1.0 CatRig3D.cs:1563-1580 liquid mochi puddle flatten (moving ears & limbs WITH head/body!)
        for s in &mut rig.spine {
            s.y += (7.8 - s.y) * sq;
        }
        let old_head = rig.head_pos;
        rig.head_pos.y += (15.5 - rig.head_pos.y) * sq;
        rig.head_pos += rig.head_fwd * (3.2 * sq);
        let head_delta = rig.head_pos - old_head;
        rig.head_squash = rig.head_squash.max(sq * 0.42);
        rig.eye_open = rig.eye_open.min(1.0 - sq * 0.20);

        let ear_drop = -rig.head_up * (sq * 2.8);
        rig.ear_l.base += head_delta;
        rig.ear_l.mid += head_delta + rig.head_right * (sq * 1.8) + ear_drop * 0.5;
        rig.ear_l.tip += head_delta + rig.head_right * (sq * 4.2) + ear_drop;
        rig.ear_r.base += head_delta;
        rig.ear_r.mid += head_delta - rig.head_right * (sq * 1.8) + ear_drop * 0.5;
        rig.ear_r.tip += head_delta - rig.head_right * (sq * 4.2) + ear_drop;

        // Flatten limb roots/mid joints smoothly with body puddle
        for limb in [&mut rig.leg_fl, &mut rig.leg_fr, &mut rig.leg_bl, &mut rig.leg_br] {
            limb.root.y += (8.2 - limb.root.y) * sq;
            limb.mid.y += (6.2 - limb.mid.y) * sq;
            limb.foot.y += (4.0 - limb.foot.y) * sq;
        }
        rig.bound_center = (rig.spine[0] + rig.head_pos) * 0.5 + Vec3::new(0.0, 2.0, 0.0);
        rig.bound_radius = rig.bound_radius.max(76.0 + sq * 16.0);
    } else if liquid_melt < -0.005 {
        // 1:1 v1.0 jelly duang overshoot rebound (moving ears WITH head!)
        let bounce = (-liquid_melt).clamp(0.0, 0.22);
        let head_lift = Vec3::new(0.0, bounce * 8.0, 0.0);
        rig.head_pos += head_lift;
        rig.ear_l.base += head_lift;
        rig.ear_l.mid += head_lift;
        rig.ear_l.tip += head_lift;
        rig.ear_r.base += head_lift;
        rig.ear_r.mid += head_lift;
        rig.ear_r.tip += head_lift;
        rig.spine[4].y += bounce * 5.0;
    }
}

/// Exact common period for `1.0x` (Walk/Trot) and `1.12x` (Gallop):
/// `25 * 1.0 = 25` integer turns, `25 * 1.12 = 28` integer turns -> ZERO wrap jump!
pub const WALK_PHASE_WRAP: f32 = 25.0 * TAU;

const ACTION_FADE_SECS: f32 = 0.12;

/// Compute zero-foot-slide gait phase increment matched to real displacement, scale,
/// active stride half-span, and 58% stance duty cycle (`0.58 * TAU` rad over `2 * stride * scale * 0.95` px).
fn grounded_walk_dphase(step_dist: f32, spd_now: f32, scale: f32, dt: f32) -> f64 {
    let eff_scale = (scale.max(0.5) * 0.95) as f64;
    let sp = ((spd_now - 25.0) / 340.0).clamp(0.0, 1.0) as f64;
    let (stride_local, phase_mul, max_rate) = if spd_now > 295.0 {
        (8.8_f64, 1.12_f64, 24.0_f64)
    } else if spd_now > 140.0 {
        (5.6 + sp * 2.6, 1.0_f64, 20.0_f64)
    } else {
        (5.6 + sp * 2.6, 1.0_f64, 16.0_f64)
    };
    let stance_rad = 0.58 * (TAU as f64);
    let stance_px = (2.0 * stride_local * eff_scale * phase_mul).max(6.0);
    let dphase = (step_dist.max(0.0) as f64) * (stance_rad / stance_px);
    dphase.min(max_rate * dt as f64)
}

/// True for active in-place performance actions that MUST stay anchored without sliding laterally.
/// Calm idle/rest states (`IdleSit`, `IdleStand`, `LieDown`, `Sleep`, `WindowPeek`, `TiredPant`)
/// still allow gentle IME caret avoidance or overlap separation.
fn is_locked_in_place_performance(action: CatAction) -> bool {
    action.is_in_place_focus()
        && !matches!(
            action,
            CatAction::IdleSit
                | CatAction::IdleStand
                | CatAction::LieDown
                | CatAction::Sleep
                | CatAction::WindowPeek
                | CatAction::TiredPant
        )
}
pub fn integrate_walk_phase(prev_phase: f32, step_dist: f32, scale: f32) -> f32 {
    let stride_k = 0.088 / scale.max(0.5);
    (prev_phase + step_dist.max(0.0) * stride_k).rem_euclid(WALK_PHASE_WRAP)
}

/// Stateful cat animator combining displacement-integrated gait, pendulum carry physics,
/// gravity free-fall with sweep landing, pose blending, 14-segment spring tail,
/// natural blinking, and independent ear twitches.
pub struct CatAnimator {
    pub skin: CatSkin,
    pub accessory: CatAccessory,
    pub personality: CatPersonality,
    pub mouth_fish: f32,
    pub scale: f32,
    pub pos: Vec2,
    pub vel: Vec2,
    pub yaw_rad: f32,
    pub action: CatAction,
    action_time: f32,
    global_time: f32,
    /// Strictly displacement-integrated gait phase (continuous f64 wrapped at 25*TAU).
    pub walk_phase: f32,
    walk_phase_f64: f64,
    pose: PoseParams,
    prev_pose_snapshot: PoseParams,
    action_fade_timer: f32,
    tail_phys: TailPhysics,
    last_rig: CatRig3D,

    // Carry pendulum spring physics
    was_carried: bool,
    prev_carry_x: f32,
    prev_carry_vx: f32,
    pub swing_angle: f32,
    swing_vel: f32,

    // Gravity fall & Q-bounce landing physics
    pub falling: bool,
    fall_start_y: f32,
    fall_target_floor_y: f32,
    last_landing_hit: Option<LandingHit>,
    landing_squash: f32,
    landing_squash_vel: f32,
    /// Previous post-step position used to auto-integrate walk_phase on external position overrides.
    last_step_pos: Vec2,

    // Natural micro-life timers (randomized feline rhythm, never rigid metronomes!)
    rng: TinyRng,
    next_blink_in: f32,
    blink_timer: f32,
    next_twitch_l_in: f32,
    twitch_l_timer: f32,
    next_twitch_r_in: f32,
    twitch_r_timer: f32,
    was_moving: bool,
    peak_move_speed: f32,
    brake_timer: f32,
    brake_is_skid: bool,
}

impl CatAnimator {
    pub fn new(skin: CatSkin, initial_pos: Vec2, scale: f32) -> Self {
        let mut rng = TinyRng::new(0xC47C_0200);
        let pose = PoseParams::sit_base(0.0);
        let mut tail_phys = TailPhysics::default();
        let last_rig = evaluate_rig(skin, &pose, 0.25, 0.0, 0.0, 0.0, 0.0, &mut tail_phys, 0.016);
        let next_blink_in = rng.range(2.4, 5.2);
        let next_twitch_l_in = rng.range(3.5, 9.0);
        let next_twitch_r_in = rng.range(4.2, 10.5);
        Self {
            skin,
            accessory: CatAccessory::None,
            personality: CatPersonality::default_primary(),
            mouth_fish: 0.0,
            scale: scale.clamp(0.5, 3.0),
            pos: initial_pos,
            vel: Vec2::ZERO,
            yaw_rad: 0.25,
            action: CatAction::IdleSit,
            action_time: 0.0,
            global_time: 0.0,
            walk_phase: 0.0,
            walk_phase_f64: 0.0,
            pose,
            prev_pose_snapshot: pose,
            action_fade_timer: 0.0,
            tail_phys,
            last_rig,
            was_carried: false,
            prev_carry_x: initial_pos.x,
            prev_carry_vx: 0.0,
            swing_angle: 0.0,
            swing_vel: 0.0,
            falling: false,
            fall_start_y: initial_pos.y,
            fall_target_floor_y: initial_pos.y,
            last_landing_hit: None,
            landing_squash: 0.0,
            landing_squash_vel: 0.0,
            last_step_pos: initial_pos,
            rng,
            next_blink_in,
            blink_timer: 0.0,
            next_twitch_l_in,
            twitch_l_timer: 0.0,
            next_twitch_r_in,
            twitch_r_timer: 0.0,
            was_moving: false,
            peak_move_speed: 0.0,
            brake_timer: 0.0,
            brake_is_skid: false,
        }
    }

    pub fn set_skin(&mut self, skin: CatSkin) {
        self.skin = skin;
    }

    pub fn set_accessory(&mut self, accessory: CatAccessory) {
        self.accessory = accessory;
    }

    pub fn set_personality(&mut self, personality: CatPersonality) {
        self.personality = personality;
    }

    pub fn set_mouth_fish(&mut self, mouth_fish: f32) {
        self.mouth_fish = mouth_fish.clamp(0.0, 1.0);
    }

    /// Apply Stage B visual FX overrides (liquid mochi melt + jelly duang rebound,
    /// night desk-lamp warmth, and spatial cat portal).
    pub fn apply_fx(&mut self, liquid_melt: f32, night_warmth: f32, portal_open: f32, cat_sink: f32) {
        apply_rig_fx(&mut self.last_rig, liquid_melt, night_warmth, portal_open, cat_sink);
    }

    pub fn set_rain_umbrella(&mut self, rain_umbrella: f32) {
        self.last_rig.rain_umbrella = rain_umbrella.clamp(0.0, 1.0);
    }

    /// Apply Stage B secondary life visual signals (`body_rot_deg` for EdgePeekaboo lean,
    /// `land_squash` impulse, `angry_puff` ear flatten, and `slow_blink_heart` soft squint).
    pub fn apply_life_signals(
        &mut self,
        body_rot_deg: f32,
        land_squash: f32,
        angry_puff: bool,
        slow_blink_heart: bool,
    ) {
        if land_squash > 0.01 {
            self.landing_squash = self.landing_squash.max(land_squash.clamp(0.0, 0.35));
        }
        let rig = &mut self.last_rig;
        if body_rot_deg.abs() > 0.5 {
            // 2D screen-space clockwise degrees map to negated Z-axis rotation in 3D Y-up rig space:
            // - Left edge peek (+82 deg) leans head & ears right (+X) into the screen.
            // - Right edge peek (-82 deg) leans head & ears left (-X) into the screen.
            // - Spider climb (+90 left wall / -90 right wall) presses belly & paws flat to the wall.
            let rad = -body_rot_deg.to_radians();
            let (sr, cr) = rad.sin_cos();
            let pivot = Vec3::new(0.0, 22.0, 0.0);
            let rot_pt = |p: Vec3| -> Vec3 {
                let d = p - pivot;
                pivot + Vec3::new(d.x * cr - d.y * sr, d.x * sr + d.y * cr, d.z)
            };
            let rot_v = |v: Vec3| -> Vec3 { Vec3::new(v.x * cr - v.y * sr, v.x * sr + v.y * cr, v.z) };
            for s in &mut rig.spine {
                *s = rot_pt(*s);
            }
            for t in &mut rig.tail {
                *t = rot_pt(*t);
            }
            rig.head_pos = rot_pt(rig.head_pos);
            rig.head_right = rot_v(rig.head_right);
            rig.head_up = rot_v(rig.head_up);
            rig.head_fwd = rot_v(rig.head_fwd);
            rig.body_right = rot_v(rig.body_right);
            rig.body_up = rot_v(rig.body_up);
            rig.body_fwd = rot_v(rig.body_fwd);
            for ear in [&mut rig.ear_l, &mut rig.ear_r] {
                ear.base = rot_pt(ear.base);
                ear.mid = rot_pt(ear.mid);
                ear.tip = rot_pt(ear.tip);
            }
            for limb in [&mut rig.leg_fl, &mut rig.leg_fr, &mut rig.leg_bl, &mut rig.leg_br] {
                limb.root = rot_pt(limb.root);
                limb.mid = rot_pt(limb.mid);
                limb.foot = rot_pt(limb.foot);
            }
            rig.bound_center = (rig.spine[0] + rig.head_pos) * 0.5 + Vec3::new(0.0, 2.0, 0.0);
        }
        if angry_puff {
            rig.pupil_dilate = rig.pupil_dilate.max(0.90);
            rig.ear_l.fold = rig.ear_l.fold.max(0.65);
            rig.ear_r.fold = rig.ear_r.fold.max(0.65);
        }
        if slow_blink_heart {
            rig.eye_happy = rig.eye_happy.max(0.85);
            rig.eye_open = rig.eye_open.min(0.32);
        }
    }

    /// Fixed Phase 1 P2: widened from (0.6, 1.6) to (0.5, 3.0) for 200%+ HiDPI displays.
    pub fn set_scale(&mut self, scale: f32) {
        self.scale = scale.clamp(0.5, 3.0);
    }

    pub fn rig(&self) -> &CatRig3D {
        &self.last_rig
    }

    /// True if the cat is airborne in free-fall.
    pub fn is_falling(&self) -> bool {
        self.falling
    }

    /// True while a deceleration / skid brake pose is still settling.
    pub fn is_braking(&self) -> bool {
        self.brake_timer > 0.0
    }

    /// Exact floating window top-bar hit from the most recent gravity landing
    /// (`None` if the cat landed on the monitor floor or has not landed on a window).
    pub fn last_landing_hit(&self) -> Option<LandingHit> {
        self.last_landing_hit
    }

    /// Immediately lands the cat at `pos` (e.g. magnetic snap into cat bed, cat-tree upper perch,
    /// or window bar), clearing carry/fall/velocity/pendulum state so release gravity never fires.
    pub fn land_immediately_at(&mut self, pos: Vec2) {
        self.pos = pos;
        self.last_step_pos = pos;
        self.vel = Vec2::ZERO;
        self.was_carried = false;
        self.prev_carry_x = pos.x;
        self.prev_carry_vx = 0.0;
        self.swing_angle = 0.0;
        self.swing_vel = 0.0;
        self.falling = false;
        self.fall_start_y = pos.y;
        self.fall_target_floor_y = pos.y;
        self.last_landing_hit = None;
        self.landing_squash = 0.0;
        self.landing_squash_vel = 0.0;
        self.was_moving = false;
        self.peak_move_speed = 0.0;
        self.brake_timer = 0.0;
        self.brake_is_skid = false;
    }

    /// Triggers a safe gravity free-fall when interrupted while elevated (e.g. spider climb cancel).
    pub fn trigger_fall(&mut self, local_floor_y: f32) {
        if self.pos.y < local_floor_y - 16.0 * self.scale {
            self.falling = true;
            self.vel.y = 0.0;
            self.fall_start_y = self.pos.y;
            self.fall_target_floor_y = local_floor_y;
            self.last_landing_hit = None;
        }
    }

    /// Clear transient physics/motion state (velocity, carry pendulum, free-fall, brake, squash).
    pub fn reset_motion_state(&mut self) {
        self.vel = Vec2::ZERO;
        self.was_carried = false;
        self.prev_carry_x = self.pos.x;
        self.prev_carry_vx = 0.0;
        self.swing_angle = 0.0;
        self.swing_vel = 0.0;
        self.falling = false;
        self.fall_start_y = self.pos.y;
        self.fall_target_floor_y = self.pos.y;
        self.last_landing_hit = None;
        self.landing_squash = 0.0;
        self.landing_squash_vel = 0.0;
        self.last_step_pos = self.pos;
        self.was_moving = false;
        self.peak_move_speed = 0.0;
        self.brake_timer = 0.0;
        self.brake_is_skid = false;
        self.action = CatAction::IdleSit;
        self.action_time = 0.0;
        self.walk_phase = 0.0;
        self.walk_phase_f64 = 0.0;
        self.action_fade_timer = 0.0;
        self.tail_phys.reset();
    }

    /// Restart the given action at `action_time = 0.0` (used for consecutive one-shot typing taps).
    pub fn restart_action(&mut self, action: CatAction) {
        if self.action != action {
            self.prev_pose_snapshot = self.pose;
            self.action_fade_timer = ACTION_FADE_SECS;
            self.action = action;
        }
        self.action_time = 0.0;
    }

    /// Access current evaluated pose parameters (for gait unit tests & diagnostics).
    pub fn current_pose(&self) -> &PoseParams {
        &self.pose
    }

    /// Snap directly to a specific action & elapsed time (used by `--smoke-test` / `--dump-views`).
    pub fn snapshot_action(skin: CatSkin, action: CatAction, action_time: f32, yaw_rad: f32) -> CatRig3D {
        Self::snapshot_action_ext(skin, action, action_time, yaw_rad, CatAccessory::None, 0.0, 0.0)
    }

    /// Extended snapshot helper specifying 3D accessory, mouth fish amount, and locomotion speed.
    pub fn snapshot_action_ext(
        skin: CatSkin,
        action: CatAction,
        action_time: f32,
        yaw_rad: f32,
        accessory: CatAccessory,
        mouth_fish: f32,
        speed_norm: f32,
    ) -> CatRig3D {
        let swing = if action == CatAction::Carried { 0.16 } else { 0.0 };
        let walk_phase = match action {
            CatAction::Gallop => 0.22,
            CatAction::Walk | CatAction::Trot => action_time * 3.2,
            _ => action_time * 3.0,
        };
        let pose = sample_action_pose_ext(
            action,
            action_time,
            action_time,
            walk_phase,
            speed_norm,
            0.0,
            Vec2::ZERO,
            swing,
            0.35,
            AudioVibeInput::default(),
            0,
        );
        let mut tail = TailPhysics::default();
        let mut rig = evaluate_rig(skin, &pose, yaw_rad, action_time, 0.0, 0.0, 0.0, &mut tail, 0.016);
        for _ in 0..8 {
            rig = evaluate_rig(skin, &pose, yaw_rad, action_time, 0.0, 0.0, 0.0, &mut tail, 0.016);
        }
        rig.accessory = accessory;
        rig.mouth_fish = mouth_fish.clamp(0.0, 1.0);
        rig
    }

    /// Advance the cat simulation by `dt` seconds.
    /// `local_floor_y` is the monitor work-area bottom Y where the cat's anchor rests.
    pub fn step(
        &mut self,
        dt: f32,
        cursor: Vec2,
        clamp_area: ScreenRect,
        local_floor_y: f32,
        windows_top_to_bottom: &[WindowTopRect],
        cmd: MotionCommand,
        carried: bool,
    ) -> &CatRig3D {
        let dt = dt.clamp(0.001, 0.05);
        self.global_time += dt;
        let ext_disp = self.pos.distance(self.last_step_pos);
        let mut moved_by_follow = false;

        // 1. Safe anti-occlusion cursor tracking (personality + FollowMode unified!)
        let profile = self.personality.profile();
        let follow_safe_mult = cmd.follow_safe_dist_mult.clamp(0.25, 3.0);
        let follow_speed_mult = cmd.follow_speed_mult.clamp(0.25, 3.0);
        let follow_accel_mult = cmd.follow_accel_mult.clamp(0.25, 4.0);
        let safe_dist = 72.0 * self.scale * profile.chase_dist_mult * follow_safe_mult;
        let stop_deadzone = 16.0 * self.scale * follow_safe_mult.min(1.0);
        let mut target_action = cmd.desired_action;
        let mut bank_roll = 0.0;

        if carried {
            // 2nd-order damped pendulum spring driven by horizontal carry acceleration!
            if !self.was_carried {
                self.was_carried = true;
                self.falling = false;
                self.last_landing_hit = None;
                self.prev_carry_x = self.pos.x;
                self.prev_carry_vx = 0.0;
                self.landing_squash = 0.0;
                self.landing_squash_vel = 0.0;
            }
            let carry_vx = (self.pos.x - self.prev_carry_x) / dt;
            self.prev_carry_x = self.pos.x;
            let carry_ax = ((carry_vx - self.prev_carry_vx) / dt).clamp(-9000.0, 9000.0);
            self.prev_carry_vx = carry_vx;
            self.vel = Vec2::new(carry_vx.clamp(-520.0, 520.0), 0.0);

            let spring_k = 36.0;
            let damping = 5.6;
            let torque = -spring_k * self.swing_angle - damping * self.swing_vel + carry_ax * 0.00055;
            self.swing_vel += torque * dt;
            self.swing_angle = (self.swing_angle + self.swing_vel * dt).clamp(-0.34, 0.34);

            self.was_moving = false;
            self.peak_move_speed = 0.0;
            self.yaw_rad = lerp_angle(self.yaw_rad, 0.14, 1.0 - (-6.0 * dt).exp());
            target_action = CatAction::Carried;
        } else {
            if self.was_carried {
                // Just released from nape carry! Transition into gravity free-fall if elevated!
                self.was_carried = false;
                self.fall_target_floor_y = local_floor_y;
                self.last_landing_hit = None;
                if self.pos.y < local_floor_y - 24.0 * self.scale {
                    self.falling = true;
                    self.fall_start_y = self.pos.y;
                    self.vel.x = self.vel.x.clamp(-360.0, 360.0);
                    self.vel.y = 0.0;
                } else {
                    self.swing_angle = 0.0;
                    self.swing_vel = 0.0;
                }
            }

            if self.falling {
                self.fall_target_floor_y = local_floor_y;
                let gravity = 1950.0 * (0.75 + 0.25 * self.scale);
                self.vel.y = (self.vel.y + gravity * dt).min(1800.0);
                self.vel.x *= (-1.8 * dt).exp();
                let next_x = (self.pos.x + self.vel.x * dt)
                    .clamp(clamp_area.left + 48.0 * self.scale, (clamp_area.right - 48.0 * self.scale).max(clamp_area.left + 48.0 * self.scale));
                let next_y = self.pos.y + self.vel.y * dt;

                // Continuous sweep check using real foot Y (`pos.y + 32 * scale`) against
                // strictly filtered visible unobstructed window top bars & monitor floor!
                let foot_offset = 32.0 * self.scale;
                if let Some((hit, is_window_hit)) = sweep_landing_classified(
                    next_x,
                    self.pos.y + foot_offset,
                    next_y + foot_offset,
                    local_floor_y + foot_offset,
                    clamp_area.top,
                    windows_top_to_bottom,
                ) {
                    let land_y = hit.top_y - foot_offset;
                    let drop_h = (land_y - self.fall_start_y).max(0.0);
                    let impact_norm = (self.vel.y / 1400.0).clamp(0.18, 1.0);
                    let height_norm = (drop_h / (420.0 * self.scale)).clamp(0.12, 1.0);
                    // Q-bounce landing squash proportional to real fall height / impact speed!
                    self.pos = Vec2::new(next_x, land_y);
                    self.vel = Vec2::ZERO;
                    self.falling = false;
                    self.last_landing_hit = if is_window_hit { Some(hit) } else { None };
                    self.swing_angle = 0.0;
                    self.swing_vel = 0.0;
                    self.landing_squash = 0.22 * impact_norm.max(height_norm);
                    self.landing_squash_vel = -0.35;
                    self.brake_timer = 0.22;
                    self.brake_is_skid = false;
                    target_action = CatAction::BrakeCrouch;
                } else {
                    self.pos = Vec2::new(next_x, next_y);
                    self.swing_angle *= (-4.0 * dt).exp();
                    target_action = CatAction::Falling;
                }
            } else {
                // Normal grounded locomotion / idle / signature actions
                self.swing_angle *= (-8.0 * dt).exp();
                self.swing_vel = 0.0;

                let allow_follow = cmd.follow_target.is_some()
                    && !cmd.manual_preview
                    && !cmd.desired_action.is_in_place_focus();

                if allow_follow {
                    let raw_target = cmd.follow_target.unwrap_or(self.pos);
                    let to_cursor = raw_target - self.pos;
                    let dist = to_cursor.length();
                    if dist > safe_dist + stop_deadzone {
                        let dir = to_cursor / dist;
                        let move_dist = dist - safe_dist;
                        let desired_speed = (if move_dist < 80.0 {
                            75.0 + move_dist * 1.75
                        } else {
                            (215.0 + (move_dist - 80.0) * 1.85).min(560.0)
                        } * profile.speed_mult
                            * follow_speed_mult)
                            .min(960.0);
                        let desired_vel = dir * desired_speed;
                        let prev_vel = self.vel;

                        // Detect sharp high-speed direction reversal -> trigger dramatic BrakeSkid!
                        let prev_spd = prev_vel.length();
                        if prev_spd > 280.0 && prev_vel.normalize_or_zero().dot(dir) < -0.35 {
                            self.brake_timer = 0.34;
                            self.brake_is_skid = true;
                        }

                        if self.brake_timer > 0.0 && self.brake_is_skid {
                            // Preserve real physical skid inertia with exponential brake damping!
                            self.brake_timer -= dt;
                            self.vel *= (-5.8 * dt).exp();
                            self.pos = clamp_area.clamp_point(self.pos + self.vel * dt, 58.0 * self.scale);
                            moved_by_follow = true;
                            target_action = CatAction::BrakeSkid;
                        } else {
                            let near_boost = if move_dist < 220.0 * self.scale { 1.22 } else { 1.0 };
                            let accel = 10.5 * profile.accel_mult * follow_accel_mult * near_boost;
                            self.vel = self.vel.lerp(desired_vel, 1.0 - (-accel * dt).exp());
                            let lat = prev_vel.perp_dot(dir);
                            bank_roll = (lat * 0.00095).clamp(-0.24, 0.24);
                            let spd_now = self.vel.length();
                            self.peak_move_speed = self.peak_move_speed.max(spd_now);

                            let next_pos = clamp_area.clamp_point(self.pos + self.vel * dt, 58.0 * self.scale);
                            let step_dist = next_pos.distance(self.pos);
                            self.pos = next_pos;
                            moved_by_follow = true;
                            // Displacement-integrated walk phase scaled by real visual stride & 58% stance duty cycle
                            // (continuous f64 wrapped at 25*TAU -> zero foot slide and zero wrap jump in Gallop!).
                            if step_dist > 0.001 && spd_now > 12.0 {
                                let dphase = grounded_walk_dphase(step_dist, spd_now, self.scale, dt);
                                self.walk_phase_f64 = (self.walk_phase_f64 + dphase) % (WALK_PHASE_WRAP as f64);
                                self.walk_phase = self.walk_phase_f64 as f32;
                            }

                            // 1:1 v1.0 heading: pure atan2(vx, vy) — eliminates crab-walk skew!
                            let desired_yaw = self.vel.x.atan2(self.vel.y);
                            self.yaw_rad = lerp_angle(self.yaw_rad, desired_yaw, 1.0 - (-9.5 * dt).exp());

                            // 1:1 v1.0 gait thresholds: smooth Walk -> Trot -> Gallop (>295 px/s)
                            target_action = if spd_now > 295.0 {
                                CatAction::Gallop
                            } else if spd_now > 140.0 {
                                CatAction::Trot
                            } else {
                                CatAction::Walk
                            };
                            self.was_moving = true;
                        }
                    } else {
                        // Entering stop zone: immediately engage inertia-preserving BrakeSkid / BrakeCrouch
                        // so fast chases overshoot slightly and skid to a low-center halt instead of freezing!
                        if self.was_moving {
                            self.was_moving = false;
                            if self.peak_move_speed > 300.0 || self.vel.length() > 260.0 {
                                self.brake_timer = 0.36;
                                self.brake_is_skid = true;
                            } else {
                                self.brake_timer = 0.22;
                                self.brake_is_skid = false;
                            }
                            self.peak_move_speed = 0.0;
                        }
                        let damp = if self.brake_is_skid { 6.2 } else { 10.5 };
                        self.vel *= (-damp * dt).exp();
                        if self.vel.length_squared() > 9.0 {
                            let candidate = clamp_area.clamp_point(self.pos + self.vel * dt, 58.0 * self.scale);
                            if candidate.distance(raw_target) >= 22.0 * self.scale
                                || candidate.distance(raw_target) >= dist
                            {
                                self.pos = candidate;
                                moved_by_follow = true;
                            }
                        } else if dist < 24.0 * self.scale && dist > 1.0 {
                            let nudge = -to_cursor / dist * 55.0 * dt;
                            self.pos = clamp_area.clamp_point(self.pos + nudge, 58.0 * self.scale);
                        }
                        if self.brake_timer > 0.0 {
                            self.brake_timer -= dt;
                            target_action = if self.brake_is_skid {
                                CatAction::BrakeSkid
                            } else {
                                CatAction::BrakeCrouch
                            };
                        }
                    }
                } else {
                    let allow_coast_skid = !cmd.manual_preview
                        && !cmd.desired_action.is_in_place_focus()
                        && cmd.walk_phase_override_delta.is_none()
                        && ext_disp < 1.0;
                    if allow_coast_skid && self.was_moving {
                        self.was_moving = false;
                        if self.peak_move_speed > 300.0 || self.vel.length() > 260.0 {
                            self.brake_timer = 0.34;
                            self.brake_is_skid = true;
                        }
                        self.peak_move_speed = 0.0;
                    }
                    if allow_coast_skid && self.brake_timer > 0.0 && self.brake_is_skid {
                        self.brake_timer -= dt;
                        self.vel *= (-6.2 * dt).exp();
                        if self.vel.length_squared() > 9.0 {
                            self.pos = clamp_area.clamp_point(self.pos + self.vel * dt, 58.0 * self.scale);
                            moved_by_follow = true;
                        }
                        target_action = CatAction::BrakeSkid;
                    } else {
                        self.vel *= (-10.0 * dt).exp();
                        self.was_moving = false;
                        self.peak_move_speed = 0.0;
                        if !allow_coast_skid {
                            self.brake_timer = 0.0;
                            self.brake_is_skid = false;
                        }
                        // For signature front-facing animations, orient smoothly toward ideal showcase angle
                        let preview_yaw = match target_action {
                            CatAction::BigStretch => 1.08,
                            CatAction::FaceGrooming => 0.28,
                            CatAction::Kneading => 0.32,
                            CatAction::PawSwat | CatAction::Typing | CatAction::Roll | CatAction::Dizzy => 0.18,
                            CatAction::SocialNuzzle | CatAction::SocialPlayTap | CatAction::SocialCuddleSleep => {
                                if let Some(look_pt) = cmd.look_override {
                                    let dx = look_pt.x - self.pos.x;
                                    (dx / 160.0).clamp(-0.62, 0.62)
                                } else {
                                    0.24
                                }
                            }
                            CatAction::PounceCrouch | CatAction::PounceLeap => 0.42,
                            CatAction::SunbeamNap => 0.95,
                            CatAction::AiCodingTap | CatAction::AiDoneHop | CatAction::AiNeedAttention => 0.22,
                            CatAction::MusicVibe | CatAction::SpeechListen | CatAction::AiThinking => 0.16,
                            CatAction::ChinScratch => 0.20,
                            CatAction::IdleSit | CatAction::IdleStand | CatAction::LieDown | CatAction::Sleep | CatAction::WindowPeek | CatAction::PetPurr | CatAction::SlowBlink | CatAction::TiredPant => {
                                if let Some(look_pt) = cmd.look_override {
                                    let dx = look_pt.x - self.pos.x;
                                    (dx / 180.0).clamp(-0.58, 0.58)
                                } else {
                                    0.22
                                }
                            }
                            _ => self.yaw_rad,
                        };
                        self.yaw_rad = lerp_angle(self.yaw_rad, preview_yaw, 1.0 - (-4.2 * dt).exp());
                    }
                }
            }
        }

        // Advance gait phase for externally-driven positions (autonomous roam, fish tug-of-war, spider climb).
        if let Some(dphase) = cmd.walk_phase_override_delta {
            if dphase > 0.0 {
                self.walk_phase_f64 = (self.walk_phase_f64 + dphase as f64) % (WALK_PHASE_WRAP as f64);
                self.walk_phase = self.walk_phase_f64 as f32;
            }
        } else if !moved_by_follow
            && !carried
            && !self.falling
            && ext_disp > 0.05
            && ext_disp < 160.0 * self.scale
            && matches!(
                target_action,
                CatAction::Walk | CatAction::Trot | CatAction::Gallop | CatAction::FlingAngryDash
            )
        {
            let ext_spd = ext_disp / dt;
            let dphase = grounded_walk_dphase(ext_disp, ext_spd, self.scale, dt);
            self.walk_phase_f64 = (self.walk_phase_f64 + dphase) % (WALK_PHASE_WRAP as f64);
            self.walk_phase = self.walk_phase_f64 as f32;
        }

        // Apply gentle dual-cat separation push and IME exclusion avoidance ONLY when grounded,
        // not carried, and not mid-way through an active in-place performance (Single-Focus Rule)!
        if !carried && !self.falling && !is_locked_in_place_performance(target_action) {
            if cmd.separation_push.length_squared() > 0.01 {
                self.pos = clamp_area.clamp_point(
                    self.pos + cmd.separation_push * dt,
                    58.0 * self.scale,
                );
            }
            if let Some(safe_pt) = cmd.ime_avoid_target {
                let delta = safe_pt - self.pos;
                let step = delta * (1.0 - (-6.5 * dt).exp());
                self.pos = clamp_area.clamp_point(self.pos + step, 58.0 * self.scale);
            }
        }

        // Smoothly ease 3D roasted dried fish visibility
        let fish_alpha = 1.0 - (-11.0 * dt).exp();
        self.mouth_fish += (cmd.target_mouth_fish.clamp(0.0, 1.0) - self.mouth_fish) * fish_alpha;
        if self.mouth_fish < 0.005 {
            self.mouth_fish = 0.0;
        }

        // Landing Q-bounce damped spring (1–2 elastic rebounds!)
        if self.landing_squash.abs() > 0.001 || self.landing_squash_vel.abs() > 0.001 {
            let k = 120.0;
            let c = 11.0;
            let acc = -k * self.landing_squash - c * self.landing_squash_vel;
            self.landing_squash_vel += acc * dt;
            self.landing_squash += self.landing_squash_vel * dt;
        } else {
            self.landing_squash = 0.0;
            self.landing_squash_vel = 0.0;
        }

        // Switch action cleanly: keep Walk<->Trot seamless without resetting cross-fade;
        // normalize root_roll when exiting Roll so 2*PI never unwinds backward into a reverse spin!
        if target_action != self.action {
            let seamless_gait = matches!(
                (self.action, target_action),
                (CatAction::Walk, CatAction::Trot) | (CatAction::Trot, CatAction::Walk)
            );
            if self.action == CatAction::Roll {
                self.pose.root_roll = wrap_angle_pi(self.pose.root_roll);
            }
            if !seamless_gait {
                self.prev_pose_snapshot = self.pose;
                self.action_fade_timer = ACTION_FADE_SECS;
            }
            self.action = target_action;
            if !seamless_gait {
                self.action_time = 0.0;
            } else {
                self.action_time += dt;
            }
        } else {
            self.action_time += dt;
        }
        if self.action_fade_timer > 0.0 {
            self.action_fade_timer = (self.action_fade_timer - dt).max(0.0);
        }

        // 2. Eye look-at tracking toward carried partner (priority) or cursor (locked in MusicVibe)
        let look_target = cmd.look_override.unwrap_or(cursor);
        let d_cur = look_target - self.pos;
        let look = if self.action == CatAction::MusicVibe {
            Vec2::ZERO
        } else {
            Vec2::new(
                (d_cur.x / 260.0).clamp(-1.0, 1.0),
                (-d_cur.y / 220.0).clamp(-0.8, 0.8),
            )
        };

        // 3. Natural randomized blink & independent ear-twitch micro-actions
        let blink_override = if matches!(
            self.action,
            CatAction::MusicVibe | CatAction::ChinScratch | CatAction::SunbeamNap
        ) {
            0.0
        } else {
            self.update_blink(dt)
        };
        let ear_l = self.update_ear_twitch(dt, true);
        let ear_r = self.update_ear_twitch(dt, false);

        // 4. Sample target pose: decouple cross-action fade from cyclic locomotion!
        // v1.0 moveSpeedNorm = clamp((spd - 25) / 340, 0, 1)
        let eff_speed = if !moved_by_follow && ext_disp > 0.05 && ext_disp < 160.0 * self.scale {
            self.vel.length().max(ext_disp / dt)
        } else {
            self.vel.length()
        };
        let speed_norm = ((eff_speed - 25.0) / 340.0).clamp(0.0, 1.0);
        let air_h = if self.falling {
            ((self.fall_target_floor_y - self.pos.y) / (420.0 * self.scale)).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let mut desired_pose = sample_action_pose_ext(
            self.action,
            self.action_time,
            self.global_time,
            self.walk_phase,
            speed_norm,
            bank_roll,
            look,
            self.swing_angle,
            air_h,
            cmd.audio_vibe,
            cmd.typing_hand,
        );
        // Apply continuous Q-bounce landing squash!
        desired_pose.squash = (desired_pose.squash - self.landing_squash).clamp(0.72, 1.28);

        let is_cyclic_gait = matches!(
            self.action,
            CatAction::Walk | CatAction::Trot | CatAction::Gallop | CatAction::FlingAngryDash
        );
        if is_cyclic_gait || self.action == CatAction::Typing || self.action == CatAction::Roll {
            if self.action_fade_timer > 0.0 {
                let u = (1.0 - self.action_fade_timer / ACTION_FADE_SECS).clamp(0.0, 1.0);
                let s = u * u * (3.0 - 2.0 * u);
                self.pose = self.prev_pose_snapshot.lerp(&desired_pose, s);
            } else {
                // Direct zero-attenuation cyclic gait / crisp one-shot typing / exact 360 roll!
                self.pose = desired_pose;
            }
        } else {
            let blend_rate = match self.action {
                CatAction::PounceCrouch => 18.0,
                CatAction::Carried | CatAction::Falling | CatAction::Roll | CatAction::MusicVibe => 16.0,
                CatAction::BrakeSkid | CatAction::PounceLeap | CatAction::PawSwat | CatAction::AiDoneHop | CatAction::AiNeedAttention => 15.0,
                CatAction::FaceGrooming | CatAction::AiCodingTap | CatAction::Dizzy => 14.0,
                CatAction::Kneading | CatAction::SocialPlayTap => 12.0,
                CatAction::BigStretch | CatAction::SocialNuzzle | CatAction::SocialCuddleSleep | CatAction::LieDown | CatAction::Sleep | CatAction::WindowPeek => 8.5,
                CatAction::SunbeamNap => 6.8,
                _ => 7.5,
            };
            let alpha = 1.0 - (-blend_rate * dt).exp();
            self.pose = self.pose.lerp(&desired_pose, alpha);
        }

        // 5. Evaluate full 3D rig (7-segment spine + 14-segment spring tail + IK + accessories)
        self.last_rig = evaluate_rig(
            self.skin,
            &self.pose,
            self.yaw_rad,
            self.global_time,
            ear_l,
            ear_r,
            blink_override,
            &mut self.tail_phys,
            dt,
        );
        self.last_rig.accessory = self.accessory;
        self.last_rig.mouth_fish = self.mouth_fish;
        self.last_step_pos = self.pos;
        &self.last_rig
    }

    fn update_blink(&mut self, dt: f32) -> f32 {
        if self.blink_timer > 0.0 {
            self.blink_timer = (self.blink_timer - dt).max(0.0);
            let u = 1.0 - self.blink_timer / 0.16;
            return (u * PI).sin();
        }
        self.next_blink_in -= dt;
        if self.next_blink_in <= 0.0 {
            self.blink_timer = 0.16;
            self.next_blink_in = self.rng.range(2.6, 6.2);
        }
        0.0
    }

    fn update_ear_twitch(&mut self, dt: f32, left: bool) -> f32 {
        let (next_in, timer) = if left {
            (&mut self.next_twitch_l_in, &mut self.twitch_l_timer)
        } else {
            (&mut self.next_twitch_r_in, &mut self.twitch_r_timer)
        };
        if *timer > 0.0 {
            *timer = (*timer - dt).max(0.0);
            let u = 1.0 - *timer / 0.14;
            return (u * PI * 2.0).sin() * (1.0 - u);
        }
        *next_in -= dt;
        if *next_in <= 0.0 {
            *timer = 0.14;
            *next_in = self.rng.range(3.8, 11.5);
        }
        0.0
    }

    pub fn head_world(&self) -> Vec3 {
        self.last_rig.head_pos
    }
}

fn wrap_angle_pi(a: f32) -> f32 {
    let mut r = (a + PI).rem_euclid(TAU) - PI;
    if r < -PI {
        r += TAU;
    }
    r
}

fn lerp_angle(a: f32, b: f32, t: f32) -> f32 {
    let mut diff = (b - a + PI) % (2.0 * PI) - PI;
    if diff < -PI {
        diff += 2.0 * PI;
    }
    a + diff * t
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn walk_phase_integrates_smoothly_without_speed_jump() {
        let mut p = 0.0;
        // Stationary step must NOT advance leg phase
        p = integrate_walk_phase(p, 0.0, 1.0);
        assert_eq!(p, 0.0);

        // Accelerate smoothly across varying step sizes — phase delta stays strictly proportional!
        let mut prev = 0.0;
        for step in [2.0f32, 4.0, 8.0, 16.0, 8.0, 3.0] {
            let next = integrate_walk_phase(prev, step, 1.0);
            let delta = (next - prev + WALK_PHASE_WRAP) % WALK_PHASE_WRAP;
            assert!((delta - step * 0.088).abs() < 1e-4, "delta={delta}, step={step}");
            prev = next;
        }

        // High-DPI scale keeps visual angular pace matched to larger stride!
        let p_1x = integrate_walk_phase(0.0, 10.0, 1.0);
        let p_2x = integrate_walk_phase(0.0, 20.0, 2.0);
        assert!((p_1x - p_2x).abs() < 1e-5);
    }

    #[test]
    fn walk_phase_wrap_is_continuous_for_gallop_multiplier() {
        let before = WALK_PHASE_WRAP - 0.02;
        let after = (before + 0.05).rem_euclid(WALK_PHASE_WRAP);
        let sin_before = (before * 1.12).sin();
        let sin_after = (after * 1.12).sin();
        let expected_step = 0.05 * 1.12;
        assert!(
            (sin_after - sin_before).abs() < expected_step + 1e-3,
            "Gallop phase jumped across wrap: before={sin_before}, after={sin_after}"
        );
    }

    #[test]
    fn gait_stride_not_attenuated_by_lowpass_after_crossfade() {
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(200.0, 500.0), 0.78);
        let bounds = ScreenRect { left: 0.0, top: 0.0, right: 2000.0, bottom: 1080.0 };
        let cmd = MotionCommand {
            desired_action: CatAction::Walk,
            follow_target: Some(Vec2::new(1400.0, 500.0)),
            ..Default::default()
        };
        let dt = 1.0 / 60.0;
        let mut min_z = f32::MAX;
        let mut max_z = f32::MIN;
        for i in 0..90 {
            anim.step(dt, Vec2::new(1400.0, 500.0), bounds, 900.0, &[], cmd, false);
            if i >= 15 {
                let z = anim.current_pose().foot_fl.z;
                min_z = min_z.min(z);
                max_z = max_z.max(z);
            }
        }
        assert!(
            max_z - min_z > 16.0,
            "expected full unattenuated front stride swing (>16), got {:.2} (min={min_z:.2}, max={max_z:.2})",
            max_z - min_z
        );
    }

    #[test]
    fn typing_single_pass_returns_to_rest_without_looping() {
        // Ordinary key tap (hand=0): active during 0..0.22s, cleanly resting at >= 0.22s..0.38s
        let p_mid = sample_action_pose_ext(
            CatAction::Typing,
            0.09,
            1.0,
            0.0,
            0.0,
            0.0,
            Vec2::ZERO,
            0.0,
            0.0,
            AudioVibeInput::default(),
            0,
        );
        let p_after = sample_action_pose_ext(
            CatAction::Typing,
            0.30,
            1.21,
            0.0,
            0.0,
            0.0,
            Vec2::ZERO,
            0.0,
            0.0,
            AudioVibeInput::default(),
            0,
        );
        let p_late = sample_action_pose_ext(
            CatAction::Typing,
            0.80,
            1.71,
            0.0,
            0.0,
            0.0,
            Vec2::ZERO,
            0.0,
            0.0,
            AudioVibeInput::default(),
            0,
        );
        assert!(p_mid.foot_fl.y > 14.0, "expected paw lifted during single tap, got {}", p_mid.foot_fl.y);
        assert!((p_after.foot_fl.y - 4.2).abs() < 1e-3, "expected clean rest after 0.22s, got {}", p_after.foot_fl.y);
        assert!((p_late.foot_fl.y - 4.2).abs() < 1e-3, "must NOT loop/re-bounce at 0.80s, got {}", p_late.foot_fl.y);

        // Enter double stamp (hand=2): clean rest after 0.36s
        let p_enter_late = sample_action_pose_ext(
            CatAction::Typing,
            0.42,
            1.0,
            0.0,
            0.0,
            0.0,
            Vec2::ZERO,
            0.0,
            0.0,
            AudioVibeInput::default(),
            2,
        );
        assert!((p_enter_late.foot_fl.y - 4.2).abs() < 1e-3 && (p_enter_late.foot_fr.y - 4.2).abs() < 1e-3);
    }

    #[test]
    fn sweep_landing_respects_z_order_occlusion() {
        let wins = [
            // Higher Z window covers x=100..250 down to y=420 (narrow popup still occludes below!)
            WindowTopRect { hwnd: 101, left: 100.0, top: 200.0, right: 250.0, bottom: 420.0 },
            // Lower Z window top bar at y=300 is occluded at x=150, exposed at x=320!
            WindowTopRect { hwnd: 202, left: 80.0, top: 300.0, right: 400.0, bottom: 500.0 },
        ];
        // Falling at x=150 crosses y=300, occluded by upper window -> should NOT land at 300!
        assert_eq!(sweep_landing_y(150.0, 280.0, 330.0, 900.0, &wins), None);
        // Falling at x=320 crosses exposed top edge at y=300 -> lands cleanly with exact hwnd!
        assert_eq!(sweep_landing_y(320.0, 280.0, 330.0, 900.0, &wins), Some(300.0));
        assert_eq!(
            sweep_landing_hit(320.0, 280.0, 330.0, 900.0, 0.0, &wins),
            Some(LandingHit { hwnd: 202, x: 320.0, top_y: 300.0 })
        );
        // Monitor floor catch
        assert_eq!(sweep_landing_y(50.0, 880.0, 920.0, 900.0, &wins), Some(900.0));
        assert_eq!(
            sweep_landing_hit(50.0, 880.0, 920.0, 900.0, 0.0, &wins),
            Some(LandingHit { hwnd: 0, x: 50.0, top_y: 900.0 })
        );
    }

    #[test]
    fn sweep_landing_hit_filters_small_and_top_pinned_windows_and_records_last_hit() {
        let wins = [
            // Too narrow (< 220px)
            WindowTopRect { hwnd: 1, left: 100.0, top: 300.0, right: 280.0, bottom: 380.0 },
            // Too short (< 120px)
            WindowTopRect { hwnd: 2, left: 100.0, top: 310.0, right: 420.0, bottom: 390.0 },
            // Top-pinned (< work_area_top + 22px)
            WindowTopRect { hwnd: 3, left: 100.0, top: 10.0, right: 600.0, bottom: 260.0 },
            // Valid landing window (unoccluded at y=400)
            WindowTopRect { hwnd: 42, left: 100.0, top: 400.0, right: 500.0, bottom: 650.0 },
        ];
        assert_eq!(sweep_landing_hit(200.0, 290.0, 340.0, 900.0, 0.0, &wins), None);
        assert_eq!(sweep_landing_hit(200.0, 0.0, 25.0, 900.0, 0.0, &wins), None);
        assert_eq!(
            sweep_landing_hit(260.0, 380.0, 420.0, 900.0, 0.0, &wins),
            Some(LandingHit { hwnd: 42, x: 260.0, top_y: 400.0 })
        );

        // Animator free-fall onto window #42 populates last_landing_hit() accurately.
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(260.0, 280.0), 1.0);
        let bounds = ScreenRect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };
        anim.trigger_fall(900.0);
        for _ in 0..80 {
            anim.step(1.0 / 60.0, Vec2::new(800.0, 800.0), bounds, 900.0, &wins, MotionCommand::default(), false);
            if !anim.is_falling() {
                break;
            }
        }
        assert!(!anim.is_falling());
        let hit = anim.last_landing_hit().expect("expected window LandingHit");
        assert_eq!(hit.hwnd, 42);
        assert!((hit.top_y - 400.0).abs() < 0.01);
        assert!((anim.pos.y + 32.0 - 400.0).abs() < 0.01);
    }

    #[test]
    fn edge_peekaboo_and_spider_rotation_orient_head_correctly() {
        // Left-edge peek (+82 deg clockwise) must project head/ears right (+X) into the screen!
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(20.0, 400.0), 1.0);
        let bounds = ScreenRect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };
        anim.step(1.0 / 60.0, Vec2::new(500.0, 400.0), bounds, 900.0, &[], MotionCommand::default(), false);
        anim.apply_life_signals(82.0, 0.0, false, false);
        assert!(
            anim.rig().head_pos.x > anim.rig().spine[0].x + 15.0,
            "left-edge peek must lean head right (+X) into screen: head_x={}, pelvis_x={}",
            anim.rig().head_pos.x,
            anim.rig().spine[0].x
        );

        // Right-edge peek (-82 deg) must project head/ears left (-X) into the screen!
        let mut anim_r = CatAnimator::new(CatSkin::Siamese, Vec2::new(1900.0, 400.0), 1.0);
        anim_r.step(1.0 / 60.0, Vec2::new(500.0, 400.0), bounds, 900.0, &[], MotionCommand::default(), false);
        anim_r.apply_life_signals(-82.0, 0.0, false, false);
        assert!(
            anim_r.rig().head_pos.x < anim_r.rig().spine[0].x - 15.0,
            "right-edge peek must lean head left (-X) into screen: head_x={}, pelvis_x={}",
            anim_r.rig().head_pos.x,
            anim_r.rig().spine[0].x
        );

        // Spider climb left wall (rot=+90, yaw=-75): head points upward (+Y) and paws press left (-X).
        let mut spider_l = CatAnimator::new(CatSkin::Siamese, Vec2::new(40.0, 500.0), 1.0);
        spider_l.yaw_rad = (-75.0f32).to_radians();
        let cmd = MotionCommand { desired_action: CatAction::Walk, manual_preview: true, ..Default::default() };
        spider_l.step(1.0 / 60.0, Vec2::new(500.0, 500.0), bounds, 900.0, &[], cmd, false);
        spider_l.apply_life_signals(90.0, 0.0, false, false);
        assert!(
            spider_l.rig().head_pos.y > spider_l.rig().spine[0].y + 10.0,
            "left-wall spider climb must point head upward: head_y={}, pelvis_y={}",
            spider_l.rig().head_pos.y,
            spider_l.rig().spine[0].y
        );
        assert!(
            spider_l.rig().leg_fl.foot.x < spider_l.rig().spine[4].x,
            "left-wall spider climb must press paws toward left wall (-X)"
        );

        // Spider climb right wall (rot=-90, yaw=+75): head points upward (+Y) and paws press right (+X).
        let mut spider_r = CatAnimator::new(CatSkin::Siamese, Vec2::new(1880.0, 500.0), 1.0);
        spider_r.yaw_rad = (75.0f32).to_radians();
        spider_r.step(1.0 / 60.0, Vec2::new(500.0, 500.0), bounds, 900.0, &[], cmd, false);
        spider_r.apply_life_signals(-90.0, 0.0, false, false);
        assert!(
            spider_r.rig().head_pos.y > spider_r.rig().spine[0].y + 10.0,
            "right-wall spider climb must point head upward: head_y={}, pelvis_y={}",
            spider_r.rig().head_pos.y,
            spider_r.rig().spine[0].y
        );
        assert!(
            spider_r.rig().leg_fl.foot.x > spider_r.rig().spine[4].x,
            "right-wall spider climb must press paws toward right wall (+X)"
        );
    }

    #[test]
    fn brake_skid_preserves_inertia_displacement_and_follow_mode_unifies_safe_dist() {
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(200.0, 500.0), 1.0);
        let bounds = ScreenRect { left: 0.0, top: 0.0, right: 2000.0, bottom: 1080.0 };
        let dt = 1.0 / 60.0;

        // Build up high sprint speed chasing right.
        let chase_right = MotionCommand {
            desired_action: CatAction::Walk,
            follow_target: Some(Vec2::new(1600.0, 500.0)),
            ..Default::default()
        };
        for _ in 0..40 {
            anim.step(dt, Vec2::new(1600.0, 500.0), bounds, 900.0, &[], chase_right, false);
        }
        assert!(anim.vel.x > 300.0, "expected high sprint velocity, got {}", anim.vel.x);

        // Suddenly reverse target to the left -> triggers BrakeSkid with real forward inertia slide!
        let pos_before_skid = anim.pos;
        let reverse_left = MotionCommand {
            desired_action: CatAction::Walk,
            follow_target: Some(Vec2::new(100.0, 500.0)),
            ..Default::default()
        };
        for _ in 0..6 {
            anim.step(dt, Vec2::new(100.0, 500.0), bounds, 900.0, &[], reverse_left, false);
        }
        assert_eq!(anim.action, CatAction::BrakeSkid);
        let skid_disp = anim.pos.x - pos_before_skid.x;
        assert!(
            skid_disp > 10.0,
            "BrakeSkid must slide forward with inertia (>10px), got {skid_disp:.2}"
        );

        // InstantLock FollowMode (follow_safe_dist_mult = 0.48) must actively move at 80px distance!
        let mut lock_anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(400.0, 500.0), 1.0);
        let start_x = lock_anim.pos.x;
        let lock_cmd = MotionCommand {
            desired_action: CatAction::Walk,
            follow_target: Some(Vec2::new(480.0, 500.0)),
            follow_speed_mult: 1.70,
            follow_accel_mult: 2.30,
            follow_safe_dist_mult: 0.48,
            ..Default::default()
        };
        for _ in 0..10 {
            lock_anim.step(dt, Vec2::new(480.0, 500.0), bounds, 900.0, &[], lock_cmd, false);
        }
        assert!(
            lock_anim.pos.x > start_x + 5.0,
            "InstantLock must not deadlock at 80px: moved {:.2}px",
            lock_anim.pos.x - start_x
        );
    }

    #[test]
    fn land_immediately_at_cancels_carry_and_prevents_release_gravity() {
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(400.0, 200.0), 1.0);
        let bounds = ScreenRect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };
        let dt = 1.0 / 60.0;
        anim.step(dt, anim.pos, bounds, 900.0, &[], MotionCommand::default(), true);
        anim.pos.x += 12.0;
        anim.step(dt, anim.pos, bounds, 900.0, &[], MotionCommand::default(), true);

        let snap_pos = Vec2::new(1500.0, 620.0);
        anim.land_immediately_at(snap_pos);
        anim.step(dt, Vec2::new(200.0, 200.0), bounds, 900.0, &[], MotionCommand::default(), false);
        assert!(!anim.is_falling(), "magnetic snap must NOT trigger release gravity");
        assert_eq!(anim.vel, Vec2::ZERO);
        assert_eq!(anim.swing_angle, 0.0);
        assert_eq!(anim.pos, snap_pos);
    }

    #[test]
    fn tired_pant_pose_preserves_chibi_proportions_and_gentle_panting() {
        let p = sample_action_pose_ext(
            CatAction::TiredPant,
            1.0,
            1.0,
            0.0,
            0.0,
            0.0,
            Vec2::ZERO,
            0.0,
            0.0,
            AudioVibeInput::default(),
            0,
        );
        assert!(CatAction::TiredPant.is_in_place_focus());
        assert!(
            (0.22..=0.36).contains(&p.mouth_open),
            "TiredPant mouth_open should hover near 0.28, got {}",
            p.mouth_open
        );
        assert!(p.tail_wrap_ground > 0.5, "TiredPant should keep coiled tail from sit_base");
        assert!((p.foot_fl.y - 4.2).abs() < 0.1, "TiredPant should keep grounded short paws");
    }

    #[test]
    fn carried_pendulum_and_release_toss_velocity() {
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(300.0, 300.0), 1.0);
        let bounds = ScreenRect {
            left: 0.0,
            top: 0.0,
            right: 1920.0,
            bottom: 1080.0,
        };
        let dt = 1.0 / 60.0;

        // First carried frame captures baseline position
        anim.step(dt, anim.pos, bounds, 900.0, &[], MotionCommand::default(), true);

        // Caller drags the cat rapidly to the right across several frames
        for _ in 0..8 {
            anim.pos.x += 6.0;
            anim.step(dt, anim.pos, bounds, 900.0, &[], MotionCommand::default(), true);
        }
        assert!(
            anim.swing_angle.abs() > 1e-3,
            "expected nonzero pendulum swing_angle during horizontal carry, got {}",
            anim.swing_angle
        );
        assert!(
            anim.vel.x > 100.0,
            "expected positive carry velocity, got {}",
            anim.vel.x
        );

        // Release mid-air -> enters free-fall keeping nonzero horizontal toss velocity
        anim.step(dt, anim.pos, bounds, 900.0, &[], MotionCommand::default(), false);
        assert!(anim.is_falling(), "releasing elevated cat must enter Falling");
        assert!(
            anim.vel.x > 100.0,
            "expected nonzero horizontal toss velocity on release, got {}",
            anim.vel.x
        );
    }

    #[test]
    fn trigger_fall_activates_only_when_elevated() {
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(300.0, 200.0), 0.78);
        anim.trigger_fall(700.0);
        assert!(anim.is_falling());
        assert_eq!(anim.vel.y, 0.0);

        let mut grounded = CatAnimator::new(CatSkin::Siamese, Vec2::new(300.0, 695.0), 0.78);
        grounded.trigger_fall(700.0);
        assert!(!grounded.is_falling());
    }

    #[test]
    fn roll_exit_does_not_reverse_spin() {
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(400.0, 500.0), 0.78);
        let bounds = ScreenRect { left: 0.0, top: 0.0, right: 2000.0, bottom: 1080.0 };
        let dt = 1.0 / 60.0;
        for _ in 0..57 {
            let cmd = MotionCommand {
                desired_action: CatAction::Roll,
                manual_preview: true,
                ..Default::default()
            };
            anim.step(dt, Vec2::new(400.0, 500.0), bounds, 900.0, &[], cmd, false);
        }
        // Exit back to IdleSit: root_roll must stay near 0, never unwinding backward through PI!
        for _ in 0..20 {
            let cmd = MotionCommand {
                desired_action: CatAction::IdleSit,
                manual_preview: true,
                ..Default::default()
            };
            anim.step(dt, Vec2::new(400.0, 500.0), bounds, 900.0, &[], cmd, false);
            assert!(
                anim.current_pose().root_roll.abs() < 0.35,
                "Roll exit unwound backward! root_roll={}",
                anim.current_pose().root_roll
            );
        }
    }

    #[test]
    fn brake_skid_and_gallop_stay_level_no_rearing() {
        let skid = sample_action_pose_ext(
            CatAction::BrakeSkid,
            0.15,
            1.0,
            0.0,
            0.0,
            0.0,
            Vec2::ZERO,
            0.0,
            0.0,
            AudioVibeInput::default(),
            0,
        );
        assert!(skid.root_pitch >= 0.0, "BrakeSkid must not pitch backward: {}", skid.root_pitch);
        assert!(
            (skid.spine[4].y - skid.spine[0].y).abs() < 3.0,
            "BrakeSkid torso must stay level"
        );
        assert!(skid.foot_fl.y <= 4.5 && skid.foot_bl.y <= 4.5, "BrakeSkid paws must stay grounded");

        for k in 0..16 {
            let ph = (k as f32 / 16.0) * TAU;
            let g = sample_action_pose_ext(
                CatAction::Gallop,
                0.5,
                0.5,
                ph,
                1.0,
                0.0,
                Vec2::ZERO,
                0.0,
                0.0,
                AudioVibeInput::default(),
                0,
            );
            assert!(g.root_pitch > -0.05, "Gallop pitched up excessively: {}", g.root_pitch);
            assert!(
                (g.spine[4].y - g.spine[0].y).abs() < 3.0,
                "Gallop torso pitched excessively: {}",
                g.spine[4].y - g.spine[0].y
            );
        }
    }

    #[test]
    fn v2_soul_actions_and_accessories_invariants() {
        // 1. PounceCrouch high-frequency butt wiggle + 0.92 grape pupils; PounceLeap never pitches up
        let pc_l = sample_action_pose_ext(CatAction::PounceCrouch, 0.085, 0.085, 0.0, 0.0, 0.0, Vec2::ZERO, 0.0, 0.0, AudioVibeInput::default(), 0);
        let pc_r = sample_action_pose_ext(CatAction::PounceCrouch, 0.255, 0.255, 0.0, 0.0, 0.0, Vec2::ZERO, 0.0, 0.0, AudioVibeInput::default(), 0);
        assert!((pc_l.spine[0].x - pc_r.spine[0].x).abs() > 4.0, "expected clear hip wiggle");
        assert!(pc_l.pupil_dilate >= 0.90, "expected dilated pounce pupils");
        let leap = sample_action_pose_ext(CatAction::PounceLeap, 0.2, 0.2, 0.0, 0.0, 0.0, Vec2::ZERO, 0.0, 0.0, AudioVibeInput::default(), 0);
        assert!(leap.root_pitch >= 0.0, "PounceLeap must lean forward, never rear back");

        // 2. SunbeamNap belly-up mochi nap: crescent smile eyes & in-place focus
        assert!(CatAction::SunbeamNap.is_in_place_focus());
        let sun = sample_action_pose_ext(CatAction::SunbeamNap, 0.6, 0.6, 0.0, 0.0, 0.0, Vec2::ZERO, 0.0, 0.0, AudioVibeInput::default(), 0);
        assert!(sun.eye_happy >= 0.85 && sun.eye_open <= 0.12);
        assert!(sun.root_roll.abs() > 0.6);

        // 3. MusicVibe closed crescent smile eyes locked straight ahead; SpeechListen wide-eyed tilt
        let mv = sample_action_pose_ext(
            CatAction::MusicVibe,
            0.5,
            0.5,
            0.0,
            0.0,
            0.0,
            Vec2::new(1.0, -0.5),
            0.0,
            0.0,
            AudioVibeInput { bass_beat_impulse: 0.9, mid_smoothness: 0.8, treble_sparkle: 0.9, ..Default::default() },
            0,
        );
        assert!(mv.eye_happy >= 0.82 && mv.eye_look == Vec2::ZERO);
        let sp = sample_action_pose_ext(CatAction::SpeechListen, 0.5, 0.5, 0.0, 0.0, 0.0, Vec2::ZERO, 0.0, 0.0, AudioVibeInput::default(), 0);
        assert!(sp.eye_open >= 0.99 && sp.head_roll.abs() > 0.15);

        // 4. New 2.0 accessories (IDs 8..=10) & SmokyTabby zh display name
        assert_eq!(CatSkin::SmokyTabby.display_name_zh(), "黑烟狸花");
        assert_eq!(CatAccessory::all().len(), 11);
        assert_eq!(CatAccessory::Glasses.id(), 8);
        assert_eq!(CatAccessory::Beret.id(), 9);
        assert_eq!(CatAccessory::Hairclip.id(), 10);
        assert!(!CatAccessory::Glasses.name_zh().is_empty() && !CatAccessory::Glasses.name_en().is_empty());
    }

    #[test]
    fn review_3d_fixes_grounding_roll_tail_and_refresh_invariance() {
        // 1. BrakeSkid planted paws stay flush on ground (not lifted by squash!)
        let skid_rig = CatAnimator::snapshot_action(CatSkin::Siamese, CatAction::BrakeSkid, 0.15, 1.4);
        assert!(
            skid_rig.leg_fl.foot.y < 4.2 && skid_rig.leg_bl.foot.y < 4.2,
            "BrakeSkid paws lifted off floor: fl={} bl={}",
            skid_rig.leg_fl.foot.y,
            skid_rig.leg_bl.foot.y
        );

        // 2. Roll inverted midpoint (0.475s, root_roll=PI) never clips head/ears below ground y=0!
        let roll_mid = CatAnimator::snapshot_action(CatSkin::SmokyTabby, CatAction::Roll, 0.475, 0.2);
        assert!(
            roll_mid.head_pos.y - 18.1 >= 0.5 && roll_mid.ear_l.tip.y >= 1.5 && roll_mid.ear_r.tip.y >= 1.5,
            "Roll inverted clipped ground: head_y={} ear_l={} ear_r={}",
            roll_mid.head_pos.y,
            roll_mid.ear_l.tip.y,
            roll_mid.ear_r.tip.y
        );

        // 3. SunbeamNap tail rests near the floor (never flipped up to y~31 by root_roll!)
        let sun_rig = CatAnimator::snapshot_action(CatSkin::Siamese, CatAction::SunbeamNap, 1.0, 0.95);
        let tip_y = sun_rig.tail[sun_rig.tail.len() - 1].y;
        assert!(
            tip_y < 10.0,
            "SunbeamNap tail tip flipped upward instead of resting on floor: tip_y={tip_y}"
        );

        // 4. Tail physics is refresh-rate invariant (30Hz vs 240Hz converge within < 0.6 units)
        let pose = PoseParams::sit_base(0.5);
        let mut tp30 = TailPhysics::default();
        let mut tp240 = TailPhysics::default();
        let mut rig30 = evaluate_rig(CatSkin::Siamese, &pose, 0.2, 0.0, 0.0, 0.0, 0.0, &mut tp30, 1.0 / 30.0);
        let mut rig240 = evaluate_rig(CatSkin::Siamese, &pose, 0.2, 0.0, 0.0, 0.0, 0.0, &mut tp240, 1.0 / 240.0);
        for _ in 0..60 {
            rig30 = evaluate_rig(CatSkin::Siamese, &pose, 0.2, 0.0, 0.0, 0.0, 0.0, &mut tp30, 1.0 / 30.0);
        }
        for _ in 0..480 {
            rig240 = evaluate_rig(CatSkin::Siamese, &pose, 0.2, 0.0, 0.0, 0.0, 0.0, &mut tp240, 1.0 / 240.0);
        }
        let tip_diff = rig30.tail[13].distance(rig240.tail[13]);
        assert!(tip_diff < 0.6, "Tail physics drifted between 30Hz and 240Hz: diff={tip_diff}");

        // 5. Active in-place performance (Roll / BigStretch) refuses lateral drift from push/IME
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(500.0, 500.0), 0.78);
        let bounds = ScreenRect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 };
        let start = anim.pos;
        for _ in 0..20 {
            let cmd = MotionCommand {
                desired_action: CatAction::BigStretch,
                manual_preview: true,
                separation_push: Vec2::new(120.0, 0.0),
                ime_avoid_target: Some(Vec2::new(700.0, 500.0)),
                ..Default::default()
            };
            anim.step(1.0 / 60.0, Vec2::new(500.0, 500.0), bounds, 900.0, &[], cmd, false);
        }
        assert!(
            anim.pos.distance(start) < 1e-3,
            "Active in-place performance drifted laterally: start={start:?} end={:?}",
            anim.pos
        );
    }
}
