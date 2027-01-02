//! Feline action library and organic pose synthesis.
//!
//! Includes classic locomotion (`Walk`, `Trot`, `Gallop`, `BrakeCrouch`), resting poses
//! (`IdleSit`, `LieDown`, `Sleep`, `WindowPeek`, `SlowBlink`, `PetPurr`), and 3 signature CatCursor 2.0 actions:
//! - `Kneading`: alternating biscuit-making front paws, soft shoulders, happy squint
//! - `FaceGrooming`: seated paw-lick (2x with pink tongue) + curved wash behind ear/cheek
//! - `BigStretch`: liquid-cat U-curve bow, front paws flat forward, high hips, question-mark tail

use core::f32::consts::PI;

use glam::{Vec2, Vec3};

use crate::rig::{
    rotate_euler, solve_2bone_ik, CatRig3D, EarRig, LimbIK, TailPhysics, SPINE_COUNT, TAIL_COUNT,
    WHISKER_COUNT,
};
use crate::skin::{BreedMetrics, CatAccessory, CatSkin};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Default)]
pub enum CatAction {
    #[default]
    IdleSit,
    IdleStand,
    /// 1:1 v1 transition from `IdleSit` to `Sleep` (1.6s).
    LieDown,
    /// 1:1 v1 side-curled relaxed sleeping pose.
    Sleep,
    /// 1:1 v1 two-stage taskbar/ledge perch (`0..3.2s` sit -> `4.6s+` tucked loaf with dangling tail).
    WindowPeek,
    Walk,
    Trot,
    Gallop,
    BrakeCrouch,
    /// Phase 2: dramatic high-speed hard stop / sharp reversal skid.
    BrakeSkid,
    /// Phase 2: nape-lift carried pendulum swing following mouse horizontal accel.
    Carried,
    /// Phase 2: mid-air gravity free-fall with dynamic ground shadow.
    Falling,
    /// Phase 2: playful mid-range butt-wiggle crouch before leaping.
    PounceCrouch,
    /// Phase 2: short arcing playful pounce keeping safe distance.
    PounceLeap,
    /// 2.0 signature action: alternating front-paw biscuit making.
    Kneading,
    /// 2.0 signature action: lick paw twice, sweep around cheek and ear.
    FaceGrooming,
    /// 2.0 signature action: liquid-cat bow stretch with U-curved 7-segment spine.
    BigStretch,
    /// Stage 1B daily interaction: quick playful front-paw swat.
    PawSwat,
    /// Stage 1B daily interaction: in-place 360-degree barrel roll (scroll wheel).
    Roll,
    /// Stage 1B daily interaction: dizzy flop with rotating golden spiral eyes.
    Dizzy,
    /// Stage 1B daily interaction: global Bongo-cat typing tap / Enter double-slam.
    Typing,
    /// Stage 1B dual-cat social skit: cozy head-rub nuzzle.
    SocialNuzzle,
    /// Stage 1B dual-cat social skit: playful mutual paw tap.
    SocialPlayTap,
    /// Stage 1B dual-cat social skit: side-by-side cuddle nap.
    SocialCuddleSleep,
    /// Stage B: yawn + sleepy bow stretch telegraph before heading to rest (1:1 v1).
    Stretch,
    /// Stage B: sleepy waking stretch (1:1 v1).
    WakeUp,
    /// Stage B: window fling airborne flailing (1:1 v1).
    FlingAirborne,
    /// Stage B: airplane-ear furious landing crouch (1:1 v1).
    FlingLandCrouch,
    /// Stage B: airplane-ear furious dash back at cursor (1:1 v1).
    FlingAngryDash,
    /// Stage B: gentle playful revenge chomp (1:1 v1).
    FlingBite,
    /// Stage B: splayed Tom & Jerry flat paper sticker pose (1:1 v1).
    PaperFlat,
    /// Dedicated post-sprint fatigue panting rest (gentle hunched sit, slight open-mouth pant).
    TiredPant,
    /// DeskMew 2.0: afternoon sunbeam belly-up mochi nap (tucked front paws, crescent smile eyes).
    SunbeamNap,
    PetPurr,
    /// Phase 2: lower chin scratch reaction (tilted-up chin, blissful crescent eyes).
    ChinScratch,
    SlowBlink,
    /// Phase 2: band-split real-time music dance (bass bob + mid wave + treble ear flick).
    MusicVibe,
    /// Phase 2: attentive quiet listening when speech/meeting audio is detected.
    SpeechListen,
    /// Phase 2: local AI agent thinking state (focused slight head tilt).
    AiThinking,
    /// Phase 2: local AI agent coding state (alternating front-paw keyboard tap).
    AiCodingTap,
    /// Phase 2: local AI agent completed celebration hop.
    AiDoneHop,
    /// Phase 2: local AI agent waiting for approval / error paw tap.
    AiNeedAttention,
}

/// Real-time band-split audio cues passed into `MusicVibe` pose synthesis.
#[derive(Debug, Clone, Copy, Default)]
pub struct AudioVibeInput {
    pub bass_energy: f32,
    pub bass_beat_impulse: f32,
    pub mid_energy: f32,
    pub mid_smoothness: f32,
    pub treble_energy: f32,
    pub treble_sparkle: f32,
    pub vibe_fade: f32,
}

impl CatAction {
    pub fn display_name_zh(self) -> &'static str {
        match self {
            CatAction::IdleSit => "端坐",
            CatAction::IdleStand => "站立",
            CatAction::LieDown => "卧倒",
            CatAction::Sleep => "趴睡",
            CatAction::WindowPeek => "窗沿揣手趴",
            CatAction::Walk => "漫步",
            CatAction::Trot => "小跑",
            CatAction::Gallop => "疾驰",
            CatAction::BrakeCrouch => "急刹",
            CatAction::BrakeSkid => "急刹滑铲",
            CatAction::Carried => "拎后颈",
            CatAction::Falling => "自由落体",
            CatAction::PounceCrouch => "扭臀伏击",
            CatAction::PounceLeap => "轻扑",
            CatAction::Kneading => "前爪踩奶",
            CatAction::FaceGrooming => "舔爪洗脸",
            CatAction::BigStretch => "液体猫大伸懒腰",
            CatAction::PawSwat => "拍爪",
            CatAction::Roll => "滚轮翻滚",
            CatAction::Dizzy => "晕倒蚊香眼",
            CatAction::Typing => "打字拍爪",
            CatAction::SocialNuzzle => "双猫贴贴蹭蹭",
            CatAction::SocialPlayTap => "双猫互拍一爪",
            CatAction::SocialCuddleSleep => "双猫贴贴睡",
            CatAction::Stretch => "打哈欠伸懒腰",
            CatAction::WakeUp => "睡醒伸腰",
            CatAction::FlingAirborne => "甩飞扑腾",
            CatAction::FlingLandCrouch => "飞机耳蹲伏",
            CatAction::FlingAngryDash => "飞机耳追咬",
            CatAction::FlingBite => "傲娇轻咬",
            CatAction::PaperFlat => "纸片猫",
            CatAction::TiredPant => "喘气歇息",
            CatAction::SunbeamNap => "晒太阳翻肚皮",
            CatAction::PetPurr => "呼噜摸头",
            CatAction::ChinScratch => "挠下巴",
            CatAction::SlowBlink => "温柔慢眨眼",
            CatAction::MusicVibe => "陶醉听歌",
            CatAction::SpeechListen => "认真听会",
            CatAction::AiThinking => "AI 思考中",
            CatAction::AiCodingTap => "AI 敲代码",
            CatAction::AiDoneHop => "AI 完成雀跃",
            CatAction::AiNeedAttention => "AI 等你确认",
        }
    }

    pub fn is_in_place_focus(self) -> bool {
        matches!(
            self,
            CatAction::LieDown
                | CatAction::Sleep
                | CatAction::WindowPeek
                | CatAction::Stretch
                | CatAction::WakeUp
                | CatAction::FlingLandCrouch
                | CatAction::FlingBite
                | CatAction::PaperFlat
                | CatAction::TiredPant
                | CatAction::SunbeamNap
                | CatAction::Kneading
                | CatAction::FaceGrooming
                | CatAction::BigStretch
                | CatAction::PawSwat
                | CatAction::Roll
                | CatAction::Dizzy
                | CatAction::Typing
                | CatAction::SocialNuzzle
                | CatAction::SocialPlayTap
                | CatAction::SocialCuddleSleep
                | CatAction::PetPurr
                | CatAction::ChinScratch
                | CatAction::SlowBlink
                | CatAction::MusicVibe
                | CatAction::SpeechListen
                | CatAction::AiThinking
                | CatAction::AiCodingTap
                | CatAction::AiDoneHop
                | CatAction::AiNeedAttention
        )
    }
}

/// High-level parametric pose interpolated cleanly before IK & spring evaluation.
#[derive(Debug, Clone, Copy)]
pub struct PoseParams {
    pub root_pitch: f32,
    pub root_roll: f32,
    pub root_y: f32,
    pub squash: f32,

    /// 7 spine control points in cat local space (before root transform + camera yaw).
    pub spine: [Vec3; SPINE_COUNT],
    pub spine_r_mul: [f32; SPINE_COUNT],

    pub head_pos: Vec3,
    pub head_pitch: f32,
    pub head_yaw: f32,
    pub head_roll: f32,
    pub head_squash: f32,

    pub ear_l_pitch: f32,
    pub ear_l_splay: f32,
    pub ear_l_fold: f32,
    pub ear_r_pitch: f32,
    pub ear_r_splay: f32,
    pub ear_r_fold: f32,

    pub foot_fl: Vec3,
    pub foot_fr: Vec3,
    pub foot_bl: Vec3,
    pub foot_br: Vec3,
    pub spread_fl: f32,
    pub spread_fr: f32,
    pub spread_bl: f32,
    pub spread_br: f32,

    // Tail pose curve parameters
    pub tail_lift: f32,
    pub tail_side: f32,
    pub tail_curl_up: f32,
    pub tail_curl_side: f32,
    pub tail_wave_amp: f32,
    pub tail_wave_speed: f32,
    pub tail_wrap_ground: f32,
    pub tail_stiffness: f32,

    // Face
    pub eye_open: f32,
    pub eye_happy: f32,
    pub eye_dizzy: f32,
    pub eye_look: Vec2,
    pub pupil_dilate: f32,
    pub mouth_open: f32,
    pub tongue_out: f32,
    pub purr_vib: f32,

    pub shadow_alpha: f32,
    pub shadow_scale: f32,
}

impl Default for PoseParams {
    fn default() -> Self {
        Self::sit_base(0.0)
    }
}

impl PoseParams {
    /// Upright attentive Q-chibi blind-box seated pose (compact short-limb proportions).
    pub fn sit_base(time: f32) -> Self {
        let br = (time * 2.0).sin() * 0.85 + (time * 4.0).sin() * 0.15;
        let sway = (time * 0.72).sin() * 0.40;
        let spine = [
            Vec3::new(0.0, 12.6, -9.2),                         // 0 pelvis
            Vec3::new(sway * 0.10, 15.5 + br * 0.16, -5.6),     // 1 sacrum
            Vec3::new(sway * 0.20, 18.5 + br * 0.30, -1.8),     // 2 lumbar
            Vec3::new(sway * 0.32, 21.5 + br * 0.55, 2.2),      // 3 mid thorax
            Vec3::new(sway * 0.40, 24.4 + br * 0.80, 6.2),      // 4 chest
            Vec3::new(sway * 0.25, 30.8 + br * 0.70, 7.6),      // 5 shoulder
            Vec3::new(sway * 0.12, 37.2 + br * 0.55, 8.8),      // 6 neck top
        ];
        Self {
            root_pitch: 0.0,
            root_roll: 0.0,
            root_y: 0.0,
            squash: 1.0,
            spine,
            spine_r_mul: [1.02, 1.02, 1.0, 1.02, 1.02, 0.98, 0.96],
            head_pos: Vec3::new(sway * 0.18, 46.2 + br * 1.0, 10.6),
            head_pitch: 0.0,
            head_yaw: 0.0,
            head_roll: 0.06 * (time * 0.72).sin() * 0.4,
            head_squash: 0.0,
            ear_l_pitch: 0.08,
            ear_l_splay: 0.0,
            ear_l_fold: 0.0,
            ear_r_pitch: 0.08,
            ear_r_splay: 0.0,
            ear_r_fold: 0.0,
            foot_fl: Vec3::new(6.2, 4.2, 11.8),
            foot_fr: Vec3::new(-6.2, 4.2, 11.8),
            foot_bl: Vec3::new(9.6, 4.2, -6.2),
            foot_br: Vec3::new(-9.6, 4.2, -6.2),
            spread_fl: 0.0,
            spread_fr: 0.0,
            spread_bl: 0.0,
            spread_br: 0.0,
            tail_lift: -0.18,
            tail_side: 1.02,
            tail_curl_up: 0.14,
            tail_curl_side: 2.02,
            tail_wave_amp: 0.10,
            tail_wave_speed: 1.45,
            tail_wrap_ground: 1.0,
            tail_stiffness: 48.0,
            eye_open: 1.0,
            eye_happy: 0.0,
            eye_dizzy: 0.0,
            eye_look: Vec2::ZERO,
            pupil_dilate: 0.42,
            mouth_open: 0.0,
            tongue_out: 0.0,
            purr_vib: 0.0,
            shadow_alpha: 0.24,
            shadow_scale: 0.94,
        }
    }

    /// Plump Q-chibi standing pose with rounded short legs & gentle single-arc tail.
    pub fn stand_base(time: f32) -> Self {
        let br = (time * 2.35).sin() * 0.85 + (time * 4.70).sin() * 0.15;
        let spine = [
            Vec3::new(0.0, 20.8, -12.6),
            Vec3::new(0.0, 21.0 + br * 0.18, -8.0),
            Vec3::new(0.0, 20.8 + br * 0.35, -1.0),
            Vec3::new(0.0, 21.1 + br * 0.60, 5.2),
            Vec3::new(0.0, 21.6 + br * 0.95, 10.8),
            Vec3::new(0.0, 27.2 + br * 0.90, 13.0),
            Vec3::new(0.0, 33.2 + br * 0.80, 14.6),
        ];
        Self {
            root_pitch: 0.0,
            root_roll: 0.0,
            root_y: 0.0,
            squash: 1.0,
            spine,
            spine_r_mul: [1.02, 1.0, 0.96, 0.98, 1.02, 0.98, 0.95],
            head_pos: Vec3::new(0.0, 42.4 + br * 1.1, 16.6),
            head_pitch: 0.04 * (time * 1.35).sin(),
            head_yaw: 0.0,
            head_roll: 0.05 * (time * 0.85).sin(),
            head_squash: 0.0,
            ear_l_pitch: 0.10,
            ear_l_splay: 0.0,
            ear_l_fold: 0.0,
            ear_r_pitch: 0.10,
            ear_r_splay: 0.0,
            ear_r_fold: 0.0,
            foot_fl: Vec3::new(8.2, 4.2, 13.0),
            foot_fr: Vec3::new(-8.2, 4.2, 13.0),
            foot_bl: Vec3::new(8.4, 4.2, -13.8),
            foot_br: Vec3::new(-8.4, 4.2, -13.8),
            spread_fl: 0.0,
            spread_fr: 0.0,
            spread_bl: 0.0,
            spread_br: 0.0,
            tail_lift: 0.42 + 0.06 * (time * 1.75).sin(),
            tail_side: 0.16 * (time * 1.65).sin(),
            tail_curl_up: 0.30 + 0.04 * (time * 2.1).sin(),
            tail_curl_side: 0.0,
            tail_wave_amp: 0.14,
            tail_wave_speed: 2.0,
            tail_wrap_ground: 0.0,
            tail_stiffness: 58.0,
            eye_open: 1.0,
            eye_happy: 0.0,
            eye_dizzy: 0.0,
            eye_look: Vec2::ZERO,
            pupil_dilate: 0.42,
            mouth_open: 0.0,
            tongue_out: 0.0,
            purr_vib: 0.0,
            shadow_alpha: 0.24,
            shadow_scale: 1.0,
        }
    }

