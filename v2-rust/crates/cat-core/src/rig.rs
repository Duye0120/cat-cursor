//! High-DOF liquid feline skeleton (`CatRig3D` v2).
//!
//! Features:
//! - 7-segment flexible spine (`spine: [Vec3; 7]`, `spine_r: [f32; 7]`)
//! - 14-segment damped spring-mass tail (`tail: [Vec3; 14]`, `tail_r: [f32; 14]`)
//! - Independent radar ears with fold/airplane angle
//! - 6 delicate curved 3D whiskers (3 per cheek)
//! - 4 two-bone IK limbs with soft toe-bean paw spread
//! - Dual-refraction glass-marble eye parameters & mouth/tongue state

use glam::{Vec2, Vec3};

use crate::skin::{BreedMetrics, CatAccessory, CatSkin};

pub const SPINE_COUNT: usize = 7;
pub const TAIL_COUNT: usize = 14;
pub const WHISKER_COUNT: usize = 6;
/// Camera elevation angle in radians (matches classic cozy 24-deg desktop perspective).
pub const CAMERA_ELEV_RAD: f32 = 24.0 * core::f32::consts::PI / 180.0;

/// Single independent feline radar ear.
#[derive(Debug, Clone, Copy, Default)]
pub struct EarRig {
    pub base: Vec3,
    pub mid: Vec3,
    pub tip: Vec3,
    pub pitch: f32,
    pub splay: f32,
    /// 0 = upright alert, 1 = flattened airplane ear.
    pub fold: f32,
}

/// 2-bone IK limb in world-local rig space (origin at ground under cat center).
#[derive(Debug, Clone, Copy, Default)]
pub struct LimbIK {
    pub root: Vec3,
    pub mid: Vec3,
    pub foot: Vec3,
    /// 0 = compact paw, 1 = happily splayed kneading biscuit toes.
    pub paw_spread: f32,
}

/// Tight 2D silhouette bounds in overlay pixel space for dynamic click-through
/// and zoned petting (crown/head vs lower chin/throat).
#[derive(Debug, Clone, Copy)]
pub struct SilhouetteHitBox {
    /// Upper crown/ears petting zone (non-overlapping with chin).
    pub head_center: Vec2,
    pub head_radius: f32,
    /// Lower chin/throat scratching zone (non-overlapping with crown).
    pub chin_center: Vec2,
    pub chin_radius: f32,
    pub spine_pts: [(Vec2, f32); SPINE_COUNT],
    pub paw_pts: [(Vec2, f32); 4],
}

impl Default for SilhouetteHitBox {
    fn default() -> Self {
        Self {
            head_center: Vec2::ZERO,
            head_radius: 0.0,
            chin_center: Vec2::ZERO,
            chin_radius: 0.0,
            spine_pts: [(Vec2::ZERO, 0.0); SPINE_COUNT],
            paw_pts: [(Vec2::ZERO, 0.0); 4],
        }
    }
}

impl SilhouetteHitBox {
    /// Strict contour hit test using head + chin + 7 spine circles + 4 paw circles
    /// (zero coarse AABB fallback so empty corners around back/chest stay 100% click-through).
    pub fn contains_body(&self, px: f32, py: f32, pad: f32) -> bool {
        let p = Vec2::new(px, py);
        if p.distance_squared(self.head_center) <= (self.head_radius + pad).powi(2) {
            return true;
        }
        if p.distance_squared(self.chin_center) <= (self.chin_radius + pad).powi(2) {
            return true;
        }
        for &(c, r) in &self.spine_pts {
            if p.distance_squared(c) <= (r + pad).powi(2) {
                return true;
            }
        }
        for &(c, r) in &self.paw_pts {
            if p.distance_squared(c) <= (r + pad).powi(2) {
                return true;
            }
        }
        false
    }

    /// True if point is in the upper head/crown/ears petting zone (excludes lower chin zone).
    pub fn contains_head(&self, px: f32, py: f32, pad: f32) -> bool {
        let p = Vec2::new(px, py);
        if p.distance_squared(self.chin_center) <= self.chin_radius.powi(2) {
            return false;
        }
        p.distance_squared(self.head_center) <= (self.head_radius + pad).powi(2)
    }

