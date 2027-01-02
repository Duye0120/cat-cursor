//! Procedural cat sound effects engine (zero external assets, default muted).
//!
//! Pre-synthesizes 8 compact 22.05 kHz 16-bit mono PCM RIFF/WAVE buffers in memory
//! (`< 250 KB` total) using formant-filtered vocal synthesis for cute meows,
//! pulse-modulated low-frequency purring, and soft envelope-shaped interaction cues.
//! On Windows, playback uses `winmm.dll`'s `PlaySoundW(SND_MEMORY | SND_ASYNC | SND_NODEFAULT)`
//! against permanently pinned, `'static`, `u16`-aligned buffers to eliminate any
//! possibility of use-after-free while audio is playing asynchronously.

use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::fmt;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Output PCM sample rate (Hz), matching v1 `src/Audio.cs`.
pub const SAMPLE_RATE: u32 = 22_050;
const SAMPLE_RATE_F64: f64 = SAMPLE_RATE as f64;
const WAV_HEADER_BYTES: usize = 44;

/// Discrete procedural sound effect kinds supported by [`CatSoundEngine`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[repr(usize)]
pub enum CatSoundKind {
    /// 元气喵（清亮活泼的三共振峰喵叫）。
    Meow = 0,
    /// 轻柔撒娇喵（音高更低、力度更轻柔）。
    SoftMeow = 1,
    /// 温暖低频呼噜（26 Hz 脉冲调制 + 低通滤波）。
    Purr = 2,
    /// 轻软肉垫拍击。
    PawTap = 3,
    /// 回车双爪盖章（轻-重两连拍）。
    EnterStamp = 4,
    /// 翻滚 / 小蹦波普声。
    RollPop = 5,
    /// 晕倒弹簧声。
    DizzyBoing = 6,
    /// `Ctrl+C` / `Ctrl+V` 叼鱼 / 抛鱼清脆啵声。
    FishPop = 7,
}

impl CatSoundKind {
    /// All sound kinds in fixed slot order.
    pub const ALL: [CatSoundKind; 8] = [
        Self::Meow,
        Self::SoftMeow,
        Self::Purr,
        Self::PawTap,
        Self::EnterStamp,
        Self::RollPop,
        Self::DizzyBoing,
        Self::FishPop,
    ];

    /// Total number of sound kinds.
    pub const COUNT: usize = Self::ALL.len();

    /// Returns the fixed slot index (`0..Self::COUNT`).
    #[inline]
    pub const fn index(self) -> usize {
        self as usize
    }

    /// Per-kind minimum cooldown interval to avoid spam or audio clipping on rapid triggers.
    #[inline]
    pub const fn cooldown(self) -> Duration {
        match self {
            Self::Meow => Duration::from_millis(600),
            Self::SoftMeow => Duration::from_millis(600),
            Self::Purr => Duration::from_millis(900),
            Self::PawTap => Duration::from_millis(70),
            Self::EnterStamp => Duration::from_millis(160),
            Self::RollPop => Duration::from_millis(260),
            Self::DizzyBoing => Duration::from_millis(700),
            Self::FishPop => Duration::from_millis(180),
        }
    }
}

/// Pinned, `u16`-aligned in-memory RIFF/WAVE PCM image.
///
/// Storing WAV bytes inside `Box<[u16]>` guarantees:
/// 1. Stable heap address for the lifetime of the owning bank;
/// 2. Proper 2-byte alignment when passed as `*const u16` to `PlaySoundW`;
/// 3. Exact little-endian byte layout with zero padding.
struct WavBuffer {
    words: Box<[u16]>,
}

impl WavBuffer {
    fn from_wav_bytes(bytes: &[u8]) -> Self {
        assert!(
            bytes.len() >= WAV_HEADER_BYTES && bytes.len() % 2 == 0,
            "WAV buffer must have a valid header and even byte length"
        );
        let mut words = Vec::with_capacity(bytes.len() / 2);
        for chunk in bytes.chunks_exact(2) {
            words.push(u16::from_ne_bytes([chunk[0], chunk[1]]));
        }
        Self {
            words: words.into_boxed_slice(),
        }
    }

    #[cfg(any(windows, test))]
    #[inline]
    fn as_u16_ptr(&self) -> *const u16 {
        self.words.as_ptr()
    }