    pub fn lerp(&self, other: &Self, t: f32) -> Self {
        let t = t.clamp(0.0, 1.0);
        let mut spine = [Vec3::ZERO; SPINE_COUNT];
        let mut spine_r_mul = [1.0; SPINE_COUNT];
        for i in 0..SPINE_COUNT {
            spine[i] = self.spine[i].lerp(other.spine[i], t);
            spine_r_mul[i] = self.spine_r_mul[i] + (other.spine_r_mul[i] - self.spine_r_mul[i]) * t;
        }
        let lf = |a: f32, b: f32| a + (b - a) * t;
        Self {
            root_pitch: lf(self.root_pitch, other.root_pitch),
            root_roll: lf(self.root_roll, other.root_roll),
            root_y: lf(self.root_y, other.root_y),
            squash: lf(self.squash, other.squash),
            spine,
            spine_r_mul,
            head_pos: self.head_pos.lerp(other.head_pos, t),
            head_pitch: lf(self.head_pitch, other.head_pitch),
            head_yaw: lf(self.head_yaw, other.head_yaw),
            head_roll: lf(self.head_roll, other.head_roll),
            head_squash: lf(self.head_squash, other.head_squash),
            ear_l_pitch: lf(self.ear_l_pitch, other.ear_l_pitch),
            ear_l_splay: lf(self.ear_l_splay, other.ear_l_splay),
            ear_l_fold: lf(self.ear_l_fold, other.ear_l_fold),
            ear_r_pitch: lf(self.ear_r_pitch, other.ear_r_pitch),
            ear_r_splay: lf(self.ear_r_splay, other.ear_r_splay),
            ear_r_fold: lf(self.ear_r_fold, other.ear_r_fold),
            foot_fl: self.foot_fl.lerp(other.foot_fl, t),
            foot_fr: self.foot_fr.lerp(other.foot_fr, t),
            foot_bl: self.foot_bl.lerp(other.foot_bl, t),
            foot_br: self.foot_br.lerp(other.foot_br, t),
            spread_fl: lf(self.spread_fl, other.spread_fl),
            spread_fr: lf(self.spread_fr, other.spread_fr),
            spread_bl: lf(self.spread_bl, other.spread_bl),
            spread_br: lf(self.spread_br, other.spread_br),
            tail_lift: lf(self.tail_lift, other.tail_lift),
            tail_side: lf(self.tail_side, other.tail_side),
            tail_curl_up: lf(self.tail_curl_up, other.tail_curl_up),
            tail_curl_side: lf(self.tail_curl_side, other.tail_curl_side),
            tail_wave_amp: lf(self.tail_wave_amp, other.tail_wave_amp),
            tail_wave_speed: lf(self.tail_wave_speed, other.tail_wave_speed),
            tail_wrap_ground: lf(self.tail_wrap_ground, other.tail_wrap_ground),
            tail_stiffness: lf(self.tail_stiffness, other.tail_stiffness),
            eye_open: lf(self.eye_open, other.eye_open),
            eye_happy: lf(self.eye_happy, other.eye_happy),
            eye_dizzy: lf(self.eye_dizzy, other.eye_dizzy),
            eye_look: self.eye_look.lerp(other.eye_look, t),
            pupil_dilate: lf(self.pupil_dilate, other.pupil_dilate),
            mouth_open: lf(self.mouth_open, other.mouth_open),
            tongue_out: lf(self.tongue_out, other.tongue_out),
            purr_vib: lf(self.purr_vib, other.purr_vib),
            shadow_alpha: lf(self.shadow_alpha, other.shadow_alpha),
            shadow_scale: lf(self.shadow_scale, other.shadow_scale),
        }
    }
}

fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Build a smooth, kink-free 7-segment spine from pelvis, chest, and neck anchors
/// with optional lumbar arch/sag (`mid_arch`) and subtle lateral sway (`sway_x`).
fn smooth_spine_7(pelvis: Vec3, chest: Vec3, neck: Vec3, mid_arch: f32, sway_x: f32) -> [Vec3; SPINE_COUNT] {
    let mid = pelvis.lerp(chest, 0.5) + Vec3::new(0.0, mid_arch, 0.0);
    [
        pelvis + Vec3::new(-sway_x * 0.6, 0.0, 0.0),
        pelvis.lerp(mid, 0.5) + Vec3::new(-sway_x * 0.3, mid_arch * 0.25, 0.0),
        mid,
        mid.lerp(chest, 0.5) + Vec3::new(sway_x * 0.4, mid_arch * 0.25, 0.0),
        chest + Vec3::new(sway_x * 0.7, 0.0, 0.0),
        chest.lerp(neck, 0.5) + Vec3::new(sway_x * 0.45, 0.0, 0.0),
        neck + Vec3::new(sway_x * 0.25, 0.0, 0.0),
    ]
}

/// 1:1 port of v1.0 `CatRig3D.StepFoot`: 58% steady stance push (zero foot slide)
/// + 42% curved swing lift & soft paw tuck.
fn step_foot(base_x: f32, base_z: f32, phase: f32, stride_z: f32, lift_y: f32) -> Vec3 {
    let u = (phase / (2.0 * PI)).rem_euclid(1.0);
    let (z, y) = if u < 0.58 {
        let st = u / 0.58;
        (base_z + (1.0 - 2.0 * st) * stride_z, 4.2)
    } else {
        let sw = (u - 0.58) / 0.42;
        let smooth_sw = sw * sw * (3.0 - 2.0 * sw);
        let arc = (sw * PI).sin().max(0.0);
        (
            base_z + (-1.0 + 2.0 * smooth_sw) * stride_z,
            4.2 + arc.powf(0.85) * lift_y,
        )
    };
    Vec3::new(base_x, y, z)
}

/// Evaluate the target `PoseParams` for a given action, elapsed action time, and global time.
///
/// Locomotion (`Walk` / `Trot` / `Gallop`) strictly uses `walk_phase` integrated from real
/// displacement (zero foot sliding and zero phase pops during acceleration/deceleration!).
pub fn sample_action_pose(
    action: CatAction,
    action_time: f32,
    global_time: f32,
    walk_phase: f32,
    speed_norm: f32,
    bank_roll: f32,
    look_offset: Vec2,
    swing_angle: f32,
    air_height_norm: f32,
    audio_vibe: AudioVibeInput,
) -> PoseParams {
    sample_action_pose_ext(
        action,
        action_time,
        global_time,
        walk_phase,
        speed_norm,
        bank_roll,
        look_offset,
        swing_angle,
        air_height_norm,
        audio_vibe,
        0,
    )
}

