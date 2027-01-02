//! Pluggable CatBrain trait and observation/intent contracts.

use glam::Vec2;

use cat_core::{AudioVibeInput, CatAction, FollowMode, ScreenRect};

/// Real-time band-split audio spectrum cue derived from WASAPI loopback 256-pt FFT.
#[derive(Debug, Clone, Copy, Default)]
pub struct AudioCue {
    pub rms_energy: f32,
    pub bass_energy: f32,
    pub bass_beat_impulse: f32,
    pub mid_energy: f32,
    pub mid_smoothness: f32,
    pub treble_energy: f32,
    pub treble_sparkle: f32,
    pub is_speech_like: bool,
    pub vibe_fade: f32,
}

impl AudioCue {
    pub fn into_vibe_input(self) -> AudioVibeInput {
        AudioVibeInput {
            bass_energy: self.bass_energy,
            bass_beat_impulse: self.bass_beat_impulse,
            mid_energy: self.mid_energy,
            mid_smoothness: self.mid_smoothness,
            treble_energy: self.treble_energy,
            treble_sparkle: self.treble_sparkle,
            vibe_fade: self.vibe_fade,
        }
    }
}

/// Local AI agent activity state mirrored from `cat-sense::AiStatus`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiActivityState {
    #[default]
    Idle,
    Thinking,
    Coding,
    WaitingApproval,
    Done,
    Error,
}

/// Snapshot passed from `cat-app` / `cat-sense` into `WorldObservation.ai`.
#[derive(Debug, Clone, Copy, Default)]
pub struct AiMonitorCue {
    pub status: AiActivityState,
    pub progress: Option<f32>,
    pub updated_age_sec: f32,
}

/// High-level feline mood vector influencing organic timing & animation choice.
#[derive(Debug, Clone, Copy)]
pub struct CatMood {
    pub energy: f32,
    pub affection: f32,
    pub comfort: f32,
}

impl Default for CatMood {
    fn default() -> Self {
        Self {
            energy: 0.65,
            affection: 0.72,
            comfort: 0.70,
        }
    }
}

/// Read-only sensory snapshot fed into `CatBrain::decide` each frame.
#[derive(Debug, Clone)]
pub struct WorldObservation {
    pub cursor_pos: Vec2,
    pub cursor_vel: Vec2,
    pub cat_pos: Vec2,
    pub work_area: ScreenRect,
    pub scale: f32,
    pub hovering_body: bool,
    pub hovering_head: bool,
    pub hovering_chin: bool,
    pub petting_intensity: f32,
    pub chin_scratch_intensity: f32,
    pub left_clicked: bool,
    pub dragging: bool,
    pub falling: bool,
    pub cursor_idle_secs: f32,
    pub time_secs: f32,
    pub follow_mode: FollowMode,
    pub fatigue_enabled: bool,
    pub shoo_enabled: bool,
    pub audio_enabled: bool,
    pub ai_enabled: bool,
    pub focus_mode_active: bool,
    pub audio: Option<AudioCue>,
    pub ai: AiMonitorCue,
}

/// High-level decision emitted by a `CatBrain`.
#[derive(Debug, Clone, Copy)]
pub enum CatIntent {
    FollowCursor { target: Vec2 },
    IdleRest { loaf: bool },
    TiredPant,
    SunbeamNap,
    LieDown,
    Sleep,
    WindowPeek,
    PounceCrouch,
    PounceLeap,
    Knead,
    FaceGroom,
    BigStretch,
    PawSwat,
    Roll,
    Dizzy,
    Typing,
    SocialNuzzle,
    SocialPlayTap,
    SocialCuddleSleep,
    SlowBlink,
    PetPurr,
    ChinScratch,
    MusicVibe,
    SpeechListen,
    AiThinking,
    AiCodingTap,
    AiDoneHop,
    AiNeedAttention,
}

impl CatIntent {
    pub fn into_action(self) -> CatAction {
        match self {
            CatIntent::FollowCursor { .. } => CatAction::Walk,
            CatIntent::IdleRest { loaf: false } => CatAction::IdleSit,
            CatIntent::IdleRest { loaf: true } => CatAction::Sleep,
            CatIntent::TiredPant => CatAction::TiredPant,
            CatIntent::SunbeamNap => CatAction::SunbeamNap,
            CatIntent::LieDown => CatAction::LieDown,
            CatIntent::Sleep => CatAction::Sleep,
            CatIntent::WindowPeek => CatAction::WindowPeek,
            CatIntent::PounceCrouch => CatAction::PounceCrouch,
            CatIntent::PounceLeap => CatAction::PounceLeap,
            CatIntent::Knead => CatAction::Kneading,
            CatIntent::FaceGroom => CatAction::FaceGrooming,
            CatIntent::BigStretch => CatAction::BigStretch,
            CatIntent::PawSwat => CatAction::PawSwat,
            CatIntent::Roll => CatAction::Roll,
            CatIntent::Dizzy => CatAction::Dizzy,
            CatIntent::Typing => CatAction::Typing,
            CatIntent::SocialNuzzle => CatAction::SocialNuzzle,
            CatIntent::SocialPlayTap => CatAction::SocialPlayTap,
            CatIntent::SocialCuddleSleep => CatAction::SocialCuddleSleep,
            CatIntent::SlowBlink => CatAction::SlowBlink,
            CatIntent::PetPurr => CatAction::PetPurr,
            CatIntent::ChinScratch => CatAction::ChinScratch,
            CatIntent::MusicVibe => CatAction::MusicVibe,
            CatIntent::SpeechListen => CatAction::SpeechListen,
            CatIntent::AiThinking => CatAction::AiThinking,
            CatIntent::AiCodingTap => CatAction::AiCodingTap,
            CatIntent::AiDoneHop => CatAction::AiDoneHop,
            CatIntent::AiNeedAttention => CatAction::AiNeedAttention,
        }
    }
}

/// Core pluggable brain interface.
pub trait CatBrain: Send {
    fn decide(&mut self, obs: &WorldObservation, dt: f32) -> CatIntent;
    fn mood(&self) -> CatMood;
    fn trigger_preview(&mut self, action: CatAction, duration_secs: f32);
    fn clear_preview(&mut self);
}