    #[inline]
    fn as_bytes(&self) -> &[u8] {
        // SAFETY: `self.words` is a fully initialized `Box<[u16]>`. `u16` has no padding
        // bytes and `u8` has alignment 1, so viewing the same allocation as `len * 2` bytes
        // is always valid and strictly bounded by the allocation.
        unsafe { std::slice::from_raw_parts(self.words.as_ptr().cast::<u8>(), self.words.len() * 2) }
    }

    #[inline]
    fn byte_len(&self) -> usize {
        self.words.len() * 2
    }
}

/// Immutable process-wide bank holding all pre-synthesized WAV buffers.
struct SoundBank {
    buffers: [WavBuffer; CatSoundKind::COUNT],
    total_bytes: usize,
}

impl SoundBank {
    fn global() -> &'static Self {
        static BANK: OnceLock<SoundBank> = OnceLock::new();
        BANK.get_or_init(Self::synthesize_all)
    }

    fn synthesize_all() -> Self {
        let buffers = CatSoundKind::ALL.map(|kind| {
            let samples = synthesize_samples(kind);
            let wav = encode_wav_i16(&samples, SAMPLE_RATE);
            WavBuffer::from_wav_bytes(&wav)
        });
        let total_bytes = buffers.iter().map(WavBuffer::byte_len).sum();
        Self {
            buffers,
            total_bytes,
        }
    }

    #[cfg(any(windows, test))]
    #[inline]
    fn wav_ptr(&self, kind: CatSoundKind) -> *const u16 {
        self.buffers[kind.index()].as_u16_ptr()
    }

    #[inline]
    fn wav_bytes(&self, kind: CatSoundKind) -> &[u8] {
        self.buffers[kind.index()].as_bytes()
    }

    #[inline]
    fn total_bytes(&self) -> usize {
        self.total_bytes
    }
}

/// Procedural cat sound controller with mute guard and per-kind cooldown throttling.
///
/// Follows the project red line: [`CatSoundEngine::default`] starts **muted (`true`)**.
/// The controller is `Send + Sync`, making it safe to share across UI, tray, and hotkey
/// handlers without extra locks.
pub struct CatSoundEngine {
    bank: &'static SoundBank,
    muted: AtomicBool,
    last_played: Mutex<[Option<Instant>; CatSoundKind::COUNT]>,
}

impl Default for CatSoundEngine {
    /// Creates a muted sound engine (`muted = true`) in compliance with project defaults.
    fn default() -> Self {
        Self::new(true)
    }
}

impl fmt::Debug for CatSoundEngine {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("CatSoundEngine")
            .field("muted", &self.is_muted())
            .field("total_wav_bytes", &self.bank.total_bytes())
            .finish()
    }
}

impl CatSoundEngine {
    /// Creates a new sound engine and eagerly initializes the shared in-memory WAV bank.
    pub fn new(muted: bool) -> Self {
        Self {
            bank: SoundBank::global(),
            muted: AtomicBool::new(muted),
            last_played: Mutex::new([None; CatSoundKind::COUNT]),
        }
    }

    /// Returns `true` when sound output is currently muted.
    #[inline]
    pub fn is_muted(&self) -> bool {
        self.muted.load(Ordering::Acquire)
    }

    /// Enables or mutes sound output.
    ///
    /// Switching to muted immediately purges any currently playing asynchronous sound via
    /// `PlaySoundW(NULL, 0, SND_PURGE)`.
    pub fn set_muted(&self, muted: bool) {
        self.muted.store(muted, Ordering::Release);
        if muted {
            stop_playback();
        }
    }

    /// Immediately stops any currently playing asynchronous sound effect.
    pub fn stop(&self) {
        stop_playback();
    }

    /// Plays the requested sound effect if unmuted and outside its per-kind cooldown window.
    pub fn play(&self, kind: CatSoundKind) {
        if self.is_muted() {
            return;
        }
        if !self.try_acquire_cooldown(kind, Instant::now()) {
            return;
        }
        #[cfg(windows)]
        unsafe {
            // SAFETY: `self.bank` resides in a `'static` `OnceLock` and stores pinned,
            // `u16`-aligned RIFF/WAVE PCM images whose lifetime extends until process exit.
            // `SND_MEMORY | SND_ASYNC | SND_NODEFAULT` reads the buffer without mutating or
            // freeing it, so asynchronous playback cannot trigger use-after-free.
            winmm::PlaySoundW(
                self.bank.wav_ptr(kind),
                0,
                winmm::SND_MEMORY | winmm::SND_ASYNC | winmm::SND_NODEFAULT,
            );
        }
    }

    /// Returns the raw pre-synthesized RIFF/WAVE bytes for `kind`.
    #[inline]
    pub fn wav_bytes(&self, kind: CatSoundKind) -> &[u8] {
        self.bank.wav_bytes(kind)
    }

