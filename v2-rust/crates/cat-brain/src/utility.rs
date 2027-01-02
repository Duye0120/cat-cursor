//! Lightweight zero-latency `UtilityBrain` with organic feline rhythms,
//! real-time audio vibe reactions, playful ambush pounces, and local AI companionship.

use cat_core::{CatAction, FollowMode, PersonalityProfile};

use crate::contract::{AiActivityState, CatBrain, CatIntent, CatMood, WorldObservation};

struct Rng(u32);

impl Rng {
    fn new(seed: u32) -> Self {
        Self(seed.max(0xA5A5_1235))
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

#[derive(Debug, Clone, Copy)]
struct ActiveBehavior {
    intent: CatIntent,
    remaining: f32,
    is_preview: bool,
}

pub struct UtilityBrain {
    mood: CatMood,
    personality: PersonalityProfile,
    rng: Rng,
    active: Option<ActiveBehavior>,
    next_spontaneous_in: f32,
    last_signature_idx: u8,
    following: bool,
    stamina: f32,
    exhausted_rest_timer: f32,
    shoo_sweep_accum: f32,
    shoo_window_timer: f32,
    shoo_cooldown: f32,
    shoo_active_timer: f32,
    shoo_just_triggered: bool,

    // Playful ambush pounce state
    pounce_cooldown: f32,
    pounce_stage: u8, // 0=none, 1=crouch, 2=leap
    pounce_timer: f32,
    pounce_egg_triggered: bool,
}

impl Default for UtilityBrain {
    fn default() -> Self {
        Self::new(0x51A3_E5E2)
    }
}

impl UtilityBrain {
    pub fn new(seed: u32) -> Self {
        let mut rng = Rng::new(seed);
        let next_spontaneous_in = rng.range(7.0, 14.0);
        let pounce_cooldown = rng.range(14.0, 26.0);
        Self {
            mood: CatMood::default(),
            personality: PersonalityProfile::default(),
            next_spontaneous_in,
            rng,
            active: None,
            last_signature_idx: 255,
            following: false,
            stamina: 1.0,
            exhausted_rest_timer: 0.0,
            shoo_sweep_accum: 0.0,
            shoo_window_timer: 0.0,
            shoo_cooldown: 0.0,
            shoo_active_timer: 0.0,
            shoo_just_triggered: false,
            pounce_cooldown,
            pounce_stage: 0,
            pounce_timer: 0.0,
            pounce_egg_triggered: false,
        }
    }

    pub fn is_previewing(&self) -> bool {
        self.active.is_some_and(|b| b.is_preview)
    }

    pub fn is_following(&self) -> bool {
        self.following
    }

    pub fn stamina(&self) -> f32 {
        self.stamina
    }

    pub fn is_panting_rest(&self) -> bool {
        self.exhausted_rest_timer > 0.0
    }

    pub fn is_shooed(&self) -> bool {
        self.shoo_active_timer > 0.0
    }

    /// Returns `true` if a shoo gesture was triggered since the last check (without clearing it).
    pub fn shoo_just_triggered(&self) -> bool {
        self.shoo_just_triggered
    }

    /// Consumes and returns the one-shot shoo trigger edge for forwarding into `LifeTickInput.shoo_triggered`.
    pub fn take_shoo_triggered(&mut self) -> bool {
        core::mem::take(&mut self.shoo_just_triggered)
    }

    /// Consumes and returns the one-shot butt-wiggle pounce Easter egg trigger edge
    /// (set once when a real `PounceCrouch -> PounceLeap` transition fires).
    pub fn take_pounce_egg_triggered(&mut self) -> bool {
        core::mem::take(&mut self.pounce_egg_triggered)
    }

    /// Synchronizes external positive feline mood state (e.g. from `MoodGiftEngine`).
    pub fn set_external_mood(&mut self, mood: CatMood) {
        let clamp_unit = |v: f32, fallback: f32| {
            if v.is_finite() {
                v.clamp(0.0, 1.0)
            } else {
                fallback
            }
        };
        self.mood = CatMood {
            energy: clamp_unit(mood.energy, self.mood.energy),
            affection: clamp_unit(mood.affection, self.mood.affection),
            comfort: clamp_unit(mood.comfort, self.mood.comfort),
        };
    }

    /// Returns unified locomotion tuning `(speed_mult, accel_mult, safe_dist_mult)`
    /// for the active `FollowMode`, calibrated to stay strictly aligned with
    /// `UtilityBrain` follow start/stop hysteresis thresholds.
    pub fn motion_tuning(mode: FollowMode) -> (f32, f32, f32) {
        // (speed_mult, accel_mult, safe_dist_mult)
        match mode {
            FollowMode::InstantLock => (1.70, 2.30, 0.45),
            FollowMode::Snappy => (1.26, 1.50, 0.72),
            FollowMode::YarnChase => (1.08, 1.18, 0.90),
            FollowMode::Chase => (0.72, 0.68, 1.42),
        }
    }

    /// Returns `(start_follow_dist, stop_follow_dist)` in logical pixels for the given
    /// `FollowMode`, scale, and personality chase multiplier.
    ///
    /// Invariant: for every mode, `stop_follow_dist > 72.0 * scale * personality_chase_mult * safe_dist_mult`
    /// and `start_follow_dist > (72.0 + 16.0) * scale * personality_chase_mult * safe_dist_mult`,
    /// guaranteeing zero start/stop deadlocks (e.g. `InstantLock` starts `> 46*s` and stops `< 34*s`).
    pub fn follow_thresholds(
        mode: FollowMode,
        scale: f32,
        personality_chase_mult: f32,
    ) -> (f32, f32) {
        let s = scale.max(0.5);
        let p = personality_chase_mult.clamp(0.4, 2.0);
        let (base_start, base_stop) = match mode {
            FollowMode::InstantLock => (46.0, 34.0),
            FollowMode::Snappy => (86.0, 60.0),
            FollowMode::YarnChase => (108.0, 76.0),
            FollowMode::Chase => (168.0, 118.0),
        };
        (base_start * s * p, base_stop * s * p)
    }

    /// Legacy alias returning `(safe_dist_mult, speed_mult, accel_mult)` for `FollowMode`.
    pub fn follow_mode_multipliers(mode: FollowMode) -> (f32, f32, f32) {
        let (speed_mult, accel_mult, safe_dist_mult) = Self::motion_tuning(mode);
        (safe_dist_mult, speed_mult, accel_mult)
    }

    pub fn set_personality_profile(&mut self, profile: PersonalityProfile) {
        self.personality = profile;
    }

    /// Trigger a short interactive reaction (e.g. PawSwat, Roll, Dizzy, Typing tap)
    /// locked in-place until duration completes.
    pub fn trigger_one_shot(&mut self, action: CatAction, duration_secs: f32) {
        self.following = false;
        self.pounce_stage = 0;
        self.trigger_preview(action, duration_secs);
    }

    fn spontaneous_interval(&mut self) -> f32 {
        // Lazier cats rest longer between playful actions; playful cats act more often.
        let mult = 0.75 + self.personality.laziness * 0.75;
        self.rng.range(7.0, 14.0) * mult
    }

    fn pick_spontaneous(&mut self) -> ActiveBehavior {
        let roll = self.rng.next_f32();
        let (intent, dur, sig) = if roll < 0.24 && self.last_signature_idx != 0 {
            (CatIntent::Knead, self.rng.range(4.8, 7.2), 0)
        } else if roll < 0.48 && self.last_signature_idx != 1 {
            (CatIntent::FaceGroom, self.rng.range(4.6, 7.0), 1)
        } else if roll < 0.70 && self.last_signature_idx != 2 {
            (CatIntent::BigStretch, self.rng.range(3.6, 4.2), 2)
        } else if roll < 0.86 {
            (CatIntent::SlowBlink, 1.5, 3)
        } else {
            (CatIntent::IdleRest { loaf: true }, self.rng.range(6.0, 12.0), 4)
        };
        self.last_signature_idx = sig;
        ActiveBehavior {
            intent,
            remaining: dur,
            is_preview: false,
        }
    }
}

impl CatBrain for UtilityBrain {
    fn decide(&mut self, obs: &WorldObservation, dt: f32) -> CatIntent {
        let dt = dt.clamp(0.0, 0.1);
        self.pounce_cooldown = (self.pounce_cooldown - dt).max(0.0);

        // 0. If carried or falling, physics in `cat-core` owns the pose and cancels interrupted clips
        if obs.dragging || obs.falling {
            self.active = None;
            self.following = false;
            self.pounce_stage = 0;
            return CatIntent::IdleRest { loaf: false };
        }

        // 1. Manual preview / one-shot interactive override always wins until complete
        if let Some(ref mut act) = self.active {
            if act.is_preview {
                act.remaining -= dt;
                if act.remaining > 0.0 {
                    return act.intent;
                }
                self.active = None;
                self.next_spontaneous_in = self.rng.range(8.0, 15.0);
            }
        }

        // 1b. Active exhaustion panting: stays in `TiredPant`, while petting / chin-scratch
        // accelerates stamina recovery by 3.5x and exits early once stamina reaches >= 0.55.
        if obs.fatigue_enabled {
            if self.exhausted_rest_timer > 0.0 {
                let being_soothed =
                    obs.petting_intensity > 0.12 || obs.chin_scratch_intensity > 0.12;
                let base_recover = 0.20;
                let recover_rate = if being_soothed {
                    self.mood.affection = (self.mood.affection + dt * 0.15).min(1.0);
                    self.mood.comfort = (self.mood.comfort + dt * 0.18).min(1.0);
                    base_recover * 3.5
                } else {
                    base_recover
                };
                self.stamina = (self.stamina + dt * recover_rate).min(1.0);
                self.exhausted_rest_timer = (self.exhausted_rest_timer - dt).max(0.0);
                if being_soothed && self.stamina >= 0.55 {
                    self.exhausted_rest_timer = 0.0;
                } else if self.exhausted_rest_timer > 0.0 {
                    self.following = false;
                    self.pounce_stage = 0;
                    return CatIntent::TiredPant;
                }
            }
        } else {
            self.stamina = 1.0;
            self.exhausted_rest_timer = 0.0;
        }

        // 2. Zoned petting & direct clicks: chin scratch / head pet / click always beat idle, AI, and music
        if obs.chin_scratch_intensity > 0.16 {
            self.mood.affection = (self.mood.affection + dt * 0.22).min(1.0);
            self.mood.comfort = (self.mood.comfort + dt * 0.24).min(1.0);
            self.active = None;
            self.following = false;
            self.pounce_stage = 0;
            return CatIntent::ChinScratch;
        }
        if obs.petting_intensity > 0.18 {
            self.mood.affection = (self.mood.affection + dt * 0.18).min(1.0);
            self.mood.comfort = (self.mood.comfort + dt * 0.20).min(1.0);
            self.active = None;
            self.following = false;
            self.pounce_stage = 0;
            return CatIntent::PetPurr;
        }
        if obs.left_clicked {
            self.active = None;
            self.following = false;
            self.pounce_stage = 0;
            return CatIntent::PawSwat;
        }

        // 3. Ongoing playful pounce sequence (crouch wiggle -> arcing leap); suppressed in focus mode
        if self.pounce_stage > 0 {
            if obs.focus_mode_active {
                self.pounce_stage = 0;
                self.pounce_timer = 0.0;
            } else {
                self.pounce_timer -= dt;
                if self.pounce_stage == 1 {
                    if self.pounce_timer <= 0.0 {
                        self.pounce_stage = 2;
                        self.pounce_timer = 0.42;
                        self.pounce_egg_triggered = true;
                        return CatIntent::PounceLeap;
                    }
                    return CatIntent::PounceCrouch;
                } else if self.pounce_timer <= 0.0 {
                    self.pounce_stage = 0;
                    self.pounce_cooldown = self.rng.range(18.0, 32.0);
                } else {
                    return CatIntent::PounceLeap;
                }
            }
        }

        // 4. Shoo gesture detection (rapid repeated sweeping right across cat body when enabled)
        self.shoo_cooldown = (self.shoo_cooldown - dt).max(0.0);
        if self.shoo_active_timer > 0.0 {
            self.shoo_active_timer = (self.shoo_active_timer - dt).max(0.0);
        }
        if obs.shoo_enabled && !obs.dragging && !obs.falling {
            let near_shoo = obs.cursor_pos.distance(obs.cat_pos) < 120.0 * obs.scale.max(0.5);
            let fast_sweep = obs.cursor_vel.length() > 720.0;
            if near_shoo && fast_sweep && self.shoo_cooldown <= 0.0 {
                self.shoo_sweep_accum += dt;
                self.shoo_window_timer = 0.85;
                if self.shoo_sweep_accum >= 0.42 {
                    self.shoo_sweep_accum = 0.0;
                    self.shoo_active_timer = 1.6;
                    self.shoo_cooldown = 5.0;
                    self.shoo_just_triggered = true;
                    self.following = false;
                    self.pounce_stage = 0;
                    self.active = None;
                    return CatIntent::PawSwat;
                }
            } else if self.shoo_window_timer > 0.0 {
                self.shoo_window_timer -= dt;
                if self.shoo_window_timer <= 0.0 {
                    self.shoo_sweep_accum = 0.0;
                }
            }
        } else {
            self.shoo_sweep_accum = 0.0;
            self.shoo_active_timer = 0.0;
            self.shoo_just_triggered = false;
        }

        // 5. Cursor following calibrated across all 4 `FollowMode` feels (strictly aligned with `motion_tuning`)
        // Compute chase distance against the edge-clamped reachable target (same `58 * scale` margin as `CatAnimator`)
        // so `InstantLock` never deadlocks when the cursor sits flush against a screen edge.
        // During Pomodoro Focus Mode (`focus_mode_active == true`), never actively chase the cursor.
        let s = obs.scale.max(0.5);
        let has_valid_work_area =
            obs.work_area.right > obs.work_area.left && obs.work_area.bottom > obs.work_area.top;
        let reachable_target = if has_valid_work_area {
            obs.work_area.clamp_point(obs.cursor_pos, 58.0 * s)
        } else {
            obs.cursor_pos
        };
        let raw_dist = obs.cursor_pos.distance(obs.cat_pos);
        let dist = raw_dist.min(reachable_target.distance(obs.cat_pos));
        let (start_follow_dist, stop_follow_dist) =
            Self::follow_thresholds(obs.follow_mode, s, self.personality.chase_dist_mult);

        if obs.focus_mode_active {
            self.following = false;
        }

        // Fatigue stamina tracking (infinite stamina when `fatigue_enabled == false`)
        if obs.fatigue_enabled {
            if self.following && dist > 180.0 * s {
                let drain = match obs.follow_mode {
                    FollowMode::InstantLock => 0.16,
                    FollowMode::Snappy => 0.14,
                    FollowMode::YarnChase => 0.11,
                    FollowMode::Chase => 0.07,
                };
                self.stamina = (self.stamina - dt * drain).max(0.0);
                if self.stamina <= 0.01 {
                    self.exhausted_rest_timer = 2.8;
                    self.following = false;
                    self.pounce_stage = 0;
                    self.active = None;
                    return CatIntent::TiredPant;
                }
            } else {
                self.stamina = (self.stamina + dt * 0.25).min(1.0);
            }
        } else {
            self.stamina = 1.0;
            self.exhausted_rest_timer = 0.0;
        }

        if !obs.focus_mode_active {
            let idle_stop_secs = match obs.follow_mode {
                FollowMode::InstantLock => f32::INFINITY, // Never drops follow on cursor pause!
                FollowMode::YarnChase => 3.0,
                FollowMode::Snappy => 2.5,
                FollowMode::Chase => 1.8,
            };
            if obs.cursor_idle_secs >= idle_stop_secs {
                self.following = false;
            } else if !self.following && dist > start_follow_dist {
                self.following = true;
            } else if self.following && dist < stop_follow_dist {
                self.following = false;
            }
        }

        let ai_fresh = obs.ai_enabled
            && obs.ai.updated_age_sec.is_finite()
            && obs.ai.updated_age_sec < 30.0
            && obs.ai.status != AiActivityState::Idle;
        let audio_active = obs.audio_enabled && obs.audio.is_some_and(|a| a.vibe_fade > 0.25);

        // If finishing an in-place spontaneous behavior and cursor isn't far chasing, let it finish!
        // Passive spontaneous loafing yields immediately to fresh AI or active audio cues.
        if let Some(ref mut act) = self.active {
            act.remaining -= dt;
            let cursor_far_chase =
                !obs.focus_mode_active && dist > 320.0 * s && obs.cursor_vel.length() > 90.0;
            let passive_loaf_yield =
                matches!(act.intent, CatIntent::IdleRest { .. }) && (ai_fresh || audio_active);
            let instant_lock_override =
                !obs.focus_mode_active && obs.follow_mode == FollowMode::InstantLock;
            if act.remaining > 0.0
                && !cursor_far_chase
                && !instant_lock_override
                && !passive_loaf_yield
            {
                self.following = false;
                return act.intent;
            }
            self.active = None;
            self.next_spontaneous_in = self.rng.range(7.5, 16.0);
        }

        if self.following {
            self.next_spontaneous_in = self.rng.range(6.5, 13.5);
            return CatIntent::FollowCursor {
                target: obs.cursor_pos,
            };
        }

        // Occasional mid-range playful ambush pounce when cursor pauses within pounce range!
        let pounce_allowed = !obs.focus_mode_active && obs.follow_mode != FollowMode::Chase;
        let pounce_max_idle = if obs.follow_mode == FollowMode::YarnChase { 5.2 } else { 4.0 };
        if pounce_allowed
            && self.pounce_cooldown <= 0.0
            && dist > 110.0 * s
            && dist < 245.0 * s
            && obs.cursor_idle_secs > 0.35
            && obs.cursor_idle_secs < pounce_max_idle
        {
            self.pounce_stage = 1;
            self.pounce_timer = 0.72;
            return CatIntent::PounceCrouch;
        }

        // 6. Local AI co-pilot awareness (strictly below chase/pet/play/click/typing, above audio & idle)
        // Explicit `Done` / `WaitingApproval` / `Error` and fresh `Coding` / `Thinking` respond cleanly;
        // when AI is `Idle` or stale (>= 30s), audio (`SpeechListen` / `MusicVibe`) takes over.
        if ai_fresh {
            match obs.ai.status {
                AiActivityState::Done => return CatIntent::AiDoneHop,
                AiActivityState::WaitingApproval | AiActivityState::Error => {
                    return CatIntent::AiNeedAttention;
                }
                AiActivityState::Coding => return CatIntent::AiCodingTap,
                AiActivityState::Thinking => return CatIntent::AiThinking,
                AiActivityState::Idle => {}
            }
        }

        // 7. Real-time WASAPI FFT audio reactions (attentive quiet speech listening vs music vibe)
        if audio_active {
            if let Some(a) = obs.audio {
                if a.is_speech_like {
                    return CatIntent::SpeechListen;
                }
                return CatIntent::MusicVibe;
            }
        }

        // 8. Quiet companion posture in Pomodoro Focus Mode (sit / loaf without distracting bursts)
        if obs.focus_mode_active {
            return CatIntent::IdleRest {
                loaf: obs.cursor_idle_secs > 10.0,
            };
        }

        // 9. Spontaneous living idle behaviors (Knead / FaceGroom / BigStretch / SlowBlink / Loaf)
        self.next_spontaneous_in -= dt;
        if self.next_spontaneous_in <= 0.0 {
            let beh = self.pick_spontaneous();
            let intent = beh.intent;
            self.active = Some(beh);
            self.next_spontaneous_in = self.spontaneous_interval();
            return intent;
        }

        if obs.cursor_idle_secs > 18.0 {
            CatIntent::IdleRest { loaf: true }
        } else {
            CatIntent::IdleRest { loaf: false }
        }
    }

    fn mood(&self) -> CatMood {
        self.mood
    }

    fn trigger_preview(&mut self, action: CatAction, duration_secs: f32) {
        let intent = match action {
            CatAction::Kneading => CatIntent::Knead,
            CatAction::FaceGrooming => CatIntent::FaceGroom,
            CatAction::BigStretch => CatIntent::BigStretch,
            CatAction::PawSwat => CatIntent::PawSwat,
            CatAction::Roll => CatIntent::Roll,
            CatAction::Dizzy => CatIntent::Dizzy,
            CatAction::Typing => CatIntent::Typing,
            CatAction::SocialNuzzle => CatIntent::SocialNuzzle,
            CatAction::SocialPlayTap => CatIntent::SocialPlayTap,
            CatAction::SocialCuddleSleep => CatIntent::SocialCuddleSleep,
            CatAction::PetPurr => CatIntent::PetPurr,
            CatAction::ChinScratch => CatIntent::ChinScratch,
            CatAction::SlowBlink => CatIntent::SlowBlink,
            CatAction::MusicVibe => CatIntent::MusicVibe,
            CatAction::SpeechListen => CatIntent::SpeechListen,
            CatAction::AiThinking => CatIntent::AiThinking,
            CatAction::AiCodingTap => CatIntent::AiCodingTap,
            CatAction::AiDoneHop => CatIntent::AiDoneHop,
            CatAction::AiNeedAttention => CatIntent::AiNeedAttention,
            CatAction::LieDown => CatIntent::LieDown,
            CatAction::Sleep => CatIntent::Sleep,
            CatAction::TiredPant => CatIntent::TiredPant,
            CatAction::SunbeamNap => CatIntent::SunbeamNap,
            CatAction::WindowPeek => CatIntent::WindowPeek,
            CatAction::PounceCrouch => CatIntent::PounceCrouch,
            CatAction::PounceLeap => CatIntent::PounceLeap,
            _ => CatIntent::IdleRest { loaf: false },
        };
        self.active = Some(ActiveBehavior {
            intent,
            remaining: duration_secs.max(0.25),
            is_preview: true,
        });
    }

    fn clear_preview(&mut self) {
        if self.active.is_some_and(|b| b.is_preview) {
            self.active = None;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::Vec2;
    use cat_core::ScreenRect;

    fn make_obs(mode: FollowMode, dist_x: f32, idle_secs: f32, fatigue_enabled: bool) -> WorldObservation {
        WorldObservation {
            cursor_pos: Vec2::new(dist_x, 0.0),
            cursor_vel: Vec2::ZERO,
            cat_pos: Vec2::ZERO,
            work_area: ScreenRect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1080.0 },
            scale: 1.0,
            hovering_body: false,
            hovering_head: false,
            hovering_chin: false,
            petting_intensity: 0.0,
            chin_scratch_intensity: 0.0,
            left_clicked: false,
            dragging: false,
            falling: false,
            cursor_idle_secs: idle_secs,
            time_secs: 1.0,
            follow_mode: mode,
            fatigue_enabled,
            shoo_enabled: true,
            audio_enabled: false,
            ai_enabled: false,
            focus_mode_active: false,
            audio: None,
            ai: Default::default(),
        }
    }

    #[test]
    fn follow_modes_have_distinct_start_thresholds_and_instant_lock_ignores_pause() {
        // At dist=90px, InstantLock (threshold ~58.6px) starts chasing immediately,
        // while Snappy (~87.8px) chases, YarnChase (~109.8px) and Chase (~173.2px) stay put.
        let mut b_lock = UtilityBrain::new(1);
        let mut b_yarn = UtilityBrain::new(1);
        let mut b_lazy = UtilityBrain::new(1);

        let i_lock = b_lock.decide(&make_obs(FollowMode::InstantLock, 90.0, 5.0, false), 0.016);
        let i_yarn = b_yarn.decide(&make_obs(FollowMode::YarnChase, 90.0, 0.2, false), 0.016);
        let i_lazy = b_lazy.decide(&make_obs(FollowMode::Chase, 140.0, 0.2, false), 0.016);

        assert!(matches!(i_lock, CatIntent::FollowCursor { .. }), "InstantLock must follow even at idle=5.0s");
        assert!(!matches!(i_yarn, CatIntent::FollowCursor { .. }), "YarnChase stays calm at 90px");
        assert!(!matches!(i_lazy, CatIntent::FollowCursor { .. }), "Chase has wide deadzone at 140px");
    }

    #[test]
    fn fatigue_drains_stamina_when_enabled_and_stays_full_when_disabled() {
        let mut b_on = UtilityBrain::new(7);
        let obs_on = make_obs(FollowMode::Snappy, 400.0, 0.0, true);
        for _ in 0..500 {
            b_on.decide(&obs_on, 0.02);
        }
        assert!(b_on.stamina() < 1.0 || b_on.is_panting_rest());

        let mut b_off = UtilityBrain::new(7);
        let obs_off = make_obs(FollowMode::Snappy, 400.0, 0.0, false);
        for _ in 0..500 {
            b_off.decide(&obs_off, 0.02);
        }
        assert!((b_off.stamina() - 1.0).abs() < 1e-4);
        assert!(!b_off.is_panting_rest());
    }

    #[test]
    fn instant_lock_80px_does_not_deadlock_and_aligns_with_motion_tuning() {
        let (spd, acc, safe_mult) = UtilityBrain::motion_tuning(FollowMode::InstantLock);
        assert!((safe_mult - 0.45).abs() < 1e-4);
        assert!(spd > 1.5 && acc > 2.0);

        let (start, stop) = UtilityBrain::follow_thresholds(FollowMode::InstantLock, 1.0, 1.0);
        assert!((start - 46.0).abs() < 1e-4);
        assert!((stop - 34.0).abs() < 1e-4);
        // Animator safe_dist = 72.0 * safe_dist_mult = 32.4 < stop (34.0) < start (46.0) < 80.0
        assert!(72.0 * safe_mult < stop);

        let mut brain = UtilityBrain::new(42);
        // Cursor at 80px must immediately trigger FollowCursor (eliminating old 80px vs 88px deadlock).
        let intent_80 = brain.decide(&make_obs(FollowMode::InstantLock, 80.0, 2.0, false), 0.016);
        assert!(matches!(intent_80, CatIntent::FollowCursor { .. }));
        // Still chasing down to 40px.
        let intent_40 = brain.decide(&make_obs(FollowMode::InstantLock, 40.0, 2.0, false), 0.016);
        assert!(matches!(intent_40, CatIntent::FollowCursor { .. }));
        // Stops cleanly inside < 34px.
        let intent_32 = brain.decide(&make_obs(FollowMode::InstantLock, 32.0, 2.0, false), 0.016);
        assert!(!matches!(intent_32, CatIntent::FollowCursor { .. }));
    }

    #[test]
    fn tired_pant_triggers_dedicated_intent_and_petting_accelerates_recovery_3_5x() {
        // Exhaust two identical brains identically.
        let mut b_pet = UtilityBrain::new(17);
        let mut b_idle = UtilityBrain::new(17);
        let chase_obs = make_obs(FollowMode::InstantLock, 420.0, 0.0, true);
        let mut entered_pant = false;
        for _ in 0..450 {
            let i1 = b_pet.decide(&chase_obs, 0.02);
            let i2 = b_idle.decide(&chase_obs, 0.02);
            if matches!(i1, CatIntent::TiredPant) {
                assert!(matches!(i2, CatIntent::TiredPant));
                assert_eq!(i1.into_action(), CatAction::TiredPant);
                entered_pant = true;
                break;
            }
        }
        assert!(entered_pant, "expected TiredPant when stamina drains out");
        assert!(b_pet.is_panting_rest());
        assert!(b_idle.is_panting_rest());

        // Compare recovery over 0.4s: petting must recover 3.5x faster than idle.
        let mut pet_obs = make_obs(FollowMode::InstantLock, 20.0, 0.0, true);
        pet_obs.petting_intensity = 0.25;
        let idle_obs = make_obs(FollowMode::InstantLock, 20.0, 0.0, true);

        let s0_pet = b_pet.stamina();
        let s0_idle = b_idle.stamina();
        for _ in 0..20 {
            let i_p = b_pet.decide(&pet_obs, 0.02);
            let i_i = b_idle.decide(&idle_obs, 0.02);
            assert!(matches!(i_p, CatIntent::TiredPant));
            assert!(matches!(i_i, CatIntent::TiredPant));
        }
        let gain_pet = b_pet.stamina() - s0_pet;
        let gain_idle = b_idle.stamina() - s0_idle;
        assert!(
            (gain_pet / gain_idle - 3.5).abs() < 0.05,
            "expected 3.5x stamina gain under petting, got pet={gain_pet} idle={gain_idle}"
        );

        // Continue petting until stamina >= 0.55 -> must exit TiredPant early while unpetted is still panting!
        for _ in 0..30 {
            let _ = b_pet.decide(&pet_obs, 0.02);
            let _ = b_idle.decide(&idle_obs, 0.02);
        }
        assert!(b_pet.stamina() >= 0.55);
        assert!(!b_pet.is_panting_rest(), "petting must exit TiredPant early at stamina >= 0.55");
        assert!(b_idle.is_panting_rest(), "unpetted cat should still be resting");
    }

    #[test]
    fn shoo_disabled_never_triggers_shoo_edge() {
        let mut brain = UtilityBrain::new(9);
        let mut obs = make_obs(FollowMode::YarnChase, 40.0, 0.0, false);
        obs.shoo_enabled = false;
        obs.cursor_vel = Vec2::new(1200.0, 0.0);
        for _ in 0..40 {
            let _ = brain.decide(&obs, 0.02);
        }
        assert!(!brain.take_shoo_triggered());
        assert!(!brain.is_shooed());

        // Enabling shoo_enabled allows rapid sweeps to fire the one-shot edge.
        obs.shoo_enabled = true;
        let mut fired = false;
        for _ in 0..40 {
            let _ = brain.decide(&obs, 0.02);
            if brain.take_shoo_triggered() {
                fired = true;
                break;
            }
        }
        assert!(fired);
        assert!(!brain.take_shoo_triggered(), "one-shot edge must clear after take");
    }

    #[test]
    fn instant_lock_curious_does_not_deadlock_at_left_screen_edge() {
        let mut brain = UtilityBrain::new(2026);
        brain.set_personality_profile(cat_core::CatPersonality::Curious.profile());
        let work_area = ScreenRect {
            left: 0.0,
            top: 0.0,
            right: 1920.0,
            bottom: 1040.0,
        };
        let mut anim = cat_core::CatAnimator::new(
            cat_core::CatSkin::Siamese,
            Vec2::new(300.0, 520.0),
            1.0,
        );
        anim.set_personality(cat_core::CatPersonality::Curious);
        let cursor = Vec2::new(0.0, 520.0);
        let (spd_m, acc_m, safe_m) = UtilityBrain::motion_tuning(FollowMode::InstantLock);

        let mut stopped_cleanly = false;
        let mut saw_follow = false;
        for step_idx in 0..240 {
            let obs = WorldObservation {
                cursor_pos: cursor,
                cursor_vel: Vec2::ZERO,
                cat_pos: anim.pos,
                work_area,
                scale: 1.0,
                hovering_body: false,
                hovering_head: false,
                hovering_chin: false,
                petting_intensity: 0.0,
                chin_scratch_intensity: 0.0,
                left_clicked: false,
                dragging: false,
                falling: false,
                cursor_idle_secs: step_idx as f32 * 0.016,
                time_secs: step_idx as f32 * 0.016,
                follow_mode: FollowMode::InstantLock,
                fatigue_enabled: false,
                shoo_enabled: false,
                audio_enabled: false,
                ai_enabled: false,
                focus_mode_active: false,
                audio: None,
                ai: Default::default(),
            };
            let intent = brain.decide(&obs, 0.016);
            if matches!(intent, CatIntent::FollowCursor { .. }) {
                saw_follow = true;
            } else if saw_follow {
                stopped_cleanly = true;
                break;
            }
            let cmd = cat_core::MotionCommand {
                desired_action: intent.into_action(),
                follow_target: match intent {
                    CatIntent::FollowCursor { target } => Some(target),
                    _ => None,
                },
                follow_speed_mult: spd_m,
                follow_accel_mult: acc_m,
                follow_safe_dist_mult: safe_m,
                ..Default::default()
            };
            anim.step(0.016, cursor, work_area, 1008.0, &[], cmd, false);
        }
        assert!(saw_follow, "cat at x=300 must chase cursor at x=0");
        assert!(
            stopped_cleanly,
            "InstantLock + Curious must stop cleanly once near left edge clamp (58px), ended at pos={:?}",
            anim.pos
        );
        assert!(!brain.is_following());

        // Also verify direct clamped position (x = 58.0, cursor x = 0.0) stays idle immediately.
        let edge_obs = WorldObservation {
            cursor_pos: Vec2::new(0.0, 520.0),
            cursor_vel: Vec2::ZERO,
            cat_pos: Vec2::new(58.0, 520.0),
            work_area,
            scale: 1.0,
            hovering_body: false,
            hovering_head: false,
            hovering_chin: false,
            petting_intensity: 0.0,
            chin_scratch_intensity: 0.0,
            left_clicked: false,
            dragging: false,
            falling: false,
            cursor_idle_secs: 0.0,
            time_secs: 5.0,
            follow_mode: FollowMode::InstantLock,
            fatigue_enabled: false,
            shoo_enabled: false,
            audio_enabled: false,
            ai_enabled: false,
            focus_mode_active: false,
            audio: None,
            ai: Default::default(),
        };
        let intent = brain.decide(&edge_obs, 0.016);
        assert!(!matches!(intent, CatIntent::FollowCursor { .. }));
        assert!(!brain.is_following());
    }

    #[test]
    fn audio_fft_switches_cleanly_between_speech_listen_and_music_vibe() {
        use crate::contract::AudioCue;

        let mut brain = UtilityBrain::new(101);
        let mut obs = make_obs(FollowMode::YarnChase, 20.0, 2.0, false);
        obs.audio_enabled = true;

        // Below vibe_fade threshold (<= 0.25) -> stays idle
        obs.audio = Some(AudioCue {
            rms_energy: 0.4,
            bass_beat_impulse: 0.7,
            mid_smoothness: 0.6,
            treble_sparkle: 0.5,
            is_speech_like: false,
            vibe_fade: 0.25,
            ..Default::default()
        });
        let low_intent = brain.decide(&obs, 0.016);
        assert!(!matches!(low_intent, CatIntent::MusicVibe | CatIntent::SpeechListen));

        // Active speech-like signal -> SpeechListen (never dances to meetings/podcasts!)
        obs.audio = Some(AudioCue {
            rms_energy: 0.45,
            mid_energy: 0.65,
            is_speech_like: true,
            vibe_fade: 0.80,
            ..Default::default()
        });
        let speech_intent = brain.decide(&obs, 0.016);
        assert!(matches!(speech_intent, CatIntent::SpeechListen));
        assert_eq!(speech_intent.into_action(), CatAction::SpeechListen);

        // Active music signal -> MusicVibe
        obs.audio = Some(AudioCue {
            rms_energy: 0.6,
            bass_energy: 0.75,
            bass_beat_impulse: 0.9,
            mid_smoothness: 0.7,
            treble_sparkle: 0.6,
            is_speech_like: false,
            vibe_fade: 0.85,
            ..Default::default()
        });
        let music_intent = brain.decide(&obs, 0.016);
        assert!(matches!(music_intent, CatIntent::MusicVibe));
        assert_eq!(music_intent.into_action(), CatAction::MusicVibe);

        // Disabled audio ignores signal
        obs.audio_enabled = false;
        let off_intent = brain.decide(&obs, 0.016);
        assert!(!matches!(off_intent, CatIntent::MusicVibe | CatIntent::SpeechListen));
    }

    #[test]
    fn local_ai_responds_to_all_four_states_without_preempting_chase_or_petting() {
        use crate::contract::{AiMonitorCue, AudioCue};

        let mut brain = UtilityBrain::new(202);
        let mut obs = make_obs(FollowMode::YarnChase, 20.0, 2.0, false);
        obs.ai_enabled = true;
        obs.audio_enabled = true;
        obs.audio = Some(AudioCue {
            rms_energy: 0.6,
            bass_beat_impulse: 0.8,
            is_speech_like: false,
            vibe_fade: 0.9,
            ..Default::default()
        });

        // 1) All 4 active AI states respond cleanly when idle & fresh (< 30s), outranking music
        for (status, expected_action) in [
            (AiActivityState::Thinking, CatAction::AiThinking),
            (AiActivityState::Coding, CatAction::AiCodingTap),
            (AiActivityState::Done, CatAction::AiDoneHop),
            (AiActivityState::WaitingApproval, CatAction::AiNeedAttention),
            (AiActivityState::Error, CatAction::AiNeedAttention),
        ] {
            obs.ai = AiMonitorCue {
                status,
                progress: Some(0.5),
                updated_age_sec: 1.5,
            };
            let intent = brain.decide(&obs, 0.016);
            assert_eq!(
                intent.into_action(),
                expected_action,
                "expected {expected_action:?} for fresh AI state {status:?}"
            );
        }

        // 2) Stale AI (>= 30s) or Idle yields cleanly to MusicVibe / SpeechListen
        obs.ai = AiMonitorCue {
            status: AiActivityState::Done,
            progress: None,
            updated_age_sec: 30.0,
        };
        assert!(matches!(brain.decide(&obs, 0.016), CatIntent::MusicVibe));

        obs.ai = AiMonitorCue {
            status: AiActivityState::Idle,
            progress: None,
            updated_age_sec: 0.2,
        };
        obs.audio.as_mut().unwrap().is_speech_like = true;
        assert!(matches!(brain.decide(&obs, 0.016), CatIntent::SpeechListen));

        // 3) Never preempts cursor following, petting, chin scratch, or direct clicks
        obs.ai = AiMonitorCue {
            status: AiActivityState::Done,
            progress: None,
            updated_age_sec: 0.5,
        };

        let mut chase_obs = obs.clone();
        chase_obs.cursor_pos = Vec2::new(420.0, 0.0);
        chase_obs.cursor_idle_secs = 0.0;
        assert!(
            matches!(brain.decide(&chase_obs, 0.016), CatIntent::FollowCursor { .. }),
            "AI Done must never preempt active cursor chasing"
        );

        let mut pet_obs = obs.clone();
        pet_obs.petting_intensity = 0.5;
        assert!(
            matches!(brain.decide(&pet_obs, 0.016), CatIntent::PetPurr),
            "AI Done must never preempt head petting"
        );

        let mut chin_obs = obs.clone();
        chin_obs.chin_scratch_intensity = 0.5;
        assert!(
            matches!(brain.decide(&chin_obs, 0.016), CatIntent::ChinScratch),
            "AI Done must never preempt chin scratch"
        );

        let mut click_obs = obs.clone();
        click_obs.left_clicked = true;
        assert!(
            matches!(brain.decide(&click_obs, 0.016), CatIntent::PawSwat),
            "AI Done must never preempt direct click"
        );
    }

    #[test]
    fn focus_mode_suppresses_cursor_chase_and_allows_direct_interactions() {
        let mut brain = UtilityBrain::new(303);
        let mut obs = make_obs(FollowMode::InstantLock, 500.0, 0.0, false);
        obs.focus_mode_active = true;

        // Even under InstantLock with cursor 500px away, cat refuses to chase and rests calmly
        for _ in 0..120 {
            let intent = brain.decide(&obs, 0.05);
            assert!(
                matches!(intent, CatIntent::IdleRest { .. }),
                "focus_mode_active must stay in quiet IdleRest, got {intent:?}"
            );
            assert!(!brain.is_following());
        }

        // Direct petting / chin scratch / click still work during focus mode
        let mut pet_obs = obs.clone();
        pet_obs.petting_intensity = 0.45;
        assert!(matches!(brain.decide(&pet_obs, 0.016), CatIntent::PetPurr));

        let mut chin_obs = obs.clone();
        chin_obs.chin_scratch_intensity = 0.45;
        assert!(matches!(brain.decide(&chin_obs, 0.016), CatIntent::ChinScratch));

        let mut click_obs = obs.clone();
        click_obs.left_clicked = true;
        assert!(matches!(brain.decide(&click_obs, 0.016), CatIntent::PawSwat));

        // Dragging stays safe and clears follow state
        let mut drag_obs = obs.clone();
        drag_obs.dragging = true;
        assert!(matches!(
            brain.decide(&drag_obs, 0.016),
            CatIntent::IdleRest { loaf: false }
        ));
    }

    #[test]
    fn trigger_preview_supports_sunbeam_nap_speech_and_all_ai_actions() {
        let mut brain = UtilityBrain::new(404);
        let obs = make_obs(FollowMode::YarnChase, 20.0, 1.0, false);

        for action in [
            CatAction::SunbeamNap,
            CatAction::SpeechListen,
            CatAction::AiThinking,
            CatAction::AiCodingTap,
            CatAction::AiDoneHop,
            CatAction::AiNeedAttention,
        ] {
            brain.trigger_preview(action, 1.0);
            assert!(brain.is_previewing());
            let intent = brain.decide(&obs, 0.016);
            assert_eq!(
                intent.into_action(),
                action,
                "trigger_preview must faithfully map {action:?}"
            );
            brain.clear_preview();
            assert!(!brain.is_previewing());
        }
    }

    #[test]
    fn pounce_egg_edge_fires_once_on_crouch_to_leap_transition() {
        let mut brain = UtilityBrain::new(505);
        // YarnChase has idle_stop_secs=3.0 and pounce_max_idle=5.2, so dist=180px & idle=3.5s
        // keeps following=false while staying inside mid-range pounce window (110..245px).
        let obs = make_obs(FollowMode::YarnChase, 180.0, 3.5, false);

        let mut saw_crouch = false;
        let mut saw_leap = false;
        let mut egg_fires = 0u32;

        for _ in 0..450 {
            let intent = brain.decide(&obs, 0.1);
            match intent {
                CatIntent::PounceCrouch => {
                    saw_crouch = true;
                    assert!(
                        !brain.take_pounce_egg_triggered(),
                        "egg edge must not fire before PounceCrouch -> PounceLeap"
                    );
                }
                CatIntent::PounceLeap => {
                    saw_leap = true;
                    if brain.take_pounce_egg_triggered() {
                        egg_fires += 1;
                    }
                    // Consumed immediately on first take
                    assert!(!brain.take_pounce_egg_triggered());
                }
                _ => {
                    if saw_leap {
                        break;
                    }
                }
            }
        }

        assert!(saw_crouch, "expected playful PounceCrouch after cooldown");
        assert!(saw_leap, "expected PounceLeap following PounceCrouch");
        assert_eq!(egg_fires, 1, "take_pounce_egg_triggered must fire exactly once");
    }

    #[test]
    fn set_external_mood_syncs_positive_mood_and_clamps_bounds() {
        let mut brain = UtilityBrain::new(606);
        brain.set_external_mood(CatMood {
            energy: 0.88,
            affection: 0.96,
            comfort: 0.91,
        });
        let m = brain.mood();
        assert!((m.energy - 0.88).abs() < 1e-5);
        assert!((m.affection - 0.96).abs() < 1e-5);
        assert!((m.comfort - 0.91).abs() < 1e-5);

        brain.set_external_mood(CatMood {
            energy: f32::NAN,
            affection: 1.5,
            comfort: -0.2,
        });
        let m2 = brain.mood();
        assert!((m2.energy - 0.88).abs() < 1e-5);
        assert!((m2.affection - 1.0).abs() < 1e-5);
        assert!((m2.comfort - 0.0).abs() < 1e-5);
    }
}