    /// True if point is in the lower chin/throat scratching zone.
    pub fn contains_chin(&self, px: f32, py: f32, pad: f32) -> bool {
        let p = Vec2::new(px, py);
        p.distance_squared(self.chin_center) <= (self.chin_radius + pad).powi(2)
    }
}

/// Complete evaluated 3D skeletal frame ready for GPU SDF upload.
#[derive(Debug, Clone, Copy)]
pub struct CatRig3D {
    pub skin: CatSkin,
    pub accessory: CatAccessory,

    // 7-segment liquid spine: 0=pelvis, 1=sacrum, 2=lumbar, 3=mid-belly, 4=chest, 5=shoulder, 6=neck-top
    pub spine: [Vec3; SPINE_COUNT],
    pub spine_r: [f32; SPINE_COUNT],

    // 14-segment spring-physics tail (0=tail root at pelvis -> 13=tip)
    pub tail: [Vec3; TAIL_COUNT],
    pub tail_r: [f32; TAIL_COUNT],

    // Head & orthonormal frames
    pub head_pos: Vec3,
    pub head_right: Vec3,
    pub head_up: Vec3,
    pub head_fwd: Vec3,

    pub body_right: Vec3,
    pub body_up: Vec3,
    pub body_fwd: Vec3,

    // Independent radar ears
    pub ear_l: EarRig,
    pub ear_r: EarRig,

    // 6 delicate curved 3D whiskers: [root, mid, tip] x (L0, L1, L2, R0, R1, R2)
    pub whiskers: [[Vec3; 3]; WHISKER_COUNT],

    // 4 two-bone IK limbs
    pub leg_fl: LimbIK,
    pub leg_fr: LimbIK,
    pub leg_bl: LimbIK,
    pub leg_br: LimbIK,

    // Facial expression & micro-life parameters
    pub eye_open: f32,
    pub eye_happy: f32,
    pub eye_dizzy: f32,
    pub eye_look: Vec2,
    pub pupil_dilate: f32,
    pub blink_phase: f32,
    pub mouth_open: f32,
    pub tongue_out: f32,
    pub mouth_fish: f32,
    pub head_squash: f32,
    pub purr_vib: f32,
    /// Stage B 3D liquid mochi puddle melt (`0.0..=1.0`, negative for jelly duang rebound).
    pub liquid_melt: f32,
    /// Stage B warm desk-lamp lighting intensity (`0.0..=1.0`).
    pub night_warmth: f32,
    /// Stage B spatial cat portal ellipse open factor (`0.0..=1.05`).
    pub portal_open: f32,
    /// Stage B vertical sink offset inside spatial cat portal (px).
    pub cat_sink: f32,
    /// Stage C mini 3D rain umbrella open factor (`0.0..=1.0`).
    pub rain_umbrella: f32,

    // Ground contact shadow
    pub shadow_alpha: f32,
    pub shadow_scale: f32,

    // Bounding sphere for raymarch early-out
    pub bound_center: Vec3,
    pub bound_radius: f32,
}