    /// Returns the combined byte size of all pre-synthesized WAV buffers.
    #[inline]
    pub fn total_wav_bytes(&self) -> usize {
        self.bank.total_bytes()
    }

    fn try_acquire_cooldown(&self, kind: CatSoundKind, now: Instant) -> bool {
        let mut slots = self
            .last_played
            .lock()
            .unwrap_or_else(|poisoned| poisoned.into_inner());
        let slot = &mut slots[kind.index()];
        if let Some(prev) = *slot {
            if now.saturating_duration_since(prev) < kind.cooldown() {
                return false;
            }
        }
        *slot = Some(now);
        true
    }
}

impl Drop for CatSoundEngine {
    fn drop(&mut self) {
        // Always purge any in-flight asynchronous playback before releasing the engine.
        stop_playback();
    }
}

#[inline]
fn stop_playback() {
    #[cfg(windows)]
    unsafe {
        // SAFETY: Passing NULL with `SND_PURGE` requests winmm to halt any active
        // asynchronous waveform playback owned by the calling process.
        winmm::PlaySoundW(std::ptr::null(), 0, winmm::SND_PURGE);
    }
}

#[cfg(windows)]
mod winmm {
    pub const SND_ASYNC: u32 = 0x0001;
    pub const SND_NODEFAULT: u32 = 0x0002;
    pub const SND_MEMORY: u32 = 0x0004;
    pub const SND_PURGE: u32 = 0x0040;

    #[link(name = "winmm")]
    extern "system" {
        pub fn PlaySoundW(psz_sound: *const u16, hmod: isize, fdw_sound: u32) -> i32;
    }
}

// =============================================================================
// Procedural Synthesis Helpers (aligned 1:1 with v1 `src/Audio.cs`)
// =============================================================================

/// Small deterministic PRNG (xorshift64*) for reproducible breath/brush textures.
struct XorShift64 {
    state: u64,
}

impl XorShift64 {
    const fn new(seed: u64) -> Self {
        let state = if seed == 0 {
            0x9E37_79B9_7F4A_7C15
        } else {
            seed
        };
        Self { state }
    }

    #[inline]
    fn next_u64(&mut self) -> u64 {
        let mut x = self.state;
        x ^= x >> 12;
        x ^= x << 25;
        x ^= x >> 27;
        self.state = x;
        x.wrapping_mul(0x2545_F491_4F6C_DD1D)
    }

    /// Returns a uniform sample in `[-1.0, 1.0)`.
    #[inline]
    fn next_bipolar(&mut self) -> f64 {
        let unit = (self.next_u64() >> 11) as f64 / ((1u64 << 53) as f64);
        unit * 2.0 - 1.0
    }
}

#[derive(Default)]
struct Biquad {
    b0: f64,
    b1: f64,
    b2: f64,
    a1: f64,
    a2: f64,
    x1: f64,
    x2: f64,
    y1: f64,
    y2: f64,
}

impl Biquad {
    fn set_bandpass(&mut self, fs: f64, freq: f64, q: f64) {
        let clamped_freq = freq.clamp(20.0, fs * 0.45);
        let safe_q = q.max(0.1);
        let w0 = TAU * clamped_freq / fs;
        let alpha = w0.sin() / (2.0 * safe_q);
        let a0 = 1.0 + alpha;
        self.b0 = alpha / a0;
        self.b1 = 0.0;
        self.b2 = -alpha / a0;
        self.a1 = (-2.0 * w0.cos()) / a0;
        self.a2 = (1.0 - alpha) / a0;
    }

    #[inline]
    fn process(&mut self, x: f64) -> f64 {
        let y = self.b0 * x + self.b1 * self.x1 + self.b2 * self.x2
            - self.a1 * self.y1
            - self.a2 * self.y2;
        self.x2 = self.x1;
        self.x1 = x;
        self.y2 = self.y1;
        self.y1 = y;
        y
    }
}

fn synthesize_samples(kind: CatSoundKind) -> Vec<f64> {
    match kind {
        CatSoundKind::Meow => build_meow_samples(635.0, 0.38, 1.4, 0.46, 635),
        CatSoundKind::SoftMeow => build_meow_samples(500.0, 0.34, 1.15, 0.30, 500),
        CatSoundKind::Purr => build_purr_samples(0.65),
        CatSoundKind::PawTap => build_paw_tap_samples(0.085),
        CatSoundKind::EnterStamp => build_enter_stamp_samples(0.16),
        CatSoundKind::RollPop => build_roll_pop_samples(0.17),
        CatSoundKind::DizzyBoing => build_dizzy_boing_samples(0.42),
        CatSoundKind::FishPop => build_fish_pop_samples(0.12),
    }
}

