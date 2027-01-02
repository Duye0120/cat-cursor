//! Non-intrusive Windows text caret / IME exclusion tracking and RawInput keyboard sensing.
//!
//! Design invariants (aligned with v1 `CaretTracker.cs` & `CatOverlayForm.cs`):
//! - **Zero keylogging & zero clipboard access**: Only key-activity timing and chord flags
//!   (`Ctrl+C` / `Ctrl+V` / `Enter` / `Esc`) are emitted; no characters are stored and no
//!   clipboard API is ever touched.
//! - **Zero key swallowing**: Keyboard registration uses `RIDEV_INPUTSINK` passive observation.
//! - **Zero UI blocking**: Caret / IME queries are throttled (default `65ms`), safely guard
//!   every handle, bound cross-process IME queries via `SendMessageTimeoutW`, and filter
//!   abnormal/zero/off-screen coordinates.

use std::time::{Duration, Instant};

use glam::Vec2;

use crate::WindowRect;

/// Default minimum interval between OS caret / IME polling probes (matches v1 `65ms`).
pub const DEFAULT_CARET_POLL_INTERVAL_MS: u64 = 65;
/// Maximum age (seconds) before a cached caret snapshot expires (matches v1 `9000ms`).
pub const MAX_CARET_AGE_SECS: f32 = 9.0;
/// Maximum accepted caret bounding-box height in pixels (matches v1 `h <= 180`).
pub const MAX_CARET_HEIGHT: i32 = 180;
/// Maximum accepted caret bounding-box width in pixels (rejects full-selection/window rects).
pub const MAX_CARET_WIDTH: i32 = 64;
/// Screen-boundary tolerance when validating caret coordinates against virtual desktop bounds.
const SCREEN_BOUNDS_MARGIN: f32 = 8.0;

/// Seconds of typing silence after which Bongo paws naturally retract.
pub const PAW_RETRACT_SECS: f32 = 0.9;
/// Minimum cooldown between visible paw taps to prevent per-character twitching.
pub const TAP_COOLDOWN_SECS: f32 = 0.065;
/// Maximum tracked typing combo count (matches v1 `Math.Min(99, ...)`).
pub const MAX_TYPING_COMBO: u32 = 99;
/// Maximum smoothed typing speed clamp (keys/sec).
const MAX_KEYS_PER_SEC: f32 = 20.0;

/// RawInput keyboard message constants.
pub const WM_KEYDOWN: u32 = 0x0100;
pub const WM_KEYUP: u32 = 0x0101;
pub const WM_SYSKEYDOWN: u32 = 0x0104;
pub const WM_SYSKEYUP: u32 = 0x0105;
pub const RI_KEY_BREAK: u16 = 0x0001;

/// RawInput mouse header & wheel constants.
pub const RIM_TYPEMOUSE: u32 = 0;
pub const RI_MOUSE_WHEEL: u16 = 0x0400;

/// Virtual-key codes used by keyboard sensing.
pub const VK_BACK: u16 = 0x08;
pub const VK_TAB: u16 = 0x09;
pub const VK_RETURN: u16 = 0x0D;
pub const VK_ESCAPE: u16 = 0x1B;
pub const VK_SPACE: u16 = 0x20;
pub const VK_DELETE: u16 = 0x2E;
pub const VK_C: u16 = 0x43;
pub const VK_V: u16 = 0x56;
pub const VK_VOLUME_DOWN: u16 = 0xAE;
pub const VK_VOLUME_UP: u16 = 0xAF;

/// Passive RawInput mouse wheel delta event (100% read-only; never swallows scroll).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RawMouseWheelEvent {
    /// Signed wheel delta (typically multiples of `±120`, sign-extended from `RAWMOUSE.usButtonData`).
    pub delta: i16,
}

/// Snapshot of the active text typing caret and its IME candidate-box exclusion zone.
#[derive(Debug, Clone, Copy, Default)]
pub struct CaretSnapshot {
    pub valid: bool,
    pub caret_pos: Vec2,
    pub exclusion_rect: WindowRect,
    pub ime_active: bool,
    pub age_secs: f32,
}

impl CaretSnapshot {
    /// Returns true if the snapshot is valid and no older than `max_age_secs`.
    pub fn is_fresh(&self, max_age_secs: f32) -> bool {
        self.valid && self.age_secs >= 0.0 && self.age_secs <= max_age_secs
    }

    /// Returns true if an axis-aligned rectangle overlaps the exclusion zone.
    pub fn overlaps_rect(&self, min_x: f32, min_y: f32, max_x: f32, max_y: f32) -> bool {
        if !self.valid {
            return false;
        }
        let ex_l = self.exclusion_rect.left as f32;
        let ex_t = self.exclusion_rect.top as f32;
        let ex_r = self.exclusion_rect.right as f32;
        let ex_b = self.exclusion_rect.bottom as f32;
        max_x > ex_l && min_x < ex_r && max_y > ex_t && min_y < ex_b
    }

    /// Returns true if a circle (e.g. cat bounding radius) overlaps the exclusion zone.
    pub fn overlaps_circle(&self, center: Vec2, radius: f32) -> bool {
        if !self.valid {
            return false;
        }
        let r = radius.max(0.0);
        let cx = center.x.clamp(
            self.exclusion_rect.left as f32,
            self.exclusion_rect.right as f32,
        );
        let cy = center.y.clamp(
            self.exclusion_rect.top as f32,
            self.exclusion_rect.bottom as f32,
        );
        let dx = center.x - cx;
        let dy = center.y - cy;
        (dx * dx + dy * dy) < (r * r)
    }
}

/// Pure validator for Win32 client-space caret rectangles (`rcCaret`).
pub fn is_valid_caret_rect(left: i32, top: i32, right: i32, bottom: i32) -> bool {
    if right < left || bottom < top {
        return false;
    }
    let w = right.saturating_sub(left);
    let h = bottom.saturating_sub(top);
    (w > 0 || h > 0) && w <= MAX_CARET_WIDTH && h <= MAX_CARET_HEIGHT
}

/// Pure validator rejecting NaN/Inf, degenerate `(0, 0)`, and off-screen coordinates.
pub fn is_valid_screen_point(pos: Vec2, virtual_bounds: (f32, f32, f32, f32)) -> bool {
    if !pos.x.is_finite() || !pos.y.is_finite() {
        return false;
    }
    if pos.x.abs() < 1.0 && pos.y.abs() < 1.0 {
        return false;
    }
    let (left, top, right, bottom) = virtual_bounds;
    if right <= left || bottom <= top {
        return false;
    }
    pos.x >= left - SCREEN_BOUNDS_MARGIN
        && pos.x <= right + SCREEN_BOUNDS_MARGIN
        && pos.y >= top - SCREEN_BOUNDS_MARGIN
        && pos.y <= bottom + SCREEN_BOUNDS_MARGIN
}