/// Extended pose synthesis passing `typing_hand` (`0=left, 1=right, 2=both stamp, 3=backspace scratch`;
/// for `SocialPlayTap`, `0=initiator paw boop, 1=responder shy duck`).
#[allow(clippy::too_many_arguments)]
pub fn sample_action_pose_ext(
    action: CatAction,
    action_time: f32,
    global_time: f32,
    walk_phase: f32,
    speed_norm: f32,
    bank_roll: f32,
    look_offset: Vec2,
    swing_angle: f32,
    air_height_norm: f32,
    audio_vibe: AudioVibeInput,
    typing_hand: u8,
) -> PoseParams {
    match action {
        CatAction::IdleSit => {
            let mut p = PoseParams::sit_base(global_time);
            p.eye_look = look_offset;
            p.head_yaw += look_offset.x * 0.28;
            p.head_pitch -= look_offset.y * 0.16;
            p
        }

        CatAction::IdleStand => {
            let mut p = PoseParams::stand_base(global_time);
            p.eye_look = look_offset;
            p.head_yaw += look_offset.x * 0.28;
            p.head_pitch -= look_offset.y * 0.16;
            p
        }

        CatAction::LieDown => {
            // 1:1 v1.0 CatState.LieDown (1.6s smooth transition from Sit to Sleep)
            let u = smoothstep(0.0, 1.6, action_time);
            let sit = sample_action_pose_ext(
                CatAction::IdleSit,
                action_time,
                global_time,
                0.0,
                0.0,
                0.0,
                Vec2::ZERO,
                0.0,
                0.0,
                audio_vibe,
                0,
            );
            let sleep = sample_action_pose_ext(
                CatAction::Sleep,
                action_time,
                global_time,
                0.0,
                0.0,
                0.0,
                Vec2::ZERO,
                0.0,
                0.0,
                audio_vibe,
                0,
            );
            let mut p = sit.lerp(&sleep, u);
            p.eye_open = (1.0 - u * 1.25).clamp(0.0, 1.0);
            p
        }

        CatAction::Sleep => {
            // 1:1 v1.0 CatState.Sleep side-curled relaxed nap
            let br = (global_time * 1.55).sin();
            let mut p = PoseParams::sit_base(global_time);
            p.spine = [
                Vec3::new(0.0, 10.5 + br * 0.6, -11.0),
                Vec3::new(0.6, 10.9 + br * 0.7, -5.5),
                Vec3::new(1.0, 11.4 + br * 0.78, -2.0),
                Vec3::new(0.8, 11.9 + br * 0.85, 2.2),
                Vec3::new(0.0, 12.2 + br * 0.9, 6.0),
                Vec3::new(1.2, 14.0 + br * 0.75, 10.5),
                Vec3::new(2.2, 15.8 + br * 0.6, 14.8),
            ];
            p.spine_r_mul = [1.04, 1.04, 1.0, 1.02, 1.04, 0.96, 0.92];
            p.head_pos = Vec3::new(3.5, 17.5 + br * 0.5, 18.5);
            p.head_yaw = -0.38;
            p.head_pitch = 0.28;
            p.head_roll = 0.22;
            p.ear_l_pitch = -0.22;
            p.ear_r_pitch = -0.22;
            p.foot_fl = Vec3::new(7.5, 4.2, 14.0);
            p.foot_fr = Vec3::new(-6.5, 4.2, 13.0);
            p.foot_bl = Vec3::new(10.5, 4.2, -9.0);
            p.foot_br = Vec3::new(-10.5, 4.2, -9.0);
            p.tail_lift = -0.26;
            p.tail_side = 0.92;
            p.tail_curl_up = 0.10;
            p.tail_curl_side = 1.75;
            p.tail_wave_amp = 0.03;
            p.tail_wave_speed = 1.2;
            p.tail_wrap_ground = 1.0;
            p.eye_open = 0.0;
            p.eye_happy = 0.35;
            p.shadow_scale = 1.12;
            p.shadow_alpha = 0.28;
            p
        }

        CatAction::WindowPeek => {
            // 1:1 v1.0 CatState.WindowPeek: Stage 1 plump rim sit -> Stage 2 tucked loaf with dangling single-arc tail
            let br = (global_time * 2.1).sin();
            let loaf = smoothstep(3.2, 4.6, action_time);
            let pelvis_y = 13.8 - loaf * 3.4;
            let pelvis_z = -9.8 - loaf * 1.8;
            let chest_y = 25.4 - loaf * 8.4 + br * 0.80;
            let chest_z = 6.2 + loaf * 2.0;
            let mid_y = (pelvis_y + chest_y) * 0.5;
            let mid_z = (pelvis_z + chest_z) * 0.5;

            let mut p = PoseParams::sit_base(global_time);
            p.spine = [
                Vec3::new(0.0, pelvis_y, pelvis_z),
                Vec3::new(0.0, pelvis_y * 0.65 + mid_y * 0.35, pelvis_z * 0.65 + mid_z * 0.35),
                Vec3::new(0.0, mid_y, mid_z),
                Vec3::new(0.0, mid_y * 0.45 + chest_y * 0.55, mid_z * 0.45 + chest_z * 0.55),
                Vec3::new(0.0, chest_y, chest_z),
                Vec3::new(0.0, chest_y + (5.6 - loaf * 1.4), chest_z + 2.0),
                Vec3::new(0.0, chest_y + (11.2 - loaf * 2.4), chest_z + 3.4),
            ];
            p.spine_r_mul = [1.06, 1.06, 1.02, 1.04, 1.06, 0.98, 0.94];
            p.head_pos = Vec3::new(0.0, 45.2 - loaf * 10.8 + br * 0.95, 12.6 + loaf * 2.8);
            p.squash = 1.0 - loaf * 0.04;
            p.head_yaw = (look_offset.x * 0.65).clamp(-0.68, 0.68);
            p.head_pitch = (-0.12 - loaf * 0.08 + look_offset.y * 0.30).clamp(-0.38, 0.28);
            p.head_roll = (-look_offset.x * 0.16 + (global_time * 1.05).sin() * 0.06).clamp(-0.22, 0.22);
            p.ear_l_pitch = -0.06 * loaf;
            p.ear_r_pitch = -0.06 * loaf;
            p.ear_l_splay = 0.08 * loaf;
            p.ear_r_splay = 0.08 * loaf;
            p.foot_fl = Vec3::new(6.2 + loaf * 0.6, 4.2, 13.4 + loaf * 1.0);
            p.foot_fr = Vec3::new(-6.2 - loaf * 0.6, 4.2, 13.4 + loaf * 1.0);
            p.foot_bl = Vec3::new(9.6 + loaf * 1.0, 4.2, -7.2 - loaf * 1.4);
            p.foot_br = Vec3::new(-9.6 - loaf * 1.0, 4.2, -7.2 - loaf * 1.4);

            let sway = (global_time * 1.55).sin();
            let sit_tail_lift = -0.22;
            let sit_tail_side = -0.82 + 0.08 * sway;
            let sit_tail_curl_side = -1.65;
            let loaf_tail_lift = -0.78;
            let loaf_tail_side = -0.52 + 0.28 * sway;
            let loaf_tail_curl_side = -0.45 + 0.18 * (global_time * 1.55).cos();
            p.tail_lift = sit_tail_lift + (loaf_tail_lift - sit_tail_lift) * loaf;
            p.tail_side = sit_tail_side + (loaf_tail_side - sit_tail_side) * loaf;
            p.tail_curl_up = 0.14 + 0.12 * loaf;
            p.tail_curl_side = sit_tail_curl_side + (loaf_tail_curl_side - sit_tail_curl_side) * loaf;
            p.tail_wave_amp = 0.12 + 0.14 * loaf;
            p.tail_wave_speed = 1.9;
            p.tail_wrap_ground = if loaf > 0.3 { 0.0 } else { 1.0 };
            p.eye_open = 1.0;
            p.eye_look = look_offset;
            p.shadow_scale = 1.0 + loaf * 0.08;
            p.shadow_alpha = 0.26;
            p
        }

        CatAction::Walk | CatAction::Trot => {
            // Plump chibi blind-box gait: crisp 4-beat pitter-patter walk -> bouncy 2-beat trot.
            // Level rounded backline, grounded short paws, gentle single-arc tail (zero frog-knee or pitch-up!).
            let sp = speed_norm.clamp(0.0, 1.0);
            let trot = smoothstep(0.25, 0.90, sp);
            let ph = walk_phase;
            let sin_ph = ph.sin();
            let cos_ph = ph.cos();
            let dbl_sin = (ph * 2.0).sin();
            let bob = (0.5 - 0.5 * (ph * 2.0).cos()) * (1.6 + trot * 1.4);
            let sway = sin_ph * (0.07 - trot * 0.02);
            let spine_x = sin_ph * (1.0 - trot * 0.3);
            let spine_flex = dbl_sin * (0.45 + trot * 0.65);

            let pelvis_y = 20.6 + bob * 0.28 - spine_flex * 0.18;
            let pelvis_z = -12.8 - trot * 0.6;
            let chest_y = 21.2 + bob * 0.35 + spine_flex * 0.22;
            let chest_z = 11.2 + trot * 0.8;

            let p_fl = ph;
            let p_fr = ph + PI;
            let stance_fl = (-p_fl.cos()).max(0.0);
            let stance_fr = (-p_fr.cos()).max(0.0);
            let scapula_lift = (stance_fl + stance_fr) * (0.35 + trot * 0.30);

            let spine = smooth_spine_7(
                Vec3::new(0.0, pelvis_y, pelvis_z),
                Vec3::new(0.0, chest_y + scapula_lift * 0.30, chest_z),
                Vec3::new(0.0, chest_y + 10.6 + scapula_lift * 0.20, chest_z + 4.2),
                -0.25,
                spine_x,
            );

            let stride_f = 5.6 + sp * 2.6;
            let stride_b = 5.4 + sp * 2.6;
            let lift_f = 3.2 + sp * 1.4;
            let lift_b = 3.0 + sp * 1.3;
            let diag_lag = 0.52 - trot * 0.34;

            let mut p = PoseParams::stand_base(global_time);
            p.root_y = bob * (0.28 + trot * 0.16);
            p.root_pitch = 0.015 + trot * 0.015 - dbl_sin * (0.012 + trot * 0.014);
            p.root_roll = bank_roll.clamp(-0.20, 0.20);
            p.squash = 1.0 + dbl_sin * (0.014 + trot * 0.022);
            p.spine = spine;
            p.spine_r_mul = [1.02, 0.98, 0.94, 0.96, 1.02, 0.97, 0.94];
            p.head_pos = Vec3::new(spine_x * 0.30, 41.8 - trot * 1.0 + bob * 0.25, 17.8 + trot * 1.4);
            p.head_pitch = 0.03 + trot * 0.03 + cos_ph * 0.025;
            p.head_yaw = (look_offset.x * 0.26 - bank_roll * 0.42).clamp(-0.34, 0.34);
            p.head_roll = -sway * 0.40 - bank_roll * 0.30;
            p.ear_l_pitch = -0.14 * trot;
            p.ear_r_pitch = -0.14 * trot;
            p.ear_l_splay = 0.06 * trot;
            p.ear_r_splay = 0.06 * trot;
            p.foot_fl = step_foot(8.0, 13.2 + trot * 0.4, p_fl, stride_f, lift_f);
            p.foot_br = step_foot(-8.2, -13.8 - trot * 0.4, p_fl + diag_lag, stride_b, lift_b);
            p.foot_fr = step_foot(-8.0, 13.2 + trot * 0.4, p_fr, stride_f, lift_f);
            p.foot_bl = step_foot(8.2, -13.8 - trot * 0.4, p_fr + diag_lag, stride_b, lift_b);
            p.tail_lift = 0.44 - trot * 0.14;
            p.tail_side = sin_ph * (0.14 - trot * 0.04) + (-bank_roll * 0.55).clamp(-0.28, 0.28);
            p.tail_curl_up = 0.30 - trot * 0.08;
            p.tail_curl_side = 0.0;
            p.tail_wave_amp = 0.14 + trot * 0.06;
            p.tail_wave_speed = 2.4 + sp * 0.9;
            p.tail_wrap_ground = 0.0;
            p.tail_stiffness = 72.0;
            p.eye_open = 1.0;
            p.pupil_dilate = 0.60 + trot * 0.14;
            p.eye_look = look_offset;
            p.shadow_scale = 1.0 - bob * 0.018;
            p.shadow_alpha = (0.24 - bob * 0.008).max(0.16);
            p
        }

        CatAction::Gallop => {
            // Chibi blind-box joyful sprint: brisk short-leg pitter-patter with level bouncy torso
            // (zero rearing chest-up motorcycle pose, zero exaggerated airborne split!).
            let ph = walk_phase * 1.12;
            let bound = ph.sin();
            let stretch = ph.cos();
            let air = (ph + 0.35).sin().max(0.0).powf(0.85);

            let pelvis_z = -12.8 - stretch * 1.5;
            let pelvis_y = 20.6 + air * 1.0 - bound * 0.55;
            let chest_z = 11.8 + stretch * 1.6;
            let chest_y = 21.0 + air * 1.1 + bound * 0.55;
            let scapula_lift = ph.sin().max(0.0) * 0.55;

            let spine = smooth_spine_7(
                Vec3::new(0.0, pelvis_y, pelvis_z),
                Vec3::new(0.0, chest_y + scapula_lift * 0.30, chest_z),
                Vec3::new(0.0, chest_y + 10.0 + scapula_lift * 0.20, chest_z + 4.8),
                -0.30 + bound * 0.25,
                0.0,
            );

            let mut p = PoseParams::stand_base(global_time);
            p.root_y = air * 2.8;
            p.root_pitch = 0.02 - bound * 0.038;
            p.root_roll = (bank_roll + ph.sin() * 0.035).clamp(-0.22, 0.22);
            p.squash = 1.0 + stretch * 0.045;
            p.spine = spine;
            p.spine_r_mul = [1.0, 0.96, 0.92, 0.95, 1.02, 0.96, 0.92];
            p.head_pos = Vec3::new(0.0, 39.2 + air * 1.0 + bound * 0.4, 19.6 + stretch * 1.2);
            p.head_pitch = 0.06 + bound * 0.03;
            p.head_yaw = (look_offset.x * 0.18 - bank_roll * 0.45).clamp(-0.24, 0.24);
            p.head_roll = -bank_roll * 0.30;
            p.ear_l_pitch = -0.36;
            p.ear_r_pitch = -0.36;
            p.ear_l_splay = 0.22;
            p.ear_r_splay = 0.22;
            p.foot_fl = step_foot(8.0, 13.8, ph, 8.8, 4.6);
            p.foot_fr = step_foot(-8.0, 13.8, ph + 0.55, 8.8, 4.6);
            p.foot_bl = step_foot(8.2, -14.0, ph + PI, 8.8, 4.6);
            p.foot_br = step_foot(-8.2, -14.0, ph + PI + 0.55, 8.8, 4.6);
            p.tail_lift = 0.24 + bound * 0.06;
            p.tail_side = (-bank_roll * 0.65).clamp(-0.32, 0.32);
            p.tail_curl_up = 0.24;
            p.tail_curl_side = 0.0;
            p.tail_wave_amp = 0.16;
            p.tail_wave_speed = 3.2;
            p.tail_wrap_ground = 0.0;
            p.tail_stiffness = 78.0;
            p.eye_open = 1.0;
            p.pupil_dilate = 0.84;
            p.eye_look = look_offset;
            p.shadow_scale = 1.0 - air * 0.10;
            p.shadow_alpha = (0.24 - air * 0.05).max(0.15);
            p
        }

        CatAction::BrakeCrouch => {
            // Cozy level low-center gentle stop: all 4 short paws firmly planted on ground!
            let mut p = PoseParams::stand_base(global_time);
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 17.6, -12.4),
                Vec3::new(0.0, 18.6, 10.6),
                Vec3::new(0.0, 29.4, 14.4),
                -0.2,
                0.0,
            );
            p.spine_r_mul = [1.04, 1.02, 0.98, 1.00, 1.04, 0.98, 0.94];
            p.root_pitch = 0.02;
            p.squash = 0.92;
            p.head_pos = Vec3::new(0.0, 37.8, 16.2);
            p.head_pitch = -0.06;
            p.foot_fl = Vec3::new(8.0, 4.2, 14.5);
            p.foot_fr = Vec3::new(-8.0, 4.2, 14.5);
            p.foot_bl = Vec3::new(8.6, 4.2, -12.6);
            p.foot_br = Vec3::new(-8.6, 4.2, -12.6);
            p.tail_lift = 0.42;
            p.tail_side = 0.0;
            p.tail_curl_up = 0.28;
            p.tail_curl_side = 0.0;
            p.tail_wave_amp = 0.12;
            p.tail_wrap_ground = 0.0;
            p.tail_stiffness = 68.0;
            p.eye_look = look_offset;
            p.pupil_dilate = 0.62;
            p.shadow_scale = 1.06;
            p
        }

        CatAction::BrakeSkid => {
            // Cute grounded low-center skid stop: level torso, all 4 paws planted forward-bracing,
            // playful airplane ears, smooth single-arc balance tail (zero rearing / floating front paws!).
            let whip = (action_time * 6.5).sin();
            let mut p = PoseParams::stand_base(global_time);
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 16.4, -12.6),
                Vec3::new(0.0, 17.4, 10.8),
                Vec3::new(0.0, 27.6, 14.4),
                -0.25,
                0.0,
            );
            p.spine_r_mul = [1.06, 1.03, 0.98, 1.00, 1.05, 0.98, 0.94];
            p.root_pitch = 0.03;
            p.root_roll = (-bank_roll * 0.65).clamp(-0.18, 0.18);
            p.squash = 0.88;
            p.head_pos = Vec3::new(0.0, 35.8, 16.0);
            p.head_pitch = -0.08;
            p.ear_l_fold = 0.58;
            p.ear_r_fold = 0.58;
            p.ear_l_splay = 0.45;
            p.ear_r_splay = 0.45;
            p.foot_fl = Vec3::new(8.4, 4.2, 15.8);
            p.foot_fr = Vec3::new(-8.4, 4.2, 15.8);
            p.foot_bl = Vec3::new(8.8, 4.2, -12.6);
            p.foot_br = Vec3::new(-8.8, 4.2, -12.6);
            p.spread_fl = 0.45;
            p.spread_fr = 0.45;
            p.tail_lift = 0.46;
            p.tail_side = whip * 0.42;
            p.tail_curl_side = 0.0;
            p.tail_curl_up = 0.24;
            p.tail_wave_amp = 0.16;
            p.tail_wave_speed = 5.5;
            p.tail_wrap_ground = 0.0;
            p.tail_stiffness = 74.0;
            p.pupil_dilate = 0.84;
            p.eye_look = look_offset;
            p.shadow_scale = 1.12;
            p.shadow_alpha = 0.28;
            p
        }

        // Phase 2: Nape-lift carried pendulum swing (ears folded, front paws tucked, hind legs kicking)
        CatAction::Carried => {
            let kick = (global_time * 7.8).sin();
            let sw = swing_angle.clamp(-0.34, 0.34);
            let mut p = PoseParams::sit_base(global_time);
            p.root_roll = sw;
            p.root_y = 6.0;
            p.squash = 1.12;
            p.spine = [
                Vec3::new(sw * 5.5, 10.0, -6.2),
                Vec3::new(sw * 4.4, 15.2, -4.8),
                Vec3::new(sw * 3.2, 20.8, -3.0),
                Vec3::new(sw * 2.0, 26.4, -0.8),
                Vec3::new(sw * 1.0, 31.8, 1.8),
                Vec3::new(0.0, 37.2, 3.6),
                Vec3::new(0.0, 41.8, 4.8),
            ];
            p.spine_r_mul = [1.04, 0.96, 0.92, 0.95, 1.00, 0.96, 0.93];
            p.head_pos = Vec3::new(-sw * 1.4, 46.2, 6.2);
            p.head_pitch = 0.14;
            p.head_roll = -sw * 0.65;
            p.ear_l_fold = 0.78;
            p.ear_r_fold = 0.78;
            p.ear_l_splay = 0.45;
            p.ear_r_splay = 0.45;
            p.foot_fl = Vec3::new(5.6, 22.0, 11.5);
            p.foot_fr = Vec3::new(-5.6, 22.0, 11.5);
            p.foot_bl = Vec3::new(6.8, 2.2 + kick.max(0.0) * 4.6, -5.6 + kick * 3.0);
            p.foot_br = Vec3::new(-6.8, 2.2 + (-kick).max(0.0) * 4.6, -5.6 - kick * 3.0);
            p.tail_lift = -0.52;
            p.tail_side = 1.24 + sw * 0.32 + 0.14 * (global_time * 3.0).sin();
            p.tail_curl_up = 0.34 + 0.06 * (global_time * 3.0).cos();
            p.tail_curl_side = 0.22 + sw * 0.25;
            p.tail_wave_amp = 0.16;
            p.tail_wave_speed = 3.8;
            p.tail_wrap_ground = 0.0;
            p.tail_stiffness = 46.0;
            p.eye_open = 1.0;
            p.pupil_dilate = 0.88;
            p.eye_look = Vec2::new(0.0, 0.25);
            p.shadow_alpha = 0.12;
            p.shadow_scale = 0.72;
            p
        }

        // Phase 2: Gravity free-fall with cute short-paw airborne flutter & dynamic shadow
        CatAction::Falling => {
            let flutter = (global_time * 12.5).sin();
            let h = air_height_norm.clamp(0.0, 1.0);
            let mut p = PoseParams::stand_base(global_time);
            p.root_roll = swing_angle.clamp(-0.26, 0.26);
            p.root_pitch = 0.04;
            p.root_y = 4.5;
            p.squash = 1.04 + h * 0.06;
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 19.6, -12.4),
                Vec3::new(0.0, 20.6, 10.6),
                Vec3::new(0.0, 31.2, 14.4),
                1.0,
                0.0,
            );
            p.head_pos = Vec3::new(0.0, 39.2, 16.6);
            p.head_pitch = 0.14;
            p.ear_l_fold = 0.56;
            p.ear_r_fold = 0.56;
            p.foot_fl = Vec3::new(9.2, 6.2 + flutter.max(0.0) * 3.2, 13.8);
            p.foot_fr = Vec3::new(-9.2, 6.2 + (-flutter).max(0.0) * 3.2, 13.8);
            p.foot_bl = Vec3::new(9.4, 5.4 + (-flutter).max(0.0) * 3.4, -12.8);
            p.foot_br = Vec3::new(-9.4, 5.4 + flutter.max(0.0) * 3.4, -12.8);
            p.spread_fl = 0.72;
            p.spread_fr = 0.72;
            p.tail_lift = 0.55;
            p.tail_curl_up = 0.22;
            p.tail_curl_side = 0.0;
            p.tail_wave_amp = 0.22;
            p.tail_wave_speed = 7.5;
            p.tail_wrap_ground = 0.0;
            p.tail_stiffness = 52.0;
            p.pupil_dilate = 0.88;
            p.eye_open = 1.0;
            p.shadow_alpha = (0.24 * (1.0 - h * 0.68)).max(0.05);
            p.shadow_scale = (1.02 - h * 0.42).max(0.45);
            p
        }

        // 2.0 Signature: Playful high-frequency butt-wiggle pounce ambush crouch!
        // Chest low, plump rear raised & wiggling side-to-side with subtle hind-paw micro-steps,
        // head laser-steady, radar ears forward, dilated 0.92 grape pupils, low rapid tail flick.
        CatAction::PounceCrouch => {
            let w_ph = global_time * 18.5;
            let wiggle = w_ph.sin();
            let step_l = wiggle.max(0.0);
            let step_r = (-wiggle).max(0.0);
            let mut p = PoseParams::stand_base(global_time);
            let mut sp = smooth_spine_7(
                Vec3::new(wiggle * 3.2, 22.8, -13.0),
                Vec3::new(0.0, 14.0, 9.6),
                Vec3::new(0.0, 23.4, 15.6),
                -0.8,
                0.0,
            );
            // Smoothly damp hip wiggle along lumbar so front chest & head stay laser-locked!
            sp[1].x = wiggle * 2.1;
            sp[2].x = wiggle * 0.9;
            sp[3].x = 0.0;
            sp[4].x = 0.0;
            p.spine = sp;
            p.spine_r_mul = [1.08, 1.04, 0.98, 1.00, 1.05, 0.98, 0.94];
            p.root_roll = wiggle * 0.08;
            p.squash = 0.92;
            p.head_pos = Vec3::new(0.0, 29.8, 18.4);
            p.head_pitch = -0.18;
            p.head_roll = -wiggle * 0.06; // counter-stabilize head like a real stalking cat!
            p.ear_l_pitch = 0.34;
            p.ear_r_pitch = 0.34;
            p.ear_l_splay = -0.05;
            p.ear_r_splay = -0.05;
            p.foot_fl = Vec3::new(7.8, 4.2, 15.2);
            p.foot_fr = Vec3::new(-7.8, 4.2, 15.2);
            p.foot_bl = Vec3::new(8.6 + wiggle * 0.9, 4.2 + step_l * 1.4, -12.6 + step_l * 0.8);
            p.foot_br = Vec3::new(-8.6 + wiggle * 0.9, 4.2 + step_r * 1.4, -12.6 + step_r * 0.8);
            p.tail_lift = 0.14;
            p.tail_side = -wiggle * 0.48;
            p.tail_curl_up = 0.22;
            p.tail_curl_side = 0.0;
            p.tail_wave_amp = 0.22;
            p.tail_wave_speed = 11.0;
            p.tail_wrap_ground = 0.0;
            p.tail_stiffness = 70.0;
            p.pupil_dilate = 0.92;
            p.eye_look = look_offset;
            p.shadow_scale = 1.10;
            p
        }

        // 2.0 Signature: Light forward-leaning chibi bunny-hop pounce leap (zero rearing back!)
        CatAction::PounceLeap => {
            let mut p = PoseParams::stand_base(global_time);
            p.root_y = 5.4;
            p.root_pitch = 0.07;
            p.squash = 1.07;
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 21.4, -13.8),
                Vec3::new(0.0, 20.4, 11.4),
                Vec3::new(0.0, 30.4, 16.4),
                0.7,
                0.0,
            );
            p.spine_r_mul = [1.02, 0.98, 0.94, 0.97, 1.02, 0.97, 0.94];
            p.head_pos = Vec3::new(0.0, 38.2, 19.2);
            p.head_pitch = 0.08;
            p.ear_l_pitch = 0.26;
            p.ear_r_pitch = 0.26;
            p.foot_fl = Vec3::new(7.2, 9.4, 19.0);
            p.foot_fr = Vec3::new(-7.2, 9.4, 19.0);
            p.foot_bl = Vec3::new(8.0, 7.6, -15.8);
            p.foot_br = Vec3::new(-8.0, 7.6, -15.8);
            p.spread_fl = 0.78;
            p.spread_fr = 0.78;
            p.tail_lift = 0.22;
            p.tail_curl_up = 0.22;
            p.tail_curl_side = 0.0;
            p.tail_wave_amp = 0.14;
            p.tail_wrap_ground = 0.0;
            p.tail_stiffness = 72.0;
            p.pupil_dilate = 0.92;
            p.eye_look = look_offset;
            p.shadow_alpha = 0.15;
            p.shadow_scale = 0.84;
            p
        }

        // DeskMew 2.0 Signature: Afternoon sunbeam belly-up mochi nap!
        // Lazy half-rolled supine sprawl exposing plush tummy, semi-tucked front paws twitching softly
        // in dream, blissful crescent smile eyes (eye_happy >= 0.85, eye_open <= 0.12), grounded slow tail tap.
        CatAction::SunbeamNap => {
            let br = (global_time * 1.45).sin();
            let dream_twitch = (global_time * 4.6).sin().powi(5) * 1.25;
            let tail_pat = (global_time * 1.35).sin();
            let mut p = PoseParams::sit_base(global_time);
            p.root_roll = 0.94;
            p.root_pitch = -0.06;
            p.root_y = -2.4;
            p.squash = 0.95;
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 11.4 + br * 0.45, -12.0),
                Vec3::new(0.0, 14.2 + br * 0.75, 8.0),
                Vec3::new(0.4, 18.8 + br * 0.55, 13.8),
                0.6,
                0.3,
            );
            p.spine_r_mul = [1.10, 1.10, 1.08, 1.13, 1.10, 1.00, 0.94];
            p.head_pos = Vec3::new(1.0, 22.4 + br * 0.45, 16.4);
            p.head_pitch = -0.18 + br * 0.03;
            p.head_yaw = 0.24;
            p.head_roll = -0.46;
            p.ear_l_pitch = -0.18;
            p.ear_r_pitch = -0.18;
            p.ear_l_fold = 0.22;
            p.ear_r_fold = 0.22;
            p.ear_l_splay = 0.26;
            p.ear_r_splay = 0.26;
            // Semi-tucked cozy front short paws hovering softly over plush exposed belly with tiny dream twitches
            p.foot_fl = Vec3::new(7.4, 19.2 + br * 0.65 + dream_twitch, 10.6);
            p.foot_fr = Vec3::new(-2.8, 15.0 + br * 0.50 - dream_twitch * 0.4, 14.0);
            p.spread_fl = 0.28 + dream_twitch.max(0.0) * 0.28;
            p.spread_fr = 0.22;
            // Relaxed sprawled hind short legs
            p.foot_bl = Vec3::new(9.6, 8.6 + br * 0.3, -10.2);
            p.foot_br = Vec3::new(-6.0, 6.0, -10.6);
            // Lazy grounded single-arc short tail gently patting the warm floor
            p.tail_lift = -0.18 + 0.09 * tail_pat;
            p.tail_side = 0.92 + 0.12 * tail_pat;
            p.tail_curl_up = 0.16;
            p.tail_curl_side = 1.38;
            p.tail_wave_amp = 0.12;
            p.tail_wave_speed = 1.3;
            p.tail_wrap_ground = 1.0;
            p.tail_stiffness = 38.0;
            p.eye_open = 0.08;
            p.eye_happy = 0.92;
            p.pupil_dilate = 0.28;
            p.purr_vib = 0.45;
            p.shadow_scale = 1.18;
            p.shadow_alpha = 0.28;
            p
        }

        // Phase 2: Chin scratch ecstatic purr (tilted-up chin, blissful crescent eyes, soft single-arc tail!)
        CatAction::ChinScratch => {
            let purr = (global_time * 28.0).sin() * 0.28;
            let sway = (global_time * 2.2).sin();
            let mut p = PoseParams::sit_base(global_time);
            p.spine[4].y += purr;
            p.spine[5].y += 1.0 + purr;
            p.spine[6].y += 1.5 + purr;
            p.head_pos = Vec3::new(sway * 0.55, 45.6 + purr, 11.4);
            p.head_pitch = -0.32;
            p.head_roll = sway * 0.12;
            p.head_yaw = sway * 0.08;
            p.ear_l_splay = 0.30;
            p.ear_r_splay = 0.30;
            p.ear_l_fold = 0.24;
            p.ear_r_fold = 0.24;
            p.tail_lift = 0.52;
            p.tail_curl_up = 0.30;
            p.tail_curl_side = 0.18 * sway;
            p.tail_side = 0.10 * sway;
            p.tail_wave_amp = 0.14;
            p.tail_wrap_ground = 0.0;
            p.eye_open = 0.14;
            p.eye_happy = 1.0;
            p.purr_vib = 1.0;
            p
        }

        // DeskMew 2.0: True 256-pt FFT 3-band real-time music vibe!
        // - bass_beat_impulse -> crisp smooth beat head-nod & soft chest bounce
        // - mid_smoothness    -> gentle fluid left-right groove sway (eyes closed front!)
        // - treble_sparkle    -> crisp single-ear cute flick (alternating side, never spastic!)
        CatAction::MusicVibe => {
            let bass = (audio_vibe.bass_beat_impulse * 0.85 + audio_vibe.bass_energy * 0.25).clamp(0.0, 1.0);
            let mid = (audio_vibe.mid_smoothness * 0.78 + audio_vibe.mid_energy * 0.30).clamp(0.0, 1.0);
            let treble = (audio_vibe.treble_sparkle * 0.85 + audio_vibe.treble_energy * 0.20).clamp(0.0, 1.0);
            let sway_wave = (global_time * 2.40).sin() * (0.35 + mid * 1.55);
            // Single-ear sparkle selector: gently switches ears every ~0.85s so only one ear flicks per sparkle
            let ear_side_sel = (global_time * 3.7).sin();
            let flick_l = if ear_side_sel >= 0.0 { treble } else { 0.0 };
            let flick_r = if ear_side_sel < 0.0 { treble } else { 0.0 };

            let mut p = PoseParams::sit_base(global_time);
            p.spine[2].x += sway_wave * 0.48;
            p.spine[3].x += sway_wave * 0.88;
            p.spine[3].y -= bass * 1.4;
            p.spine[4].x += sway_wave * 1.15;
            p.spine[4].y -= bass * 1.9;
            p.spine[5].x += sway_wave * 0.88;
            p.spine[5].y -= bass * 1.7;
            p.spine[6].x += sway_wave * 0.48;
            p.spine[6].y -= bass * 1.3;
            // Beat-locked smooth head nod facing straight ahead (NEVER staring sideways at cursor!)
            p.head_pos = Vec3::new(sway_wave * 0.95, 44.6 - bass * 2.6, 11.6);
            p.head_pitch = 0.04 + bass * 0.26;
            p.head_yaw = sway_wave * 0.08;
            p.head_roll = sway_wave * 0.16;
            // Crisp single-ear treble flick
            p.ear_l_pitch = 0.08 + flick_l * 0.46;
            p.ear_r_pitch = 0.08 + flick_r * 0.46;
            p.ear_l_splay = 0.10 + flick_l * 0.34;
            p.ear_r_splay = 0.10 + flick_r * 0.34;
            // Rhythmic single-arc short tail swaying with mid groove & bass bounce
            p.tail_lift = 0.46 + bass * 0.28;
            p.tail_side = sway_wave * 0.44;
            p.tail_curl_up = 0.26;
            p.tail_curl_side = 0.0;
            p.tail_wave_amp = 0.16 + mid * 0.10;
            p.tail_wave_speed = 2.5 + bass * 2.0;
            p.tail_wrap_ground = 0.0;
            p.tail_stiffness = 60.0;
            // IRON RULE: blissful crescent smile eyes (>= 0.82), gaze locked straight forward!
            p.eye_happy = 0.92;
            p.eye_open = 0.10;
            p.eye_look = Vec2::ZERO;
            p
        }

        // DeskMew 2.0: Speech/meeting/podcast quiet attentive listening!
        // Bright wide eyes (eye_open = 1.0), cute single-side head tilt, perked forward ears,
        // tail quietly resting & gently swaying on ground — NEVER dancing!
        CatAction::SpeechListen => {
            let breathe_tilt = (global_time * 0.65).sin();
            let mut p = PoseParams::sit_base(global_time);
            p.head_roll = 0.22 + breathe_tilt * 0.05;
            p.head_pitch = -0.05;
            p.head_yaw = look_offset.x * 0.16;
            p.ear_l_pitch = 0.30;
            p.ear_r_pitch = 0.26;
            p.ear_l_splay = -0.05;
            p.ear_r_splay = -0.05;
            p.tail_lift = -0.18;
            p.tail_side = 0.96 + 0.06 * breathe_tilt;
            p.tail_curl_up = 0.14;
            p.tail_curl_side = 1.85;
            p.tail_wave_amp = 0.08;
            p.tail_wave_speed = 1.1;
            p.tail_wrap_ground = 1.0;
            p.eye_open = 1.0;
            p.eye_happy = 0.0;
            p.pupil_dilate = 0.50;
            p.eye_look = look_offset * 0.42;
            p
        }

        // DeskMew 2.0: Local AI Thinking (curious tilted head, thoughtful slight squint, slow tail tip sway)
        CatAction::AiThinking => {
            let ponder = (global_time * 1.15).sin();
            let mut p = PoseParams::sit_base(global_time);
            p.head_roll = 0.26 + ponder * 0.05;
            p.head_pitch = -0.08 + ponder * 0.03;
            p.head_yaw = 0.08 * ponder;
            p.ear_l_pitch = 0.26;
            p.ear_r_pitch = 0.16;
            p.tail_lift = 0.34;
            p.tail_curl_up = 0.24;
            p.tail_curl_side = 0.28;
            p.tail_side = 0.20 * ponder;
            p.tail_wave_amp = 0.14;
            p.tail_wave_speed = 1.35;
            p.tail_wrap_ground = 0.0;
            p.eye_open = 0.64;
            p.eye_happy = 0.18;
            p.pupil_dilate = 0.48;
            p.eye_look = Vec2::new(0.24 * ponder, 0.22);
            p
        }

        // DeskMew 2.0: Local AI Coding (brisk alternating short-paw air-keyboard typing!)
        CatAction::AiCodingTap => {
            let tap = action_time * 12.2;
            let tap_l = tap.sin().max(0.0);
            let tap_r = (tap + PI).sin().max(0.0);
            let bob = (tap * 2.0).sin() * 0.42;
            let shoulder_sway = tap.sin() * 0.55;
            let mut p = PoseParams::sit_base(global_time);
            p.spine[3].x += shoulder_sway * 0.5;
            p.spine[4].x += shoulder_sway;
            p.spine[4].y -= 1.0 + bob * 0.35;
            p.spine[5].y -= 0.8;
            p.head_pos = Vec3::new(shoulder_sway * 0.25, 42.4 + bob, 13.4);
            p.head_pitch = 0.20;
            p.head_yaw = (tap * 0.25).sin() * 0.10;
            p.head_roll = -shoulder_sway * 0.08;
            p.foot_fl = Vec3::new(6.4, 4.2 + tap_l * 7.2, 14.8 + tap_l * 2.4);
            p.foot_fr = Vec3::new(-6.4, 4.2 + tap_r * 7.2, 14.8 + tap_r * 2.4);
            p.spread_fl = 0.45 * (1.0 - tap_l);
            p.spread_fr = 0.45 * (1.0 - tap_r);
            p.tail_lift = 0.36;
            p.tail_curl_up = 0.24;
            p.tail_curl_side = 0.0;
            p.tail_side = 0.18 * (tap * 0.25).sin();
            p.tail_wave_amp = 0.14;
            p.tail_wave_speed = 3.2;
            p.tail_wrap_ground = 0.0;
            p.eye_open = 1.0;
            p.pupil_dilate = 0.66;
            p.eye_look = Vec2::new(0.0, -0.32);
            p
        }

        // DeskMew 2.0: Local AI Completed (perked ears + Q-bouncy celebratory hop + happy crescent eyes!)
        CatAction::AiDoneHop => {
            let cyc = (action_time / 0.80).rem_euclid(1.0);
            let hop = if cyc < 0.72 {
                ((cyc / 0.72) * PI).sin().max(0.0)
            } else {
                0.0
            };
            let land_sq = if cyc >= 0.72 {
                (((cyc - 0.72) / 0.28) * PI).sin().max(0.0)
            } else {
                0.0
            };
            let mut p = PoseParams::sit_base(global_time);
            p.root_y = hop * 10.2;
            p.squash = 1.0 + hop * 0.08 - land_sq * 0.09;
            p.head_pos.y += 0.8 + hop * 1.4 - land_sq * 1.0;
            p.ear_l_pitch = 0.36;
            p.ear_r_pitch = 0.36;
            p.foot_fl = Vec3::new(7.0, 4.2 + hop * 7.8, 14.2 + hop * 1.8);
            p.foot_fr = Vec3::new(-7.0, 4.2 + hop * 7.8, 14.2 + hop * 1.8);
            p.spread_fl = 0.45 * hop;
            p.spread_fr = 0.45 * hop;
            p.tail_lift = 0.82;
            p.tail_curl_up = 0.32;
            p.tail_side = (global_time * 7.5).sin() * 0.34;
            p.tail_curl_side = 0.0;
            p.tail_wave_amp = 0.18;
            p.tail_wave_speed = 6.0;
            p.tail_wrap_ground = 0.0;
            p.eye_happy = 1.0;
            p.eye_open = 0.14;
            p.shadow_alpha = (0.25 - hop * 0.09).max(0.10);
            p.shadow_scale = 0.96 - hop * 0.20 + land_sq * 0.08;
            p
        }

        // DeskMew 2.0: Local AI WaitingApproval / Error (alert lean-in + clear double-tap paw nudge!)
        CatAction::AiNeedAttention => {
            // Distinct 1.45s cadence: tap1 (0.00..0.26) -> tap2 (0.30..0.56) -> expectant hold (0.56..1.00)
            let u = (action_time / 1.45).rem_euclid(1.0);
            let tap1 = if u < 0.26 { ((u / 0.26) * PI).sin() } else { 0.0 };
            let tap2 = if u >= 0.30 && u < 0.56 {
                (((u - 0.30) / 0.26) * PI).sin()
            } else {
                0.0
            };
            let nudge = tap1.max(tap2);
            let mut p = PoseParams::sit_base(global_time);
            p.spine[4].z += 1.4;
            p.spine[5].z += 1.6;
            p.spine[6].z += 1.8;
            p.ear_l_pitch = 0.38;
            p.ear_r_pitch = 0.38;
            p.head_pos = Vec3::new(0.0, 46.6 + nudge * 0.6, 12.4);
            p.head_pitch = -0.10;
            p.head_roll = -0.12 - 0.08 * nudge;
            p.foot_fl = Vec3::new(7.2 + nudge * 1.2, 10.6 + nudge * 9.8, 15.8 + nudge * 3.2);
            p.spread_fl = 0.62;
            p.tail_lift = 0.64;
            p.tail_curl_up = 0.28;
            p.tail_side = (action_time * 6.5).sin() * 0.26;
            p.tail_curl_side = 0.0;
            p.tail_wrap_ground = 0.0;
            p.eye_open = 1.0;
            p.pupil_dilate = 0.84;
            p.eye_look = look_offset;
            p
        }

        // =====================================================================
        // 2.0 Signature Action #1: Kneading (前爪踩奶)
        // =====================================================================
        CatAction::Kneading => {
            let cyc = action_time * 3.15;
            let press_l = cyc.sin();
            let press_r = (cyc + PI).sin();
            let lift_l = press_l.max(0.0);
            let lift_r = press_r.max(0.0);
            let push_l = (-press_l).max(0.0);
            let push_r = (-press_r).max(0.0);

            let rock = cyc.sin() * 1.25;
            let purr = (global_time * 24.0).sin() * 0.25;
            let spine = smooth_spine_7(
                Vec3::new(0.0, 12.8, -11.4),
                Vec3::new(0.0, 21.8 + purr, 8.0),
                Vec3::new(0.0, 32.6 + purr, 12.2),
                0.4,
                rock * 0.75,
            );

            let mut p = PoseParams::sit_base(global_time);
            p.spine = spine;
            p.spine_r_mul = [1.06, 1.05, 1.02, 1.05, 1.08, 1.00, 0.95];
            p.head_pos = Vec3::new(rock * 0.30, 39.4 + purr + (cyc * 2.0).sin() * 0.55, 14.4);
            p.head_pitch = 0.14 + (cyc * 2.0).cos() * 0.04;
            p.head_roll = (cyc * 0.5).sin() * 0.12;
            p.head_yaw = (cyc * 0.5).cos() * 0.07;
            p.ear_l_splay = 0.24;
            p.ear_r_splay = 0.24;
            p.ear_l_fold = 0.18;
            p.ear_r_fold = 0.18;
            p.foot_fl = Vec3::new(
                7.2 + push_l * 1.1,
                4.0 + lift_l * 7.2,
                13.4 + push_l * 3.2 - lift_l * 2.0,
            );
            p.foot_fr = Vec3::new(
                -7.2 - push_r * 1.1,
                4.0 + lift_r * 7.2,
                13.4 + push_r * 3.2 - lift_r * 2.0,
            );
            p.spread_fl = 0.15 + push_l * 0.85;
            p.spread_fr = 0.15 + push_r * 0.85;
            p.foot_bl = Vec3::new(9.6, 4.0, -8.8);
            p.foot_br = Vec3::new(-9.6, 4.0, -8.8);
            p.tail_lift = -0.14;
            p.tail_side = 0.72;
            p.tail_curl_up = 0.14;
            p.tail_curl_side = 1.55;
            p.tail_wave_amp = 0.12;
            p.tail_wave_speed = 2.0;
            p.tail_wrap_ground = 1.0;
            p.tail_stiffness = 44.0;
            p.eye_open = 0.30;
            p.eye_happy = 0.94;
            p.purr_vib = 1.0;
            p.shadow_scale = 1.04;
            p
        }

        // =====================================================================
        // 2.0 Signature Action #2: FaceGrooming (举爪绕圈舔脸洗脸)
        // Recalibrated for short chibi limbs (zero stretched forearm, crisp lick + ear sweep).
        // =====================================================================
        CatAction::FaceGrooming => {
            let phase = (action_time / 2.35).rem_euclid(1.0);
            let paw_rest = Vec3::new(-6.2, 4.2, 11.8);
            let paw_lick = Vec3::new(-5.6, 35.8, 20.4);
            let paw_cheek = Vec3::new(-11.4, 38.2, 18.8);

            let paw_r;
            let head_yaw;
            let head_pitch;
            let head_roll;
            let mut tongue = 0.0;
            let mut mouth = 0.0;
            let mut ear_r_fold = 0.0;
            let eye_happy;
            let eye_open;

            if phase < 0.40 {
                let u = phase / 0.40;
                let lift_in = smoothstep(0.0, 0.24, u);
                let lick_env = smoothstep(0.18, 0.30, u) * smoothstep(1.0, 0.84, u);
                let lick_wave = (u * PI * 4.0).sin().max(0.0) * lick_env;
                paw_r = paw_rest.lerp(paw_lick, lift_in) + Vec3::new(0.0, lick_wave * 1.2, -lick_wave * 0.4);
                head_pitch = -0.02 + (0.18 + lick_wave * 0.10) * lift_in;
                head_yaw = -0.18 * lift_in;
                head_roll = 0.08 * lift_in;
                mouth = 0.30 * lick_wave;
                tongue = 0.95 * lick_wave;
                eye_open = 1.0 - 0.45 * lift_in;
                eye_happy = 0.58 * lift_in;
            } else if phase < 0.88 {
                let u = (phase - 0.40) / 0.48;
                let s = (u * PI).sin();
                // Compact plush arc right around outer right cheek & gently folded ear
                paw_r = paw_lick.lerp(paw_cheek, u) + Vec3::new(-3.8 * s, 5.8 * s, -2.4 * s);
                head_roll = 0.08 * (1.0 - u) - 0.24 * s - 0.12 * u;
                head_yaw = -0.18 + 0.12 * s + 0.08 * u;
                head_pitch = 0.14 * (1.0 - u) - 0.10 * s + 0.04 * u;
                ear_r_fold = 0.56 * s;
                eye_open = 0.55 - 0.30 * s + 0.10 * u;
                eye_happy = 0.58 + 0.32 * s - 0.10 * u;
            } else {
                let u = smoothstep(0.88, 1.0, phase);
                paw_r = paw_cheek.lerp(paw_rest, u);
                head_roll = -0.12 * (1.0 - u);
                head_yaw = -0.10 * (1.0 - u);
                head_pitch = 0.04 * (1.0 - u) - 0.02 * u;
                eye_open = 0.65 + 0.35 * u;
                eye_happy = 0.48 * (1.0 - u);
            }

            let mut p = PoseParams::sit_base(global_time);
            p.spine[3].x += 0.8;
            p.spine[4].x += 1.2;
            p.spine[4].y += 0.2;
            p.spine[5].y += 0.6;
            p.spine[6].y += 0.6;
            p.head_pos = Vec3::new(1.0, 44.0, 12.0);
            p.head_yaw = head_yaw;
            p.head_pitch = head_pitch;
            p.head_roll = head_roll;
            p.ear_r_fold = ear_r_fold;
            p.foot_fr = paw_r;
            p.spread_fr = 0.34;
            p.foot_fl = Vec3::new(6.4, 4.2, 12.4);
            p.mouth_open = mouth;
            p.tongue_out = tongue;
            p.eye_open = eye_open;
            p.eye_happy = eye_happy;
            p
        }

        // =====================================================================
        // 2.0 Signature Action #3: BigStretch (Q 版圆润大伸懒腰)
        // Compact plush blind-box bow stretch with raised plump hips, grounded short paws,
        // and happy single-arc raised tail (zero stretched sausage waist or snake-hook tail!).
        // =====================================================================
        CatAction::BigStretch => {
            let cyc = (action_time % 3.8) / 3.8;
            let hold_in = smoothstep(0.0, 0.24, cyc);
            let hold_out = smoothstep(1.0, 0.72, cyc);
            let s = (hold_in * hold_out).max(0.0);
            let quiver = (global_time * 18.0).sin() * 0.40 * s * smoothstep(0.20, 0.45, cyc) * smoothstep(0.80, 0.62, cyc);

            let sit = PoseParams::sit_base(global_time);
            let stretch_spine = smooth_spine_7(
                Vec3::new(0.0, 24.4 + quiver * 0.4, -13.4),
                Vec3::new(0.0, 14.0 + quiver * 0.2, 8.2),
                Vec3::new(0.0, 20.6, 16.8),
                -2.6,
                0.0,
            );
            let mut stretch = sit;
            stretch.spine = stretch_spine;
            stretch.spine_r_mul = [1.06, 1.00, 0.94, 0.98, 1.04, 0.96, 0.92];
            stretch.head_pos = Vec3::new(0.0, 25.8 + quiver * 0.3, 20.4);
            stretch.head_pitch = -0.26;
            stretch.head_roll = 0.06 * (action_time * 1.4).sin();
            stretch.ear_l_splay = 0.26;
            stretch.ear_r_splay = 0.26;
            stretch.ear_l_fold = 0.20;
            stretch.ear_r_fold = 0.20;
            stretch.foot_fl = Vec3::new(7.2, 4.0, 21.8);
            stretch.foot_fr = Vec3::new(-7.2, 4.0, 21.8);
            stretch.spread_fl = 0.72;
            stretch.spread_fr = 0.72;
            stretch.foot_bl = Vec3::new(8.6, 4.2, -14.0);
            stretch.foot_br = Vec3::new(-8.6, 4.2, -14.0);
            stretch.tail_lift = 0.85;
            stretch.tail_side = 0.0;
            stretch.tail_curl_up = 0.25;
            stretch.tail_curl_side = 0.0;
            stretch.tail_wave_amp = 0.10 + quiver.abs() * 0.08;
            stretch.tail_wave_speed = 7.5;
            stretch.tail_wrap_ground = 0.0;
            stretch.tail_stiffness = 74.0;
            stretch.eye_open = 0.22;
            stretch.eye_happy = 0.96;
            stretch.mouth_open = 0.38 * smoothstep(0.15, 0.40, cyc) * smoothstep(0.70, 0.48, cyc);
            stretch.shadow_scale = 1.18;
            stretch.shadow_alpha = 0.24;

            sit.lerp(&stretch, s)
        }

        CatAction::Stretch => {
            // Expressive yawn + sleepy bow-stretch telegraph (compact chibi proportions & single-arc tail)
            let u = (action_time / 1.50).clamp(0.0, 1.0);
            let s = (u * PI).sin().max(0.0).powf(0.82);
            let yawn = if u > 0.16 && u < 0.78 {
                (((u - 0.16) / 0.62) * PI).sin()
            } else {
                0.0
            };
            let py = 20.8 + s * 4.0;
            let pz = -12.6 - s * 1.4;
            let cy = 21.6 - s * 7.6;
            let cz = 10.8 + s * 2.2;
            let mut p = PoseParams::stand_base(global_time);
            p.spine = smooth_spine_7(
                Vec3::new(0.0, py, pz),
                Vec3::new(0.0, cy, cz),
                Vec3::new(0.0, cy + 8.6, cz + 5.6),
                -2.0 * s,
                0.0,
            );
            p.head_pos = Vec3::new(0.0, 42.4 - s * 13.8 + yawn * 2.0, 16.6 + s * 5.2);
            p.head_pitch = -0.24 * s - yawn * 0.14;
            p.head_roll = 0.08 * (u * PI).sin();
            p.ear_l_pitch = -0.16 * s;
            p.ear_r_pitch = -0.16 * s;
            p.ear_l_splay = 0.22 * s;
            p.ear_r_splay = 0.22 * s;
            p.foot_fl = Vec3::new(7.6, 4.2, 13.2 + s * 9.0);
            p.foot_fr = Vec3::new(-7.6, 4.2, 13.2 + s * 9.0);
            p.foot_bl = Vec3::new(8.6, 4.2, -13.8 - s * 1.4);
            p.foot_br = Vec3::new(-8.6, 4.2, -13.8 - s * 1.4);
            p.tail_lift = 0.72 + s * 0.22;
            p.tail_curl_up = 0.28;
            p.tail_wave_amp = 0.14;
            p.tail_wave_speed = 2.6;
            p.tail_wrap_ground = 0.0;
            p.eye_open = (1.0 - s * 0.90).clamp(0.05, 1.0);
            p.eye_happy = s * 0.88;
            p.mouth_open = (yawn * 0.92).clamp(0.0, 1.0);
            p.shadow_scale = 1.12;
            p
        }

        CatAction::WakeUp => {
            // Smooth continuous sleepy bow stretch -> gentle return to stand_base (zero hard jump at u=0.55!)
            let u = (action_time / 0.85).clamp(0.0, 1.0);
            let env = smoothstep(0.0, 0.35, u) * smoothstep(1.0, 0.52, u);
            let base = PoseParams::stand_base(global_time);
            let mut stretch = base;
            stretch.spine = smooth_spine_7(
                Vec3::new(0.0, 24.4, -13.2),
                Vec3::new(0.0, 14.8, 9.6),
                Vec3::new(0.0, 23.0, 15.8),
                -2.2,
                0.0,
            );
            stretch.head_pos = Vec3::new(0.0, 29.8, 20.0);
            stretch.head_pitch = -0.22;
            stretch.foot_fl = Vec3::new(7.4, 4.2, 21.4);
            stretch.foot_fr = Vec3::new(-7.4, 4.2, 21.4);
            stretch.foot_bl = Vec3::new(8.6, 4.2, -14.2);
            stretch.foot_br = Vec3::new(-8.6, 4.2, -14.2);
            stretch.tail_lift = 0.88;
            stretch.tail_curl_up = 0.28;
            stretch.tail_wrap_ground = 0.0;
            stretch.mouth_open = 0.72;
            stretch.eye_happy = 0.78;
            stretch.eye_open = 0.28;
            base.lerp(&stretch, env)
        }

        CatAction::FlingAirborne => {
            let flail = global_time * 28.0;
            let sl = flail.sin();
            let sr = (flail + PI).sin();
            let mut p = PoseParams::stand_base(global_time);
            p.root_y = 6.5;
            p.root_pitch = (flail * 0.5).sin() * 0.08;
            p.root_roll = (flail * 0.4).cos() * 0.08;
            p.head_pos = Vec3::new(0.0, 41.2, 16.8);
            p.head_yaw = (flail * 0.35).sin() * 0.14;
            p.head_pitch = -0.10;
            p.ear_l_pitch = -0.52;
            p.ear_r_pitch = -0.52;
            p.ear_l_splay = 0.58;
            p.ear_r_splay = 0.58;
            p.foot_fl = Vec3::new(9.2, 6.2 + sl.max(0.0) * 8.0, 13.8 + sl * 4.5);
            p.foot_fr = Vec3::new(-9.2, 6.2 + sr.max(0.0) * 8.0, 13.8 + sr * 4.5);
            p.foot_bl = Vec3::new(9.2, 5.8 + sr.max(0.0) * 7.5, -13.2 + sr * 4.5);
            p.foot_br = Vec3::new(-9.2, 5.8 + sl.max(0.0) * 7.5, -13.2 + sl * 4.5);
            p.tail_lift = 0.80;
            p.tail_curl_up = 0.22;
            p.tail_wave_amp = 0.24;
            p.tail_wave_speed = 10.0;
            p.tail_wrap_ground = 0.0;
            p.eye_open = 1.0;
            p.pupil_dilate = 0.90;
            p.mouth_open = 0.62;
            p.shadow_alpha = 0.14;
            p.shadow_scale = 0.64;
            p
        }

        CatAction::FlingLandCrouch => {
            let tremor = (global_time * 24.0).sin() * 0.14;
            let mut p = PoseParams::stand_base(global_time);
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 17.0, -12.6),
                Vec3::new(0.0, 17.6, 10.4),
                Vec3::new(0.0, 27.8, 14.6),
                -0.2,
                0.0,
            );
            p.head_pos = Vec3::new(0.0, 35.6, 16.8);
            p.squash = 0.88;
            p.head_yaw = (look_offset.x * 0.60).clamp(-0.55, 0.55);
            p.head_pitch = (-0.16 + look_offset.y * 0.28).clamp(-0.40, 0.22);
            p.ear_l_pitch = -0.58;
            p.ear_r_pitch = -0.58;
            p.ear_l_splay = 0.62;
            p.ear_r_splay = 0.62;
            p.ear_l_fold = 0.62;
            p.ear_r_fold = 0.62;
            p.foot_fl = Vec3::new(8.6, 4.2, 13.8);
            p.foot_fr = Vec3::new(-8.6, 4.2, 13.8);
            p.foot_bl = Vec3::new(8.8, 4.2, -12.8);
            p.foot_br = Vec3::new(-8.8, 4.2, -12.8);
            p.tail_lift = 0.72;
            p.tail_curl_up = 0.24;
            p.tail_side = tremor;
            p.tail_wave_amp = 0.20;
            p.tail_wave_speed = 9.0;
            p.tail_wrap_ground = 0.0;
            p.eye_open = 1.0;
            p.pupil_dilate = 0.88;
            p.mouth_open = 0.20;
            p.shadow_scale = 1.08;
            p
        }

        CatAction::FlingAngryDash => {
            // Exact integer-turn multiplier (25 * 1.20 = 30 turns at WALK_PHASE_WRAP -> zero wrap pop!)
            // Plump airplane-ear chibi angry sprint (zero flying torpedo legs!).
            let ph = walk_phase * 1.20;
            let bnd = ph.sin();
            let mut p = PoseParams::stand_base(global_time);
            p.root_y = bnd.abs() * 2.4;
            p.root_pitch = 0.05 - bnd * 0.04;
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 18.8 - bnd * 0.8, -12.8),
                Vec3::new(0.0, 19.2 + bnd * 0.9, 11.4),
                Vec3::new(0.0, 29.0 + bnd * 0.8, 16.0),
                -0.25,
                0.0,
            );
            p.head_pos = Vec3::new(0.0, 36.8 + bnd * 0.8, 18.8);
            p.squash = 0.94;
            p.head_pitch = 0.06;
            p.head_yaw = (look_offset.x * 0.35).clamp(-0.35, 0.35);
            p.ear_l_pitch = -0.58;
            p.ear_r_pitch = -0.58;
            p.ear_l_splay = 0.62;
            p.ear_r_splay = 0.62;
            p.ear_l_fold = 0.58;
            p.ear_r_fold = 0.58;
            p.foot_fl = step_foot(8.0, 14.0, ph, 9.2, 5.0);
            p.foot_fr = step_foot(-8.0, 14.0, ph + 0.50, 9.2, 5.0);
            p.foot_bl = step_foot(8.4, -14.0, ph + PI, 9.2, 5.0);
            p.foot_br = step_foot(-8.4, -14.0, ph + PI + 0.50, 9.2, 5.0);
            p.tail_lift = 0.36;
            p.tail_curl_up = 0.20;
            p.tail_wave_amp = 0.22;
            p.tail_wave_speed = 9.0;
            p.tail_wrap_ground = 0.0;
            p.mouth_open = 0.30;
            p.pupil_dilate = 0.90;
            p
        }

        CatAction::FlingBite => {
            let u = (action_time / 0.42).clamp(0.0, 1.0);
            let chomp = if u < 0.45 {
                0.96
            } else if u < 0.72 {
                0.96 - smoothstep(0.45, 0.65, u) * 0.78
            } else {
                0.18 + smoothstep(0.72, 0.92, u) * 0.24
            };
            let shake = (action_time * 24.0).sin();
            let mut p = PoseParams::stand_base(global_time);
            p.root_y = (1.0 - u) * 2.4;
            p.root_pitch = 0.06;
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 18.8, -12.4),
                Vec3::new(0.0, 20.6, 11.2),
                Vec3::new(0.0, 31.2, 15.8),
                0.0,
                0.0,
            );
            p.head_pos = Vec3::new(0.0, 39.2, 18.8);
            p.head_yaw = shake * 0.24;
            p.head_pitch = 0.14;
            p.head_roll = shake * 0.16;
            p.ear_l_pitch = -0.58;
            p.ear_r_pitch = -0.58;
            p.ear_l_splay = 0.64;
            p.ear_r_splay = 0.64;
            p.ear_l_fold = 0.62;
            p.ear_r_fold = 0.62;
            p.foot_fl = Vec3::new(5.6, 8.2, 15.8);
            p.foot_fr = Vec3::new(-5.6, 8.2, 15.8);
            p.foot_bl = Vec3::new(8.6, 4.2, -12.8);
            p.foot_br = Vec3::new(-8.6, 4.2, -12.8);
            p.tail_lift = 0.74;
            p.tail_curl_up = 0.24;
            p.tail_wave_amp = 0.22;
            p.tail_wave_speed = 9.0;
            p.tail_wrap_ground = 0.0;
            p.mouth_open = chomp;
            p
        }

        CatAction::PaperFlat => {
            // Splayed Tom & Jerry flat paper sticker pose with chibi short limbs!
            let mut p = PoseParams::stand_base(global_time);
            p.root_y = 2.0;
            p.root_pitch = -0.95;
            p.root_roll = 0.0;
            p.squash = 1.0;
            p.spine = [
                Vec3::new(0.0, 12.0, -7.0),
                Vec3::new(0.0, 14.2, -5.0),
                Vec3::new(0.0, 17.5, -2.5),
                Vec3::new(0.0, 20.4, -0.2),
                Vec3::new(0.0, 23.0, 2.0),
                Vec3::new(0.0, 28.0, 3.4),
                Vec3::new(0.0, 33.2, 4.6),
            ];
            p.head_pos = Vec3::new(0.0, 38.0, 6.0);
            p.head_yaw = 0.0;
            p.head_pitch = 0.72;
            p.head_roll = 0.0;
            p.head_squash = 0.08;
            p.ear_l_pitch = -0.10;
            p.ear_r_pitch = -0.10;
            p.ear_l_splay = 0.45;
            p.ear_r_splay = 0.45;
            p.foot_fl = Vec3::new(19.5, 25.5, 7.5);
            p.foot_fr = Vec3::new(-19.5, 25.5, 7.5);
            p.foot_bl = Vec3::new(17.5, 4.5, -7.5);
            p.foot_br = Vec3::new(-17.5, 4.5, -7.5);
            p.tail_lift = 0.15;
            p.tail_side = 0.95;
            p.tail_curl_up = 0.12;
            p.tail_curl_side = 0.25;
            p.tail_wave_amp = 0.0;
            p.tail_wrap_ground = 0.0;
            p.eye_open = 1.0;
            p.eye_dizzy = 1.0;
            p.eye_happy = 0.0;
            p.mouth_open = 0.48;
            p.shadow_alpha = 0.0;
            p
        }

        CatAction::TiredPant => {
            // Gentle hunched post-sprint fatigue panting rest:
            // keeps compact short chibi legs & coiled tail from sit_base intact.
            let pant = (global_time * 7.2).sin();
            let pant_pos = pant * 0.5 + 0.5;
            let mut p = PoseParams::sit_base(global_time);
            p.spine[2].y += -0.6 + pant * 0.55;
            p.spine[3].y += -1.2 + pant * 0.95;
            p.spine[4].y += -1.8 + pant * 1.15;
            p.spine[5].y += -1.6 + pant * 0.85;
            p.spine[6].y += -1.4 + pant * 0.65;
            p.spine_r_mul[2] = 1.0 + pant_pos * 0.05;
            p.spine_r_mul[3] = 1.02 + pant_pos * 0.06;
            p.spine_r_mul[4] = 1.02 + pant_pos * 0.05;
            p.head_pos = Vec3::new(0.0, 43.2 + pant * 0.85, 12.6);
            p.head_pitch = 0.14 + pant_pos * 0.05;
            p.head_yaw = look_offset.x * 0.18;
            p.head_roll = (global_time * 0.9).sin() * 0.05;
            p.ear_l_pitch = -0.14;
            p.ear_r_pitch = -0.14;
            p.ear_l_splay = 0.24;
            p.ear_r_splay = 0.24;
            p.ear_l_fold = 0.22;
            p.ear_r_fold = 0.22;
            p.eye_open = 0.68;
            p.eye_happy = 0.22;
            p.pupil_dilate = 0.46;
            p.eye_look = look_offset * 0.5;
            p.mouth_open = 0.24 + pant_pos * 0.10;
            p.tongue_out = 0.22 + pant_pos * 0.14;
            p
        }

        CatAction::PetPurr => {
            let purr = (global_time * 26.0).sin() * 0.32;
            let nuzzle = (global_time * 2.8).sin();
            let mut p = PoseParams::sit_base(global_time);
            p.spine[4].y += purr;
            p.head_pos.y += -2.4 + nuzzle * 0.7 + purr;
            p.head_squash = 0.62;
            p.head_pitch = -0.12;
            p.head_roll = nuzzle * 0.14;
            p.ear_l_fold = 0.36;
            p.ear_r_fold = 0.36;
            p.ear_l_splay = 0.40;
            p.ear_r_splay = 0.40;
            p.tail_lift = 0.54;
            p.tail_curl_up = 0.30;
            p.tail_curl_side = 0.22 * nuzzle;
            p.tail_side = 0.12 * nuzzle;
            p.tail_wave_amp = 0.14;
            p.tail_wrap_ground = 0.0;
            p.eye_open = 0.20;
            p.eye_happy = 1.0;
            p.purr_vib = 1.0;
            p
        }

        CatAction::SlowBlink => {
            let u = (action_time / 1.45).clamp(0.0, 1.0);
            let blink = (u * PI).sin();
            let mut p = PoseParams::sit_base(global_time);
            p.eye_open = 1.0 - blink * 0.92;
            p.eye_happy = blink * 0.75;
            p.head_pitch = -0.04 + blink * 0.08;
            p.eye_look = look_offset * 0.5;
            p
        }

        CatAction::PawSwat => {
            let u = (action_time / 0.42).clamp(0.0, 1.0);
            let arc = (u * PI).sin();
            let flick = (u * PI * 1.45).sin().max(0.0);
            let mut p = PoseParams::sit_base(global_time);
            p.spine[4].y += 0.9 * arc;
            p.head_pos.y += 1.0 * arc;
            p.head_pitch = -0.08 * arc;
            p.head_roll = -0.14 * arc;
            p.ear_l_pitch = 0.26 * arc;
            p.ear_r_pitch = 0.14 * arc;
            p.foot_fl = Vec3::new(
                6.4 + arc * 3.0,
                4.2 + arc * 14.5,
                12.8 + flick * 8.5,
            );
            p.spread_fl = 0.62 * arc;
            p.tail_lift = 0.28 * arc - 0.22 * (1.0 - arc);
            p.tail_curl_up = 0.22;
            p.tail_wave_amp = 0.20;
            p.tail_wave_speed = 5.5;
            p.pupil_dilate = 0.78;
            p.eye_look = look_offset;
            p
        }

        CatAction::Roll => {
            let u = (action_time / 0.95).clamp(0.0, 1.0);
            let s = u * u * (3.0 - 2.0 * u);
            let tuck = (u * PI).sin();
            let mut p = PoseParams::sit_base(global_time);
            p.root_roll = s * 2.0 * PI;
            p.root_y = tuck * 7.5;
            p.squash = 1.0 - tuck * 0.08;
            p.head_pos = Vec3::new(0.0, 42.6, 11.2);
            p.head_pitch = 0.20 * tuck;
            p.ear_l_fold = 0.50 * tuck;
            p.ear_r_fold = 0.50 * tuck;
            p.foot_fl = Vec3::new(5.8, 12.6, 10.6);
            p.foot_fr = Vec3::new(-5.8, 12.6, 10.6);
            p.foot_bl = Vec3::new(7.4, 10.8, -5.6);
            p.foot_br = Vec3::new(-7.4, 10.8, -5.6);
            p.tail_lift = 0.12;
            p.tail_side = 0.55;
            p.tail_curl_up = 0.18;
            p.tail_curl_side = 1.55;
            p.tail_wrap_ground = 0.0;
            p.eye_happy = tuck * 0.95;
            p.eye_open = 1.0 - tuck * 0.75;
            p.shadow_scale = 0.98 + tuck * 0.10;
            p
        }

        CatAction::Dizzy => {
            let wobble_env = smoothstep(2.6, 0.4, action_time);
            let slump = smoothstep(0.0, 0.42, action_time);
            let wob = (global_time * 8.8).sin() * wobble_env;
            let mut p = PoseParams::sit_base(global_time);
            p.root_roll = slump * 0.44 + wob * 0.16;
            p.root_pitch = slump * 0.10;
            p.root_y = -slump * 3.8;
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 12.2, -9.8),
                Vec3::new(0.0, 19.8, 7.6),
                Vec3::new(0.0, 29.8, 11.4),
                -0.2,
                wob * 1.4,
            );
            p.head_pos = Vec3::new(wob * 2.2, 37.8 + (global_time * 4.4).cos() * 1.0 * wobble_env, 13.0);
            p.head_roll = -0.28 * slump + wob * 0.24;
            p.head_pitch = 0.12 * slump;
            p.ear_l_fold = 0.72 * slump;
            p.ear_r_fold = 0.72 * slump;
            p.ear_l_splay = 0.48 * slump;
            p.ear_r_splay = 0.48 * slump;
            p.foot_fl = Vec3::new(8.6, 4.2 + 2.0 * slump, 13.6);
            p.foot_fr = Vec3::new(-8.6, 4.2, 12.2);
            p.foot_bl = Vec3::new(10.0, 4.2, -8.2);
            p.foot_br = Vec3::new(-10.0, 4.2, -8.2);
            p.tail_lift = 0.18;
            p.tail_side = 0.75 + wob * 0.30;
            p.tail_curl_up = 0.16;
            p.tail_curl_side = 1.35;
            p.tail_wave_amp = 0.18;
            p.tail_wave_speed = 5.0;
            p.eye_open = 1.0;
            p.eye_dizzy = 1.0;
            p.mouth_open = 0.34;
            p.shadow_scale = 1.10;
            p
        }

        CatAction::Typing => {
            // Single-shot bongo-cat typing clip (ZERO looping!):
            // - hand 0/1: single L/R paw tap over 0..0.22s, clean retract through 0.38s
            // - hand 2:   Enter double-paw slam over 0..0.36s, clean retract through 0.44s
            // - hand 3:   Backspace rapid double-scratch over 0..0.40s, clean retract
            let mut p = PoseParams::sit_base(global_time);
            p.spine = smooth_spine_7(
                Vec3::new(0.0, 13.4, -9.2),
                Vec3::new(0.0, 25.4, 6.8),
                Vec3::new(0.0, 37.2, 10.0),
                0.2,
                0.0,
            );
            p.head_pos = Vec3::new(0.0, 46.0, 12.2);
            p.head_yaw = (look_offset.x * 0.62).clamp(-0.66, 0.66);
            p.head_pitch = (0.08 + look_offset.y * 0.32).clamp(-0.24, 0.38);
            p.foot_bl = Vec3::new(9.6, 4.2, -6.6);
            p.foot_br = Vec3::new(-9.6, 4.2, -6.6);

            if typing_hand == 2 {
                // Enter both-paws stamp: wind-up (0..0.22) -> slam (0.22..0.58) -> bouncy rebound (0.58..1.0)
                let su = (action_time / 0.36).clamp(0.0, 1.0);
                let (lift, slam, squash_amt) = if action_time >= 0.36 {
                    (0.0, 0.0, 0.0)
                } else if su < 0.22 {
                    let w = su / 0.22;
                    let l = smoothstep(0.0, 1.0, w);
                    p.root_y = l * 7.5;
                    p.head_pitch -= l * 0.14;
                    (l, 0.0, 0.0)
                } else if su < 0.58 {
                    let w = (su - 0.22) / 0.36;
                    let drop = 1.0 - w * w;
                    let sl = (w * PI).sin();
                    p.root_y = drop * 4.8 - sl * 1.8;
                    let sq = if w > 0.35 {
                        (((w - 0.35) / 0.65) * PI).sin()
                    } else {
                        0.0
                    };
                    p.head_pitch += w * 0.16;
                    (0.0, sl, sq)
                } else {
                    let w = (su - 0.58) / 0.42;
                    let reb = (w * PI * 1.5).sin() * (1.0 - w);
                    p.root_y = (reb * 2.5).max(0.0);
                    (0.0, 0.0, (-reb * 0.50).max(0.0))
                };
                p.squash = (1.0 - squash_amt * 0.14 + lift * 0.06).clamp(0.84, 1.10);
                p.head_squash = p.head_squash.max(squash_amt * 0.26);
                p.ear_l_pitch = p.ear_l_pitch.max(0.18 * (lift + slam * 0.6));
                p.ear_r_pitch = p.ear_r_pitch.max(0.18 * (lift + slam * 0.6));
                p.eye_happy = if action_time < 0.36 { 1.0 } else { 0.0 };
                let paw_y = 4.2 + lift * 19.5 + slam * 6.5 - squash_amt * 1.5;
                let paw_z = 14.2 + lift * 4.0 + slam * 5.8;
                p.foot_fl = Vec3::new(7.6, paw_y, paw_z);
                p.foot_fr = Vec3::new(-7.6, paw_y, paw_z);
                p.spread_fl = if slam > 0.1 { 0.55 } else { 0.08 };
                p.spread_fr = p.spread_fl;
            } else if typing_hand == 3 {
                // Backspace single-pass rapid double scratch (0..0.40s then clean rest)
                let u = (action_time / 0.40).clamp(0.0, 1.0);
                let env = if action_time < 0.40 {
                    (u * PI).sin().powf(0.5)
                } else {
                    0.0
                };
                let scr = (u * PI * 4.0).sin() * env;
                p.head_roll = scr * 0.14;
                p.foot_fl = Vec3::new(7.6, 4.2 + (scr.max(0.0)) * 10.5 + 3.2 * env, 15.0 + 3.5 * env);
                p.foot_fr = Vec3::new(-7.6, 4.2 + ((-scr).max(0.0)) * 10.5 + 3.2 * env, 15.0 + 3.5 * env);
                p.spread_fl = if env > 0.1 { 0.35 } else { 0.0 };
                p.spread_fr = p.spread_fl;
            } else {
                // Ordinary keystroke: single 0.22s strike-and-retract, ZERO repeating wave!
                let left_tap = typing_hand == 0;
                let u = (action_time / 0.22).clamp(0.0, 1.0);
                let strike = if action_time < 0.22 {
                    ((u * 1.6).min(1.0) * PI).sin().max(0.0)
                } else {
                    0.0
                };
                let amp = 15.0;
                p.head_roll = if left_tap { -0.10 } else { 0.10 } * strike;
                if left_tap {
                    p.foot_fl = Vec3::new(7.2, 4.2 + strike * amp, 14.0 + strike * 6.0);
                    p.foot_fr = Vec3::new(-7.2, 4.2, 13.4);
                    p.spread_fl = if strike > 0.1 { 0.35 } else { 0.0 };
                } else {
                    p.foot_fl = Vec3::new(7.2, 4.2, 13.4);
                    p.foot_fr = Vec3::new(-7.2, 4.2 + strike * amp, 14.0 + strike * 6.0);
                    p.spread_fr = if strike > 0.1 { 0.35 } else { 0.0 };
                }
            }
            p.tail_lift = 0.50;
            p.tail_side = 0.60;
            p.tail_curl_up = 0.26;
            p.tail_curl_side = 1.25;
            p.tail_wave_amp = 0.20;
            p.tail_wave_speed = 5.5;
            p.pupil_dilate = 0.66;
            p.eye_look = Vec2::new(0.0, -0.35);
            p
        }

        CatAction::SocialNuzzle => {
            let rub = (global_time * 3.8).sin();
            let purr = (global_time * 24.0).sin() * 0.25;
            let mut p = PoseParams::sit_base(global_time);
            p.spine[4].y += -1.2 + purr;
            p.head_pos = Vec3::new(rub * 1.2, 44.4 + purr, 11.8);
            p.head_roll = 0.26 + rub * 0.12;
            p.head_pitch = 0.08 + rub * 0.05;
            p.ear_l_fold = 0.26;
            p.ear_r_fold = 0.26;
            p.ear_l_splay = 0.20;
            p.ear_r_splay = 0.20;
            p.tail_lift = 0.54;
            p.tail_curl_up = 0.30;
            p.tail_curl_side = 0.24 * rub;
            p.tail_side = 0.14 * rub;
            p.tail_wave_amp = 0.14;
            p.tail_wrap_ground = 0.0;
            p.eye_happy = 1.0;
            p.eye_open = 0.16;
            p.purr_vib = 1.0;
            p
        }

        CatAction::SocialPlayTap => {
            let cyc = (action_time / 0.80).rem_euclid(1.0);
            let arc = (cyc * PI).sin().max(0.0);
            let mut p = PoseParams::sit_base(global_time);
            if typing_hand == 0 {
                p.head_pitch = -0.06;
                p.ear_l_pitch = 0.28;
                p.ear_r_pitch = 0.20;
                p.foot_fl = Vec3::new(6.8 + arc * 2.8, 4.2 + arc * 13.5, 13.2 + arc * 7.2);
                p.spread_fl = 0.55 * arc;
                p.tail_lift = 0.44;
                p.tail_curl_up = 0.26;
                p.tail_wave_amp = 0.20;
                p.tail_wave_speed = 5.5;
                p.pupil_dilate = 0.82;
            } else {
                p.spine[4].y -= 1.6 * arc;
                p.head_pos.y -= 2.0 * arc;
                p.head_roll = -0.20 * arc;
                p.ear_l_fold = 0.44 * arc;
                p.ear_r_fold = 0.44 * arc;
                p.foot_fr = Vec3::new(-6.6, 4.2 + arc * 7.0, 13.6 + arc * 3.0);
                p.pupil_dilate = 0.84;
            }
            p.eye_look = look_offset;
            p
        }

        CatAction::SocialCuddleSleep => {
            let br = (global_time * 1.25).sin();
            let mut p = PoseParams::sit_base(global_time);
            p.spine = [
                Vec3::new(0.0, 11.2, -13.0),
                Vec3::new(0.0, 12.2, -8.6),
                Vec3::new(0.0, 13.4 + br * 0.65, -3.0),
                Vec3::new(0.0, 14.4 + br * 0.85, 2.5),
                Vec3::new(0.0, 15.2 + br * 0.75, 8.0),
                Vec3::new(0.0, 18.4 + br * 0.50, 12.0),
                Vec3::new(0.0, 22.2 + br * 0.38, 14.6),
            ];
            p.spine_r_mul = [1.14, 1.14, 1.12, 1.14, 1.12, 1.02, 0.94];
            p.head_pos = Vec3::new(0.0, 26.8 + br * 0.35, 16.4);
            p.head_pitch = 0.14 + br * 0.03;
            p.head_roll = 0.24;
            p.ear_l_fold = 0.25;
            p.ear_r_fold = 0.25;
            p.foot_fl = Vec3::new(6.8, 3.8, 11.0);
            p.foot_fr = Vec3::new(-6.8, 3.8, 11.0);
            p.foot_bl = Vec3::new(9.6, 3.8, -8.2);
            p.foot_br = Vec3::new(-9.6, 3.8, -8.2);
            p.tail_lift = -0.18;
            p.tail_side = 0.92;
            p.tail_curl_up = 0.10;
            p.tail_curl_side = 1.65;
            p.tail_wave_amp = 0.03;
            p.eye_open = 0.0;
            p.eye_happy = 0.85;
            p.shadow_scale = 1.10;
            p.shadow_alpha = 0.28;
            p
        }
    }
}