/// Formant-filtered kitten meow, ported 1:1 from v1 `CatSound.BuildMeowWav`.
fn build_meow_samples(
    base_freq: f64,
    duration_sec: f64,
    drive: f64,
    gain: f64,
    seed: u64,
) -> Vec<f64> {
    let n = (SAMPLE_RATE_F64 * duration_sec).round().max(2.0) as usize;
    let last = (n - 1) as f64;
    let mut out = Vec::with_capacity(n);

    let mut f1 = Biquad::default();
    let mut f2 = Biquad::default();
    let mut f3 = Biquad::default();
    let mut phase = 0.0_f64;
    let mut rng = XorShift64::new(seed);

    for i in 0..n {
        let t = i as f64 / last;
        let sec = i as f64 / SAMPLE_RATE_F64;

        // Expressive pitch contour: soft rise "m-ee" -> sweet peak -> gentle drop "a-ow".
        let pitch_mult = if t < 0.25 {
            let u = t / 0.25;
            0.88 + 0.34 * (u * FRAC_PI_2).sin()
        } else if t < 0.58 {
            let u = (t - 0.25) / 0.33;
            1.22 - 0.14 * u
        } else {
            let u = (t - 0.58) / 0.42;
            1.08 - 0.36 * (u * u)
        };
        let vibrato = 1.0 + 0.014 * (TAU * 7.5 * sec).sin();
        let f0 = base_freq * pitch_mult * vibrato;

        phase += f0 / SAMPLE_RATE_F64;
        if phase >= 1.0 {
            phase -= 1.0;
        }

        // Glottal-like rich source: saw + rounded triangle + subtle whisper breath.
        let saw = 2.0 * phase - 1.0;
        let tri = 1.0 - 4.0 * (phase - 0.5).abs();
        let breath = rng.next_bipolar() * 0.07;
        let src = saw * 0.62 + tri * 0.38 + breath;

        // Sweep cat vocal formants: "m" (closed) -> "ee/aa" (bright open) -> "ow" (rounded).
        let (fmt1, fmt2, fmt3) = if t < 0.22 {
            let u = t / 0.22;
            (420.0 + 480.0 * u, 1350.0 + 1150.0 * u, 2900.0 + 400.0 * u)
        } else if t < 0.55 {
            let u = (t - 0.22) / 0.33;
            (
                900.0 + 180.0 * (u * PI).sin(),
                2500.0 - 450.0 * u,
                3300.0 - 300.0 * u,
            )
        } else {
            let u = (t - 0.55) / 0.45;
            (900.0 - 420.0 * u, 2050.0 - 1050.0 * u, 3000.0 - 450.0 * u)
        };

        if (i & 15) == 0 {
            f1.set_bandpass(SAMPLE_RATE_F64, fmt1, 5.5);
            f2.set_bandpass(SAMPLE_RATE_F64, fmt2, 7.0);
            f3.set_bandpass(SAMPLE_RATE_F64, fmt3, 8.5);
        }

        let filtered = f1.process(src) * 1.35 + f2.process(src) * 0.95 + f3.process(src) * 0.35;

        let env = if t < 0.09 {
            ((t / 0.09) * FRAC_PI_2).sin()
        } else if t > 0.72 {
            (((t - 0.72) / 0.28) * FRAC_PI_2).cos()
        } else {
            1.0
        };

        let sample = (filtered * drive).tanh() * env * gain;
        out.push(sample.clamp(-1.0, 1.0));
    }

    apply_edge_fade(&mut out, 66, 88);
    out
}

/// Warm low-frequency purr, ported 1:1 from v1 `CatSound.BuildPurrWav`.
fn build_purr_samples(duration_sec: f64) -> Vec<f64> {
    let n = (SAMPLE_RATE_F64 * duration_sec).round().max(2.0) as usize;
    let last = (n - 1) as f64;
    let mut out = Vec::with_capacity(n);
    let mut rng = XorShift64::new(42);
    let mut lp = 0.0_f64;

    for i in 0..n {
        let sec = i as f64 / SAMPLE_RATE_F64;
        let t = i as f64 / last;
        let pulse = 0.5 + 0.5 * (TAU * 26.0 * sec).sin();
        let carrier = (TAU * 52.0 * sec).sin() * 0.55
            + (TAU * 104.0 * sec).sin() * 0.25
            + rng.next_bipolar() * 0.22;
        lp = lp * 0.86 + carrier * 0.14;
        let env = (t * PI).sin();
        let sample = lp * (0.35 + 0.65 * pulse) * env * 0.35;
        out.push(sample.clamp(-1.0, 1.0));
    }

    apply_edge_fade(&mut out, 88, 110);
    out
}