/// Computes the IME/caret exclusion rectangle matching v1 `EvaluateImeAvoidance` geometry.
///
/// When `caret_pos` sits near the bottom of its monitor work area (`< 160px`), the candidate
/// box flips upward above the caret line.
pub fn compute_ime_exclusion_rect(
    caret_pos: Vec2,
    ime_active: bool,
    work_bottom: f32,
    hwnd: isize,
) -> WindowRect {
    let near_bottom = (work_bottom - caret_pos.y) < 160.0;
    let (left, right, top, bottom) = if ime_active {
        (
            caret_pos.x - 45.0,
            caret_pos.x + 320.0,
            if near_bottom {
                caret_pos.y - 125.0
            } else {
                caret_pos.y - 36.0
            },
            if near_bottom {
                caret_pos.y + 60.0
            } else {
                caret_pos.y + 115.0
            },
        )
    } else {
        (
            caret_pos.x - 24.0,
            caret_pos.x + 48.0,
            if near_bottom {
                caret_pos.y - 48.0
            } else {
                caret_pos.y - 24.0
            },
            caret_pos.y + 36.0,
        )
    };

    WindowRect {
        left: left.round() as i32,
        top: top.round() as i32,
        right: right.round() as i32,
        bottom: bottom.round() as i32,
        hwnd,
    }
}

/// Builds a validated `CaretSnapshot` from raw probe parameters.
pub fn build_caret_snapshot(
    caret_pos: Vec2,
    ime_active: bool,
    work_bottom: f32,
    virtual_bounds: (f32, f32, f32, f32),
    hwnd: isize,
    age_secs: f32,
) -> CaretSnapshot {
    if !is_valid_screen_point(caret_pos, virtual_bounds)
        || !age_secs.is_finite()
        || age_secs < 0.0
        || age_secs > MAX_CARET_AGE_SECS
    {
        return CaretSnapshot {
            ime_active,
            ..Default::default()
        };
    }

    CaretSnapshot {
        valid: true,
        caret_pos,
        exclusion_rect: compute_ime_exclusion_rect(caret_pos, ime_active, work_bottom, hwnd),
        ime_active,
        age_secs,
    }
}

/// Throttled, non-blocking tracker for the active foreground text caret and IME state.
#[derive(Debug)]
pub struct CaretTracker {
    min_poll_interval: Duration,
    last_poll: Option<Instant>,
    force_refresh: bool,
    last_fg_hwnd: isize,
    cached_valid: bool,
    cached_pos: Vec2,
    cached_hwnd: isize,
    cached_work_bottom: f32,
    cached_ime_active: bool,
    cached_stamp: Option<Instant>,
}

impl CaretTracker {
    pub fn new() -> Self {
        Self::with_poll_interval(Duration::from_millis(DEFAULT_CARET_POLL_INTERVAL_MS))
    }

    pub fn with_poll_interval(min_poll_interval: Duration) -> Self {
        Self {
            min_poll_interval,
            last_poll: None,
            force_refresh: true,
            last_fg_hwnd: 0,
            cached_valid: false,
            cached_pos: Vec2::ZERO,
            cached_hwnd: 0,
            cached_work_bottom: 1080.0,
            cached_ime_active: false,
            cached_stamp: None,
        }
    }

    /// Requests an immediate caret refresh on the next `poll` call (e.g. after a keystroke).
    pub fn notify_keystroke(&mut self) {
        self.force_refresh = true;
    }

    /// Clears the cached caret snapshot immediately.
    pub fn clear(&mut self) {
        self.cached_valid = false;
        self.cached_ime_active = false;
        self.cached_stamp = None;
        self.last_fg_hwnd = 0;
    }

    /// Returns the cached snapshot with updated `age_secs`, issuing zero OS queries.
    pub fn snapshot(&self, now: Instant) -> CaretSnapshot {
        if !self.cached_valid {
            return CaretSnapshot {
                ime_active: self.cached_ime_active,
                ..Default::default()
            };
        }
        let age_secs = self
            .cached_stamp
            .map(|stamp| now.saturating_duration_since(stamp).as_secs_f32())
            .unwrap_or(f32::INFINITY);
        if age_secs > MAX_CARET_AGE_SECS {
            return CaretSnapshot {
                ime_active: self.cached_ime_active,
                ..Default::default()
            };
        }
        CaretSnapshot {
            valid: true,
            caret_pos: self.cached_pos,
            exclusion_rect: compute_ime_exclusion_rect(
                self.cached_pos,
                self.cached_ime_active,
                self.cached_work_bottom,
                self.cached_hwnd,
            ),
            ime_active: self.cached_ime_active,
            age_secs,
        }
    }

    /// Polls foreground caret & IME state if the throttle interval has elapsed.
    pub fn poll(&mut self, now: Instant) -> CaretSnapshot {
        let elapsed_ok = match self.last_poll {
            None => true,
            Some(prev) => now.saturating_duration_since(prev) >= self.min_poll_interval,
        };
        if !elapsed_ok && !self.force_refresh {
            return self.snapshot(now);
        }

        // Still prevent extreme per-keystroke query storms when force_refresh is spammed.
        if self.force_refresh {
            if let Some(prev) = self.last_poll {
                if now.saturating_duration_since(prev) < Duration::from_millis(16) {
                    return self.snapshot(now);
                }
            }
        }

        self.last_poll = Some(now);
        self.force_refresh = false;

        let probe = probe_foreground_caret();
        match probe {
            ProbeOutcome::NoForeground => {
                self.clear();
            }
            ProbeOutcome::Foreground {
                fg_hwnd,
                caret,
                ime_active,
            } => {
                // Invalidate stale caret coordinates immediately when the user switches windows.
                if fg_hwnd != self.last_fg_hwnd {
                    self.cached_valid = false;
                    self.cached_stamp = None;
                    self.last_fg_hwnd = fg_hwnd;
                }
                self.cached_ime_active = ime_active;

                if let Some((pos, caret_hwnd, work_bottom)) = caret {
                    self.cached_valid = true;
                    self.cached_pos = pos;
                    self.cached_hwnd = caret_hwnd;
                    self.cached_work_bottom = work_bottom;
                    self.cached_stamp = Some(now);
                } else if let Some(stamp) = self.cached_stamp {
                    if now.saturating_duration_since(stamp).as_secs_f32() > MAX_CARET_AGE_SECS {
                        self.cached_valid = false;
                        self.cached_stamp = None;
                    }
                }
            }
        }

        self.snapshot(now)
    }
}

impl Default for CaretTracker {
    fn default() -> Self {
        Self::new()
    }
}

#[allow(dead_code)]
enum ProbeOutcome {
    NoForeground,
    Foreground {
        fg_hwnd: isize,
        caret: Option<(Vec2, isize, f32)>,
        ime_active: bool,
    },
}

/// Snapshot of the modifier keys relevant for shortcut vs typing classification.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct ModifierState {
    pub ctrl: bool,
    pub alt: bool,
    pub win: bool,
    pub shift: bool,
}

impl ModifierState {
    /// True when Ctrl is held without Alt or Win (matches v1 `Ctrl+C`/`Ctrl+V` guard).
    pub fn ctrl_only(&self) -> bool {
        self.ctrl && !self.alt && !self.win
    }

    /// True when any shortcut modifier (Ctrl, Alt, or Win) is held.
    pub fn any_shortcut_chord(&self) -> bool {
        self.ctrl || self.alt || self.win
    }
}

/// Smoothed Bongo-paw typing cadence state.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct TypingCadence {
    /// True while within `PAW_RETRACT_SECS` (`0.9s`) of the last accepted typing keystroke.
    pub active: bool,
    /// Consecutive typing combo counter (clamped to `MAX_TYPING_COMBO`).
    pub combo_count: u32,
    /// Exponentially smoothed typing speed in keys/second.
    pub keys_per_sec: f32,
    /// Alternating paw hand matching v1:
    /// `0` = left paw, `1` = right paw, `2` = both-paw slam (Enter), `3` = rapid scratch (Backspace/Delete).
    pub paw_hand: u8,
    /// True if this keystroke cleared anti-twitch cooldown and should trigger a visible tap.
    pub should_tap: bool,
    /// Seconds elapsed since the last accepted typing keystroke (`99.0` when idle).
    pub idle_secs: f32,
}

