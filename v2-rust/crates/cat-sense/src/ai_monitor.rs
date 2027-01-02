//! Privacy-preserving local AI activity monitor (dual-source async probe).
//!
//! - **Source 1 — Generic local protocol (`ai-status.json`)**:
//!   Watches `%LOCALAPPDATA%\CatCursor\ai-status.json` and `<exe_dir>\ai-status.json`
//!   (preferring the more recently modified existing file). Reads and parses only when
//!   `mtime` or file size changes, rejects files larger than `16 KB`, parses via a minimal
//!   zero-dependency pure-`std` JSON parser, and auto-expires entries older than `30s`
//!   back to [`LocalAiStatus::Idle`].
//! - **Source 2 — Privacy-safe local AI tool pulse (`mtime`-only)**:
//!   Scans `%USERPROFILE%\{.t3, .claude, .codex, .gemini}` (if present) strictly capped
//!   at depth `<= 2` and `<= 256` entries per poll. **Strict privacy rule**: ONLY calls
//!   `fs::metadata()` / `DirEntry::metadata()?.modified()` — NEVER opens or reads any
//!   AI chat/session file, never captures screenshots, and never performs network I/O.
//! - **Priority**:
//!   `ManualPreview` > fresh non-`Idle` `JsonFile` > `ActivityPulse` > `Idle`.
//!   When disabled via [`AiMonitor::set_enabled`], background disk polling is skipped and
//!   the worker parks at 0% CPU on a [`Condvar`], while explicit manual previews still work.

use std::collections::{HashMap, VecDeque};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant, SystemTime};

/// Age threshold (seconds) after which `ai-status.json` expires back to `Idle`.
pub const AI_JSON_STALE_SECS: f32 = 30.0;
/// Maximum accepted size (bytes) for `ai-status.json`.
pub const MAX_AI_JSON_BYTES: usize = 16 * 1024;
/// Maximum Unicode scalar characters kept for `AiStatusSnapshot::label`.
pub const MAX_LABEL_CHARS: usize = 64;
/// Sliding window (seconds) for counting recent local AI directory `mtime` pulses.
pub const PULSE_WINDOW_SECS: f32 = 4.0;
/// Minimum continuous active duration (seconds) before quiescence triggers a `Done` hop.
pub const PULSE_MIN_ACTIVE_FOR_DONE_SECS: f32 = 6.0;
/// Duration (seconds) to hold the one-shot `Done` celebration before returning to `Idle`.
pub const PULSE_DONE_HOLD_SECS: f32 = 2.5;
/// Maximum subdirectory traversal depth when scanning local AI tool directories.
pub const PULSE_MAX_DEPTH: usize = 2;
/// Maximum filesystem entries inspected per poll across all local AI tool directories.
pub const PULSE_MAX_ENTRIES: usize = 256;

const POLL_INTERVAL: Duration = Duration::from_secs(1);
const MAX_JSON_NESTING_DEPTH: usize = 32;
const MAX_RECENT_PULSE_EVENTS: usize = 1024;
const MAX_PREVIEW_DURATION_SECS: f32 = 3600.0;
const CLOCK_SKEW_TOLERANCE_SECS: f32 = 2.0;
const AI_STATUS_FILENAME: &str = "ai-status.json";
const AI_TOOL_DIR_NAMES: &[&str] = &[".t3", ".claude", ".codex", ".gemini"];

/// Local AI agent activity state aligned 1:1 with `cat_brain::contract::AiActivityState`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum LocalAiStatus {
    #[default]
    Idle,
    Thinking,
    Coding,
    WaitingApproval,
    Done,
    Error,
}

impl LocalAiStatus {
    /// Parse a case-insensitive status token from the `ai-status.json` protocol.
    pub fn parse_str(raw: &str) -> Option<Self> {
        let trimmed = raw.trim();
        if trimmed.eq_ignore_ascii_case("idle") {
            Some(Self::Idle)
        } else if trimmed.eq_ignore_ascii_case("thinking") {
            Some(Self::Thinking)
        } else if trimmed.eq_ignore_ascii_case("coding") {
            Some(Self::Coding)
        } else if trimmed.eq_ignore_ascii_case("waiting_approval") {
            Some(Self::WaitingApproval)
        } else if trimmed.eq_ignore_ascii_case("done") {
            Some(Self::Done)
        } else if trimmed.eq_ignore_ascii_case("error") {
            Some(Self::Error)
        } else {
            None
        }
    }

    /// Canonical lowercase protocol name for this state.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Idle => "idle",
            Self::Thinking => "thinking",
            Self::Coding => "coding",
            Self::WaitingApproval => "waiting_approval",
            Self::Done => "done",
            Self::Error => "error",
        }
    }
}

/// Origin of the currently active [`AiStatusSnapshot`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiStatusSource {
    #[default]
    None,
    JsonFile,
    ActivityPulse,
    ManualPreview,
}

/// Non-blocking snapshot of the local AI monitor state.
#[derive(Debug, Clone, PartialEq)]
pub struct AiStatusSnapshot {
    pub status: LocalAiStatus,
    pub label: String,
    pub progress: Option<f32>,
    pub updated_age_secs: f32,
    pub source: AiStatusSource,
}

impl Default for AiStatusSnapshot {
    fn default() -> Self {
        Self {
            status: LocalAiStatus::Idle,
            label: String::new(),
            progress: None,
            updated_age_secs: 0.0,
            source: AiStatusSource::None,
        }
    }
}

/// Validated payload extracted from `ai-status.json`.
#[derive(Debug, Clone, PartialEq)]
pub struct ParsedAiJson {
    pub status: LocalAiStatus,
    pub label: String,
    pub progress: Option<f32>,
}

/// Returns `true` when a JSON status age exceeds [`AI_JSON_STALE_SECS`] (or is non-finite).
#[inline]
pub fn is_json_stale(age_secs: f32) -> bool {
    !age_secs.is_finite() || age_secs > AI_JSON_STALE_SECS
}