/// Soft cushioned toe-bean paw tap.
fn build_paw_tap_samples(duration_sec: f64) -> Vec<f64> {
    let n = (SAMPLE_RATE_F64 * duration_sec).round().max(2.0) as usize;
    let last = (n - 1) as f64;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0_f64;
    let mut lp = 0.0_f64;
    let mut rng = XorShift64::new(0x5041_5731);

    for i in 0..n {
        let sec = i as f64 / SAMPLE_RATE_F64;
        let t = i as f64 / last;

        let freq = 68.0 + 107.0 * (-sec * 42.0).exp();
        phase += freq / SAMPLE_RATE_F64;

        let thump = (TAU * phase).sin();
        lp = lp * 0.72 + rng.next_bipolar() * 0.28;
        let attack = (sec / 0.004).min(1.0);
        let decay = (-sec * 34.0).exp();
        let tail = if t > 0.72 {
            (((t - 0.72) / 0.28) * FRAC_PI_2).cos()
        } else {
            1.0
        };

        let sample = (thump * 0.80 + lp * 0.24) * attack * decay * tail * 0.42;
        out.push(sample.clamp(-1.0, 1.0));
    }

    apply_edge_fade(&mut out, 32, 64);
    out
}

/// Cute double-paw stamp for Enter key confirmation.
fn build_enter_stamp_samples(duration_sec: f64) -> Vec<f64> {
    let n = (SAMPLE_RATE_F64 * duration_sec).round().max(2.0) as usize;
    let mut out = vec![0.0_f64; n];

    let hits = [
        (0.0_f64, 195.0_f64, 78.0_f64, 0.30_f64, 0xE11A_0001_u64),
        (0.058_f64, 152.0_f64, 58.0_f64, 0.40_f64, 0xE11A_0002_u64),
    ];

    for (start_sec, f_start, f_end, gain, seed) in hits {
        let start_idx = (start_sec * SAMPLE_RATE_F64).round() as usize;
        let mut phase = 0.0_f64;
        let mut lp = 0.0_f64;
        let mut rng = XorShift64::new(seed);
        let hit_len = (0.095 * SAMPLE_RATE_F64).round() as usize;

        for j in 0..hit_len {
            let idx = start_idx + j;
            if idx >= n {
                break;
            }
            let local_sec = j as f64 / SAMPLE_RATE_F64;
            let local_t = j as f64 / (hit_len - 1) as f64;
            let freq = f_end + (f_start - f_end) * (-local_sec * 46.0).exp();
            phase += freq / SAMPLE_RATE_F64;

            let body = (TAU * phase).sin();
            lp = lp * 0.74 + rng.next_bipolar() * 0.26;
            let attack = (local_sec / 0.0035).min(1.0);
            let decay = (-local_sec * 36.0).exp();
            let tail = if local_t > 0.70 {
                (((local_t - 0.70) / 0.30) * FRAC_PI_2).cos()
            } else {
                1.0
            };
            out[idx] += (body * 0.82 + lp * 0.22) * attack * decay * tail * gain;
        }
    }

    for sample in &mut out {
        *sample = (*sample * 1.1).tanh().clamp(-1.0, 1.0);
    }

    apply_edge_fade(&mut out, 36, 88);
    out
}

/// Playful bubble-like pop for rolling and little hops.
fn build_roll_pop_samples(duration_sec: f64) -> Vec<f64> {
    let n = (SAMPLE_RATE_F64 * duration_sec).round().max(2.0) as usize;
    let mut out = vec![0.0_f64; n];

    let blips = [
        (0.0_f64, 0.095_f64, 280.0_f64, 620.0_f64, 0.38_f64),
        (0.068_f64, 0.098_f64, 360.0_f64, 540.0_f64, 0.20_f64),
    ];

    for (start_sec, dur_sec, f_start, f_end, gain) in blips {
        let start_idx = (start_sec * SAMPLE_RATE_F64).round() as usize;
        let len = (dur_sec * SAMPLE_RATE_F64).round().max(2.0) as usize;
        let last = (len - 1) as f64;
        let mut phase = 0.0_f64;

        for j in 0..len {
            let idx = start_idx + j;
            if idx >= n {
                break;
            }
            let u = j as f64 / last;
            let freq = f_start + (f_end - f_start) * (u * FRAC_PI_2).sin();
            phase += freq / SAMPLE_RATE_F64;

            let tone = (TAU * phase).sin() * 0.84 + (TAU * phase * 2.0).sin() * 0.16;
            let env = (u * PI).sin().powf(0.85) * (1.0 - 0.35 * u);
            out[idx] += tone * env * gain;
        }
    }

    for sample in &mut out {
        *sample = sample.clamp(-1.0, 1.0);
    }

    apply_edge_fade(&mut out, 40, 88);
    out
}