impl Default for TypingCadence {
    fn default() -> Self {
        Self {
            active: false,
            combo_count: 0,
            keys_per_sec: 0.0,
            paw_hand: 0,
            should_tap: false,
            idle_secs: 99.0,
        }
    }
}

/// Parsed, privacy-safe keyboard activity event emitted by RawInput.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct KeyboardEvent {
    pub vkey: u16,
    pub is_key_down: bool,
    pub is_repeat: bool,
    /// `Ctrl+C` (without Alt/Win) — triggers 3D fish pickup only; never reads clipboard.
    pub is_ctrl_c: bool,
    /// `Ctrl+V` (without Alt/Win) — triggers throwing out the fish only; never reads clipboard.
    pub is_ctrl_v: bool,
    /// `Enter` (non-shortcut chord) — triggers double-paw slam.
    pub is_enter: bool,
    /// `Esc` — cancels active special actions/toys without blocking other apps.
    pub is_esc: bool,
    /// `Backspace` / `Delete` (non-shortcut chord) — triggers rapid paw scratch.
    pub is_backspace: bool,
    /// Printable typing key (letters, digits, space, tab, backspace/delete, enter, punctuation).
    pub is_typing_key: bool,
    /// System volume up/down key (`VK_VOLUME_UP` / `VK_VOLUME_DOWN`), independent of typing filter.
    pub is_volume_key: bool,
    pub cadence: TypingCadence,
}

/// Stateful repeat-filter and typing-cadence tracker fed by `parse_wm_input`.
#[derive(Debug)]
pub struct KeyboardMonitorState {
    held_keys: [bool; 256],
    combo_count: u32,
    keys_per_sec: f32,
    paw_hand: u8,
    last_typing_at: Option<Instant>,
    last_tap_at: Option<Instant>,
}

impl KeyboardMonitorState {
    pub fn new() -> Self {
        Self {
            held_keys: [false; 256],
            combo_count: 0,
            keys_per_sec: 0.0,
            paw_hand: 0,
            last_typing_at: None,
            last_tap_at: None,
        }
    }

    /// Resets held-key tracking (e.g. after system sleep/resume or desktop lock).
    pub fn reset_held_keys(&mut self) {
        self.held_keys = [false; 256];
    }

    /// Resets both held keys and typing cadence state.
    pub fn reset(&mut self) {
        self.held_keys = [false; 256];
        self.combo_count = 0;
        self.keys_per_sec = 0.0;
        self.paw_hand = 0;
        self.last_typing_at = None;
        self.last_tap_at = None;
    }

    /// Pure read of current typing cadence, naturally retracting paws after `PAW_RETRACT_SECS`.
    pub fn cadence_at(&self, now: Instant) -> TypingCadence {
        let Some(last) = self.last_typing_at else {
            return TypingCadence::default();
        };
        let idle_secs = now.saturating_duration_since(last).as_secs_f32();
        if idle_secs >= PAW_RETRACT_SECS {
            return TypingCadence {
                active: false,
                combo_count: 0,
                keys_per_sec: 0.0,
                paw_hand: self.paw_hand,
                should_tap: false,
                idle_secs,
            };
        }
        let decay = (-idle_secs * 1.8).exp();
        TypingCadence {
            active: true,
            combo_count: self.combo_count,
            keys_per_sec: (self.keys_per_sec * decay).max(0.0),
            paw_hand: self.paw_hand,
            should_tap: false,
            idle_secs,
        }
    }

    /// Advances idle decay and retracts paws cleanly once typing stops for `0.9s`.
    pub fn tick(&mut self, now: Instant) -> TypingCadence {
        if let Some(last) = self.last_typing_at {
            let idle_secs = now.saturating_duration_since(last).as_secs_f32();
            if idle_secs >= PAW_RETRACT_SECS {
                self.combo_count = 0;
                self.keys_per_sec = 0.0;
            }
        }
        self.cadence_at(now)
    }

    /// Pure RawInput key parser (shared by `parse_wm_input` and deterministic unit tests).
    pub fn process_raw_key(
        &mut self,
        vkey: u16,
        flags: u16,
        message: u32,
        mods: ModifierState,
        now: Instant,
    ) -> Option<KeyboardEvent> {
        if vkey == 0 || vkey == 0xFF {
            return None;
        }
        let vk_idx = vkey as usize;
        if vk_idx >= self.held_keys.len() {
            return None;
        }

        let is_break = (flags & RI_KEY_BREAK) != 0;
        let is_key_down = !is_break && (message == WM_KEYDOWN || message == WM_SYSKEYDOWN);
        let is_key_up = is_break || message == WM_KEYUP || message == WM_SYSKEYUP;

        if is_key_up {
            self.held_keys[vk_idx] = false;
            return None;
        }
        if !is_key_down {
            return None;
        }

        let is_repeat = self.held_keys[vk_idx];
        self.held_keys[vk_idx] = true;

        // Suppress action triggers & cadence inflation on key-repeat holds.
        if is_repeat {
            let cadence = self.cadence_at(now);
            if vkey == VK_ESCAPE || is_typing_vkey(vkey) {
                return Some(KeyboardEvent {
                    vkey,
                    is_key_down: true,
                    is_repeat: true,
                    is_ctrl_c: false,
                    is_ctrl_v: false,
                    is_enter: false,
                    is_esc: false,
                    is_backspace: false,
                    is_typing_key: false,
                    is_volume_key: false,
                    cadence,
                });
            }
            return None;
        }

        let is_esc = vkey == VK_ESCAPE;
        let is_ctrl_c = mods.ctrl_only() && vkey == VK_C;
        let is_ctrl_v = mods.ctrl_only() && vkey == VK_V;
        let shortcut_chord = mods.any_shortcut_chord();
        let is_enter = !shortcut_chord && vkey == VK_RETURN;
        let is_backspace = !shortcut_chord && (vkey == VK_BACK || vkey == VK_DELETE);
        let is_typing_key = !shortcut_chord && is_typing_vkey(vkey);
        let is_volume_key = is_volume_vkey(vkey);

        if !is_esc && !is_ctrl_c && !is_ctrl_v && !is_typing_key && !is_volume_key {
            return None;
        }

        let cadence = if is_typing_key {
            self.record_typing_stroke(is_enter, is_backspace, now)
        } else {
            self.cadence_at(now)
        };

        Some(KeyboardEvent {
            vkey,
            is_key_down: true,
            is_repeat: false,
            is_ctrl_c,
            is_ctrl_v,
            is_enter,
            is_esc,
            is_backspace,
            is_typing_key,
            is_volume_key,
            cadence,
        })
    }