impl CatRig3D {
    pub fn default_for(skin: CatSkin) -> Self {
        let m = BreedMetrics::for_skin(skin);
        let mut spine = [Vec3::ZERO; SPINE_COUNT];
        let spine_r = [
            11.6 * m.torso_scale,
            11.4 * m.torso_scale,
            10.6 * m.torso_scale,
            10.9 * m.torso_scale,
            11.8 * m.torso_scale,
            10.0 * m.torso_scale,
            8.6 * m.torso_scale,
        ];
        for i in 0..SPINE_COUNT {
            let t = i as f32 / (SPINE_COUNT - 1) as f32;
            spine[i] = Vec3::new(0.0, 20.0 + t * 20.0, -13.0 + t * 28.0);
        }
        let mut tail = [Vec3::ZERO; TAIL_COUNT];
        let mut tail_r = [0.0; TAIL_COUNT];
        let seg = m.tail_len_total / (TAIL_COUNT - 1) as f32;
        for i in 0..TAIL_COUNT {
            let u = i as f32 / (TAIL_COUNT - 1) as f32;
            tail[i] = Vec3::new(0.0, 22.0 + u * 18.0, -19.0 - u * seg * 7.0);
            tail_r[i] = m.tail_base_r + (m.tail_tip_r - m.tail_base_r) * u;
        }
        Self {
            skin,
            accessory: CatAccessory::None,
            spine,
            spine_r,
            tail,
            tail_r,
            head_pos: Vec3::new(0.0, 44.0, 16.0),
            head_right: Vec3::X,
            head_up: Vec3::Y,
            head_fwd: Vec3::Z,
            body_right: Vec3::X,
            body_up: Vec3::Y,
            body_fwd: Vec3::Z,
            ear_l: EarRig::default(),
            ear_r: EarRig::default(),
            whiskers: [[Vec3::ZERO; 3]; WHISKER_COUNT],
            leg_fl: LimbIK::default(),
            leg_fr: LimbIK::default(),
            leg_bl: LimbIK::default(),
            leg_br: LimbIK::default(),
            eye_open: 1.0,
            eye_happy: 0.0,
            eye_dizzy: 0.0,
            eye_look: Vec2::ZERO,
            pupil_dilate: 0.50,
            blink_phase: 0.0,
            mouth_open: 0.0,
            tongue_out: 0.0,
            mouth_fish: 0.0,
            head_squash: 0.0,
            purr_vib: 0.0,
            liquid_melt: 0.0,
            night_warmth: 0.0,
            portal_open: 0.0,
            cat_sink: 0.0,
            rain_umbrella: 0.0,
            shadow_alpha: 0.24,
            shadow_scale: 1.0,
            bound_center: Vec3::new(0.0, 26.0, 0.0),
            bound_radius: 82.0,
        }
    }

    /// Orthographic 24-deg projection of a rig-space 3D point to overlay pixel coordinates.
    pub fn project_point(p: Vec3, center: Vec2, scale: f32) -> Vec2 {
        let sin_e = CAMERA_ELEV_RAD.sin();
        let cos_e = CAMERA_ELEV_RAD.cos();
        let sx = p.x;
        let sy = p.y * cos_e - p.z * sin_e;
        Vec2::new(center.x + sx * scale, center.y - sy * scale)
    }

    /// Compute tight 2D silhouette circles in overlay pixel coords for zero-interference click-through
    /// and zoned petting (crown/head vs lower chin/throat).
    pub fn compute_hitbox(&self, center: Vec2, scale: f32) -> SilhouetteHitBox {
        let hs = BreedMetrics::for_skin(self.skin).head_scale;
        let head_world_crown = self.head_pos + self.head_up * (4.2 * hs);
        let chin_world = self.head_pos - self.head_up * (11.2 * hs) + self.head_fwd * (5.8 * hs);
        let head_p = Self::project_point(head_world_crown, center, scale);
        let head_r = 14.5 * hs * scale;
        let chin_p = Self::project_point(chin_world, center, scale);
        let chin_r = 8.4 * hs * scale;

        let mut spine_pts = [(Vec2::ZERO, 0.0); SPINE_COUNT];
        for i in 0..SPINE_COUNT {
            spine_pts[i] = (
                Self::project_point(self.spine[i], center, scale),
                self.spine_r[i] * scale,
            );
        }
        let paw_r = 5.6 * BreedMetrics::for_skin(self.skin).limb_scale * scale;
        let paw_pts = [
            (Self::project_point(self.leg_fl.foot, center, scale), paw_r),
            (Self::project_point(self.leg_fr.foot, center, scale), paw_r),
            (Self::project_point(self.leg_bl.foot, center, scale), paw_r),
            (Self::project_point(self.leg_br.foot, center, scale), paw_r),
        ];

        SilhouetteHitBox {
            head_center: head_p,
            head_radius: head_r,
            chin_center: chin_p,
            chin_radius: chin_r,
            spine_pts,
            paw_pts,
        }
    }
}