/// Soft cartoon spring wobble for the dizzy state.
fn build_dizzy_boing_samples(duration_sec: f64) -> Vec<f64> {
    let n = (SAMPLE_RATE_F64 * duration_sec).round().max(2.0) as usize;
    let last = (n - 1) as f64;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0_f64;
    let mut lp = 0.0_f64;

    for i in 0..n {
        let sec = i as f64 / SAMPLE_RATE_F64;
        let t = i as f64 / last;

        let base = 390.0 - 155.0 * t;
        let wobble_depth = 0.22 * (-sec * 3.8).exp();
        let wobble = (TAU * 11.5 * sec).sin() * wobble_depth;
        let freq = (base * (1.0 + wobble)).clamp(80.0, 900.0);

        phase += freq / SAMPLE_RATE_F64;
        if phase >= 1.0 {
            phase -= 1.0;
        }

        let sine = (TAU * phase).sin();
        let tri = 1.0 - 4.0 * (phase - 0.5).abs();
        let raw = sine * 0.78 + tri * 0.22;
        lp = lp * 0.55 + raw * 0.45;

        let attack = (sec / 0.010).min(1.0);
        let decay = (-sec * 4.8).exp();
        let tail = if t > 0.78 {
            (((t - 0.78) / 0.22) * FRAC_PI_2).cos()
        } else {
            1.0
        };

        out.push((lp * attack * decay * tail * 0.42).clamp(-1.0, 1.0));
    }

    apply_edge_fade(&mut out, 64, 128);
    out
}

/// Crisp water-drop pop for `Ctrl+C` / `Ctrl+V` fish grab & toss cues.
fn build_fish_pop_samples(duration_sec: f64) -> Vec<f64> {
    let n = (SAMPLE_RATE_F64 * duration_sec).round().max(2.0) as usize;
    let last = (n - 1) as f64;
    let mut out = Vec::with_capacity(n);
    let mut phase = 0.0_f64;

    for i in 0..n {
        let sec = i as f64 / SAMPLE_RATE_F64;
        let t = i as f64 / last;

        let freq = 440.0 + 680.0 * (1.0 - (-sec * 38.0).exp());
        phase += freq / SAMPLE_RATE_F64;

        let fundamental = (TAU * phase).sin() * 0.84;
        let sparkle = (TAU * phase * 1.5).sin() * 0.16 * (-sec * 45.0).exp();
        let attack = (sec / 0.0025).min(1.0);
        let decay = (-sec * 22.0).exp();
        let tail = if t > 0.78 {
            (((t - 0.78) / 0.22) * FRAC_PI_2).cos()
        } else {
            1.0
        };

        let sample = (fundamental + sparkle) * attack * decay * tail * 0.38;
        out.push(sample.clamp(-1.0, 1.0));
    }

    apply_edge_fade(&mut out, 28, 72);
    out
}

/// Smoothly fades both ends to exact silence to guarantee zero click/pop artifacts.
fn apply_edge_fade(samples: &mut [f64], fade_in: usize, fade_out: usize) {
    let len = samples.len();
    if len == 0 {
        return;
    }
    let fin = fade_in.min(len);
    for (i, sample) in samples[..fin].iter_mut().enumerate() {
        let u = if fin <= 1 {
            0.0
        } else {
            i as f64 / (fin - 1) as f64
        };
        *sample *= (u * FRAC_PI_2).sin();
    }
    let fout = fade_out.min(len);
    let start = len - fout;
    for (i, sample) in samples[start..].iter_mut().enumerate() {
        let u = if fout <= 1 {
            1.0
        } else {
            i as f64 / (fout - 1) as f64
        };
        *sample *= (u * FRAC_PI_2).cos();
    }
}