/// Parse `ai-status.json` using a minimal zero-dependency pure-`std` JSON parser.
///
/// Extracts top-level fields:
/// - `status` (required): `"idle" | "thinking" | "coding" | "done" | "waiting_approval" | "error"` (case-insensitive)
/// - `label` (optional string or `null`): control characters stripped and truncated to `<= 64` chars
/// - `progress` (optional finite number or `null`): clamped to `0.0..=1.0`
///
/// Returns `None` if `raw.len() > MAX_AI_JSON_BYTES`, if JSON syntax is malformed, or if
/// `status` is missing or unrecognized.
pub fn parse_ai_status_json(raw: &str) -> Option<ParsedAiJson> {
    if raw.len() > MAX_AI_JSON_BYTES {
        return None;
    }
    let trimmed = raw.strip_prefix('\u{FEFF}').unwrap_or(raw);
    let mut parser = JsonParser::new(trimmed);
    parser.parse_root_status_object()
}

struct JsonParser<'a> {
    src: &'a str,
    bytes: &'a [u8],
    pos: usize,
    depth: usize,
}

impl<'a> JsonParser<'a> {
    fn new(src: &'a str) -> Self {
        Self {
            src,
            bytes: src.as_bytes(),
            pos: 0,
            depth: 0,
        }
    }

    fn peek(&self) -> Option<u8> {
        self.bytes.get(self.pos).copied()
    }

    fn skip_ws(&mut self) {
        while let Some(b) = self.peek() {
            if matches!(b, b' ' | b'\t' | b'\r' | b'\n') {
                self.pos += 1;
            } else {
                break;
            }
        }
    }

    fn parse_root_status_object(&mut self) -> Option<ParsedAiJson> {
        self.skip_ws();
        if self.peek()? != b'{' {
            return None;
        }
        self.pos += 1;
        self.depth += 1;

        let mut status: Option<LocalAiStatus> = None;
        let mut label = String::new();
        let mut progress: Option<f32> = None;

        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return None;
        }

        loop {
            self.skip_ws();
            let key = self.parse_string()?;
            self.skip_ws();
            if self.peek()? != b':' {
                return None;
            }
            self.pos += 1;
            self.skip_ws();

            match key.as_str() {
                "status" => {
                    let s = self.parse_string()?;
                    status = Some(LocalAiStatus::parse_str(&s)?);
                }
                "label" => {
                    if self.peek() == Some(b'n') {
                        self.expect_literal(b"null")?;
                        label.clear();
                    } else {
                        let raw_label = self.parse_string()?;
                        label = sanitize_label(&raw_label);
                    }
                }
                "progress" => {
                    if self.peek() == Some(b'n') {
                        self.expect_literal(b"null")?;
                        progress = None;
                    } else {
                        let num = self.parse_number()?;
                        progress = if num.is_finite() {
                            Some(num.clamp(0.0, 1.0))
                        } else {
                            None
                        };
                    }
                }
                _ => {
                    self.skip_value()?;
                }
            }

            self.skip_ws();
            match self.peek()? {
                b',' => {
                    self.pos += 1;
                }
                b'}' => {
                    self.pos += 1;
                    self.depth -= 1;
                    break;
                }
                _ => return None,
            }
        }

        self.skip_ws();
        if self.pos != self.bytes.len() {
            return None;
        }