    fn record_typing_stroke(&mut self, is_enter: bool, is_backspace: bool, now: Instant) -> TypingCadence {
        let idle_gap = self
            .last_typing_at
            .map(|prev| now.saturating_duration_since(prev).as_secs_f32());

        let burst_expired = idle_gap.map(|g| g >= PAW_RETRACT_SECS).unwrap_or(true);
        if burst_expired {
            self.combo_count = 1;
            self.keys_per_sec = 2.0;
        } else {
            self.combo_count = self.combo_count.saturating_add(1).min(MAX_TYPING_COMBO);
            let gap = idle_gap.unwrap_or(0.25).max(0.04);
            let inst_rate = (1.0 / gap).clamp(0.0, MAX_KEYS_PER_SEC);
            self.keys_per_sec = (self.keys_per_sec * 0.65 + inst_rate * 0.35).clamp(0.0, MAX_KEYS_PER_SEC);
        }
        self.last_typing_at = Some(now);

        let should_tap = match self.last_tap_at {
            None => true,
            Some(prev) => {
                // Enter slams and burst starts always trigger immediately; normal keys respect cooldown.
                is_enter
                    || burst_expired
                    || now.saturating_duration_since(prev).as_secs_f32() >= TAP_COOLDOWN_SECS
            }
        };

        if should_tap {
            self.last_tap_at = Some(now);
            self.paw_hand = if is_enter {
                2
            } else if is_backspace {
                3
            } else if self.paw_hand == 0 {
                1
            } else {
                0
            };
        }

        TypingCadence {
            active: true,
            combo_count: self.combo_count,
            keys_per_sec: self.keys_per_sec,
            paw_hand: self.paw_hand,
            should_tap,
            idle_secs: 0.0,
        }
    }
}

impl Default for KeyboardMonitorState {
    fn default() -> Self {
        Self::new()
    }
}

/// Convenience wrapper combining RawInput registration and `KeyboardMonitorState`.
#[derive(Debug, Default)]
pub struct RawKeyboardMonitor {
    pub state: KeyboardMonitorState,
    registered: bool,
}

impl RawKeyboardMonitor {
    pub fn new() -> Self {
        Self::default()
    }

    /// Registers passive `RIDEV_INPUTSINK` keyboard RawInput observation for `hwnd`.
    pub fn register(&mut self, hwnd: isize) -> bool {
        self.registered = register_raw_keyboard(hwnd);
        self.registered
    }

    pub fn is_registered(&self) -> bool {
        self.registered
    }

    /// Parses a `WM_INPUT` message `lparam` without swallowing keys or reading clipboard.
    pub fn handle_wm_input(&mut self, lparam: isize) -> Option<KeyboardEvent> {
        parse_wm_input(lparam, &mut self.state)
    }

    pub fn tick(&mut self, now: Instant) -> TypingCadence {
        self.state.tick(now)
    }

    pub fn cadence_at(&self, now: Instant) -> TypingCadence {
        self.state.cadence_at(now)
    }

    pub fn reset_held_keys(&mut self) {
        self.state.reset_held_keys();
    }
}

/// Returns true for system volume up/down virtual keys (`VK_VOLUME_DOWN`, `VK_VOLUME_UP`).
pub fn is_volume_vkey(vkey: u16) -> bool {
    matches!(vkey, VK_VOLUME_DOWN | VK_VOLUME_UP)
}

/// Pure parser extracting a signed vertical wheel delta from RawInput mouse fields.
///
/// Validates `dw_type == RIM_TYPEMOUSE (0)` and `(us_button_flags & RI_MOUSE_WHEEL) != 0`,
/// then sign-extends `us_button_data` into `i16`.
pub fn parse_raw_mouse_wheel_fields(
    dw_type: u32,
    us_button_flags: u16,
    us_button_data: u16,
) -> Option<RawMouseWheelEvent> {
    if dw_type != RIM_TYPEMOUSE || (us_button_flags & RI_MOUSE_WHEEL) == 0 {
        return None;
    }
    let delta = us_button_data as i16;
    if delta == 0 {
        return None;
    }
    Some(RawMouseWheelEvent { delta })
}

/// Classifies whether a virtual key represents a typing stroke (excludes pure modifiers,
/// function keys, PrintScreen, Win/Apps, and media/volume keys).
pub fn is_typing_vkey(vkey: u16) -> bool {
    // Reject pure modifiers, Esc, PrintScreen, Win/Apps, F1-F24, lock toggles, and media keys.
    if (0x10..=0x14).contains(&vkey)
        || vkey == VK_ESCAPE
        || vkey == 0x2C
        || (0x5B..=0x5D).contains(&vkey)
        || (0x70..=0x87).contains(&vkey)
        || (0x90..=0x91).contains(&vkey)
        || (0xA0..=0xB7).contains(&vkey)
    {
        return false;
    }

    matches!(
        vkey,
        VK_BACK
            | VK_TAB
            | VK_RETURN
            | VK_SPACE
            | VK_DELETE
            | 0x30..=0x39 // 0..9
            | 0x41..=0x5A // A..Z
            | 0x60..=0x6F // Numpad digits & arithmetic operators
            | 0xBA..=0xC0 // OEM punctuation ; = , - . / `
            | 0xDB..=0xDF // OEM punctuation [ \ ] '
            | 0xE2        // OEM 102 (< > |)
    )
}

#[cfg(windows)]
mod ffi {
    use core::ffi::c_void;

    pub const RIDEV_INPUTSINK: u32 = 0x0000_0100;
    pub const RID_INPUT: u32 = 0x1000_0003;
    pub const RIM_TYPEMOUSE: u32 = 0;
    pub const RIM_TYPEKEYBOARD: u32 = 1;
    pub const HID_USAGE_PAGE_GENERIC: u16 = 0x01;
    pub const HID_USAGE_GENERIC_MOUSE: u16 = 0x02;
    pub const HID_USAGE_GENERIC_KEYBOARD: u16 = 0x06;

    pub const VK_CONTROL: i32 = 0x11;
    pub const VK_MENU: i32 = 0x12;
    pub const VK_SHIFT: i32 = 0x10;
    pub const VK_LWIN: i32 = 0x5B;
    pub const VK_RWIN: i32 = 0x5C;

    pub const SM_XVIRTUALSCREEN: i32 = 76;
    pub const SM_YVIRTUALSCREEN: i32 = 77;
    pub const SM_CXVIRTUALSCREEN: i32 = 78;
    pub const SM_CYVIRTUALSCREEN: i32 = 79;