#[inline]
fn sample_to_i16(sample: f64) -> i16 {
    if !sample.is_finite() {
        return 0;
    }
    (sample.clamp(-1.0, 1.0) * i16::MAX as f64).round() as i16
}

/// Encodes normalized mono floating-point samples into a 16-bit PCM RIFF/WAVE buffer.
fn encode_wav_i16(samples: &[f64], sample_rate: u32) -> Vec<u8> {
    let data_bytes = samples.len() * 2;
    let total_bytes = WAV_HEADER_BYTES + data_bytes;
    let mut wav = Vec::with_capacity(total_bytes);

    let chunk_size = (36 + data_bytes) as u32;
    let byte_rate = sample_rate * 2;

    wav.extend_from_slice(b"RIFF");
    wav.extend_from_slice(&chunk_size.to_le_bytes());
    wav.extend_from_slice(b"WAVE");
    wav.extend_from_slice(b"fmt ");
    wav.extend_from_slice(&16u32.to_le_bytes()); // PCM fmt chunk length
    wav.extend_from_slice(&1u16.to_le_bytes()); // PCM format tag
    wav.extend_from_slice(&1u16.to_le_bytes()); // Mono channel
    wav.extend_from_slice(&sample_rate.to_le_bytes());
    wav.extend_from_slice(&byte_rate.to_le_bytes());
    wav.extend_from_slice(&2u16.to_le_bytes()); // Block align (1 * 16 / 8)
    wav.extend_from_slice(&16u16.to_le_bytes()); // Bits per sample
    wav.extend_from_slice(b"data");
    wav.extend_from_slice(&(data_bytes as u32).to_le_bytes());

    for &sample in samples {
        wav.extend_from_slice(&sample_to_i16(sample).to_le_bytes());
    }

    debug_assert_eq!(wav.len(), total_bytes);
    wav
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_wavs_have_valid_riff_wave_headers_and_lengths() {
        let engine = CatSoundEngine::default();
        for kind in CatSoundKind::ALL {
            let bytes = engine.wav_bytes(kind);
            assert!(
                bytes.len() > WAV_HEADER_BYTES && bytes.len() % 2 == 0,
                "{kind:?} has unexpected byte length {}",
                bytes.len()
            );

            assert_eq!(&bytes[0..4], b"RIFF", "{kind:?} missing RIFF");
            let chunk_size = u32::from_le_bytes([bytes[4], bytes[5], bytes[6], bytes[7]]);
            assert_eq!(
                chunk_size as usize,
                bytes.len() - 8,
                "{kind:?} chunk size mismatch"
            );
            assert_eq!(&bytes[8..12], b"WAVE", "{kind:?} missing WAVE");
            assert_eq!(&bytes[12..16], b"fmt ", "{kind:?} missing fmt ");

            let fmt_size = u32::from_le_bytes([bytes[16], bytes[17], bytes[18], bytes[19]]);
            let audio_format = u16::from_le_bytes([bytes[20], bytes[21]]);
            let channels = u16::from_le_bytes([bytes[22], bytes[23]]);
            let sample_rate = u32::from_le_bytes([bytes[24], bytes[25], bytes[26], bytes[27]]);
            let byte_rate = u32::from_le_bytes([bytes[28], bytes[29], bytes[30], bytes[31]]);
            let block_align = u16::from_le_bytes([bytes[32], bytes[33]]);
            let bits_per_sample = u16::from_le_bytes([bytes[34], bytes[35]]);

            assert_eq!(fmt_size, 16);
            assert_eq!(audio_format, 1);
            assert_eq!(channels, 1);
            assert_eq!(sample_rate, SAMPLE_RATE);
            assert_eq!(byte_rate, SAMPLE_RATE * 2);
            assert_eq!(block_align, 2);
            assert_eq!(bits_per_sample, 16);

            assert_eq!(&bytes[36..40], b"data", "{kind:?} missing data chunk");
            let data_size = u32::from_le_bytes([bytes[40], bytes[41], bytes[42], bytes[43]]);
            assert_eq!(
                data_size as usize,
                bytes.len() - WAV_HEADER_BYTES,
                "{kind:?} data size mismatch"
            );
        }
    }

    #[test]
    fn total_bank_size_stays_under_250kb() {
        let engine = CatSoundEngine::default();
        assert!(
            engine.total_wav_bytes() < 250 * 1024,
            "total WAV bank size {} exceeds 250 KB budget",
            engine.total_wav_bytes()
        );
    }

    #[test]
    fn synthesized_waveforms_are_finite_unclipped_and_click_free() {
        let engine = CatSoundEngine::default();
        for kind in CatSoundKind::ALL {
            let floats = synthesize_samples(kind);
            assert!(!floats.is_empty(), "{kind:?} produced empty waveform");
            for &s in &floats {
                assert!(s.is_finite(), "{kind:?} produced NaN/Inf sample");
                assert!(s.abs() < 0.99, "{kind:?} sample {s} too close to clipping");
            }

            let pcm_bytes = &engine.wav_bytes(kind)[WAV_HEADER_BYTES..];
            let mut peak: i32 = 0;
            let mut sum_sq: f64 = 0.0;
            let mut samples = Vec::with_capacity(pcm_bytes.len() / 2);
            for chunk in pcm_bytes.chunks_exact(2) {
                let s = i16::from_le_bytes([chunk[0], chunk[1]]);
                let abs_s = (s as i32).abs();
                peak = peak.max(abs_s);
                let norm = s as f64 / i16::MAX as f64;
                sum_sq += norm * norm;
                samples.push(s);
            }

            assert!(peak >= 1_500, "{kind:?} peak {peak} is unexpectedly quiet");
            assert!(peak < 32_000, "{kind:?} peak {peak} risks clipping");
            let rms = (sum_sq / samples.len() as f64).sqrt();
            assert!(rms > 0.01, "{kind:?} rms {rms} is unexpectedly silent");

            // Head and tail must start/end cleanly at silence to avoid pops/clicks.
            assert!(
                samples[0].unsigned_abs() <= 4,
                "{kind:?} head sample {} is not silent",
                samples[0]
            );
            let last = *samples.last().unwrap();
            assert!(
                last.unsigned_abs() <= 4,
                "{kind:?} tail sample {last} is not silent"
            );
        }
    }

    #[test]
    fn sample_to_i16_sanitizes_non_finite_and_out_of_range_values() {
        assert_eq!(sample_to_i16(f64::NAN), 0);
        assert_eq!(sample_to_i16(f64::INFINITY), 0);
        assert_eq!(sample_to_i16(f64::NEG_INFINITY), 0);
        assert_eq!(sample_to_i16(2.5), i16::MAX);
        assert_eq!(sample_to_i16(-2.5), -i16::MAX);
    }

    #[test]
    fn default_engine_is_muted_and_does_not_arm_cooldown_while_muted() {
        let engine = CatSoundEngine::default();
        assert!(engine.is_muted());

        // Playing while muted must be a no-op and must not block the first unmuted cue.
        engine.play(CatSoundKind::Purr);
        engine.set_muted(false);
        assert!(!engine.is_muted());
        assert!(engine.try_acquire_cooldown(CatSoundKind::Purr, Instant::now()));

        engine.set_muted(true);
        assert!(engine.is_muted());
    }

    #[test]
    fn cooldown_throttling_is_independent_per_kind() {
        let engine = CatSoundEngine::new(true);
        let t0 = Instant::now();

        assert!(engine.try_acquire_cooldown(CatSoundKind::PawTap, t0));
        assert!(!engine.try_acquire_cooldown(CatSoundKind::PawTap, t0 + Duration::from_millis(69)));
        assert!(engine.try_acquire_cooldown(CatSoundKind::Meow, t0 + Duration::from_millis(10)));
        assert!(engine.try_acquire_cooldown(CatSoundKind::PawTap, t0 + Duration::from_millis(70)));

        assert!(engine.try_acquire_cooldown(CatSoundKind::Purr, t0));
        assert!(!engine.try_acquire_cooldown(CatSoundKind::Purr, t0 + Duration::from_millis(899)));
        assert!(engine.try_acquire_cooldown(CatSoundKind::Purr, t0 + Duration::from_millis(900)));

        assert!(!engine.try_acquire_cooldown(CatSoundKind::Meow, t0 + Duration::from_millis(609)));
        assert!(engine.try_acquire_cooldown(CatSoundKind::Meow, t0 + Duration::from_millis(610)));
    }

    #[test]
    fn wav_buffers_are_u16_aligned_and_statically_pinned() {
        let bank_a = SoundBank::global();
        let bank_b = SoundBank::global();
        assert!(std::ptr::eq(bank_a, bank_b));

        for kind in CatSoundKind::ALL {
            let ptr = bank_a.wav_ptr(kind);
            assert!(!ptr.is_null());
            assert_eq!(
                (ptr as usize) % std::mem::align_of::<u16>(),
                0,
                "{kind:?} buffer pointer must be u16-aligned"
            );
        }
    }
}