/// Damped spring-mass chain driving the 14-segment organic feline tail.
/// Uses a fixed 180Hz internal physics timestep accumulator so 30Hz/60Hz/144Hz/240Hz
/// produce identical tail curvature, plus a continuous integrated wave phase (zero jump on speed change).
#[derive(Debug, Clone)]
pub struct TailPhysics {
    pos: [Vec3; TAIL_COUNT],
    vel: [Vec3; TAIL_COUNT],
    initialized: bool,
    accum_dt: f32,
    wave_phase: f32,
}

impl Default for TailPhysics {
    fn default() -> Self {
        Self {
            pos: [Vec3::ZERO; TAIL_COUNT],
            vel: [Vec3::ZERO; TAIL_COUNT],
            initialized: false,
            accum_dt: 0.0,
            wave_phase: 0.0,
        }
    }
}

impl TailPhysics {
    pub fn reset(&mut self) {
        self.initialized = false;
        self.vel = [Vec3::ZERO; TAIL_COUNT];
        self.accum_dt = 0.0;
    }

    /// Advance persistent tail wave phase smoothly by `wave_speed * dt` wrapped in `[0, TAU)`
    /// so dynamic speed changes (e.g. `MusicVibe` bass modulation) never cause phase jumps
    /// even after hours of uptime.
    pub fn advance_wave_phase(&mut self, wave_speed: f32, dt: f32) -> f32 {
        let dt = dt.clamp(0.0, 0.05);
        self.wave_phase = (self.wave_phase + wave_speed.max(0.0) * dt)
            .rem_euclid(core::f32::consts::TAU);
        self.wave_phase
    }

    /// Solve refresh-rate-independent fixed-step (180Hz) spring-mass tail update so the tail
    /// trails turns with real inertia and holds a smooth plush single-arc silhouette across 30..240Hz+.
    pub fn solve(
        &mut self,
        root_anchor: Vec3,
        targets: &[Vec3; TAIL_COUNT],
        seg_len: f32,
        ground_y: f32,
        stiffness: f32,
        damping: f32,
        dt: f32,
    ) -> [Vec3; TAIL_COUNT] {
        let dt = dt.clamp(0.0005, 0.05);
        if !self.initialized {
            self.pos = *targets;
            self.vel = [Vec3::ZERO; TAIL_COUNT];
            self.accum_dt = 0.0;
            self.initialized = true;
            return self.pos;
        }

        const FIXED_DT: f32 = 1.0 / 180.0;
        const MAX_SUBSTEPS: usize = 12;

        self.pos[0] = root_anchor;
        self.vel[0] = Vec3::ZERO;
        self.accum_dt = (self.accum_dt + dt).min(FIXED_DT * MAX_SUBSTEPS as f32);

        let eff_damping = damping.max(16.5);
        let mut steps = 0usize;
        while self.accum_dt >= FIXED_DT && steps < MAX_SUBSTEPS {
            self.accum_dt -= FIXED_DT;
            steps += 1;

            // Spring attraction to smooth single-arc pose target (gentle follow, zero whip kinks)
            for i in 1..TAIL_COUNT {
                let u = i as f32 / (TAIL_COUNT - 1) as f32;
                let k = stiffness * (1.35 - 0.25 * u);
                let disp = targets[i] - self.pos[i];
                let acc = disp * k - self.vel[i] * eff_damping;
                self.vel[i] += acc * FIXED_DT;
                let speed = self.vel[i].length();
                if speed > 145.0 {
                    self.vel[i] *= 145.0 / speed;
                }
                self.pos[i] += self.vel[i] * FIXED_DT;
            }

            // Soft Laplacian curvature smoothing at fixed 180Hz cadence (refresh-rate invariant!)
            let prev = self.pos;
            for i in 1..(TAIL_COUNT - 1) {
                let mid = (prev[i - 1] + prev[i + 1]) * 0.5;
                self.pos[i] = self.pos[i].lerp(mid, 0.22);
            }

            // Distance constraint projection (keeps tail length organically constant!)
            for _iter in 0..3 {
                self.pos[0] = root_anchor;
                for i in 1..TAIL_COUNT {
                    let delta = self.pos[i] - self.pos[i - 1];
                    let d = delta.length();
                    if d > 1e-4 {
                        let corrected = self.pos[i - 1] + delta * (seg_len / d);
                        self.pos[i] = self.pos[i].lerp(corrected, 0.94);
                    }
                    if self.pos[i].y < ground_y {
                        self.pos[i].y = ground_y;
                        if self.vel[i].y < 0.0 {
                            self.vel[i].y *= -0.10;
                        }
                    }
                }
            }
        }

        // Always keep root attached tightly to the moving pelvis even on ultra-high-Hz sub-step frames
        if steps == 0 {
            let root_delta = root_anchor - self.pos[0];
            if root_delta.length_squared() > 1e-6 {
                self.pos[0] = root_anchor;
                for i in 1..TAIL_COUNT {
                    let delta = self.pos[i] - self.pos[i - 1];
                    let d = delta.length();
                    if d > 1e-4 {
                        self.pos[i] = self.pos[i - 1] + delta * (seg_len / d);
                    }
                    if self.pos[i].y < ground_y {
                        self.pos[i].y = ground_y;
                    }
                }
            }
        }

        self.pos
    }
}

