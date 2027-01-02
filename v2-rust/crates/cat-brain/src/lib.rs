//! Decoupled pluggable cat brain layer.

pub mod companion;
pub mod contract;
pub mod life;
pub mod social;
pub mod utility;

pub use companion::{
    is_daytime_hour, DeskGiftState, FocusCompletedEvent, FocusTimer, GiftTickInput, GiftTickOutput,
    MoodBoostKind, MoodGiftEngine, SunbeamCatPhase, SunbeamCatSnapshot, SunbeamController,
    SunbeamPhase, SunbeamTickInput, SunbeamTickOutput, SunbeamVisualState,
    FOCUS_COMPLETE_BUBBLE_EN, FOCUS_COMPLETE_BUBBLE_ZH, FOCUS_LONG_MINS, FOCUS_REWARD_FISH,
    FOCUS_SHORT_MINS, GLASSES_ACCESSORY_ID,
};

pub use contract::{
    AiActivityState, AiMonitorCue, AudioCue, CatBrain, CatIntent, CatMood, WorldObservation,
};
pub use life::{
    CatBedInput, CatLifeMachine, FlingPhase, LifeEggTrigger, LifeMode, LifePersonality,
    LifePersonalityWeights, LifePoseHint, LifeRect, LifeSoundCue, LifeTickInput, LifeTickOutput,
    PaperCrushPhase, PeekSide, PeekabooPhase, PortalHopPhase, RestTarget, WelcomePhase,
    WindowAnchorInput,
};
pub use social::{
    DualCatCoordinator, DuetTapSlot, SocialCatDirective, SocialCatSnapshot, SocialSkitDirective,
    SocialSkitKind,
};
pub use utility::UtilityBrain;