/// Compile `PoseParams` into a full world-oriented `CatRig3D` with 2-bone IK limbs,
/// 14-segment damped spring tail, radar ears, and 6 animated 3D curved whiskers.
pub fn evaluate_rig(
    skin: CatSkin,
    pose: &PoseParams,
    base_yaw_rad: f32,
    _global_time: f32,
    ear_twitch_l: f32,
    ear_twitch_r: f32,
    blink_override: f32,
    tail_phys: &mut TailPhysics,
    dt: f32,
) -> CatRig3D {
    let m = BreedMetrics::for_skin(skin);
    let ts = m.torso_scale;
    let pivot_y = 22.0;
    // Grounded poses squash toward the floor (y=0) so BrakeSkid / landing squash compress downward
    // instead of lifting planted paws up toward pivot_y!
    let grounded_squash = pose.root_y <= 0.5 && pose.root_roll.abs() < 0.30 && pose.root_pitch.abs() < 0.35;

    let apply_root = |local: Vec3| -> Vec3 {
        let sq = pose.squash.clamp(0.72, 1.28);
        let inv_sq = 1.0 / sq.sqrt();
        let q = if grounded_squash {
            Vec3::new(local.x * inv_sq, local.y * sq - pivot_y, local.z * inv_sq)
        } else {
            Vec3::new(local.x * inv_sq, (local.y - pivot_y) * sq, local.z * inv_sq)
        };
        let r = rotate_euler(q, pose.root_pitch, base_yaw_rad, pose.root_roll);
        Vec3::new(r.x, r.y + pivot_y + pose.root_y, r.z)
    };

    // 7-segment liquid spine (sleek waist radii so belly never swallows legs)
    let base_spine_r = [11.6, 11.4, 10.6, 10.9, 11.8, 10.0, 8.6];
    let mut spine = [Vec3::ZERO; SPINE_COUNT];
    let mut spine_r = [0.0; SPINE_COUNT];
    for i in 0..SPINE_COUNT {
        spine[i] = apply_root(pose.spine[i]);
        spine_r[i] = base_spine_r[i] * ts * pose.spine_r_mul[i];
    }

    // Body & head orthonormal frames
    let body_fwd = rotate_euler(Vec3::Z, pose.root_pitch, base_yaw_rad, pose.root_roll).normalize();
    let body_right = rotate_euler(Vec3::X, pose.root_pitch, base_yaw_rad, pose.root_roll).normalize();
    let body_up = rotate_euler(Vec3::Y, pose.root_pitch, base_yaw_rad, pose.root_roll).normalize();

    let hf = rotate_euler(Vec3::Z, pose.head_pitch, pose.head_yaw, pose.head_roll);
    let hr = rotate_euler(Vec3::X, pose.head_pitch, pose.head_yaw, pose.head_roll);
    let hu = rotate_euler(Vec3::Y, pose.head_pitch, pose.head_yaw, pose.head_roll);
    let head_fwd = rotate_euler(hf, pose.root_pitch, base_yaw_rad, pose.root_roll).normalize();
    let head_right = rotate_euler(hr, pose.root_pitch, base_yaw_rad, pose.root_roll).normalize();
    let head_up = rotate_euler(hu, pose.root_pitch, base_yaw_rad, pose.root_roll).normalize();
    let mut head_pos = apply_root(pose.head_pos);

    // 2-bone soft chibi IK limbs anchored to shoulder (spine[4]) and pelvis (spine[0]).
    // Slightly widen stance on chonky SmokyTabby so plump torso never swallows short paws.
    // For grounded stance paws, pin foot Y cleanly to ground contact height in world space
    // and solve IK in world space so squash/pitch never lifts planted paws off the floor.
    let chest_l = pose.spine[4];
    let pelvis_l = pose.spine[0];
    let width_scale = 0.95 + 0.05 * ts;
    let sh_l = chest_l + Vec3::new(7.4 * width_scale, -3.2, 2.2);
    let sh_r = chest_l + Vec3::new(-7.4 * width_scale, -3.2, 2.2);
    let hip_l = pelvis_l + Vec3::new(7.8 * width_scale, -2.4, -1.2);
    let hip_r = pelvis_l + Vec3::new(-7.8 * width_scale, -2.4, -1.2);

    let l1_f = 8.4;
    let l2_f = 8.4;
    let l1_b = 8.5;
    let l2_b = 8.4;
    let paw_ground_y = 4.2 * m.limb_scale;

    let build_limb = |hip: Vec3, foot: Vec3, l1: f32, l2: f32, bend: Vec3, spread: f32| {
        let root_w = apply_root(hip);
        let mut foot_w = apply_root(foot);
        if grounded_squash && foot.y <= 4.35 {
            foot_w.y = paw_ground_y;
            let bend_w = rotate_euler(bend, pose.root_pitch, base_yaw_rad, pose.root_roll).normalize_or_zero();
            let mid_w = solve_2bone_ik(root_w, foot_w, l1, l2, bend_w);
            LimbIK {
                root: root_w,
                mid: mid_w,
                foot: foot_w,
                paw_spread: spread,
            }
        } else {
            let mid = solve_2bone_ik(hip, foot, l1, l2, bend);
            LimbIK {
                root: root_w,
                mid: apply_root(mid),
                foot: foot_w,
                paw_spread: spread,
            }
        }
    };

    let mut leg_fl = build_limb(sh_l, pose.foot_fl, l1_f, l2_f, Vec3::new(0.12, -0.08, -1.0), pose.spread_fl);
    let mut leg_fr = build_limb(sh_r, pose.foot_fr, l1_f, l2_f, Vec3::new(-0.12, -0.08, -1.0), pose.spread_fr);
    let mut leg_bl = build_limb(hip_l, pose.foot_bl, l1_b, l2_b, Vec3::new(0.18, 0.12, 1.0), pose.spread_bl);
    let mut leg_br = build_limb(hip_r, pose.foot_br, l1_b, l2_b, Vec3::new(-0.18, 0.12, 1.0), pose.spread_br);

    // Independent radar ears (with fold / airplane angle & twitch)
    let build_ear = |side: f32, pitch: f32, splay: f32, fold: f32, twitch: f32| -> EarRig {
        let p_ang = pitch - fold * 0.45 + twitch * 0.42;
        let sp_ang = m.ear_splay_base + splay * 0.48 + fold * 0.65 + twitch * 0.30;
        let dir = (head_up * (1.0 - fold * 0.42)
            + head_right * (side * sp_ang)
            + head_fwd * (0.14 + p_ang * 0.55))
            .normalize();
        let base = head_pos
            + head_right * (side * m.ear_offset_x)
            + head_up * m.ear_offset_y
            + head_fwd * 1.2;
        let mid = base + dir * (m.ear_len * 0.54);
        let tip_droop = if fold > 0.25 { -head_up * (fold * 1.6) } else { Vec3::ZERO };
        let tip = base + dir * m.ear_len + tip_droop;
        EarRig {
            base,
            mid,
            tip,
            pitch: p_ang,
            splay: sp_ang,
            fold,
        }
    };

    let mut ear_l = build_ear(1.0, pose.ear_l_pitch, pose.ear_l_splay, pose.ear_l_fold, ear_twitch_l);
    let mut ear_r = build_ear(-1.0, pose.ear_r_pitch, pose.ear_r_splay, pose.ear_r_fold, ear_twitch_r);

    // Dynamic ground-clearance compensation during barrel rolls (prevents inverted head/ears clipping below y=0!)
    let mut roll_lift = 0.0f32;
    if pose.root_roll.abs() > 1.05 {
        let head_r_y = if skin == CatSkin::Siamese { 17.2 } else { 18.1 };
        let mut min_world_y = (head_pos.y - head_r_y)
            .min(ear_l.tip.y - 2.4)
            .min(ear_r.tip.y - 2.4);
        for i in 0..SPINE_COUNT {
            min_world_y = min_world_y.min(spine[i].y - spine_r[i]);
        }
        if min_world_y < 3.6 {
            roll_lift = 3.6 - min_world_y;
            let lift_v = Vec3::new(0.0, roll_lift, 0.0);
            for s in &mut spine {
                *s += lift_v;
            }
            head_pos += lift_v;
            for ear in [&mut ear_l, &mut ear_r] {
                ear.base += lift_v;
                ear.mid += lift_v;
                ear.tip += lift_v;
            }
            for limb in [&mut leg_fl, &mut leg_fr, &mut leg_bl, &mut leg_br] {
                limb.root += lift_v;
                limb.mid += lift_v;
                limb.foot += lift_v;
            }
        }
    }

    // 14-segment plush chibi single-arc damped spring tail (continuous integrated wave phase!)
    let wave_phase = tail_phys.advance_wave_phase(pose.tail_wave_speed, dt);
    let seg_len = m.tail_len_total / (TAIL_COUNT - 1) as f32;
    let mut tail_targets = [Vec3::ZERO; TAIL_COUNT];
    let tail_root_local = pelvis_l + Vec3::new(0.0, 2.4, -8.5);
    let tail_anchor = apply_root(tail_root_local) + Vec3::new(0.0, roll_lift, 0.0);
    tail_targets[0] = tail_anchor;
    let ground_min = m.tail_tip_r.max(3.8);
    let curl_up_clamped = pose.tail_curl_up.clamp(-0.32, 0.48);
    let curl_side_clamped = pose.tail_curl_side.clamp(-2.10, 2.10);
    let wave_amp_clamped = pose.tail_wave_amp.clamp(0.0, 0.24);

    if pose.tail_wrap_ground > 0.5 && pose.root_roll.abs() > 0.30 {
        // Rolled floor-resting poses (e.g. SunbeamNap): construct grounded wrap arc directly in
        // world space so root_roll never flips the tail upward into the air!
        let mut cur_w = tail_anchor;
        let back_dir = Vec3::new(-base_yaw_rad.sin(), 0.0, -base_yaw_rad.cos()).normalize_or_zero();
        let right_dir = Vec3::new(base_yaw_rad.cos(), 0.0, -base_yaw_rad.sin()).normalize_or_zero();
        for i in 1..TAIL_COUNT {
            let u = i as f32 / (TAIL_COUNT - 1) as f32;
            let wave = (wave_phase - u * 1.4).sin() * wave_amp_clamped * u;
            let side = pose.tail_side + curl_side_clamped * u * (0.65 + 0.35 * u) + wave;
            let (ss, cs) = side.sin_cos();
            let horiz = (back_dir * cs + right_dir * ss).normalize_or_zero();
            // Gently settle from pelvis anchor down onto the floor with a subtle lazy pat ripple
            let pat_y = (pose.tail_lift + 0.16).clamp(-0.15, 0.25) * 4.5 * u;
            let target_y = (tail_anchor.y * (1.0 - u) + ground_min * u + pat_y).max(ground_min);
            let dy = (target_y - cur_w.y).clamp(-seg_len * 0.72, seg_len * 0.72);
            let dh = (seg_len * seg_len - dy * dy).max(0.0).sqrt();
            cur_w += horiz * dh + Vec3::new(0.0, dy, 0.0);
            cur_w.y = cur_w.y.max(ground_min);
            tail_targets[i] = cur_w;
        }
    } else {
        let mut cur_local = tail_root_local;
        for i in 1..TAIL_COUNT {
            let u = i as f32 / (TAIL_COUNT - 1) as f32;
            let wave = (wave_phase - u * 1.4).sin() * wave_amp_clamped * u;
            let pitch = (pose.tail_lift + curl_up_clamped * u).clamp(-1.15, 1.25);
            let side = pose.tail_side + curl_side_clamped * u * (0.65 + 0.35 * u) + wave;
            let (sp, cp) = pitch.sin_cos();
            let (ss, cs) = side.sin_cos();
            cur_local += Vec3::new(ss * cp * seg_len, sp * seg_len, -cs * cp * seg_len);
            if pose.tail_wrap_ground > 0.5 && cur_local.y < ground_min {
                cur_local.y = ground_min;
            }
            let mut w_pt = apply_root(cur_local) + Vec3::new(0.0, roll_lift, 0.0);
            if pose.tail_wrap_ground > 0.5 && w_pt.y < ground_min {
                w_pt.y = ground_min;
            }
            tail_targets[i] = w_pt;
        }
    }

    let phys_ground = if pose.tail_wrap_ground > 0.5 {
        ground_min
    } else {
        -40.0
    };
    let tail = tail_phys.solve(
        tail_anchor,
        &tail_targets,
        seg_len,
        phys_ground,
        pose.tail_stiffness,
        17.5,
        dt,
    );
    let mut tail_r = [0.0; TAIL_COUNT];
    for i in 0..TAIL_COUNT {
        let u = i as f32 / (TAIL_COUNT - 1) as f32;
        let tip_soft = if i == TAIL_COUNT - 1 { 0.94 } else { 1.0 };
        tail_r[i] = (m.tail_base_r + (m.tail_tip_r - m.tail_base_r) * u.powf(0.82)) * tip_soft;
    }

    // 3D rod whiskers intentionally disabled for blind-box matte aesthetic (zero wire spikes)
    let whiskers = [[Vec3::ZERO; 3]; WHISKER_COUNT];

    // Bounding sphere encompassing spine, head, limbs, and tail
    let bound_center = (spine[0] + head_pos) * 0.5 + Vec3::new(0.0, 2.0, 0.0);
    let mut max_d2 = 64.0f32 * 64.0;
    for pt in spine.iter().chain(tail.iter()).chain([&head_pos, &leg_fl.foot, &leg_fr.foot, &leg_bl.foot, &leg_br.foot]) {
        max_d2 = max_d2.max(pt.distance_squared(bound_center));
    }
    let bound_radius = max_d2.sqrt() + 26.0;

    let effective_eye_open = (pose.eye_open * (1.0 - blink_override)).clamp(0.0, 1.0);

    CatRig3D {
        skin,
        accessory: CatAccessory::None,
        spine,
        spine_r,
        tail,
        tail_r,
        head_pos,
        head_right,
        head_up,
        head_fwd,
        body_right,
        body_up,
        body_fwd,
        ear_l,
        ear_r,
        whiskers,
        leg_fl,
        leg_fr,
        leg_bl,
        leg_br,
        eye_open: effective_eye_open,
        eye_happy: pose.eye_happy,
        eye_dizzy: pose.eye_dizzy,
        eye_look: pose.eye_look,
        pupil_dilate: pose.pupil_dilate,
        blink_phase: blink_override,
        mouth_open: pose.mouth_open,
        tongue_out: pose.tongue_out,
        mouth_fish: 0.0,
        head_squash: pose.head_squash,
        purr_vib: pose.purr_vib,
        liquid_melt: 0.0,
        night_warmth: 0.0,
        portal_open: 0.0,
        cat_sink: 0.0,
        rain_umbrella: 0.0,
        shadow_alpha: pose.shadow_alpha,
        shadow_scale: pose.shadow_scale,
        bound_center,
        bound_radius,
    }
}