/// Soft chibi 2-bone IK solver with rounded bend capping.
/// Prevents sharp >60-deg frog-knee / motorcycle spikes when limbs fold closely during sit/brake/loaf,
/// while preserving smooth anatomical curvature across walking, running, and paw gestures.
pub fn solve_2bone_ik(hip: Vec3, foot: Vec3, l1: f32, l2: f32, bend_dir: Vec3) -> Vec3 {
    let diff = foot - hip;
    let d = diff.length();
    if d < 1e-4 {
        return hip + bend_dir.normalize_or_zero() * (l1 * 0.30);
    }
    let dir = diff / d;
    let sum_l = (l1 + l2).max(1e-3);
    let max_d = sum_l * 0.992;
    let cd = d.min(max_d);
    let ratio = (cd / sum_l).clamp(0.0, 1.0);
    // Softly scale effective bone length when compressed so the knee stays plush and rounded
    let soft_scale = (ratio / 0.84).clamp(0.42, 1.0);
    let eff_l1 = (l1 * soft_scale).max(cd * 0.505);
    let eff_l2 = (l2 * soft_scale).max(cd * 0.505);
    let eff_sum = eff_l1 + eff_l2;
    let cd_eff = cd.clamp((eff_l1 - eff_l2).abs() + 0.12, eff_sum * 0.995);

    let cos_a = ((eff_l1 * eff_l1 + cd_eff * cd_eff - eff_l2 * eff_l2) / (2.0 * eff_l1 * cd_eff))
        .clamp(-1.0, 1.0);
    let sin_a = (1.0 - cos_a * cos_a).max(0.0).sqrt();
    // Bound lateral protrusion so folded hind/front knees form a smooth blind-box curve, never a spike
    let max_bend_off = (cd * 0.22).min(l1 * 0.34);
    let bend_off = (eff_l1 * sin_a).min(max_bend_off);
    let along = d * 0.5;

    let mut perp = bend_dir - dir * bend_dir.dot(dir);
    if perp.length_squared() < 1e-6 {
        perp = dir.cross(Vec3::X);
    }
    perp = perp.normalize_or_zero();
    hip + dir * along + perp * bend_off
}

pub fn rotate_euler(v: Vec3, pitch: f32, yaw: f32, roll: f32) -> Vec3 {
    let (sp, cp) = pitch.sin_cos();
    let y1 = v.y * cp - v.z * sp;
    let z1 = v.y * sp + v.z * cp;
    let x1 = v.x;

    let (sr, cr) = roll.sin_cos();
    let x2 = x1 * cr - y1 * sr;
    let y2 = x1 * sr + y1 * cr;
    let z2 = z1;

    let (sy, cy) = yaw.sin_cos();
    Vec3::new(x2 * cy + z2 * sy, y2, -x2 * sy + z2 * cy)
}
