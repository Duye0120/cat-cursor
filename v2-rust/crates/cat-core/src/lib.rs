//! Pure platform-independent 3D feline skeleton, skins, poses, and kinematics.
//! Zero `windows` or `wgpu` dependencies.

pub mod animator;
pub mod persistence;
pub mod personality;
pub mod pose;
pub mod rig;
pub mod skin;
pub mod toys;

pub use animator::{
    apply_rig_fx, integrate_walk_phase, sweep_landing_hit, sweep_landing_y, CatAnimator,
    LandingHit, MotionCommand, ScreenRect, WindowTopRect,
};
pub use persistence::{
    accessory_price, sanitize_cat_name, CatBedLayout, CatBedSkin, CatConfig, ConfigLoadOutcome,
    DiscoveryLog, EggId, FollowMode, NightGlowMode, WeatherMode, DEFAULT_PARTNER_NAME,
    DEFAULT_PRIMARY_NAME, DEFAULT_SCALE, MAX_SCALE, MIN_SCALE, PRESET_CAT_NAMES, TREAT_STICK_COST,
};
pub use personality::{CatPersonality, PersonalityProfile};
pub use pose::{evaluate_rig, sample_action_pose, AudioVibeInput, CatAction, PoseParams};
pub use rig::{
    CatRig3D, EarRig, LimbIK, SilhouetteHitBox, TailPhysics, CAMERA_ELEV_RAD, SPINE_COUNT,
    TAIL_COUNT, WHISKER_COUNT,
};
pub use skin::{BreedMetrics, CatAccessory, CatSkin};
pub use toys::{
    treat_tip_position, ActiveToyKind, FishTugPhase, SpiderPhase, ToyCatInput, ToyCatOutput,
    ToyCoordinator, ToyEvent, ToySoundCue, ToyStepContext, ToyStepOutput, TREAT_CANVAS_SIZE,
    TREAT_DEFAULT_ROT_DEG,
};

/// Default anti-occlusion safe distance from system cursor (multiplied by scale).
pub const FOLLOW_SAFE_DIST_BASE: f32 = 72.0;