    pub const WM_IME_CONTROL: u32 = 0x0283;
    pub const IMC_GETOPENSTATUS: usize = 0x0005;
    pub const SMTO_ABORTIFHUNG: u32 = 0x0002;
    pub const IME_TIMEOUT_MS: u32 = 10;

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Rect {
        pub left: i32,
        pub top: i32,
        pub right: i32,
        pub bottom: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    pub struct Point {
        pub x: i32,
        pub y: i32,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    #[allow(dead_code)]
    pub struct GuiThreadInfo {
        pub cb_size: u32,
        pub flags: u32,
        pub hwnd_active: isize,
        pub hwnd_focus: isize,
        pub hwnd_capture: isize,
        pub hwnd_menu_owner: isize,
        pub hwnd_move_size: isize,
        pub hwnd_caret: isize,
        pub rc_caret: Rect,
    }

    #[repr(C)]
    #[derive(Clone, Copy, Default)]
    #[allow(dead_code)]
    pub struct CompositionForm {
        pub dw_style: u32,
        pub pt_current_pos: Point,
        pub rc_area: Rect,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    pub struct RawInputDevice {
        pub us_usage_page: u16,
        pub us_usage: u16,
        pub dw_flags: u32,
        pub hwnd_target: isize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    #[allow(dead_code)]
    pub struct RawInputHeader {
        pub dw_type: u32,
        pub dw_size: u32,
        pub h_device: isize,
        pub w_param: usize,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    #[allow(dead_code)]
    pub struct RawKeyboard {
        pub make_code: u16,
        pub flags: u16,
        pub reserved: u16,
        pub vkey: u16,
        pub message: u32,
        pub extra_information: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    #[allow(dead_code)]
    pub struct RawMouse {
        pub us_flags: u16,
        /// Explicit 2-byte alignment padding matching C `RAWMOUSE`'s 4-byte aligned `union { ULONG ulButtons; ... }`.
        pub _padding: u16,
        pub us_button_flags: u16,
        pub us_button_data: u16,
        pub ul_raw_buttons: u32,
        pub l_last_x: i32,
        pub l_last_y: i32,
        pub ul_extra_information: u32,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    #[allow(dead_code)]
    pub struct RawInputMouse {
        pub header: RawInputHeader,
        pub mouse: RawMouse,
    }

    #[repr(C)]
    #[derive(Clone, Copy)]
    #[allow(dead_code)]
    pub struct RawInputKeyboard {
        pub header: RawInputHeader,
        pub keyboard: RawKeyboard,
    }

    #[link(name = "user32")]
    extern "system" {
        pub fn GetForegroundWindow() -> isize;
        pub fn GetWindowThreadProcessId(hwnd: isize, lpdw_process_id: *mut u32) -> u32;
        pub fn GetGUIThreadInfo(id_thread: u32, pgui: *mut GuiThreadInfo) -> i32;
        pub fn ClientToScreen(hwnd: isize, lp_point: *mut Point) -> i32;
        pub fn GetSystemMetrics(n_index: i32) -> i32;
        pub fn RegisterRawInputDevices(
            p_raw_input_devices: *const RawInputDevice,
            ui_num_devices: u32,
            cb_size: u32,
        ) -> i32;
        pub fn GetRawInputData(
            h_raw_input: isize,
            ui_command: u32,
            p_data: *mut c_void,
            pcb_size: *mut u32,
            cb_size_header: u32,
        ) -> u32;
        pub fn GetAsyncKeyState(v_key: i32) -> i16;
        pub fn SendMessageTimeoutW(
            hwnd: isize,
            msg: u32,
            w_param: usize,
            l_param: isize,
            fu_flags: u32,
            u_timeout: u32,
            lpdw_result: *mut usize,
        ) -> isize;
    }

    #[link(name = "imm32")]
    extern "system" {
        pub fn ImmGetDefaultIMEWnd(hwnd: isize) -> isize;
        pub fn ImmGetContext(hwnd: isize) -> isize;
        pub fn ImmGetCompositionWindow(himc: isize, lp_comp_form: *mut CompositionForm) -> i32;
        pub fn ImmGetOpenStatus(himc: isize) -> i32;
        pub fn ImmReleaseContext(hwnd: isize, himc: isize) -> i32;
    }
}

/// Registers passive global keyboard RawInput monitoring (`RIDEV_INPUTSINK`) for `hwnd`.
#[cfg(windows)]
pub fn register_raw_keyboard(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let rid = ffi::RawInputDevice {
        us_usage_page: ffi::HID_USAGE_PAGE_GENERIC,
        us_usage: ffi::HID_USAGE_GENERIC_KEYBOARD,
        dw_flags: ffi::RIDEV_INPUTSINK,
        hwnd_target: hwnd,
    };
    let ok = unsafe {
        ffi::RegisterRawInputDevices(&rid, 1, core::mem::size_of::<ffi::RawInputDevice>() as u32)
    };
    ok != 0
}

#[cfg(not(windows))]
pub fn register_raw_keyboard(_hwnd: isize) -> bool {
    false
}

/// Registers passive global mouse RawInput monitoring (`UsagePage = 0x01, Usage = 0x02, RIDEV_INPUTSINK`).
///
/// 100% passive read-only observation: never intercepts or swallows scrolling in underlying windows.
#[cfg(windows)]
pub fn register_raw_mouse(hwnd: isize) -> bool {
    if hwnd == 0 {
        return false;
    }
    let rid = ffi::RawInputDevice {
        us_usage_page: ffi::HID_USAGE_PAGE_GENERIC,
        us_usage: ffi::HID_USAGE_GENERIC_MOUSE,
        dw_flags: ffi::RIDEV_INPUTSINK,
        hwnd_target: hwnd,
    };
    let ok = unsafe {
        ffi::RegisterRawInputDevices(&rid, 1, core::mem::size_of::<ffi::RawInputDevice>() as u32)
    };
    ok != 0
}

#[cfg(not(windows))]
pub fn register_raw_mouse(_hwnd: isize) -> bool {
    false
}

/// Reads and parses a `WM_INPUT` `lparam` (`HRAWINPUT`) for passive vertical mouse-wheel deltas.
///
/// Handles x64 24-byte `RAWINPUTHEADER` + `RAWMOUSE` union alignment and sign-extends
/// `usButtonData` into `i16`. Returns `None` for non-mouse or non-wheel packets.
#[cfg(windows)]
pub fn parse_wm_input_mouse_wheel(lparam: isize) -> Option<RawMouseWheelEvent> {
    if lparam == 0 {
        return None;
    }

    let header_size = core::mem::size_of::<ffi::RawInputHeader>() as u32;
    let mouse_packet_size = core::mem::size_of::<ffi::RawInputMouse>() as u32;
    // 128-byte 8-byte-aligned stack buffer fits any standard RAWINPUT mouse packet cleanly.
    let mut buf = [0u64; 16];
    let mut dw_size = core::mem::size_of_val(&buf) as u32;

    let copied = unsafe {
        ffi::GetRawInputData(
            lparam,
            ffi::RID_INPUT,
            buf.as_mut_ptr().cast::<core::ffi::c_void>(),
            &mut dw_size,
            header_size,
        )
    };
    if copied == u32::MAX || copied < mouse_packet_size {
        return None;
    }

    // SAFETY: `buf` is 8-byte aligned and `copied >= size_of::<RawInputMouse>()`.
    let header = unsafe { core::ptr::read(buf.as_ptr().cast::<ffi::RawInputHeader>()) };
    if header.dw_type != ffi::RIM_TYPEMOUSE {
        return None;
    }

    // SAFETY: `copied >= size_of::<RawInputMouse>()` and `buf` is 8-byte aligned.
    let raw = unsafe { core::ptr::read(buf.as_ptr().cast::<ffi::RawInputMouse>()) };
    parse_raw_mouse_wheel_fields(
        raw.header.dw_type,
        raw.mouse.us_button_flags,
        raw.mouse.us_button_data,
    )
}

#[cfg(not(windows))]
pub fn parse_wm_input_mouse_wheel(_lparam: isize) -> Option<RawMouseWheelEvent> {
    None
}

/// Reads and parses a `WM_INPUT` `lparam` (`HRAWINPUT`) into a privacy-safe `KeyboardEvent`.
///
/// Never swallows keys and never touches any clipboard API.
#[cfg(windows)]
pub fn parse_wm_input(lparam: isize, state: &mut KeyboardMonitorState) -> Option<KeyboardEvent> {
    if lparam == 0 {
        return None;
    }

    let header_size = core::mem::size_of::<ffi::RawInputHeader>() as u32;
    let kb_packet_size = core::mem::size_of::<ffi::RawInputKeyboard>() as u32;
    // 128-byte aligned buffer fits any standard RAWINPUT packet without heap allocation.
    let mut buf = [0u64; 16];
    let mut dw_size = core::mem::size_of_val(&buf) as u32;

    let copied = unsafe {
        ffi::GetRawInputData(
            lparam,
            ffi::RID_INPUT,
            buf.as_mut_ptr().cast::<core::ffi::c_void>(),
            &mut dw_size,
            header_size,
        )
    };
    if copied == u32::MAX || copied < header_size {
        return None;
    }

    // SAFETY: `buf` is 8-byte aligned and `copied >= size_of::<RawInputHeader>()`.
    let header = unsafe { core::ptr::read(buf.as_ptr().cast::<ffi::RawInputHeader>()) };
    if header.dw_type != ffi::RIM_TYPEKEYBOARD || copied < kb_packet_size {
        return None;
    }

    // SAFETY: `copied >= size_of::<RawInputKeyboard>()` and `buf` is properly aligned.
    let raw = unsafe { core::ptr::read(buf.as_ptr().cast::<ffi::RawInputKeyboard>()) };

    let mods = unsafe {
        ModifierState {
            ctrl: ffi::GetAsyncKeyState(ffi::VK_CONTROL) < 0,
            alt: ffi::GetAsyncKeyState(ffi::VK_MENU) < 0,
            win: ffi::GetAsyncKeyState(ffi::VK_LWIN) < 0
                || ffi::GetAsyncKeyState(ffi::VK_RWIN) < 0,
            shift: ffi::GetAsyncKeyState(ffi::VK_SHIFT) < 0,
        }
    };

    state.process_raw_key(
        raw.keyboard.vkey,
        raw.keyboard.flags,
        raw.keyboard.message,
        mods,
        Instant::now(),
    )
}

#[cfg(not(windows))]
pub fn parse_wm_input(_lparam: isize, _state: &mut KeyboardMonitorState) -> Option<KeyboardEvent> {
    None
}

#[cfg(windows)]
fn virtual_desktop_bounds() -> (f32, f32, f32, f32) {
    unsafe {
        let l = ffi::GetSystemMetrics(ffi::SM_XVIRTUALSCREEN);
        let t = ffi::GetSystemMetrics(ffi::SM_YVIRTUALSCREEN);
        let w = ffi::GetSystemMetrics(ffi::SM_CXVIRTUALSCREEN);
        let h = ffi::GetSystemMetrics(ffi::SM_CYVIRTUALSCREEN);
        if w > 0 && h > 0 {
            (l as f32, t as f32, (l + w) as f32, (t + h) as f32)
        } else {
            (0.0, 0.0, 1920.0, 1080.0)
        }
    }
}

#[cfg(windows)]
fn monitor_work_bottom_at(pos: Vec2) -> f32 {
    use windows::Win32::Foundation::POINT;
    use windows::Win32::Graphics::Gdi::{
        GetMonitorInfoW, MonitorFromPoint, MONITORINFO, MONITOR_DEFAULTTONEAREST,
    };

    let pt = POINT {
        x: pos.x.round() as i32,
        y: pos.y.round() as i32,
    };
    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: core::mem::size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            info.rcWork.bottom as f32
        } else {
            virtual_desktop_bounds().3
        }
    }
}

#[cfg(windows)]
fn probe_foreground_caret() -> ProbeOutcome {
    let fg_hwnd = unsafe { ffi::GetForegroundWindow() };
    if fg_hwnd == 0 {
        return ProbeOutcome::NoForeground;
    }

    let mut pid: u32 = 0;
    let tid = unsafe { ffi::GetWindowThreadProcessId(fg_hwnd, &mut pid) };
    if tid == 0 {
        return ProbeOutcome::Foreground {
            fg_hwnd,
            caret: None,
            ime_active: false,
        };
    }

    let mut gti = ffi::GuiThreadInfo {
        cb_size: core::mem::size_of::<ffi::GuiThreadInfo>() as u32,
        ..Default::default()
    };
    let got_gui = unsafe { ffi::GetGUIThreadInfo(tid, &mut gti) } != 0;
    if !got_gui {
        return ProbeOutcome::Foreground {
            fg_hwnd,
            caret: None,
            ime_active: false,
        };
    }

    let vbounds = virtual_desktop_bounds();
    let mut caret: Option<(Vec2, isize, f32)> = None;

    // 1. Fast Win32 caret rectangle (`rcCaret` + `ClientToScreen`).
    if gti.hwnd_caret != 0 {
        let r = gti.rc_caret;
        if is_valid_caret_rect(r.left, r.top, r.right, r.bottom) {
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            let mut pt = ffi::Point {
                x: r.left + (w / 2).max(0),
                y: r.top + (h / 2).max(0),
            };
            if unsafe { ffi::ClientToScreen(gti.hwnd_caret, &mut pt) } != 0 {
                let pos = Vec2::new(pt.x as f32, pt.y as f32);
                if is_valid_screen_point(pos, vbounds) {
                    let work_bottom = monitor_work_bottom_at(pos);
                    caret = Some((pos, gti.hwnd_caret, work_bottom));
                }
            }
        }
    }

    // 2. Non-blocking IME state & composition window check.
    let focus_hwnd = if gti.hwnd_focus != 0 {
        gti.hwnd_focus
    } else {
        fg_hwnd
    };
    let mut ime_active = false;

    let himc = unsafe { ffi::ImmGetContext(focus_hwnd) };
    if himc != 0 {
        if unsafe { ffi::ImmGetOpenStatus(himc) } != 0 {
            ime_active = true;
        }
        let mut comp = ffi::CompositionForm::default();
        if unsafe { ffi::ImmGetCompositionWindow(himc, &mut comp) } != 0 && comp.dw_style != 0 {
            ime_active = true;
            if caret.is_none() {
                let mut pt = comp.pt_current_pos;
                if unsafe { ffi::ClientToScreen(focus_hwnd, &mut pt) } != 0 {
                    let pos = Vec2::new(pt.x as f32, pt.y as f32);
                    if is_valid_screen_point(pos, vbounds) {
                        let work_bottom = monitor_work_bottom_at(pos);
                        caret = Some((pos, focus_hwnd, work_bottom));
                    }
                }
            }
        }
        let _ = unsafe { ffi::ImmReleaseContext(focus_hwnd, himc) };
    }

    if !ime_active {
        let ime_wnd = unsafe { ffi::ImmGetDefaultIMEWnd(focus_hwnd) };
        if ime_wnd != 0 {
            let mut result: usize = 0;
            let ok = unsafe {
                ffi::SendMessageTimeoutW(
                    ime_wnd,
                    ffi::WM_IME_CONTROL,
                    ffi::IMC_GETOPENSTATUS,
                    0,
                    ffi::SMTO_ABORTIFHUNG,
                    ffi::IME_TIMEOUT_MS,
                    &mut result,
                )
            };
            if ok != 0 && result != 0 {
                ime_active = true;
            }
        }
    }

    ProbeOutcome::Foreground {
        fg_hwnd,
        caret,
        ime_active,
    }
}

#[cfg(not(windows))]
fn probe_foreground_caret() -> ProbeOutcome {
    ProbeOutcome::NoForeground
}

#[cfg(test)]
mod tests {
    use super::*;

    const VK_A: u16 = 0x41;
    const VK_B: u16 = 0x42;
    const VK_SHIFT: u16 = 0x10;
    const VK_CONTROL: u16 = 0x11;
    const VK_MENU: u16 = 0x12;
    const VK_F5: u16 = 0x74;
    const VK_LWIN: u16 = 0x5B;
    const VK_VOLUME_MUTE: u16 = 0xAD;
    const VK_OEM_COMMA: u16 = 0xBC;

    #[test]
    fn ctrl_c_and_ctrl_v_detect_without_alt_or_win() {
        let mut st = KeyboardMonitorState::new();
        let t0 = Instant::now();
        let ctrl = ModifierState {
            ctrl: true,
            ..Default::default()
        };

        let copy = st
            .process_raw_key(VK_C, 0, WM_KEYDOWN, ctrl, t0)
            .expect("Ctrl+C should emit event");
        assert!(copy.is_ctrl_c);
        assert!(!copy.is_ctrl_v);
        assert!(!copy.is_typing_key);
        assert!(!copy.is_repeat);

        // Key-repeat while holding Ctrl+C must not re-fire is_ctrl_c.
        let copy_repeat = st
            .process_raw_key(VK_C, 0, WM_KEYDOWN, ctrl, t0 + Duration::from_millis(80))
            .expect("repeat emits suppressed event");
        assert!(copy_repeat.is_repeat);
        assert!(!copy_repeat.is_ctrl_c);
        assert!(!copy_repeat.is_typing_key);
        assert!(st
            .process_raw_key(VK_C, RI_KEY_BREAK, WM_KEYUP, ctrl, t0 + Duration::from_millis(120))
            .is_none());

        // Ctrl+V triggers paste throw flag.
        let paste = st
            .process_raw_key(VK_V, 0, WM_KEYDOWN, ctrl, t0 + Duration::from_millis(200))
            .expect("Ctrl+V should emit event");
        assert!(paste.is_ctrl_v);
        assert!(!paste.is_ctrl_c);
        assert!(!paste.is_typing_key);
        st.process_raw_key(VK_V, RI_KEY_BREAK, WM_KEYUP, ctrl, t0 + Duration::from_millis(250));

        // Ctrl+Alt+C must NOT trigger Ctrl+C fish pickup.
        let ctrl_alt = ModifierState {
            ctrl: true,
            alt: true,
            ..Default::default()
        };
        assert!(st
            .process_raw_key(VK_C, 0, WM_KEYDOWN, ctrl_alt, t0 + Duration::from_millis(300))
            .is_none());

        // Ctrl+Win+V must NOT trigger Ctrl+V fish throw.
        let ctrl_win = ModifierState {
            ctrl: true,
            win: true,
            ..Default::default()
        };
        assert!(st
            .process_raw_key(VK_V, 0, WM_KEYDOWN, ctrl_win, t0 + Duration::from_millis(350))
            .is_none());
    }

    #[test]
    fn enter_esc_and_backspace_classify_correctly() {
        let mut st = KeyboardMonitorState::new();
        let t0 = Instant::now();
        let none = ModifierState::default();

        let enter = st
            .process_raw_key(VK_RETURN, 0, WM_KEYDOWN, none, t0)
            .expect("Enter should emit event");
        assert!(enter.is_enter);
        assert!(enter.is_typing_key);
        assert_eq!(enter.cadence.paw_hand, 2);
        assert!(enter.cadence.should_tap);
        st.process_raw_key(VK_RETURN, RI_KEY_BREAK, WM_KEYUP, none, t0 + Duration::from_millis(30));

        let back = st
            .process_raw_key(VK_BACK, 0, WM_KEYDOWN, none, t0 + Duration::from_millis(120))
            .expect("Backspace should emit event");
        assert!(back.is_backspace);
        assert!(back.is_typing_key);
        assert_eq!(back.cadence.paw_hand, 3);
        st.process_raw_key(VK_BACK, RI_KEY_BREAK, WM_KEYUP, none, t0 + Duration::from_millis(160));

        let esc = st
            .process_raw_key(VK_ESCAPE, 0, WM_KEYDOWN, none, t0 + Duration::from_millis(200))
            .expect("Esc should emit event");
        assert!(esc.is_esc);
        assert!(!esc.is_typing_key);

        // Ctrl+Enter should not emit typing slam.
        let ctrl = ModifierState {
            ctrl: true,
            ..Default::default()
        };
        assert!(st
            .process_raw_key(VK_RETURN, 0, WM_KEYDOWN, ctrl, t0 + Duration::from_millis(300))
            .is_none());
    }

    #[test]
    fn pure_modifiers_and_non_typing_keys_are_filtered() {
        let mut st = KeyboardMonitorState::new();
        let t0 = Instant::now();
        let none = ModifierState::default();

        for vk in [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_F5, VK_VOLUME_MUTE] {
            assert!(!is_typing_vkey(vk), "vk {vk:#x} must not be typing key");
            assert!(st.process_raw_key(vk, 0, WM_KEYDOWN, none, t0).is_none());
        }
        assert!(!is_typing_vkey(VK_VOLUME_UP));
        assert!(!is_typing_vkey(VK_VOLUME_DOWN));

        // Shift+A is still a typing key (capital letter).
        let shift = ModifierState {
            shift: true,
            ..Default::default()
        };
        let cap_a = st
            .process_raw_key(VK_A, 0, WM_KEYDOWN, shift, t0 + Duration::from_millis(50))
            .expect("Shift+A is a typing key");
        assert!(cap_a.is_typing_key);
        assert!(!cap_a.is_volume_key);
        assert!(cap_a.cadence.active);

        // Punctuation is a typing key.
        assert!(is_typing_vkey(VK_OEM_COMMA));
        assert!(is_typing_vkey(VK_SPACE));
    }

    #[test]
    fn volume_keys_emit_event_without_affecting_typing_cadence() {
        let mut st = KeyboardMonitorState::new();
        let t0 = Instant::now();
        let none = ModifierState::default();

        let vol_up = st
            .process_raw_key(VK_VOLUME_UP, 0, WM_KEYDOWN, none, t0)
            .expect("VK_VOLUME_UP should emit volume event");
        assert!(vol_up.is_volume_key);
        assert!(!vol_up.is_typing_key);
        assert!(!vol_up.is_repeat);
        assert!(!vol_up.cadence.active);
        assert_eq!(vol_up.cadence.combo_count, 0);

        // Holding volume key suppresses repeat spam.
        assert!(st
            .process_raw_key(VK_VOLUME_UP, 0, WM_KEYDOWN, none, t0 + Duration::from_millis(40))
            .is_none());
        // Release clears held state.
        assert!(st
            .process_raw_key(
                VK_VOLUME_UP,
                RI_KEY_BREAK,
                WM_KEYUP,
                none,
                t0 + Duration::from_millis(80),
            )
            .is_none());

        let vol_down = st
            .process_raw_key(
                VK_VOLUME_DOWN,
                0,
                WM_KEYDOWN,
                ModifierState {
                    ctrl: true,
                    ..Default::default()
                },
                t0 + Duration::from_millis(120),
            )
            .expect("VK_VOLUME_DOWN should emit volume event regardless of typing filter");
        assert!(vol_down.is_volume_key);
        assert!(!vol_down.is_typing_key);
        assert!(!vol_down.cadence.active);

        // Re-pressing VK_VOLUME_UP after keyup fires cleanly again.
        let vol_up_again = st
            .process_raw_key(VK_VOLUME_UP, 0, WM_KEYDOWN, none, t0 + Duration::from_millis(160))
            .expect("second press after keyup should fire");
        assert!(vol_up_again.is_volume_key);
    }

    #[test]
    fn raw_mouse_wheel_parses_positive_negative_deltas_and_x64_layout() {
        // Positive scroll up (+120, +240)
        assert_eq!(
            parse_raw_mouse_wheel_fields(RIM_TYPEMOUSE, RI_MOUSE_WHEEL, 120u16),
            Some(RawMouseWheelEvent { delta: 120 })
        );
        assert_eq!(
            parse_raw_mouse_wheel_fields(RIM_TYPEMOUSE, RI_MOUSE_WHEEL | 0x0001, 240u16),
            Some(RawMouseWheelEvent { delta: 240 })
        );

        // Negative scroll down (-120 == 0xFF88u16, -240 == 0xFF10u16)
        assert_eq!(
            parse_raw_mouse_wheel_fields(RIM_TYPEMOUSE, RI_MOUSE_WHEEL, (-120i16) as u16),
            Some(RawMouseWheelEvent { delta: -120 })
        );
        assert_eq!(
            parse_raw_mouse_wheel_fields(RIM_TYPEMOUSE, RI_MOUSE_WHEEL, 0xFF10u16),
            Some(RawMouseWheelEvent { delta: -240 })
        );

        // Zero delta, non-wheel button flags, and non-mouse packets return None.
        assert_eq!(parse_raw_mouse_wheel_fields(RIM_TYPEMOUSE, RI_MOUSE_WHEEL, 0), None);
        assert_eq!(parse_raw_mouse_wheel_fields(RIM_TYPEMOUSE, 0x0001, 120), None);
        assert_eq!(parse_raw_mouse_wheel_fields(1, RI_MOUSE_WHEEL, 120), None);

        #[cfg(all(windows, target_pointer_width = "64"))]
        {
            assert_eq!(core::mem::size_of::<ffi::RawInputHeader>(), 24);
            assert_eq!(core::mem::size_of::<ffi::RawMouse>(), 24);
            assert_eq!(core::mem::size_of::<ffi::RawInputMouse>(), 48);

            let sample = core::mem::MaybeUninit::<ffi::RawInputMouse>::uninit();
            let base = sample.as_ptr() as usize;
            let flags_off = unsafe {
                core::ptr::addr_of!((*sample.as_ptr()).mouse.us_button_flags) as usize - base
            };
            let data_off = unsafe {
                core::ptr::addr_of!((*sample.as_ptr()).mouse.us_button_data) as usize - base
            };
            assert_eq!(flags_off, 28);
            assert_eq!(data_off, 30);
        }
    }

    #[test]
    fn typing_cadence_filters_twitch_repeat_and_retracts_after_900ms() {
        let mut st = KeyboardMonitorState::new();
        let t0 = Instant::now();
        let none = ModifierState::default();

        let e1 = st.process_raw_key(VK_A, 0, WM_KEYDOWN, none, t0).unwrap();
        assert!(e1.cadence.active);
        assert_eq!(e1.cadence.combo_count, 1);
        assert!(e1.cadence.should_tap);
        let first_hand = e1.cadence.paw_hand;

        // Repeat of held key A must not bump combo or fire another tap.
        let e1_rep = st
            .process_raw_key(VK_A, 0, WM_KEYDOWN, none, t0 + Duration::from_millis(15))
            .unwrap();
        assert!(e1_rep.is_repeat);
        assert_eq!(e1_rep.cadence.combo_count, 1);
        assert!(!e1_rep.cadence.should_tap);

        // Different key within TAP_COOLDOWN_SECS (65ms) increments combo but suppresses twitch tap.
        let e2 = st
            .process_raw_key(VK_B, 0, WM_KEYDOWN, none, t0 + Duration::from_millis(25))
            .unwrap();
        assert_eq!(e2.cadence.combo_count, 2);
        assert!(!e2.cadence.should_tap);
        assert_eq!(e2.cadence.paw_hand, first_hand);

        // After cooldown elapses, next key taps with the opposite hand and grows keys_per_sec.
        let e3 = st
            .process_raw_key(VK_C, 0, WM_KEYDOWN, none, t0 + Duration::from_millis(110))
            .unwrap();
        assert_eq!(e3.cadence.combo_count, 3);
        assert!(e3.cadence.should_tap);
        assert_ne!(e3.cadence.paw_hand, first_hand);
        assert!(e3.cadence.keys_per_sec > 0.0);

        // At 0.5s idle paws are still active.
        let mid = st.tick(t0 + Duration::from_millis(610));
        assert!(mid.active);
        assert_eq!(mid.combo_count, 3);

        // At >= 0.9s idle paws naturally retract and combo resets.
        let retracted = st.tick(t0 + Duration::from_millis(1020));
        assert!(!retracted.active);
        assert_eq!(retracted.combo_count, 0);
        assert_eq!(retracted.keys_per_sec, 0.0);
    }

    #[test]
    fn caret_validation_and_ime_exclusion_rect_geometry() {
        let vbounds = (0.0, 0.0, 1920.0, 1080.0);

        // Valid slim vertical caret passes; zero, negative, and oversized rects fail.
        assert!(is_valid_caret_rect(100, 200, 102, 220));
        assert!(is_valid_caret_rect(100, 200, 100, 218));
        assert!(!is_valid_caret_rect(100, 200, 100, 200));
        assert!(!is_valid_caret_rect(100, 200, 100 + MAX_CARET_WIDTH + 1, 220));
        assert!(!is_valid_caret_rect(100, 200, 102, 200 + MAX_CARET_HEIGHT + 1));
        assert!(!is_valid_caret_rect(120, 200, 100, 220));

        // Origin / NaN / off-screen coordinates are rejected.
        assert!(!is_valid_screen_point(Vec2::ZERO, vbounds));
        assert!(!is_valid_screen_point(Vec2::new(f32::NAN, 100.0), vbounds));
        assert!(!is_valid_screen_point(Vec2::new(-50.0, 100.0), vbounds));
        assert!(!is_valid_screen_point(Vec2::new(2000.0, 100.0), vbounds));

        // Mid-screen active IME box extends down & right.
        let snap_mid = build_caret_snapshot(Vec2::new(500.0, 400.0), true, 1040.0, vbounds, 42, 0.1);
        assert!(snap_mid.valid);
        assert!(snap_mid.ime_active);
        assert!(snap_mid.is_fresh(1.0));
        assert_eq!(snap_mid.exclusion_rect.hwnd, 42);
        assert_eq!(snap_mid.exclusion_rect.left, 455);
        assert_eq!(snap_mid.exclusion_rect.right, 820);
        assert_eq!(snap_mid.exclusion_rect.top, 364);
        assert_eq!(snap_mid.exclusion_rect.bottom, 515);
        assert!(snap_mid.overlaps_circle(Vec2::new(600.0, 450.0), 20.0));
        assert!(!snap_mid.overlaps_circle(Vec2::new(200.0, 200.0), 20.0));

        // Near bottom of work area (< 160px) flips IME box upward.
        let snap_bot = build_caret_snapshot(Vec2::new(500.0, 960.0), true, 1040.0, vbounds, 42, 0.0);
        assert!(snap_bot.valid);
        assert_eq!(snap_bot.exclusion_rect.top, 835);
        assert_eq!(snap_bot.exclusion_rect.bottom, 1020);

        // Expired snapshot becomes invalid.
        let expired = build_caret_snapshot(Vec2::new(500.0, 400.0), true, 1040.0, vbounds, 42, 10.0);
        assert!(!expired.valid);
    }
}