        Some(ParsedAiJson {
            status: status?,
            label,
            progress,
        })
    }

    fn skip_value(&mut self) -> Option<()> {
        self.skip_ws();
        match self.peek()? {
            b'"' => {
                let _ = self.parse_string()?;
                Some(())
            }
            b'{' => self.skip_object(),
            b'[' => self.skip_array(),
            b't' => self.expect_literal(b"true"),
            b'f' => self.expect_literal(b"false"),
            b'n' => self.expect_literal(b"null"),
            b'-' | b'0'..=b'9' => {
                let _ = self.parse_number()?;
                Some(())
            }
            _ => None,
        }
    }

    fn skip_object(&mut self) -> Option<()> {
        if self.depth >= MAX_JSON_NESTING_DEPTH {
            return None;
        }
        self.pos += 1; // '{'
        self.depth += 1;
        self.skip_ws();
        if self.peek() == Some(b'}') {
            self.pos += 1;
            self.depth -= 1;
            return Some(());
        }
        loop {
            self.skip_ws();
            let _ = self.parse_string()?;
            self.skip_ws();
            if self.peek()? != b':' {
                return None;
            }
            self.pos += 1;
            self.skip_value()?;
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b'}' => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    fn skip_array(&mut self) -> Option<()> {
        if self.depth >= MAX_JSON_NESTING_DEPTH {
            return None;
        }
        self.pos += 1; // '['
        self.depth += 1;
        self.skip_ws();
        if self.peek() == Some(b']') {
            self.pos += 1;
            self.depth -= 1;
            return Some(());
        }
        loop {
            self.skip_value()?;
            self.skip_ws();
            match self.peek()? {
                b',' => self.pos += 1,
                b']' => {
                    self.pos += 1;
                    self.depth -= 1;
                    return Some(());
                }
                _ => return None,
            }
        }
    }

    fn expect_literal(&mut self, lit: &[u8]) -> Option<()> {
        if self.bytes.get(self.pos..self.pos + lit.len()) == Some(lit) {
            self.pos += lit.len();
            Some(())
        } else {
            None
        }
    }

    fn parse_string(&mut self) -> Option<String> {
        if self.peek()? != b'"' {
            return None;
        }
        self.pos += 1;
        let mut out = String::new();
        let mut chunk_start = self.pos;

        while let Some(b) = self.peek() {
            match b {
                b'"' => {
                    out.push_str(&self.src[chunk_start..self.pos]);
                    self.pos += 1;
                    return Some(out);
                }
                b'\\' => {
                    out.push_str(&self.src[chunk_start..self.pos]);
                    self.pos += 1;
                    let esc = self.peek()?;
                    self.pos += 1;
                    match esc {
                        b'"' => out.push('"'),
                        b'\\' => out.push('\\'),
                        b'/' => out.push('/'),
                        b'b' => out.push('\u{0008}'),
                        b'f' => out.push('\u{000C}'),
                        b'n' => out.push('\n'),
                        b'r' => out.push('\r'),
                        b't' => out.push('\t'),
                        b'u' => {
                            let code = self.parse_hex4()?;
                            if (0xD800..=0xDBFF).contains(&code) {
                                // High surrogate must be followed by \uXXXX low surrogate.
                                if self.bytes.get(self.pos..self.pos + 2) != Some(b"\\u") {
                                    return None;
                                }
                                self.pos += 2;
                                let low = self.parse_hex4()?;
                                if !(0xDC00..=0xDFFF).contains(&low) {
                                    return None;
                                }
                                let combined = 0x10000
                                    + (((code as u32 - 0xD800) << 10) | (low as u32 - 0xDC00));
                                out.push(char::from_u32(combined)?);
                            } else if (0xDC00..=0xDFFF).contains(&code) {
                                return None;
                            } else {
                                out.push(char::from_u32(code as u32)?);
                            }
                        }
                        _ => return None,
                    }
                    chunk_start = self.pos;
                }
                0x00..=0x1F => return None,
                _ => self.pos += 1,
            }
        }
        None
    }

    fn parse_hex4(&mut self) -> Option<u16> {
        let slice = self.bytes.get(self.pos..self.pos + 4)?;
        let mut val: u16 = 0;
        for &b in slice {
            let digit = match b {
                b'0'..=b'9' => (b - b'0') as u16,
                b'a'..=b'f' => (b - b'a' + 10) as u16,
                b'A'..=b'F' => (b - b'A' + 10) as u16,
                _ => return None,
            };
            val = (val << 4) | digit;
        }
        self.pos += 4;
        Some(val)
    }

    fn parse_number(&mut self) -> Option<f32> {
        let start = self.pos;
        if self.peek() == Some(b'-') {
            self.pos += 1;
        }
        match self.peek()? {
            b'0' => {
                self.pos += 1;
            }
            b'1'..=b'9' => {
                self.pos += 1;
                while matches!(self.peek(), Some(b'0'..=b'9')) {
                    self.pos += 1;
                }
            }
            _ => return None,
        }
        if self.peek() == Some(b'.') {
            self.pos += 1;
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return None;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        if matches!(self.peek(), Some(b'e' | b'E')) {
            self.pos += 1;
            if matches!(self.peek(), Some(b'+' | b'-')) {
                self.pos += 1;
            }
            if !matches!(self.peek(), Some(b'0'..=b'9')) {
                return None;
            }
            while matches!(self.peek(), Some(b'0'..=b'9')) {
                self.pos += 1;
            }
        }
        self.src[start..self.pos].parse::<f32>().ok()
    }
}

fn sanitize_label(raw: &str) -> String {
    raw.chars()
        .filter(|c| !c.is_control())
        .take(MAX_LABEL_CHARS)
        .collect()
}

/// Pure, deterministic state machine converting local AI directory `mtime` pulse counts
/// into feline-friendly [`LocalAiStatus`] transitions.
///
/// Rules:
/// - High-frequency bursts (`pulse_count >= 3` in the active window, or `>= 2` pulses for
///   `2` consecutive rounds) -> [`LocalAiStatus::Coding`].
/// - Low-frequency activity (`1..=2` pulses not meeting the consecutive-round rule) ->
///   [`LocalAiStatus::Thinking`].
/// - After `>= 6.0s` of continuous activity, quiescence (`pulse_count == 0`) triggers a
///   single `2.5s` [`LocalAiStatus::Done`] celebration and then returns to `Idle`.
/// - Brief pulses lasting `< 6.0s` return directly to `Idle` on quiescence without `Done`.
#[derive(Debug, Clone)]
pub struct ActivityPulseTracker {
    status: LocalAiStatus,
    active_secs: f32,
    consecutive_high_rounds: u32,
    done_remaining_secs: f32,
    updated_age_secs: f32,
}

impl Default for ActivityPulseTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl ActivityPulseTracker {
    pub const fn new() -> Self {
        Self {
            status: LocalAiStatus::Idle,
            active_secs: 0.0,
            consecutive_high_rounds: 0,
            done_remaining_secs: 0.0,
            updated_age_secs: 0.0,
        }
    }

    /// Advance the pulse state machine with the active-window pulse count and elapsed `dt`.
    pub fn update(&mut self, pulse_count: usize, dt: f32) -> LocalAiStatus {
        let dt = sanitize_dt(dt);

        if pulse_count > 0 {
            self.done_remaining_secs = 0.0;
            self.active_secs += dt;
            self.updated_age_secs = 0.0;

            if pulse_count >= 3 {
                self.consecutive_high_rounds = self.consecutive_high_rounds.saturating_add(1);
                self.status = LocalAiStatus::Coding;
            } else if pulse_count >= 2 {
                self.consecutive_high_rounds = self.consecutive_high_rounds.saturating_add(1);
                if self.consecutive_high_rounds >= 2 {
                    self.status = LocalAiStatus::Coding;
                } else {
                    self.status = LocalAiStatus::Thinking;
                }
            } else {
                self.consecutive_high_rounds = 0;
                self.status = LocalAiStatus::Thinking;
            }
            return self.status;
        }

        // Quiescent poll (`pulse_count == 0`):
        self.consecutive_high_rounds = 0;

        if self.done_remaining_secs > 0.0 {
            self.done_remaining_secs = (self.done_remaining_secs - dt).max(0.0);
            if self.done_remaining_secs > 0.0 {
                self.updated_age_secs += dt;
                self.status = LocalAiStatus::Done;
            } else {
                self.updated_age_secs = 0.0;
                self.status = LocalAiStatus::Idle;
            }
            return self.status;
        }

        if self.active_secs >= PULSE_MIN_ACTIVE_FOR_DONE_SECS {
            self.active_secs = 0.0;
            self.done_remaining_secs = PULSE_DONE_HOLD_SECS;
            self.updated_age_secs = 0.0;
            self.status = LocalAiStatus::Done;
        } else {
            self.active_secs = 0.0;
            self.updated_age_secs = 0.0;
            self.status = LocalAiStatus::Idle;
        }

        self.status
    }

    /// Clear all accumulated pulse state back to `Idle`.
    pub fn reset(&mut self) {
        self.status = LocalAiStatus::Idle;
        self.active_secs = 0.0;
        self.consecutive_high_rounds = 0;
        self.done_remaining_secs = 0.0;
        self.updated_age_secs = 0.0;
    }

    pub const fn status(&self) -> LocalAiStatus {
        self.status
    }

    pub const fn active_secs(&self) -> f32 {
        self.active_secs
    }

    pub const fn done_remaining_secs(&self) -> f32 {
        self.done_remaining_secs
    }

    pub const fn updated_age_secs(&self) -> f32 {
        self.updated_age_secs
    }
}

#[inline]
fn sanitize_dt(dt: f32) -> f32 {
    if dt.is_finite() && dt > 0.0 {
        dt
    } else {
        0.0
    }
}

#[inline]
fn mtime_age_secs(now_sys: SystemTime, mtime: SystemTime) -> Option<f32> {
    match now_sys.duration_since(mtime) {
        Ok(d) => Some(d.as_secs_f32()),
        Err(err) => {
            if err.duration().as_secs_f32() <= CLOCK_SKEW_TOLERANCE_SECS {
                Some(0.0)
            } else {
                None
            }
        }
    }
}

struct CachedJsonFile {
    path: PathBuf,
    mtime: SystemTime,
    len: u64,
    parsed: Option<ParsedAiJson>,
}

struct LiveJsonState {
    parsed: ParsedAiJson,
    age_at_poll_secs: f32,
    observed_at: Instant,
}

struct LivePulseState {
    status: LocalAiStatus,
    age_at_poll_secs: f32,
    observed_at: Instant,
    done_until: Option<Instant>,
}

#[derive(Clone, Copy)]
struct PreviewState {
    status: LocalAiStatus,
    started_at: Instant,
    expires_at: Instant,
}

#[derive(Default)]
struct SharedState {
    preview: Option<PreviewState>,
    json: Option<LiveJsonState>,
    pulse: Option<LivePulseState>,
}

struct WakeState {
    enabled: bool,
    stop: bool,
}

/// Pure priority resolution helper shared by [`AiMonitor::snapshot`] and unit tests.
///
/// Priority: `ManualPreview` > valid non-expired non-`Idle` `JsonFile` > `ActivityPulse` > `Idle`.
fn resolve_snapshot(
    enabled: bool,
    preview: Option<(LocalAiStatus, f32)>,
    json: Option<(&ParsedAiJson, f32)>,
    pulse: Option<(LocalAiStatus, f32)>,
) -> AiStatusSnapshot {
    if let Some((status, age_secs)) = preview {
        return AiStatusSnapshot {
            status,
            label: String::new(),
            progress: None,
            updated_age_secs: sanitize_dt(age_secs),
            source: AiStatusSource::ManualPreview,
        };
    }

    if !enabled {
        return AiStatusSnapshot::default();
    }

    if let Some((parsed, age_secs)) = json {
        if !is_json_stale(age_secs) && parsed.status != LocalAiStatus::Idle {
            return AiStatusSnapshot {
                status: parsed.status,
                label: parsed.label.clone(),
                progress: parsed.progress,
                updated_age_secs: sanitize_dt(age_secs),
                source: AiStatusSource::JsonFile,
            };
        }
    }

    if let Some((status, age_secs)) = pulse {
        if status != LocalAiStatus::Idle {
            return AiStatusSnapshot {
                status,
                label: String::new(),
                progress: None,
                updated_age_secs: sanitize_dt(age_secs),
                source: AiStatusSource::ActivityPulse,
            };
        }
    }

    AiStatusSnapshot::default()
}

/// Background dual-source local AI activity monitor.
pub struct AiMonitor {
    shared: Arc<Mutex<SharedState>>,
    enabled_flag: Arc<AtomicBool>,
    wake: Arc<(Mutex<WakeState>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl Default for AiMonitor {
    fn default() -> Self {
        Self::new(None)
    }
}

impl AiMonitor {
    /// Start the background local AI monitor thread (~1s polling interval, instant `Condvar` stop).
    pub fn new(exe_dir: Option<PathBuf>) -> Self {
        let shared = Arc::new(Mutex::new(SharedState::default()));
        let enabled_flag = Arc::new(AtomicBool::new(true));
        let wake = Arc::new((
            Mutex::new(WakeState {
                enabled: true,
                stop: false,
            }),
            Condvar::new(),
        ));

        let json_candidates = build_json_candidates(exe_dir.as_deref());
        let pulse_roots = build_pulse_roots();

        let shared_bg = Arc::clone(&shared);
        let enabled_bg = Arc::clone(&enabled_flag);
        let wake_bg = Arc::clone(&wake);
        let worker = thread::Builder::new()
            .name("cat-sense-ai-monitor".to_string())
            .spawn(move || {
                worker_loop(shared_bg, enabled_bg, wake_bg, json_candidates, pulse_roots)
            })
            .ok();

        Self {
            shared,
            enabled_flag,
            wake,
            worker,
        }
    }

    /// Enable or disable background disk polling.
    ///
    /// When `enabled` is `false`, disk polling stops immediately and the background thread
    /// parks on its `Condvar`; explicit manual previews continue to take effect.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled_flag.store(enabled, Ordering::Release);
        if !enabled {
            let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
            guard.json = None;
            guard.pulse = None;
        }
        let (lock, cvar) = &*self.wake;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        guard.enabled = enabled;
        cvar.notify_all();
    }

    /// Returns whether background disk probing is currently enabled.
    pub fn is_enabled(&self) -> bool {
        self.enabled_flag.load(Ordering::Acquire)
    }

    /// Trigger a temporary manual preview (highest priority, auto-recovers after `duration_secs`).
    pub fn trigger_preview(&self, status: LocalAiStatus, duration_secs: f32) {
        if !duration_secs.is_finite() || duration_secs <= 0.0 {
            self.clear_preview();
            return;
        }
        let clamped = duration_secs.min(MAX_PREVIEW_DURATION_SECS);
        let now = Instant::now();
        let expires_at = now + Duration::from_secs_f32(clamped);
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        guard.preview = Some(PreviewState {
            status,
            started_at: now,
            expires_at,
        });
    }

    /// Cancel any active manual preview immediately.
    pub fn clear_preview(&self) {
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());
        guard.preview = None;
    }

    /// Return the current prioritized AI activity snapshot (non-blocking).
    pub fn snapshot(&self) -> AiStatusSnapshot {
        let enabled = self.enabled_flag.load(Ordering::Acquire);
        let now = Instant::now();
        let mut guard = self.shared.lock().unwrap_or_else(|e| e.into_inner());

        let preview = if let Some(p) = guard.preview {
            if now < p.expires_at {
                let age = now.saturating_duration_since(p.started_at).as_secs_f32();
                Some((p.status, age))
            } else {
                guard.preview = None;
                None
            }
        } else {
            None
        };

        let json = guard.json.as_ref().map(|j| {
            let live_age =
                j.age_at_poll_secs + now.saturating_duration_since(j.observed_at).as_secs_f32();
            (&j.parsed, live_age)
        });

        let pulse = guard.pulse.as_ref().and_then(|p| {
            if let Some(done_until) = p.done_until {
                if now >= done_until {
                    return None;
                }
            }
            let live_age =
                p.age_at_poll_secs + now.saturating_duration_since(p.observed_at).as_secs_f32();
            Some((p.status, live_age))
        });

        resolve_snapshot(enabled, preview, json, pulse)
    }
}

impl Drop for AiMonitor {
    fn drop(&mut self) {
        {
            let (lock, cvar) = &*self.wake;
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            guard.stop = true;
            cvar.notify_all();
        }
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn build_json_candidates(exe_dir: Option<&Path>) -> Vec<PathBuf> {
    let mut candidates = Vec::with_capacity(2);
    if let Some(local_app_data) = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty()) {
        let mut p = PathBuf::from(local_app_data);
        p.push("CatCursor");
        p.push(AI_STATUS_FILENAME);
        candidates.push(p);
    }
    if let Some(dir) = exe_dir {
        let p = dir.join(AI_STATUS_FILENAME);
        if !candidates.iter().any(|existing| existing == &p) {
            candidates.push(p);
        }
    }
    candidates
}

fn build_pulse_roots() -> Vec<PathBuf> {
    let Some(home) = std::env::var_os("USERPROFILE")
        .or_else(|| std::env::var_os("HOME"))
        .filter(|v| !v.is_empty())
        .map(PathBuf::from)
    else {
        return Vec::new();
    };
    AI_TOOL_DIR_NAMES.iter().map(|name| home.join(name)).collect()
}

fn poll_json_candidates(
    candidates: &[PathBuf],
    cache: &mut Option<CachedJsonFile>,
    now_sys: SystemTime,
    now_inst: Instant,
) -> Option<LiveJsonState> {
    // Select the most recently modified existing regular file among candidates.
    let mut newest: Option<(&Path, SystemTime, u64)> = None;
    for path in candidates {
        let Ok(meta) = fs::metadata(path) else {
            continue;
        };
        if !meta.is_file() {
            continue;
        }
        let Ok(mtime) = meta.modified() else {
            continue;
        };
        let len = meta.len();
        let replace = match newest {
            None => true,
            Some((_, prev_mtime, _)) => mtime > prev_mtime,
        };
        if replace {
            newest = Some((path.as_path(), mtime, len));
        }
    }

    let Some((path, mtime, len)) = newest else {
        *cache = None;
        return None;
    };

    let age_at_poll_secs = mtime_age_secs(now_sys, mtime)?;
    let cache_hit = matches!(
        cache.as_ref(),
        Some(c) if c.path == path && c.mtime == mtime && c.len == len
    );

    if !cache_hit {
        let parsed = if len > MAX_AI_JSON_BYTES as u64 {
            None
        } else {
            read_and_parse_json_file(path)
        };
        *cache = Some(CachedJsonFile {
            path: path.to_path_buf(),
            mtime,
            len,
            parsed,
        });
    }

    let parsed = cache.as_ref()?.parsed.as_ref()?.clone();
    if is_json_stale(age_at_poll_secs) {
        return None;
    }

    Some(LiveJsonState {
        parsed,
        age_at_poll_secs,
        observed_at: now_inst,
    })
}

fn read_and_parse_json_file(path: &Path) -> Option<ParsedAiJson> {
    let file = File::open(path).ok()?;
    let mut buf = Vec::new();
    let limit = (MAX_AI_JSON_BYTES + 1) as u64;
    file.take(limit).read_to_end(&mut buf).ok()?;
    if buf.len() > MAX_AI_JSON_BYTES {
        return None;
    }
    let text = std::str::from_utf8(&buf).ok()?;
    parse_ai_status_json(text)
}

/// Privacy-safe metadata-only directory scanner for `~/.t3`, `~/.claude`, `~/.codex`, `~/.gemini`.
///
/// Strictly enforces:
/// - Depth `<= PULSE_MAX_DEPTH` (`2`)
/// - Total inspected entries `<= PULSE_MAX_ENTRIES` (`256`)
/// - Metadata-only (`fs::metadata` / `DirEntry::metadata().modified()`); NEVER opens any file.
struct PulseScanner {
    prev_mtimes: HashMap<PathBuf, SystemTime>,
    recent_pulse_events: VecDeque<Instant>,
}

impl PulseScanner {
    fn new() -> Self {
        Self {
            prev_mtimes: HashMap::new(),
            recent_pulse_events: VecDeque::new(),
        }
    }

    fn reset(&mut self) {
        self.prev_mtimes.clear();
        self.recent_pulse_events.clear();
    }

    /// Scan existing roots and return `(active_window_pulse_count, total_entries_scanned)`.
    fn scan(&mut self, roots: &[PathBuf], now_sys: SystemTime, now_inst: Instant) -> (usize, usize) {
        let mut current_mtimes: HashMap<PathBuf, SystemTime> = HashMap::new();
        let mut window_recent_entries: usize = 0;
        let mut total_scanned: usize = 0;

        let existing_roots: Vec<&Path> = roots
            .iter()
            .map(PathBuf::as_path)
            .filter(|p| fs::metadata(p).map(|m| m.is_dir()).unwrap_or(false))
            .collect();

        let mut remaining_roots = existing_roots.len();
        for root in existing_roots {
            if total_scanned >= PULSE_MAX_ENTRIES || remaining_roots == 0 {
                break;
            }
            let remaining_budget = PULSE_MAX_ENTRIES - total_scanned;
            let root_budget = (remaining_budget / remaining_roots).max(1);
            remaining_roots -= 1;

            let mut root_scanned = 0usize;
            let mut queue: VecDeque<(PathBuf, usize)> = VecDeque::new();

            if let Ok(meta) = fs::metadata(root) {
                root_scanned += 1;
                total_scanned += 1;
                if let Ok(mtime) = meta.modified() {
                    self.record_mtime(
                        root.to_path_buf(),
                        mtime,
                        now_sys,
                        now_inst,
                        &mut current_mtimes,
                        &mut window_recent_entries,
                    );
                }
            }
            queue.push_back((root.to_path_buf(), 0));

            while let Some((dir_path, depth)) = queue.pop_front() {
                if depth >= PULSE_MAX_DEPTH
                    || root_scanned >= root_budget
                    || total_scanned >= PULSE_MAX_ENTRIES
                {
                    break;
                }
                let Ok(entries) = fs::read_dir(&dir_path) else {
                    continue;
                };
                for entry_res in entries {
                    if root_scanned >= root_budget || total_scanned >= PULSE_MAX_ENTRIES {
                        break;
                    }
                    let Ok(entry) = entry_res else {
                        continue;
                    };
                    root_scanned += 1;
                    total_scanned += 1;

                    let path = entry.path();
                    if let Ok(meta) = entry.metadata() {
                        if let Ok(mtime) = meta.modified() {
                            self.record_mtime(
                                path.clone(),
                                mtime,
                                now_sys,
                                now_inst,
                                &mut current_mtimes,
                                &mut window_recent_entries,
                            );
                        }
                    }

                    if depth + 1 < PULSE_MAX_DEPTH {
                        let is_real_dir = entry
                            .file_type()
                            .map(|ft| ft.is_dir() && !ft.is_symlink())
                            .unwrap_or(false);
                        if is_real_dir {
                            queue.push_back((path, depth + 1));
                        }
                    }
                }
            }
        }

        // Prune expired pulse timestamps outside the 4-second window.
        while let Some(&oldest) = self.recent_pulse_events.front() {
            if now_inst.saturating_duration_since(oldest).as_secs_f32() > PULSE_WINDOW_SECS {
                self.recent_pulse_events.pop_front();
            } else {
                break;
            }
        }

        self.prev_mtimes = current_mtimes;
        let effective_count = self.recent_pulse_events.len().max(window_recent_entries);
        (effective_count, total_scanned)
    }

    fn record_mtime(
        &mut self,
        path: PathBuf,
        mtime: SystemTime,
        now_sys: SystemTime,
        now_inst: Instant,
        current_mtimes: &mut HashMap<PathBuf, SystemTime>,
        window_recent_entries: &mut usize,
    ) {
        if let Some(age) = mtime_age_secs(now_sys, mtime) {
            if age <= PULSE_WINDOW_SECS {
                *window_recent_entries += 1;
                if self.prev_mtimes.get(&path) != Some(&mtime) {
                    let event_ts = now_inst
                        .checked_sub(Duration::from_secs_f32(age))
                        .unwrap_or(now_inst);
                    if self.recent_pulse_events.len() >= MAX_RECENT_PULSE_EVENTS {
                        self.recent_pulse_events.pop_front();
                    }
                    self.recent_pulse_events.push_back(event_ts);
                }
            }
        }
        current_mtimes.insert(path, mtime);
    }
}

fn worker_loop(
    shared: Arc<Mutex<SharedState>>,
    enabled_flag: Arc<AtomicBool>,
    wake: Arc<(Mutex<WakeState>, Condvar)>,
    json_candidates: Vec<PathBuf>,
    pulse_roots: Vec<PathBuf>,
) {
    let mut json_cache: Option<CachedJsonFile> = None;
    let mut scanner = PulseScanner::new();
    let mut tracker = ActivityPulseTracker::new();
    let mut last_tick = Instant::now();
    let mut was_enabled = true;

    let (lock, cvar) = &*wake;

    loop {
        {
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            while !guard.stop && !guard.enabled {
                if was_enabled {
                    was_enabled = false;
                    json_cache = None;
                    scanner.reset();
                    tracker.reset();
                }
                guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
            }
            if guard.stop {
                break;
            }
            if !was_enabled {
                was_enabled = true;
                last_tick = Instant::now();
            }
        }

        let now_inst = Instant::now();
        let now_sys = SystemTime::now();
        let dt = now_inst
            .duration_since(last_tick)
            .as_secs_f32()
            .clamp(0.0, 5.0);
        last_tick = now_inst;

        // Perform all filesystem metadata/read work outside any mutex lock.
        let live_json = poll_json_candidates(&json_candidates, &mut json_cache, now_sys, now_inst);
        let (pulse_count, _scanned) = scanner.scan(&pulse_roots, now_sys, now_inst);
        let pulse_status = tracker.update(pulse_count, dt);
        let live_pulse = if pulse_status != LocalAiStatus::Idle {
            let done_until = if pulse_status == LocalAiStatus::Done {
                let rem = tracker.done_remaining_secs().max(0.0);
                Some(now_inst + Duration::from_secs_f32(rem))
            } else {
                None
            };
            Some(LivePulseState {
                status: pulse_status,
                age_at_poll_secs: tracker.updated_age_secs(),
                observed_at: now_inst,
                done_until,
            })
        } else {
            None
        };

        {
            let mut guard = shared.lock().unwrap_or_else(|e| e.into_inner());
            if enabled_flag.load(Ordering::Acquire) {
                guard.json = live_json;
                guard.pulse = live_pulse;
            } else {
                guard.json = None;
                guard.pulse = None;
            }
        }

        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.stop && guard.enabled {
            let _ = cvar.wait_timeout(guard, POLL_INTERVAL);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering as AtomicOrdering};

    #[test]
    fn parse_json_supports_all_six_statuses_case_insensitively_and_ignores_nested_fields() {
        let cases = [
            ("idle", LocalAiStatus::Idle),
            ("THINKING", LocalAiStatus::Thinking),
            ("Coding", LocalAiStatus::Coding),
            ("waiting_approval", LocalAiStatus::WaitingApproval),
            ("DONE", LocalAiStatus::Done),
            ("eRrOr", LocalAiStatus::Error),
        ];

        for (raw_status, expected) in cases {
            let json = format!(
                r#"{{"meta":{{"status":"error","arr":[1,true,null,false]}},"status":"{}","extra":42}}"#,
                raw_status
            );
            let parsed = parse_ai_status_json(&json).expect("valid status JSON must parse");
            assert_eq!(parsed.status, expected);
            assert_eq!(parsed.label, "");
            assert_eq!(parsed.progress, None);
        }
    }

    #[test]
    fn parse_json_decodes_escaped_chinese_label_strips_controls_and_truncates_64_chars() {
        // Escaped Chinese + emoji surrogate pair + control chars (\n, \t, \u0000) + quotes
        let raw = r#"{"status":"coding","label":"\u6b63\u5728\u5199\u4ee3\u7801\n\t\u0000\"Rust\"\uD83D\uDC31","progress":0.65}"#;
        let parsed = parse_ai_status_json(raw).expect("valid escaped JSON must parse");
        assert_eq!(parsed.status, LocalAiStatus::Coding);
        assert_eq!(parsed.label, "正在写代码\"Rust\"🐱");
        assert!((parsed.progress.expect("progress present") - 0.65).abs() < 1e-5);

        // Verify truncation to exactly 64 Unicode chars without splitting multi-byte UTF-8.
        let long_cn: String = "猫".repeat(80);
        let raw_long = format!(r#"{{"status":"thinking","label":"{}"}}"#, long_cn);
        let parsed_long = parse_ai_status_json(&raw_long).expect("long label JSON must parse");
        assert_eq!(parsed_long.label.chars().count(), MAX_LABEL_CHARS);
        assert!(parsed_long.label.chars().all(|c| c == '猫'));
    }

    #[test]
    fn parse_json_clamps_progress_and_accepts_null_optional_fields() {
        let low = parse_ai_status_json(r#"{"status":"coding","progress":-0.4}"#).unwrap();
        assert_eq!(low.progress, Some(0.0));

        let high = parse_ai_status_json(r#"{"status":"coding","progress":1.75}"#).unwrap();
        assert_eq!(high.progress, Some(1.0));

        let sci = parse_ai_status_json(r#"{"status":"coding","progress":5e-1}"#).unwrap();
        assert!((sci.progress.unwrap() - 0.5).abs() < 1e-5);

        let nulls =
            parse_ai_status_json(r#"{"status":"done","label":null,"progress":null}"#).unwrap();
        assert_eq!(nulls.status, LocalAiStatus::Done);
        assert_eq!(nulls.label, "");
        assert_eq!(nulls.progress, None);
    }

    #[test]
    fn parse_json_rejects_malformed_and_oversized_inputs() {
        let bad_cases = [
            "",
            "{}",
            "[]",
            r#""coding""#,
            r#"{"status":"unknown_state"}"#,
            r#"{"status":"coding",}"#,
            r#"{"status":"coding"} trailing"#,
            r#"{"status":"coding""#,
            r#"{"status":"coding","label":"bad\x01escape"}"#,
            "{\"status\":\"coding\",\"label\":\"raw\x01ctrl\"}",
            "{\"status\":\"coding\",\"label\":\"raw\nnewline\"}",
            r#"{"status":"coding","label":"\uD800"}"#,
            r#"{"status":"coding","progress":01}"#,
            r#"{"status":"coding","progress":1.}"#,
            r#"{"status":123}"#,
        ];
        for bad in bad_cases {
            assert!(
                parse_ai_status_json(bad).is_none(),
                "expected malformed JSON to return None: {bad:?}"
            );
        }

        // Reject excessively nested JSON payloads (recursion depth guard).
        let deep_open = "[".repeat(MAX_JSON_NESTING_DEPTH + 4);
        let deep_close = "]".repeat(MAX_JSON_NESTING_DEPTH + 4);
        let deep = format!(r#"{{"status":"coding","x":{deep_open}1{deep_close}}}"#);
        assert!(parse_ai_status_json(&deep).is_none());

        // Reject inputs exceeding 16 KB.
        let oversized_label = "a".repeat(MAX_AI_JSON_BYTES);
        let oversized = format!(r#"{{"status":"coding","label":"{}"}}"#, oversized_label);
        assert!(oversized.len() > MAX_AI_JSON_BYTES);
        assert!(parse_ai_status_json(&oversized).is_none());
    }

    #[test]
    fn json_expires_to_idle_after_30_seconds() {
        let parsed = ParsedAiJson {
            status: LocalAiStatus::Coding,
            label: "building".to_string(),
            progress: Some(0.5),
        };

        let fresh = resolve_snapshot(true, None, Some((&parsed, 29.9)), None);
        assert_eq!(fresh.status, LocalAiStatus::Coding);
        assert_eq!(fresh.source, AiStatusSource::JsonFile);
        assert_eq!(fresh.label, "building");

        let exact_boundary = resolve_snapshot(true, None, Some((&parsed, AI_JSON_STALE_SECS)), None);
        assert_eq!(exact_boundary.status, LocalAiStatus::Coding);
        assert_eq!(exact_boundary.source, AiStatusSource::JsonFile);

        let expired = resolve_snapshot(true, None, Some((&parsed, AI_JSON_STALE_SECS + 0.1)), None);
        assert_eq!(expired.status, LocalAiStatus::Idle);
        assert_eq!(expired.source, AiStatusSource::None);
        assert_eq!(expired.label, "");
        assert_eq!(expired.progress, None);

        // Expired JSON falls back to active ActivityPulse rather than blocking it.
        let fallback = resolve_snapshot(
            true,
            None,
            Some((&parsed, AI_JSON_STALE_SECS + 5.0)),
            Some((LocalAiStatus::Thinking, 0.5)),
        );
        assert_eq!(fallback.status, LocalAiStatus::Thinking);
        assert_eq!(fallback.source, AiStatusSource::ActivityPulse);
    }

    #[test]
    fn pulse_tracker_transitions_idle_thinking_coding_done_and_back_to_idle() {
        let mut tracker = ActivityPulseTracker::new();
        assert_eq!(tracker.status(), LocalAiStatus::Idle);

        // Low-frequency pulse -> Thinking
        assert_eq!(tracker.update(1, 1.0), LocalAiStatus::Thinking);
        // First medium pulse (2) -> still Thinking
        assert_eq!(tracker.update(2, 1.0), LocalAiStatus::Thinking);
        // Second consecutive medium pulse (2) -> promoted to Coding
        assert_eq!(tracker.update(2, 1.0), LocalAiStatus::Coding);
        // High-frequency burst (>= 3) -> Coding
        assert_eq!(tracker.update(4, 1.0), LocalAiStatus::Coding);
        assert_eq!(tracker.update(3, 1.0), LocalAiStatus::Coding);
        assert_eq!(tracker.update(3, 1.0), LocalAiStatus::Coding);
        assert!(tracker.active_secs() >= PULSE_MIN_ACTIVE_FOR_DONE_SECS);

        // Quiescence after >= 6s continuous work triggers one-shot 2.5s Done celebration.
        assert_eq!(tracker.update(0, 1.0), LocalAiStatus::Done);
        assert!((tracker.done_remaining_secs() - PULSE_DONE_HOLD_SECS).abs() < 1e-5);

        // Still Done across 2.4s of hold time.
        assert_eq!(tracker.update(0, 1.0), LocalAiStatus::Done);
        assert_eq!(tracker.update(0, 1.4), LocalAiStatus::Done);

        // Expires back to Idle once 2.5s elapses and does not re-trigger.
        assert_eq!(tracker.update(0, 0.2), LocalAiStatus::Idle);
        assert_eq!(tracker.update(0, 1.0), LocalAiStatus::Idle);
    }

    #[test]
    fn pulse_tracker_does_not_trigger_done_after_short_burst_under_6_seconds() {
        let mut tracker = ActivityPulseTracker::new();
        assert_eq!(tracker.update(1, 1.0), LocalAiStatus::Thinking);
        assert_eq!(tracker.update(3, 1.0), LocalAiStatus::Coding);
        assert_eq!(tracker.update(2, 1.0), LocalAiStatus::Coding);
        assert_eq!(tracker.update(1, 1.0), LocalAiStatus::Thinking);
        assert_eq!(tracker.update(1, 1.0), LocalAiStatus::Thinking);
        assert!(tracker.active_secs() < PULSE_MIN_ACTIVE_FOR_DONE_SECS);

        // Only 5s of activity (< 6s) -> settles directly to Idle without Done.
        assert_eq!(tracker.update(0, 1.0), LocalAiStatus::Idle);
        assert_eq!(tracker.done_remaining_secs(), 0.0);
    }

    #[test]
    fn pulse_tracker_new_activity_interrupts_done_hold() {
        let mut tracker = ActivityPulseTracker::new();
        for _ in 0..6 {
            assert_eq!(tracker.update(3, 1.0), LocalAiStatus::Coding);
        }
        assert_eq!(tracker.update(0, 1.0), LocalAiStatus::Done);
        assert!(tracker.done_remaining_secs() > 0.0);

        // New pulse during Done immediately resumes Thinking/Coding and clears Done timer.
        assert_eq!(tracker.update(1, 0.5), LocalAiStatus::Thinking);
        assert_eq!(tracker.done_remaining_secs(), 0.0);
    }

    #[test]
    fn preview_overrides_sources_and_recovers_on_expiry_and_disable() {
        let parsed = ParsedAiJson {
            status: LocalAiStatus::Thinking,
            label: "plan".to_string(),
            progress: Some(0.2),
        };

        // ManualPreview beats JsonFile and ActivityPulse even when monitoring is disabled.
        let p_enabled = resolve_snapshot(
            true,
            Some((LocalAiStatus::WaitingApproval, 0.3)),
            Some((&parsed, 1.0)),
            Some((LocalAiStatus::Coding, 0.2)),
        );
        assert_eq!(p_enabled.status, LocalAiStatus::WaitingApproval);
        assert_eq!(p_enabled.source, AiStatusSource::ManualPreview);

        let p_disabled = resolve_snapshot(
            false,
            Some((LocalAiStatus::Done, 0.1)),
            Some((&parsed, 1.0)),
            Some((LocalAiStatus::Coding, 0.2)),
        );
        assert_eq!(p_disabled.status, LocalAiStatus::Done);
        assert_eq!(p_disabled.source, AiStatusSource::ManualPreview);

        // Disabled without preview returns Idle.
        let disabled_idle = resolve_snapshot(
            false,
            None,
            Some((&parsed, 1.0)),
            Some((LocalAiStatus::Coding, 0.2)),
        );
        assert_eq!(disabled_idle.status, LocalAiStatus::Idle);
        assert_eq!(disabled_idle.source, AiStatusSource::None);

        // Live AiMonitor preview trigger & auto-expiry recovery.
        let monitor = AiMonitor::new(None);
        monitor.set_enabled(false);
        assert!(!monitor.is_enabled());
        assert_eq!(monitor.snapshot().status, LocalAiStatus::Idle);

        monitor.trigger_preview(LocalAiStatus::Coding, 0.06);
        let active = monitor.snapshot();
        assert_eq!(active.status, LocalAiStatus::Coding);
        assert_eq!(active.source, AiStatusSource::ManualPreview);

        thread::sleep(Duration::from_millis(90));
        let recovered = monitor.snapshot();
        assert_eq!(recovered.status, LocalAiStatus::Idle);
        assert_eq!(recovered.source, AiStatusSource::None);

        monitor.trigger_preview(LocalAiStatus::Error, 10.0);
        assert_eq!(monitor.snapshot().status, LocalAiStatus::Error);
        monitor.clear_preview();
        assert_eq!(monitor.snapshot().status, LocalAiStatus::Idle);
    }

    #[test]
    fn pulse_scanner_enforces_depth_and_entry_cap() {
        static TEST_SEQ: AtomicUsize = AtomicUsize::new(0);
        let seq = TEST_SEQ.fetch_add(1, AtomicOrdering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "cat_sense_ai_pulse_test_{}_{}",
            std::process::id(),
            seq
        ));
        let _ = fs::remove_dir_all(&root);
        let d1 = root.join("sub1");
        let d2 = d1.join("sub2");
        fs::create_dir_all(&d2).expect("create temp dirs");

        // Depth-1 and depth-2 files (must be observed) vs depth-3 file (must be ignored).
        fs::write(root.join("f1.txt"), b"x").expect("write depth-1 file");
        fs::write(d1.join("f2.txt"), b"w").expect("write depth-2 file");
        fs::write(d2.join("deep.txt"), b"y").expect("write depth-3 file");

        let mut scanner = PulseScanner::new();
        let (count, scanned) = scanner.scan(&[root.clone()], SystemTime::now(), Instant::now());
        assert!(count >= 2);
        assert!(scanned <= PULSE_MAX_ENTRIES);
        assert!(scanner.prev_mtimes.contains_key(&root.join("f1.txt")));
        assert!(scanner.prev_mtimes.contains_key(&d1.join("f2.txt")));
        assert!(!scanner.prev_mtimes.contains_key(&d2.join("deep.txt")));

        // Populate > 256 files and verify hard entry cap <= PULSE_MAX_ENTRIES.
        for i in 0..270 {
            let _ = fs::write(root.join(format!("bulk_{i}.tmp")), b"z");
        }
        let (_count2, scanned2) = scanner.scan(&[root.clone()], SystemTime::now(), Instant::now());
        assert!(scanned2 <= PULSE_MAX_ENTRIES);

        let _ = fs::remove_dir_all(&root);
    }
}
