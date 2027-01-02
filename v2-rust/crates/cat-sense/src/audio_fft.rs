//! WASAPI Loopback 256-point Hann-windowed radix-2 FFT audio analyzer & watcher.
//!
//! - **Zero microphone access, zero audio recording to disk**: captures only the
//!   Windows default playback endpoint (`eRender` / `eConsole`) render mix in shared
//!   loopback mode (`AUDCLNT_SHAREMODE_SHARED | AUDCLNT_STREAMFLAGS_LOOPBACK`) using
//!   minimal hand-written `ole32` COM vtable FFI — matching `music.rs` with zero extra
//!   crate dependencies.
//! - **Seamless hot-switch & fallback**: detects default playback device changes every
//!   ~1.5s or immediately on `AUDCLNT_E_DEVICE_INVALIDATED`, cleanly rebinding COM
//!   interfaces. If loopback is unavailable or unsupported on the active endpoint,
//!   automatically falls back to [`MusicOutputWatcher`] (`IAudioMeterInformation` peak
//!   meter) without panicking or spamming errors.
//! - **Zero FFT work on silence**: packets flagged `AUDCLNT_BUFFERFLAGS_SILENT` or with
//!   peak amplitude `< 1e-4` bypass FFT completely and smoothly decay outputs to `0.0`.
//! - **Pure platform-independent DSP**: [`FftAnalyzer`] implements a zero-allocation
//!   256-point Hann-windowed radix-2 Cooley-Tukey FFT and perceptual band/transient/
//!   speech feature extractor for deterministic unit testing across sample rates.

use core::f32::consts::{PI, SQRT_2, TAU};
use std::sync::atomic::{fence, AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use crate::music::{Guid, MusicOutputWatcher, MusicVibeSnapshot};

#[cfg(windows)]
use crate::music::{
    AUDCLNT_E_DEVICE_INVALIDATED, CLSID_MMDEVICE_ENUMERATOR, IID_IMMDEVICE_ENUMERATOR,
};

/// `IID_IAudioClient`: `1CB9AD4C-DBFA-4C32-B178-C2F568A703B2`.
pub const IID_IAUDIO_CLIENT: Guid = Guid {
    data1: 0x1CB9_AD4C,
    data2: 0xDBFA,
    data3: 0x4C32,
    data4: [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2],
};

/// `IID_IAudioCaptureClient`: `C8ADBD64-E71E-48A0-A4DE-185C395CD317`.
pub const IID_IAUDIO_CAPTURE_CLIENT: Guid = Guid {
    data1: 0xC8AD_BD64,
    data2: 0xE71E,
    data3: 0x48A0,
    data4: [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17],
};

/// `KSDATAFORMAT_SUBTYPE_PCM`: `00000001-0000-0010-8000-00AA00389B71`.
pub const KSDATAFORMAT_SUBTYPE_PCM: Guid = Guid {
    data1: 0x0000_0001,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
};

/// `KSDATAFORMAT_SUBTYPE_IEEE_FLOAT`: `00000003-0000-0010-8000-00AA00389B71`.
pub const KSDATAFORMAT_SUBTYPE_IEEE_FLOAT: Guid = Guid {
    data1: 0x0000_0003,
    data2: 0x0000,
    data3: 0x0010,
    data4: [0x80, 0x00, 0x00, 0xAA, 0x00, 0x38, 0x9B, 0x71],
};

/// Number of time-domain samples per FFT frame (radix-2 power of two).
pub const FFT_SIZE: usize = 256;
/// Number of unique positive-frequency bins (`0..FFT_HALF`).
pub const FFT_HALF: usize = FFT_SIZE / 2;
/// 50% overlap hop size for smooth temporal response.
const FFT_HOP: usize = FFT_SIZE / 2;
/// Peak amplitude below which packets are treated as silence (skipping FFT).
pub const SILENCE_PEAK_THRESHOLD: f32 = 1e-4;

const BASS_LO_HZ: f32 = 20.0;
const BASS_HI_HZ: f32 = 180.0;
const MID_LO_HZ: f32 = 180.0;
const MID_HI_HZ: f32 = 2400.0;
const TREBLE_LO_HZ: f32 = 2400.0;
const TREBLE_HI_HZ: f32 = 10000.0;
const SPEECH_LO_HZ: f32 = 300.0;
const SPEECH_HI_HZ: f32 = 3400.0;

const ACTIVE_FADE_THRESHOLD: f32 = 0.08;
const VIBE_ACTIVATE_SECS: f32 = 0.35;
const VIBE_SILENCE_HOLD_SECS: f32 = 1.6;
const SPEECH_ON_CONFIRM_SECS: f32 = 0.45;
const SPEECH_OFF_SILENCE_SECS: f32 = 1.2;
const SPEECH_OFF_MUSIC_SECS: f32 = 0.55;

const FALLBACK_POLL_INTERVAL: Duration = Duration::from_millis(30);
const MAX_DT_SECS: f32 = 0.25;

#[cfg(windows)]
const LOOPBACK_POLL_INTERVAL: Duration = Duration::from_millis(16);
#[cfg(windows)]
const DEVICE_CHECK_INTERVAL: Duration = Duration::from_millis(1500);
#[cfg(windows)]
const LOOPBACK_RETRY_INTERVAL: Duration = Duration::from_millis(3000);

/// Wait-free snapshot of real-time band-split audio spectrum and vibe features.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct AudioFftSnapshot {
    /// Overall smoothed RMS loudness (`0.0..=1.0`).
    pub rms_energy: f32,
    /// Low-frequency band energy (`20..180 Hz`, `0.0..=1.0`).
    pub bass_energy: f32,
    /// Adaptive bass drum beat transient impulse with crisp decay (`0.0..=1.0`).
    pub bass_beat_impulse: f32,
    /// Mid-frequency band energy (`180..2400 Hz`, `0.0..=1.0`).
    pub mid_energy: f32,
    /// Mid-band melodic continuity / steadiness (`0.0..=1.0`).
    pub mid_smoothness: f32,
    /// High-frequency band energy (`2400..10000 Hz`, `0.0..=1.0`).
    pub treble_energy: f32,
    /// Crisp high-frequency transient sparkle detector (`0.0..=1.0`).
    pub treble_sparkle: f32,
    /// `true` when 300..3400 Hz speech-like cadence dominates without bass beats.
    pub is_speech_like: bool,
    /// Smooth fade-in / fade-out activity envelope (`0.0..=1.0`).
    pub vibe_fade: f32,
    /// `true` when backed by live WASAPI loopback FFT (`false` on peak-meter fallback).
    pub using_loopback: bool,
    /// `true` when `vibe_fade > 0.08`.
    pub is_active: bool,
}

impl AudioFftSnapshot {
    #[inline]
    #[allow(clippy::too_many_arguments)]
    fn sanitized(
        rms_energy: f32,
        bass_energy: f32,
        bass_beat_impulse: f32,
        mid_energy: f32,
        mid_smoothness: f32,
        treble_energy: f32,
        treble_sparkle: f32,
        is_speech_like: bool,
        vibe_fade: f32,
        using_loopback: bool,
    ) -> Self {
        let vibe_fade = sanitize_unit(vibe_fade);
        Self {
            rms_energy: sanitize_unit(rms_energy),
            bass_energy: sanitize_unit(bass_energy),
            bass_beat_impulse: sanitize_unit(bass_beat_impulse),
            mid_energy: sanitize_unit(mid_energy),
            mid_smoothness: sanitize_unit(mid_smoothness),
            treble_energy: sanitize_unit(treble_energy),
            treble_sparkle: sanitize_unit(treble_sparkle),
            is_speech_like,
            vibe_fade,
            using_loopback,
            is_active: vibe_fade > ACTIVE_FADE_THRESHOLD,
        }
    }
}

/// Second-order Direct Form II Transposed biquad filter (zero heap allocation).
#[derive(Debug, Clone, Copy)]
struct Biquad {
    b0: f32,
    b1: f32,
    b2: f32,
    a1: f32,
    a2: f32,
    z1: f32,
    z2: f32,
}

impl Biquad {
    const fn identity() -> Self {
        Self {
            b0: 1.0,
            b1: 0.0,
            b2: 0.0,
            a1: 0.0,
            a2: 0.0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn lowpass_butterworth(cutoff_hz: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let fc = cutoff_hz.clamp(10.0, sr * 0.45);
        let w0 = TAU * fc / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        // Butterworth Q = 1 / sqrt(2)
        let alpha = sin_w0 / SQRT_2;
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;
        let b1 = (1.0 - cos_w0) * inv_a0;
        let b0 = b1 * 0.5;
        Self {
            b0,
            b1,
            b2: b0,
            a1: (-2.0 * cos_w0) * inv_a0,
            a2: (1.0 - alpha) * inv_a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    fn highpass_butterworth(cutoff_hz: f32, sample_rate: f32) -> Self {
        let sr = sample_rate.max(8000.0);
        let fc = cutoff_hz.clamp(5.0, sr * 0.45);
        let w0 = TAU * fc / sr;
        let cos_w0 = w0.cos();
        let sin_w0 = w0.sin();
        let alpha = sin_w0 / SQRT_2;
        let a0 = 1.0 + alpha;
        let inv_a0 = 1.0 / a0;
        let b0 = (1.0 + cos_w0) * 0.5 * inv_a0;
        let b1 = -(1.0 + cos_w0) * inv_a0;
        Self {
            b0,
            b1,
            b2: b0,
            a1: (-2.0 * cos_w0) * inv_a0,
            a2: (1.0 - alpha) * inv_a0,
            z1: 0.0,
            z2: 0.0,
        }
    }

    #[inline]
    fn reset_state(&mut self) {
        self.z1 = 0.0;
        self.z2 = 0.0;
    }

    #[inline]
    fn process(&mut self, x: f32) -> f32 {
        let y = self.b0 * x + self.z1;
        self.z1 = self.b1 * x - self.a1 * y + self.z2;
        self.z2 = self.b2 * x - self.a2 * y;
        if y.is_finite() {
            y
        } else {
            self.reset_state();
            0.0
        }
    }
}

/// Pure, platform-independent 256-point Hann-windowed radix-2 FFT analyzer and
/// perceptual feature state machine.
#[derive(Debug, Clone)]
pub struct FftAnalyzer {
    hann: [f32; FFT_SIZE],
    ring: [f32; FFT_SIZE],
    bass_ring: [f32; FFT_SIZE],
    ring_pos: usize,
    ring_filled: usize,
    hop_accum: usize,
    configured_sr: u32,
    dc_hp: Biquad,
    bass_lp1: Biquad,
    bass_lp2: Biquad,

    // Smoothed feature channels
    rms_energy: f32,
    bass_energy: f32,
    bass_local_mean: f32,
    bass_beat_impulse: f32,
    bass_beat_cooldown: f32,
    beat_activity: f32,

    mid_energy: f32,
    mid_mean: f32,
    mid_var: f32,
    mid_smoothness: f32,

    treble_energy: f32,
    treble_local_mean: f32,
    treble_sparkle: f32,
    treble_cooldown: f32,

    // Speech detector with modulation & hysteresis
    speech_ratio_ema: f32,
    bass_ratio_ema: f32,
    speech_env_fast: f32,
    speech_env_slow: f32,
    speech_mod_ema: f32,
    speech_on_timer: f32,
    speech_off_timer: f32,
    is_speech_like: bool,

    // Activity fade envelope
    sound_timer: f32,
    silence_timer: f32,
    vibe_engaged: bool,
    vibe_fade: f32,

    // Instrumentation for verifying zero-FFT silence fast-path
    fft_runs: u64,
    using_loopback: bool,
}

impl Default for FftAnalyzer {
    fn default() -> Self {
        Self::new()
    }
}

impl FftAnalyzer {
    /// Construct a fresh analyzer initialized for 48 kHz (auto-reconfigures on any sample rate).
    pub fn new() -> Self {
        let mut hann = [0.0f32; FFT_SIZE];
        let denom = (FFT_SIZE - 1) as f32;
        let mut i = 0;
        while i < FFT_SIZE {
            hann[i] = 0.5 * (1.0 - (TAU * (i as f32) / denom).cos());
            i += 1;
        }
        let mut analyzer = Self {
            hann,
            ring: [0.0; FFT_SIZE],
            bass_ring: [0.0; FFT_SIZE],
            ring_pos: 0,
            ring_filled: 0,
            hop_accum: 0,
            configured_sr: 0,
            dc_hp: Biquad::identity(),
            bass_lp1: Biquad::identity(),
            bass_lp2: Biquad::identity(),
            rms_energy: 0.0,
            bass_energy: 0.0,
            bass_local_mean: 0.0,
            bass_beat_impulse: 0.0,
            bass_beat_cooldown: 0.0,
            beat_activity: 0.0,
            mid_energy: 0.0,
            mid_mean: 0.0,
            mid_var: 0.0,
            mid_smoothness: 0.0,
            treble_energy: 0.0,
            treble_local_mean: 0.0,
            treble_sparkle: 0.0,
            treble_cooldown: 0.0,
            speech_ratio_ema: 0.0,
            bass_ratio_ema: 0.0,
            speech_env_fast: 0.0,
            speech_env_slow: 0.0,
            speech_mod_ema: 0.0,
            speech_on_timer: 0.0,
            speech_off_timer: 0.0,
            is_speech_like: false,
            sound_timer: 0.0,
            silence_timer: 0.0,
            vibe_engaged: false,
            vibe_fade: 0.0,
            fft_runs: 0,
            using_loopback: true,
        };
        analyzer.ensure_sample_rate(48_000);
        analyzer
    }

    /// Frequency spacing in Hz of one 256-point FFT bin (`sample_rate / 256.0`).
    #[inline]
    pub fn bin_hz(sample_rate: u32) -> f32 {
        sample_rate.max(1) as f32 / FFT_SIZE as f32
    }

    /// Total number of 256-point FFT transforms executed so far.
    #[inline]
    pub fn fft_runs(&self) -> u64 {
        self.fft_runs
    }

    /// Reset all rolling buffers, filter states, and smoothed channels to exact zero.
    pub fn reset(&mut self) {
        self.ring = [0.0; FFT_SIZE];
        self.bass_ring = [0.0; FFT_SIZE];
        self.ring_pos = 0;
        self.ring_filled = 0;
        self.hop_accum = 0;
        self.dc_hp.reset_state();
        self.bass_lp1.reset_state();
        self.bass_lp2.reset_state();

        self.rms_energy = 0.0;
        self.bass_energy = 0.0;
        self.bass_local_mean = 0.0;
        self.bass_beat_impulse = 0.0;
        self.bass_beat_cooldown = 0.0;
        self.beat_activity = 0.0;

        self.mid_energy = 0.0;
        self.mid_mean = 0.0;
        self.mid_var = 0.0;
        self.mid_smoothness = 0.0;

        self.treble_energy = 0.0;
        self.treble_local_mean = 0.0;
        self.treble_sparkle = 0.0;
        self.treble_cooldown = 0.0;

        self.speech_ratio_ema = 0.0;
        self.bass_ratio_ema = 0.0;
        self.speech_env_fast = 0.0;
        self.speech_env_slow = 0.0;
        self.speech_mod_ema = 0.0;
        self.speech_on_timer = 0.0;
        self.speech_off_timer = 0.0;
        self.is_speech_like = false;

        self.sound_timer = 0.0;
        self.silence_timer = 0.0;
        self.vibe_engaged = false;
        self.vibe_fade = 0.0;
    }

    /// Feed a slice of mono `f32` PCM samples (`-1.0..=1.0`) at `sample_rate` Hz.
    ///
    /// If the input slice peak is `< 1e-4`, FFT computation is skipped entirely and
    /// all output channels decay smoothly toward `0.0`.
    pub fn push_samples(&mut self, samples: &[f32], sample_rate: u32) -> AudioFftSnapshot {
        let sr = if sample_rate >= 8000 {
            sample_rate
        } else {
            48_000
        };
        self.ensure_sample_rate(sr);

        if samples.is_empty() {
            return self.snapshot();
        }

        let mut peak = 0.0f32;
        for &s in samples {
            if s.is_finite() {
                let a = s.abs();
                if a > peak {
                    peak = a;
                }
            }
        }

        if peak < SILENCE_PEAK_THRESHOLD {
            let dt = samples.len() as f32 / sr as f32;
            return self.push_silent(dt);
        }

        let mut ran_fft = false;
        for &raw in samples {
            let x = if raw.is_finite() {
                raw.clamp(-1.0, 1.0)
            } else {
                0.0
            };
            let hp = self.dc_hp.process(x);
            let lp = self.bass_lp2.process(self.bass_lp1.process(hp));

            self.ring[self.ring_pos] = hp;
            self.bass_ring[self.ring_pos] = lp;
            self.ring_pos = (self.ring_pos + 1) & (FFT_SIZE - 1);
            if self.ring_filled < FFT_SIZE {
                self.ring_filled += 1;
            }
            self.hop_accum += 1;

            if self.ring_filled >= FFT_SIZE && self.hop_accum >= FFT_HOP {
                let hop_dt = self.hop_accum as f32 / sr as f32;
                self.hop_accum = 0;
                self.analyze_current_window(sr, hop_dt);
                ran_fft = true;
            }
        }

        // If the caller pushed a single short non-silent packet (< 128 samples) before
        // accumulating a full hop, keep timers alive without spinning extra FFTs.
        if !ran_fft && self.ring_filled >= FFT_SIZE {
            let dt = samples.len() as f32 / sr as f32;
            self.decay_transients_only(dt);
        }

        self.snapshot()
    }

    /// Advance decay envelopes during a silent packet (`AUDCLNT_BUFFERFLAGS_SILENT`,
    /// peak `< 1e-4`, or idle loopback gap) **without** running any FFT.
    pub fn push_silent(&mut self, duration_secs: f32) -> AudioFftSnapshot {
        let dt = sanitize_dt(duration_secs);
        if dt <= 0.0 {
            return self.snapshot();
        }

        // Flush partial sample buffers after >= 20ms continuous silence so stale audio
        // never leaks into the next transient burst.
        self.silence_timer += dt;
        if self.ring_filled > 0 && self.silence_timer >= 0.02 {
            self.ring = [0.0; FFT_SIZE];
            self.bass_ring = [0.0; FFT_SIZE];
            self.ring_pos = 0;
            self.ring_filled = 0;
            self.hop_accum = 0;
            self.dc_hp.reset_state();
            self.bass_lp1.reset_state();
            self.bass_lp2.reset_state();
        }

        decay_to_zero(&mut self.rms_energy, 5.5, dt);
        decay_to_zero(&mut self.bass_energy, 5.5, dt);
        decay_to_zero(&mut self.bass_local_mean, 2.5, dt);
        decay_to_zero(&mut self.bass_beat_impulse, 8.5, dt);
        self.bass_beat_cooldown = (self.bass_beat_cooldown - dt).max(0.0);
        decay_to_zero(&mut self.beat_activity, 1.2, dt);

        decay_to_zero(&mut self.mid_energy, 5.0, dt);
        decay_to_zero(&mut self.mid_mean, 3.2, dt);
        decay_to_zero(&mut self.mid_var, 4.0, dt);
        decay_to_zero(&mut self.mid_smoothness, 4.5, dt);

        decay_to_zero(&mut self.treble_energy, 6.0, dt);
        decay_to_zero(&mut self.treble_local_mean, 2.8, dt);
        decay_to_zero(&mut self.treble_sparkle, 10.0, dt);
        self.treble_cooldown = (self.treble_cooldown - dt).max(0.0);

        // Short inter-word pauses (~50-350ms) inside active speech create characteristic
        // envelope dips; update modulation tracking before slow envelope decays away.
        let fast_alpha = exp_alpha(18.0, dt);
        self.speech_env_fast += (0.0 - self.speech_env_fast) * fast_alpha;
        if self.speech_env_fast < 0.0005 {
            self.speech_env_fast = 0.0;
        }
        if self.speech_env_slow > 0.04 {
            let rel_dev =
                (self.speech_env_fast - self.speech_env_slow).abs() / (self.speech_env_slow + 0.05);
            let mod_alpha = exp_alpha(4.5, dt);
            self.speech_mod_ema += (rel_dev.clamp(0.0, 1.2) - self.speech_mod_ema) * mod_alpha;
        } else {
            decay_to_zero(&mut self.speech_mod_ema, 3.0, dt);
        }
        decay_to_zero(&mut self.speech_env_slow, 2.2, dt);
        // Preserve spectral ratios across brief inter-word pauses (< 0.8s) so natural
        // speech cadence does not wash out speech_ratio_ema between syllables/words.
        if self.silence_timer >= 0.8 {
            decay_to_zero(&mut self.speech_ratio_ema, 3.0, dt);
            decay_to_zero(&mut self.bass_ratio_ema, 3.0, dt);
        }

        // Speech hysteresis: survive brief pauses (< 1.2s), then exit cleanly.
        self.sound_timer = (self.sound_timer - dt * 0.7).max(0.0);
        if self.is_speech_like {
            self.speech_off_timer += dt;
            if self.speech_off_timer >= SPEECH_OFF_SILENCE_SECS {
                self.is_speech_like = false;
                self.speech_on_timer = 0.0;
                self.speech_off_timer = 0.0;
            }
        } else {
            // Preserve speech_on_timer across brief inter-word pauses while speech_env_slow is still warm.
            if self.silence_timer > 0.35 {
                self.speech_on_timer = (self.speech_on_timer - dt * 1.2).max(0.0);
            }
        }

        if self.vibe_engaged && self.silence_timer >= VIBE_SILENCE_HOLD_SECS {
            self.vibe_engaged = false;
            self.sound_timer = 0.0;
        }
        let target_fade = if self.vibe_engaged { 1.0 } else { 0.0 };
        let fade_rate = if self.vibe_engaged { 2.4 } else { 3.0 };
        self.vibe_fade += (target_fade - self.vibe_fade) * exp_alpha(fade_rate, dt);
        if !self.vibe_engaged && self.vibe_fade < 0.002 {
            self.vibe_fade = 0.0;
        }

        self.snapshot()
    }

    /// Return the latest sanitized [`AudioFftSnapshot`].
    pub fn snapshot(&self) -> AudioFftSnapshot {
        AudioFftSnapshot::sanitized(
            self.rms_energy,
            self.bass_energy,
            self.bass_beat_impulse,
            self.mid_energy,
            self.mid_smoothness,
            self.treble_energy,
            self.treble_sparkle,
            self.is_speech_like,
            self.vibe_fade,
            self.using_loopback,
        )
    }

    fn ensure_sample_rate(&mut self, sample_rate: u32) {
        if self.configured_sr == sample_rate {
            return;
        }
        self.configured_sr = sample_rate;
        let sr = sample_rate as f32;
        self.dc_hp = Biquad::highpass_butterworth(BASS_LO_HZ, sr);
        self.bass_lp1 = Biquad::lowpass_butterworth(BASS_HI_HZ, sr);
        self.bass_lp2 = Biquad::lowpass_butterworth(BASS_HI_HZ, sr);
        self.ring = [0.0; FFT_SIZE];
        self.bass_ring = [0.0; FFT_SIZE];
        self.ring_pos = 0;
        self.ring_filled = 0;
        self.hop_accum = 0;
    }

    fn decay_transients_only(&mut self, dt: f32) {
        let dt = sanitize_dt(dt);
        if dt <= 0.0 {
            return;
        }
        decay_to_zero(&mut self.bass_beat_impulse, 8.5, dt);
        decay_to_zero(&mut self.treble_sparkle, 10.0, dt);
        self.bass_beat_cooldown = (self.bass_beat_cooldown - dt).max(0.0);
        self.treble_cooldown = (self.treble_cooldown - dt).max(0.0);
    }

    fn analyze_current_window(&mut self, sample_rate: u32, dt: f32) {
        let dt = sanitize_dt(dt).clamp(1e-4, MAX_DT_SECS);
        let mut re = [0.0f32; FFT_SIZE];
        let mut im = [0.0f32; FFT_SIZE];

        let mut rms_sq_sum = 0.0f32;
        let mut bass_sq_sum = 0.0f32;
        let start = self.ring_pos;
        for i in 0..FFT_SIZE {
            let idx = (start + i) & (FFT_SIZE - 1);
            let s = self.ring[idx];
            let b = self.bass_ring[idx];
            rms_sq_sum += s * s;
            bass_sq_sum += b * b;
            re[i] = s * self.hann[i];
        }

        // Run in-place 256-point radix-2 Cooley-Tukey FFT.
        fft_radix2_256(&mut re, &mut im);
        self.fft_runs = self.fft_runs.wrapping_add(1);

        // Compute one-sided power spectrum for bins 1..FFT_HALF.
        let mut power = [0.0f32; FFT_HALF];
        for k in 1..FFT_HALF {
            power[k] = re[k] * re[k] + im[k] * im[k];
        }

        let bin_hz = Self::bin_hz(sample_rate);
        // Parseval normalization factor for Hann-windowed 256-pt FFT so a unit-amplitude
        // sine wave integrates to band_amp == 1.0 regardless of sample rate or bin alignment.
        const HANN_MEAN_SQ: f32 = 0.375;
        const PARSEVAL_SCALE: f32 = 4.0 / ((FFT_SIZE as f32) * (FFT_SIZE as f32) * HANN_MEAN_SQ);

        let rms_amp = ((rms_sq_sum / FFT_SIZE as f32).sqrt() * SQRT_2).min(1.5);
        // 4th-order 20..180 Hz bandpass RMS provides consistent bass separation at 44.1k/48k/96k
        // where a 256-point FFT has ~172-375 Hz bin spacing.
        let bass_lp_amp = ((bass_sq_sum / FFT_SIZE as f32).sqrt() * SQRT_2).min(1.5);
        let bass_fft_amp = band_amplitude(&power, bin_hz, BASS_LO_HZ, BASS_HI_HZ, PARSEVAL_SCALE);
        let bass_amp = if bin_hz <= 90.0 {
            bass_lp_amp.max(bass_fft_amp)
        } else {
            bass_lp_amp
        };

        // Suppress low-bass (<180 Hz) main-lobe leakage into bin 1 when computing mid band.
        let mut mid_power = band_weighted_power(&power, bin_hz, MID_LO_HZ, MID_HI_HZ);
        if bin_hz > 140.0 && bass_lp_amp > 0.01 {
            let bin1_mid_w = bin_overlap_weight(1, bin_hz, MID_LO_HZ, MID_HI_HZ);
            if bin1_mid_w > 0.0 {
                let leak_est = (bass_lp_amp * bass_lp_amp / PARSEVAL_SCALE) * 0.55;
                let subtract = (power[1] * bin1_mid_w).min(leak_est * bin1_mid_w);
                mid_power = (mid_power - subtract).max(0.0);
            }
        }
        let mid_amp = (mid_power * PARSEVAL_SCALE).sqrt().min(1.5);
        let treble_amp = band_amplitude(&power, bin_hz, TREBLE_LO_HZ, TREBLE_HI_HZ, PARSEVAL_SCALE);
        let speech_amp = band_amplitude(&power, bin_hz, SPEECH_LO_HZ, SPEECH_HI_HZ, PARSEVAL_SCALE);

        let rms_inst = amp_to_energy(rms_amp);
        let bass_inst = amp_to_energy(bass_amp);
        let mid_inst = amp_to_energy(mid_amp);
        let treble_inst = amp_to_energy(treble_amp);
        let speech_inst = amp_to_energy(speech_amp);

        // 1. RMS envelope
        let rms_rate = if rms_inst > self.rms_energy { 18.0 } else { 5.0 };
        self.rms_energy += (rms_inst - self.rms_energy) * exp_alpha(rms_rate, dt);

        // 2. Bass energy + adaptive beat impulse
        let total_amp =
            (bass_amp * bass_amp + mid_amp * mid_amp + treble_amp * treble_amp).sqrt();
        let speech_ratio = if total_amp > 1e-4 {
            (speech_amp / total_amp).clamp(0.0, 1.0)
        } else {
            0.0
        };
        let bass_ratio = if total_amp > 1e-4 {
            (bass_amp / total_amp).clamp(0.0, 1.0)
        } else {
            0.0
        };

        let bass_rate = if bass_inst > self.bass_energy { 24.0 } else { 5.5 };
        self.bass_energy += (bass_inst - self.bass_energy) * exp_alpha(bass_rate, dt);

        self.bass_beat_cooldown = (self.bass_beat_cooldown - dt).max(0.0);
        let bass_excess = bass_inst - (self.bass_local_mean * 1.18 + 0.045);
        if bass_inst >= 0.16
            && bass_ratio >= 0.20
            && bass_excess > 0.0
            && self.bass_beat_cooldown <= 0.0
        {
            let strength = (bass_excess * 3.2).clamp(0.30, 1.0);
            self.bass_beat_impulse = self.bass_beat_impulse.max(strength);
            self.bass_beat_cooldown = 0.16;
            self.beat_activity = (self.beat_activity + 0.45).min(1.5);
        }
        decay_to_zero(&mut self.bass_beat_impulse, 8.5, dt);
        decay_to_zero(&mut self.beat_activity, 0.55, dt);
        let bass_mean_rate = if bass_inst > self.bass_local_mean {
            2.4
        } else {
            1.8
        };
        self.bass_local_mean += (bass_inst - self.bass_local_mean) * exp_alpha(bass_mean_rate, dt);

        // 3. Mid energy + melodic smoothness
        let mid_rate = if mid_inst > self.mid_energy { 16.0 } else { 4.5 };
        self.mid_energy += (mid_inst - self.mid_energy) * exp_alpha(mid_rate, dt);

        self.mid_mean += (mid_inst - self.mid_mean) * exp_alpha(3.2, dt);
        let mid_dev = (mid_inst - self.mid_mean).abs();
        self.mid_var += (mid_dev - self.mid_var) * exp_alpha(4.2, dt);
        let stability = 1.0 - (self.mid_var / (self.mid_mean + 0.08)).clamp(0.0, 1.0);
        let presence = ((self.mid_mean - 0.04) / 0.22).clamp(0.0, 1.0);
        let target_smooth = (stability * presence).clamp(0.0, 1.0);
        self.mid_smoothness += (target_smooth - self.mid_smoothness) * exp_alpha(3.5, dt);

        // 4. Treble energy + crisp transient sparkle
        let treble_rate = if treble_inst > self.treble_energy {
            32.0
        } else {
            6.0
        };
        self.treble_energy += (treble_inst - self.treble_energy) * exp_alpha(treble_rate, dt);

        self.treble_cooldown = (self.treble_cooldown - dt).max(0.0);
        let sparkle_excess = treble_inst - (self.treble_local_mean * 1.25 + 0.04);
        if sparkle_excess > 0.0 && self.treble_cooldown <= 0.0 {
            let strength = (sparkle_excess * 3.0).clamp(0.28, 1.0);
            self.treble_sparkle = self.treble_sparkle.max(strength);
            self.treble_cooldown = 0.08;
        }
        decay_to_zero(&mut self.treble_sparkle, 10.0, dt);
        self.treble_local_mean += (treble_inst - self.treble_local_mean) * exp_alpha(2.5, dt);

        // 5. Speech detection: 300..3400 Hz dominance + sparse bass/beats + syllabic modulation
        self.speech_ratio_ema += (speech_ratio - self.speech_ratio_ema) * exp_alpha(6.0, dt);
        self.bass_ratio_ema += (bass_ratio - self.bass_ratio_ema) * exp_alpha(4.0, dt);

        if self.speech_env_slow < 0.01 && speech_inst > 0.02 {
            // Seed envelopes on cold-start onset so a steady tone's initial step isn't mistaken for speech modulation.
            self.speech_env_fast = speech_inst;
            self.speech_env_slow = speech_inst;
        } else {
            self.speech_env_fast += (speech_inst - self.speech_env_fast) * exp_alpha(18.0, dt);
            self.speech_env_slow += (speech_inst - self.speech_env_slow) * exp_alpha(2.0, dt);
        }
        let rel_dev = if self.speech_env_slow > 0.03 {
            (self.speech_env_fast - self.speech_env_slow).abs() / (self.speech_env_slow + 0.05)
        } else {
            0.0
        };
        self.speech_mod_ema += (rel_dev.clamp(0.0, 1.2) - self.speech_mod_ema) * exp_alpha(4.0, dt);

        let speech_evidence = self.speech_ratio_ema > 0.62
            && self.bass_ratio_ema < 0.28
            && self.beat_activity < 0.38
            && self.speech_mod_ema > 0.16
            && self.speech_env_slow > 0.05;

        let music_override = self.bass_ratio_ema > 0.36
            || self.beat_activity > 0.52
            || self.speech_ratio_ema < 0.48
            || self.speech_mod_ema < 0.08;

        if speech_evidence {
            self.speech_on_timer += dt;
            self.speech_off_timer = 0.0;
            if !self.is_speech_like && self.speech_on_timer >= SPEECH_ON_CONFIRM_SECS {
                self.is_speech_like = true;
            }
        } else if self.is_speech_like {
            if music_override {
                self.speech_off_timer += dt;
                if self.speech_off_timer >= SPEECH_OFF_MUSIC_SECS {
                    self.is_speech_like = false;
                    self.speech_on_timer = 0.0;
                    self.speech_off_timer = 0.0;
                }
            } else {
                // Within hysteresis band: decay exit timer gently so meetings stay steady.
                self.speech_off_timer = (self.speech_off_timer - dt * 0.5).max(0.0);
            }
        } else {
            let decay_mult = if music_override { 2.5 } else { 0.8 };
            self.speech_on_timer = (self.speech_on_timer - dt * decay_mult).max(0.0);
        }

        // 6. Vibe fade envelope
        let has_audible =
            rms_inst > 0.035 || bass_inst > 0.04 || mid_inst > 0.04 || treble_inst > 0.04;
        if has_audible {
            self.sound_timer += dt;
            self.silence_timer = 0.0;
            if !self.vibe_engaged && self.sound_timer >= VIBE_ACTIVATE_SECS {
                self.vibe_engaged = true;
            }
        } else {
            self.silence_timer += dt;
            self.sound_timer = (self.sound_timer - dt * 0.5).max(0.0);
            if self.vibe_engaged && self.silence_timer >= VIBE_SILENCE_HOLD_SECS {
                self.vibe_engaged = false;
                self.sound_timer = 0.0;
            }
        }
        let target_fade = if self.vibe_engaged { 1.0 } else { 0.0 };
        let fade_rate = if self.vibe_engaged { 2.4 } else { 2.2 };
        self.vibe_fade += (target_fade - self.vibe_fade) * exp_alpha(fade_rate, dt);
        if !self.vibe_engaged && self.vibe_fade < 0.002 {
            self.vibe_fade = 0.0;
        }
    }
}

/// In-place 256-point radix-2 decimation-in-time Cooley-Tukey FFT.
fn fft_radix2_256(re: &mut [f32; FFT_SIZE], im: &mut [f32; FFT_SIZE]) {
    // 1. Bit-reversal permutation.
    let mut j = 0usize;
    for i in 1..FFT_SIZE {
        let mut bit = FFT_SIZE >> 1;
        while (j & bit) != 0 {
            j ^= bit;
            bit >>= 1;
        }
        j ^= bit;
        if i < j {
            re.swap(i, j);
            im.swap(i, j);
        }
    }

    // 2. Butterfly stages (len = 2, 4, 8, 16, 32, 64, 128, 256).
    let mut len = 2usize;
    while len <= FFT_SIZE {
        let half = len >> 1;
        let angle_step = -2.0 * PI / (len as f32);
        let mut start = 0usize;
        while start < FFT_SIZE {
            for k in 0..half {
                let angle = angle_step * (k as f32);
                let wr = angle.cos();
                let wi = angle.sin();

                let even = start + k;
                let odd = even + half;

                let tr = re[odd] * wr - im[odd] * wi;
                let ti = re[odd] * wi + im[odd] * wr;

                re[odd] = re[even] - tr;
                im[odd] = im[even] - ti;
                re[even] += tr;
                im[even] += ti;
            }
            start += len;
        }
        len <<= 1;
    }
}

/// Fractional overlap of FFT bin `k` (`[(k - 0.5) * bin_hz, (k + 0.5) * bin_hz]`)
/// with frequency band `[lo_hz, hi_hz]`.
#[inline]
fn bin_overlap_weight(k: usize, bin_hz: f32, lo_hz: f32, hi_hz: f32) -> f32 {
    if k == 0 || bin_hz <= 0.0 || hi_hz <= lo_hz {
        return 0.0;
    }
    let b_lo = (k as f32 - 0.5) * bin_hz;
    let b_hi = (k as f32 + 0.5) * bin_hz;
    let overlap = b_hi.min(hi_hz) - b_lo.max(lo_hz);
    if overlap > 0.0 {
        (overlap / bin_hz).clamp(0.0, 1.0)
    } else {
        0.0
    }
}

#[inline]
fn band_weighted_power(power: &[f32; FFT_HALF], bin_hz: f32, lo_hz: f32, hi_hz: f32) -> f32 {
    if bin_hz <= 0.0 || hi_hz <= lo_hz {
        return 0.0;
    }
    let k_start = ((lo_hz / bin_hz) - 0.5).floor().max(1.0) as usize;
    let k_end = (((hi_hz / bin_hz) + 0.5).ceil() as usize).min(FFT_HALF - 1);
    if k_start > k_end {
        return 0.0;
    }
    let mut sum = 0.0f32;
    for k in k_start..=k_end {
        let w = bin_overlap_weight(k, bin_hz, lo_hz, hi_hz);
        if w > 0.0 {
            sum += power[k] * w;
        }
    }
    sum
}

#[inline]
fn band_amplitude(
    power: &[f32; FFT_HALF],
    bin_hz: f32,
    lo_hz: f32,
    hi_hz: f32,
    parseval_scale: f32,
) -> f32 {
    let p = band_weighted_power(power, bin_hz, lo_hz, hi_hz);
    (p * parseval_scale).sqrt().min(1.5)
}

#[inline]
fn amp_to_energy(amp: f32) -> f32 {
    if !amp.is_finite() || amp <= 0.001 {
        return 0.0;
    }
    let scaled = (amp / 0.58).clamp(0.0, 1.0);
    scaled.powf(0.65).clamp(0.0, 1.0)
}

#[inline]
fn sanitize_unit(v: f32) -> f32 {
    if v.is_finite() {
        v.clamp(0.0, 1.0)
    } else {
        0.0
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
fn exp_alpha(rate: f32, dt: f32) -> f32 {
    1.0 - (-rate * dt).exp()
}

#[inline]
fn decay_to_zero(val: &mut f32, rate: f32, dt: f32) {
    *val *= (-rate * dt).exp();
    if *val < 0.0005 || !val.is_finite() {
        *val = 0.0;
    }
}

fn map_fallback_snapshot(mv: MusicVibeSnapshot) -> AudioFftSnapshot {
    let smooth = sanitize_unit(mv.smooth_level);
    let peak = sanitize_unit(mv.raw_peak);
    let pulse = sanitize_unit(mv.beat_pulse);
    let fade = sanitize_unit(mv.vibe_fade);
    let sparkle = ((peak - smooth).max(0.0) * 1.4 * fade).clamp(0.0, 1.0);
    AudioFftSnapshot::sanitized(
        smooth,
        (smooth * 0.85).clamp(0.0, 1.0),
        pulse,
        (smooth * 0.75).clamp(0.0, 1.0),
        (smooth * fade * 0.65).clamp(0.0, 1.0),
        (peak * 0.55).clamp(0.0, 1.0),
        sparkle,
        false,
        fade,
        false,
    )
}

/// Bounded wait-free seqlock carrying [`AudioFftSnapshot`] without blocking UI threads.
struct AtomicAudioFftSnapshot {
    seq: AtomicUsize,
    rms_energy: AtomicU32,
    bass_energy: AtomicU32,
    bass_beat_impulse: AtomicU32,
    mid_energy: AtomicU32,
    mid_smoothness: AtomicU32,
    treble_energy: AtomicU32,
    treble_sparkle: AtomicU32,
    vibe_fade: AtomicU32,
    flags: AtomicU32,
}

impl AtomicAudioFftSnapshot {
    const FLAG_SPEECH: u32 = 1 << 0;
    const FLAG_LOOPBACK: u32 = 1 << 1;

    const fn new() -> Self {
        Self {
            seq: AtomicUsize::new(0),
            rms_energy: AtomicU32::new(0),
            bass_energy: AtomicU32::new(0),
            bass_beat_impulse: AtomicU32::new(0),
            mid_energy: AtomicU32::new(0),
            mid_smoothness: AtomicU32::new(0),
            treble_energy: AtomicU32::new(0),
            treble_sparkle: AtomicU32::new(0),
            vibe_fade: AtomicU32::new(0),
            flags: AtomicU32::new(0),
        }
    }

    fn store(&self, snap: AudioFftSnapshot) {
        let mut flags = 0u32;
        if snap.is_speech_like {
            flags |= Self::FLAG_SPEECH;
        }
        if snap.using_loopback {
            flags |= Self::FLAG_LOOPBACK;
        }

        let s = self.seq.load(Ordering::Relaxed);
        self.seq.store(s.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        self.rms_energy
            .store(snap.rms_energy.to_bits(), Ordering::Relaxed);
        self.bass_energy
            .store(snap.bass_energy.to_bits(), Ordering::Relaxed);
        self.bass_beat_impulse
            .store(snap.bass_beat_impulse.to_bits(), Ordering::Relaxed);
        self.mid_energy
            .store(snap.mid_energy.to_bits(), Ordering::Relaxed);
        self.mid_smoothness
            .store(snap.mid_smoothness.to_bits(), Ordering::Relaxed);
        self.treble_energy
            .store(snap.treble_energy.to_bits(), Ordering::Relaxed);
        self.treble_sparkle
            .store(snap.treble_sparkle.to_bits(), Ordering::Relaxed);
        self.vibe_fade
            .store(snap.vibe_fade.to_bits(), Ordering::Relaxed);
        self.flags.store(flags, Ordering::Relaxed);
        self.seq.store(s.wrapping_add(2), Ordering::Release);
    }

    fn load(&self) -> AudioFftSnapshot {
        let mut last = AudioFftSnapshot::default();
        for _ in 0..4 {
            let s1 = self.seq.load(Ordering::Acquire);
            let rms_energy = f32::from_bits(self.rms_energy.load(Ordering::Relaxed));
            let bass_energy = f32::from_bits(self.bass_energy.load(Ordering::Relaxed));
            let bass_beat_impulse = f32::from_bits(self.bass_beat_impulse.load(Ordering::Relaxed));
            let mid_energy = f32::from_bits(self.mid_energy.load(Ordering::Relaxed));
            let mid_smoothness = f32::from_bits(self.mid_smoothness.load(Ordering::Relaxed));
            let treble_energy = f32::from_bits(self.treble_energy.load(Ordering::Relaxed));
            let treble_sparkle = f32::from_bits(self.treble_sparkle.load(Ordering::Relaxed));
            let vibe_fade = f32::from_bits(self.vibe_fade.load(Ordering::Relaxed));
            let flags = self.flags.load(Ordering::Relaxed);
            fence(Ordering::Acquire);
            let s2 = self.seq.load(Ordering::Relaxed);
            last = AudioFftSnapshot::sanitized(
                rms_energy,
                bass_energy,
                bass_beat_impulse,
                mid_energy,
                mid_smoothness,
                treble_energy,
                treble_sparkle,
                (flags & Self::FLAG_SPEECH) != 0,
                vibe_fade,
                (flags & Self::FLAG_LOOPBACK) != 0,
            );
            if (s1 & 1) == 0 && s1 == s2 {
                return last;
            }
        }
        last
    }
}

struct WakeState {
    enabled: bool,
    stop: bool,
}

/// Non-blocking background WASAPI loopback FFT watcher with automatic fallback to
/// [`MusicOutputWatcher`] (`IAudioMeterInformation`).
pub struct AudioFftWatcher {
    shared: Arc<AtomicAudioFftSnapshot>,
    using_loopback: Arc<AtomicBool>,
    enabled_flag: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    wake: Arc<(Mutex<WakeState>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl Default for AudioFftWatcher {
    fn default() -> Self {
        Self::new()
    }
}

impl AudioFftWatcher {
    /// Start the background WASAPI loopback FFT watcher immediately.
    pub fn new() -> Self {
        let shared = Arc::new(AtomicAudioFftSnapshot::new());
        let using_loopback = Arc::new(AtomicBool::new(false));
        let enabled_flag = Arc::new(AtomicBool::new(true));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let wake = Arc::new((
            Mutex::new(WakeState {
                enabled: true,
                stop: false,
            }),
            Condvar::new(),
        ));

        let shared_bg = Arc::clone(&shared);
        let loopback_bg = Arc::clone(&using_loopback);
        let stop_bg = Arc::clone(&stop_flag);
        let wake_bg = Arc::clone(&wake);
        let worker = thread::Builder::new()
            .name("cat-sense-audio-fft".to_string())
            .spawn(move || worker_loop(shared_bg, loopback_bg, stop_bg, wake_bg))
            .ok();

        Self {
            shared,
            using_loopback,
            enabled_flag,
            stop_flag,
            wake,
            worker,
        }
    }

    /// Wait-free, non-blocking read of the latest band-split audio snapshot.
    pub fn snapshot(&self) -> AudioFftSnapshot {
        self.shared.load()
    }

    /// Returns `true` if the watcher is currently capturing via WASAPI Loopback FFT
    /// (`false` when running on the `MusicOutputWatcher` peak-meter fallback or paused).
    pub fn is_using_loopback(&self) -> bool {
        self.using_loopback.load(Ordering::Acquire)
    }

    /// Enable or pause background capture. Pausing releases COM endpoints and parks the thread.
    pub fn set_enabled(&self, enabled: bool) {
        self.enabled_flag.store(enabled, Ordering::Release);
        let (lock, cvar) = &*self.wake;
        let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        guard.enabled = enabled;
        cvar.notify_all();
    }

    /// Returns whether the watcher is currently enabled.
    pub fn is_enabled(&self) -> bool {
        self.enabled_flag.load(Ordering::Acquire)
    }
}

impl Drop for AudioFftWatcher {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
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

fn worker_loop(
    shared: Arc<AtomicAudioFftSnapshot>,
    using_loopback: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    wake: Arc<(Mutex<WakeState>, Condvar)>,
) {
    // Declare ComGuard BEFORE LoopbackSession so Rust drops all COM objects strictly
    // prior to calling CoUninitialize().
    #[cfg(windows)]
    let _com_guard = com::ComGuard::init_mta();
    #[cfg(windows)]
    let mut session = com::LoopbackSession::default();
    #[cfg(windows)]
    let mut analyzer = FftAnalyzer::new();
    #[cfg(windows)]
    let mut mono_buf: Vec<f32> = Vec::with_capacity(2048);
    #[cfg(windows)]
    let mut last_device_check: Option<Instant> = None;
    #[cfg(windows)]
    let mut last_retry: Option<Instant> = None;

    let mut fallback: Option<MusicOutputWatcher> = None;
    let mut last_tick = Instant::now();
    let mut was_enabled = false;
    let (lock, cvar) = &*wake;

    loop {
        let enabled = {
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            while !guard.stop && !guard.enabled && !was_enabled {
                guard = cvar.wait(guard).unwrap_or_else(|e| e.into_inner());
                last_tick = Instant::now();
            }
            if guard.stop || stop_flag.load(Ordering::Acquire) {
                break;
            }
            guard.enabled
        };

        let now = Instant::now();
        let dt = now
            .duration_since(last_tick)
            .as_secs_f32()
            .clamp(0.0, MAX_DT_SECS);
        last_tick = now;

        if !enabled {
            if was_enabled {
                #[cfg(windows)]
                {
                    session.release_all();
                    analyzer.reset();
                    last_device_check = None;
                    last_retry = None;
                }
                fallback = None;
                using_loopback.store(false, Ordering::Release);
                shared.store(AudioFftSnapshot::default());
                was_enabled = false;
            }
            continue;
        }

        if !was_enabled {
            was_enabled = true;
            #[cfg(windows)]
            {
                last_device_check = None;
                last_retry = None;
            }
        }

        #[cfg(windows)]
        let sleep_interval = {
            if !session.is_bound() {
                if last_retry.map_or(true, |t| now.duration_since(t) >= LOOPBACK_RETRY_INTERVAL) {
                    last_retry = Some(now);
                    last_device_check = Some(now);
                    if session.try_bind() {
                        analyzer.reset();
                        fallback = None;
                        using_loopback.store(true, Ordering::Release);
                    }
                }
            } else if last_device_check
                .map_or(true, |t| now.duration_since(t) >= DEVICE_CHECK_INTERVAL)
            {
                last_device_check = Some(now);
                if session.has_default_device_changed() {
                    session.release_all();
                    analyzer.reset();
                    last_retry = Some(now);
                    if session.try_bind() {
                        fallback = None;
                        using_loopback.store(true, Ordering::Release);
                    } else {
                        using_loopback.store(false, Ordering::Release);
                    }
                }
            }

            if session.is_bound() {
                match session.drain_packets(&mut analyzer, &mut mono_buf) {
                    Ok(drained_any) => {
                        let snap = if drained_any {
                            analyzer.snapshot()
                        } else {
                            analyzer.push_silent(dt)
                        };
                        using_loopback.store(true, Ordering::Release);
                        shared.store(snap);
                        LOOPBACK_POLL_INTERVAL
                    }
                    Err(hr) => {
                        session.release_all();
                        analyzer.reset();
                        // Immediately attempt seamless rebind once on device invalidation.
                        if hr == AUDCLNT_E_DEVICE_INVALIDATED && session.try_bind() {
                            last_device_check = Some(now);
                            last_retry = Some(now);
                            using_loopback.store(true, Ordering::Release);
                            shared.store(analyzer.snapshot());
                            LOOPBACK_POLL_INTERVAL
                        } else {
                            last_retry = Some(now);
                            using_loopback.store(false, Ordering::Release);
                            let fb = fallback.get_or_insert_with(|| MusicOutputWatcher::new(true));
                            shared.store(map_fallback_snapshot(fb.snapshot()));
                            FALLBACK_POLL_INTERVAL
                        }
                    }
                }
            } else {
                using_loopback.store(false, Ordering::Release);
                let fb = fallback.get_or_insert_with(|| MusicOutputWatcher::new(true));
                shared.store(map_fallback_snapshot(fb.snapshot()));
                FALLBACK_POLL_INTERVAL
            }
        };

        #[cfg(not(windows))]
        let sleep_interval = {
            let _ = dt;
            using_loopback.store(false, Ordering::Release);
            let fb = fallback.get_or_insert_with(|| MusicOutputWatcher::new(true));
            shared.store(map_fallback_snapshot(fb.snapshot()));
            FALLBACK_POLL_INTERVAL
        };

        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.stop && guard.enabled {
            let _ = cvar.wait_timeout(guard, sleep_interval);
        }
    }

    drop(fallback);
    using_loopback.store(false, Ordering::Release);
    shared.store(AudioFftSnapshot::default());
}

/// Windows `WAVEFORMATEX` (1-byte packed per `mmreg.h` `<pshpack1.h>`, exact size 18 bytes).
#[cfg(any(windows, test))]
#[repr(C, packed)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct WaveFormatEx {
    w_format_tag: u16,
    n_channels: u16,
    n_samples_per_sec: u32,
    n_avg_bytes_per_sec: u32,
    n_block_align: u16,
    w_bits_per_sample: u16,
    cb_size: u16,
}

/// Windows `WAVEFORMATEXTENSIBLE` (1-byte packed per `ksmedia.h`, exact size 40 bytes).
#[cfg(any(windows, test))]
#[repr(C, packed)]
#[derive(Clone, Copy)]
#[allow(dead_code)]
struct WaveFormatExtensible {
    format: WaveFormatEx,
    w_valid_bits_per_sample: u16,
    dw_channel_mask: u32,
    sub_format: Guid,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum SampleFormat {
    F32,
    I16,
    I24,
    I32,
}

#[cfg(any(windows, test))]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct MixFormatInfo {
    sample_rate: u32,
    channels: usize,
    sample_format: SampleFormat,
}

#[cfg(any(windows, test))]
const WAVE_FORMAT_PCM: u16 = 0x0001;
#[cfg(any(windows, test))]
const WAVE_FORMAT_IEEE_FLOAT: u16 = 0x0003;
#[cfg(any(windows, test))]
const WAVE_FORMAT_EXTENSIBLE: u16 = 0xFFFE;

/// Decode a `WAVEFORMATEX` / `WAVEFORMATEXTENSIBLE` pointer returned by `IAudioClient::GetMixFormat`.
///
/// # Safety
/// `ptr` must point to a valid `WAVEFORMATEX` allocation whose trailing `cbSize` bytes are readable.
#[cfg(any(windows, test))]
unsafe fn parse_mix_format(ptr: *const WaveFormatEx) -> Option<MixFormatInfo> {
    if ptr.is_null() {
        return None;
    }
    let wf = core::ptr::read_unaligned(ptr);
    let tag = wf.w_format_tag;
    let channels = wf.n_channels as usize;
    let sample_rate = wf.n_samples_per_sec;
    let bits = wf.w_bits_per_sample;
    let cb_size = wf.cb_size;

    if channels == 0 || channels > 32 || sample_rate < 8000 || sample_rate > 384_000 {
        return None;
    }

    let sample_format = match tag {
        WAVE_FORMAT_IEEE_FLOAT if bits == 32 => SampleFormat::F32,
        WAVE_FORMAT_PCM => match bits {
            16 => SampleFormat::I16,
            24 => SampleFormat::I24,
            32 => SampleFormat::I32,
            _ => return None,
        },
        WAVE_FORMAT_EXTENSIBLE if cb_size >= 22 => {
            let ext = core::ptr::read_unaligned(ptr.cast::<WaveFormatExtensible>());
            let sub = core::ptr::addr_of!(ext.sub_format).read_unaligned();
            if sub == KSDATAFORMAT_SUBTYPE_IEEE_FLOAT && bits == 32 {
                SampleFormat::F32
            } else if sub == KSDATAFORMAT_SUBTYPE_PCM {
                match bits {
                    16 => SampleFormat::I16,
                    24 => SampleFormat::I24,
                    32 => SampleFormat::I32,
                    _ => return None,
                }
            } else {
                return None;
            }
        }
        _ => return None,
    };

    Some(MixFormatInfo {
        sample_rate,
        channels,
        sample_format,
    })
}

/// Downmix raw interleaved capture bytes into mono `f32` samples and return the peak amplitude.
#[cfg(any(windows, test))]
fn mix_bytes_to_mono(
    raw_bytes: &[u8],
    frames: usize,
    fmt: MixFormatInfo,
    out_mono: &mut Vec<f32>,
) -> f32 {
    out_mono.clear();
    if frames == 0 || fmt.channels == 0 {
        return 0.0;
    }
    let bytes_per_sample = match fmt.sample_format {
        SampleFormat::I16 => 2usize,
        SampleFormat::I24 => 3usize,
        SampleFormat::F32 | SampleFormat::I32 => 4usize,
    };
    let Some(frame_bytes) = bytes_per_sample.checked_mul(fmt.channels) else {
        return 0.0;
    };
    let Some(total_bytes) = frame_bytes.checked_mul(frames) else {
        return 0.0;
    };
    if raw_bytes.len() < total_bytes {
        return 0.0;
    }

    out_mono.reserve(frames);
    let inv_ch = 1.0 / (fmt.channels as f32);
    let mut peak = 0.0f32;

    for frame_idx in 0..frames {
        let base = frame_idx * frame_bytes;
        let mut sum = 0.0f32;
        for ch in 0..fmt.channels {
            let off = base + ch * bytes_per_sample;
            let s = match fmt.sample_format {
                SampleFormat::F32 => {
                    let v = f32::from_le_bytes([
                        raw_bytes[off],
                        raw_bytes[off + 1],
                        raw_bytes[off + 2],
                        raw_bytes[off + 3],
                    ]);
                    if v.is_finite() {
                        v.clamp(-1.0, 1.0)
                    } else {
                        0.0
                    }
                }
                SampleFormat::I16 => {
                    let v = i16::from_le_bytes([raw_bytes[off], raw_bytes[off + 1]]);
                    (v as f32) / 32_768.0
                }
                SampleFormat::I24 => {
                    let b0 = raw_bytes[off] as i32;
                    let b1 = raw_bytes[off + 1] as i32;
                    let b2 = raw_bytes[off + 2] as i32;
                    let signed = ((b2 << 24) | (b1 << 16) | (b0 << 8)) >> 8;
                    (signed as f32) / 8_388_608.0
                }
                SampleFormat::I32 => {
                    let v = i32::from_le_bytes([
                        raw_bytes[off],
                        raw_bytes[off + 1],
                        raw_bytes[off + 2],
                        raw_bytes[off + 3],
                    ]);
                    (v as f32) / 2_147_483_648.0
                }
            };
            sum += s;
        }
        let mono = (sum * inv_ch).clamp(-1.0, 1.0);
        let a = mono.abs();
        if a > peak {
            peak = a;
        }
        out_mono.push(mono);
    }

    peak
}

#[cfg(any(windows, test))]
fn eq_utf16_ignore_ascii_case(a: &[u16], b: &[u16]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    a.iter().zip(b.iter()).all(|(&x, &y)| {
        let lx = if x <= 0x7F {
            (x as u8).to_ascii_lowercase() as u16
        } else {
            x
        };
        let ly = if y <= 0x7F {
            (y as u8).to_ascii_lowercase() as u16
        } else {
            y
        };
        lx == ly
    })
}

#[cfg(windows)]
mod com {
    use super::*;
    use core::ffi::c_void;
    use core::ptr::{self, NonNull};

    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_ALL: u32 = 23;
    const E_RENDER: i32 = 0;
    const E_CONSOLE: i32 = 0;
    const S_OK: i32 = 0;
    const S_FALSE: i32 = 1;
    const AUDCLNT_SHAREMODE_SHARED: i32 = 0;
    const AUDCLNT_STREAMFLAGS_LOOPBACK: u32 = 0x0002_0000;
    const AUDCLNT_BUFFERFLAGS_SILENT: u32 = 0x0000_0002;
    const AUDCLNT_S_BUFFER_EMPTY: i32 = 0x0889_0001_u32 as i32;
    const BUFFER_DURATION_100NS: i64 = 500_000; // 50 ms shared loopback buffer
    const MAX_DEVICE_ID_LEN: usize = 4096;
    const MAX_PACKETS_PER_DRAIN: usize = 32;

    #[link(name = "ole32")]
    extern "system" {
        fn CoInitializeEx(pv_reserved: *mut c_void, dw_co_init: u32) -> i32;
        fn CoUninitialize();
        fn CoCreateInstance(
            rclsid: *const Guid,
            p_unk_outer: *mut c_void,
            dw_cls_context: u32,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32;
        fn CoTaskMemFree(pv: *mut c_void);
    }

    /// Calls `CoUninitialize` on drop iff `CoInitializeEx` returned `S_OK` or `S_FALSE`.
    pub(super) struct ComGuard {
        should_uninit: bool,
    }

    impl ComGuard {
        pub(super) fn init_mta() -> Self {
            let hr = unsafe { CoInitializeEx(ptr::null_mut(), COINIT_MULTITHREADED) };
            Self {
                should_uninit: hr == S_OK || hr == S_FALSE,
            }
        }
    }

    impl Drop for ComGuard {
        fn drop(&mut self) {
            if self.should_uninit {
                unsafe {
                    CoUninitialize();
                }
            }
        }
    }

    /// RAII guard for COM task-allocated buffers freed via `CoTaskMemFree`.
    struct CoTaskMemGuard<T> {
        ptr: *mut T,
    }

    impl<T> CoTaskMemGuard<T> {
        fn new(ptr: *mut T) -> Option<Self> {
            if ptr.is_null() {
                None
            } else {
                Some(Self { ptr })
            }
        }

        #[inline]
        fn as_ptr(&self) -> *const T {
            self.ptr as *const T
        }
    }

    impl<T> Drop for CoTaskMemGuard<T> {
        fn drop(&mut self) {
            if !self.ptr.is_null() {
                unsafe {
                    CoTaskMemFree(self.ptr.cast::<c_void>());
                }
            }
        }
    }

    /// Base `IUnknown` vtable slots (0..=2).
    #[repr(C)]
    #[allow(dead_code)]
    struct IUnknownVTable {
        query_interface: unsafe extern "system" fn(
            this: *mut c_void,
            riid: *const Guid,
            ppv_object: *mut *mut c_void,
        ) -> i32,
        add_ref: unsafe extern "system" fn(this: *mut c_void) -> u32,
        release: unsafe extern "system" fn(this: *mut c_void) -> u32,
    }

    /// `IMMDeviceEnumerator` vtable slots (0..=4):
    /// slot 3 `EnumAudioEndpoints`, slot 4 `GetDefaultAudioEndpoint`.
    #[repr(C)]
    #[allow(dead_code)]
    struct IMMDeviceEnumeratorVTable {
        base: IUnknownVTable,
        enum_audio_endpoints: unsafe extern "system" fn(
            this: *mut c_void,
            data_flow: i32,
            dw_state_mask: u32,
            pp_devices: *mut *mut c_void,
        ) -> i32,
        get_default_audio_endpoint: unsafe extern "system" fn(
            this: *mut c_void,
            data_flow: i32,
            role: i32,
            pp_endpoint: *mut *mut ComObject<IMMDeviceVTable>,
        ) -> i32,
    }

    /// `IMMDevice` vtable slots (0..=5):
    /// slot 3 `Activate`, slot 4 `OpenPropertyStore`, slot 5 `GetId`.
    #[repr(C)]
    #[allow(dead_code)]
    struct IMMDeviceVTable {
        base: IUnknownVTable,
        activate: unsafe extern "system" fn(
            this: *mut c_void,
            iid: *const Guid,
            dw_cls_ctx: u32,
            p_activation_params: *mut c_void,
            pp_interface: *mut *mut c_void,
        ) -> i32,
        open_property_store: unsafe extern "system" fn(
            this: *mut c_void,
            stgm_access: u32,
            pp_properties: *mut *mut c_void,
        ) -> i32,
        get_id: unsafe extern "system" fn(this: *mut c_void, ppstr_id: *mut *mut u16) -> i32,
    }

    /// `IAudioClient` vtable slots (0..=14) per Windows SDK `audioclient.h`:
    /// - 0..=2: `IUnknown`
    /// - 3: `Initialize`
    /// - 4: `GetBufferSize`
    /// - 5: `GetStreamLatency`
    /// - 6: `GetCurrentPadding`
    /// - 7: `IsFormatSupported`
    /// - 8: `GetMixFormat`
    /// - 9: `GetDevicePeriod`
    /// - 10: `Start`
    /// - 11: `Stop`
    /// - 12: `Reset`
    /// - 13: `SetEventHandle`
    /// - 14: `GetService`
    #[repr(C)]
    #[allow(dead_code)]
    struct IAudioClientVTable {
        base: IUnknownVTable,
        initialize: unsafe extern "system" fn(
            this: *mut c_void,
            share_mode: i32,
            stream_flags: u32,
            hns_buffer_duration: i64,
            hns_periodicity: i64,
            p_format: *const WaveFormatEx,
            audio_session_guid: *const Guid,
        ) -> i32,
        get_buffer_size:
            unsafe extern "system" fn(this: *mut c_void, p_num_buffer_frames: *mut u32) -> i32,
        get_stream_latency:
            unsafe extern "system" fn(this: *mut c_void, phns_latency: *mut i64) -> i32,
        get_current_padding:
            unsafe extern "system" fn(this: *mut c_void, p_num_padding_frames: *mut u32) -> i32,
        is_format_supported: unsafe extern "system" fn(
            this: *mut c_void,
            share_mode: i32,
            p_format: *const WaveFormatEx,
            pp_closest_match: *mut *mut WaveFormatEx,
        ) -> i32,
        get_mix_format: unsafe extern "system" fn(
            this: *mut c_void,
            pp_device_format: *mut *mut WaveFormatEx,
        ) -> i32,
        get_device_period: unsafe extern "system" fn(
            this: *mut c_void,
            phns_default_device_period: *mut i64,
            phns_minimum_device_period: *mut i64,
        ) -> i32,
        start: unsafe extern "system" fn(this: *mut c_void) -> i32,
        stop: unsafe extern "system" fn(this: *mut c_void) -> i32,
        reset: unsafe extern "system" fn(this: *mut c_void) -> i32,
        set_event_handle:
            unsafe extern "system" fn(this: *mut c_void, event_handle: *mut c_void) -> i32,
        get_service: unsafe extern "system" fn(
            this: *mut c_void,
            riid: *const Guid,
            ppv: *mut *mut c_void,
        ) -> i32,
    }

    /// `IAudioCaptureClient` vtable slots (0..=5) per Windows SDK `audioclient.h`:
    /// - 0..=2: `IUnknown`
    /// - 3: `GetBuffer`
    /// - 4: `ReleaseBuffer`
    /// - 5: `GetNextPacketSize`
    #[repr(C)]
    #[allow(dead_code)]
    struct IAudioCaptureClientVTable {
        base: IUnknownVTable,
        get_buffer: unsafe extern "system" fn(
            this: *mut c_void,
            pp_data: *mut *mut u8,
            p_num_frames_to_read: *mut u32,
            pdw_flags: *mut u32,
            pu64_device_position: *mut u64,
            pu64_qpc_position: *mut u64,
        ) -> i32,
        release_buffer:
            unsafe extern "system" fn(this: *mut c_void, num_frames_read: u32) -> i32,
        get_next_packet_size: unsafe extern "system" fn(
            this: *mut c_void,
            p_num_frames_in_next_packet: *mut u32,
        ) -> i32,
    }

    trait HasIUnknownVTable {
        fn unknown(&self) -> &IUnknownVTable;
    }

    impl HasIUnknownVTable for IMMDeviceEnumeratorVTable {
        fn unknown(&self) -> &IUnknownVTable {
            &self.base
        }
    }

    impl HasIUnknownVTable for IMMDeviceVTable {
        fn unknown(&self) -> &IUnknownVTable {
            &self.base
        }
    }

    impl HasIUnknownVTable for IAudioClientVTable {
        fn unknown(&self) -> &IUnknownVTable {
            &self.base
        }
    }

    impl HasIUnknownVTable for IAudioCaptureClientVTable {
        fn unknown(&self) -> &IUnknownVTable {
            &self.base
        }
    }

    #[repr(C)]
    struct ComObject<V> {
        vtable: *const V,
    }

    struct ComPtr<V: HasIUnknownVTable> {
        ptr: NonNull<ComObject<V>>,
    }

    impl<V: HasIUnknownVTable> ComPtr<V> {
        unsafe fn from_raw(raw: *mut ComObject<V>) -> Option<Self> {
            NonNull::new(raw).map(|ptr| Self { ptr })
        }

        #[inline]
        fn as_void(&self) -> *mut c_void {
            self.ptr.as_ptr().cast::<c_void>()
        }

        #[inline]
        unsafe fn vtable(&self) -> &V {
            &*self.ptr.as_ref().vtable
        }
    }

    impl<V: HasIUnknownVTable> Drop for ComPtr<V> {
        fn drop(&mut self) {
            unsafe {
                let release = self.vtable().unknown().release;
                let _ = release(self.as_void());
            }
        }
    }

    /// Holds bound WASAPI loopback COM interfaces in strict child-first drop order:
    /// `capture_client` -> `audio_client` -> `device` -> `enumerator`.
    #[derive(Default)]
    pub(super) struct LoopbackSession {
        capture_client: Option<ComPtr<IAudioCaptureClientVTable>>,
        audio_client: Option<ComPtr<IAudioClientVTable>>,
        device: Option<ComPtr<IMMDeviceVTable>>,
        enumerator: Option<ComPtr<IMMDeviceEnumeratorVTable>>,
        bound_device_id: Option<Vec<u16>>,
        mix_format: Option<MixFormatInfo>,
        started: bool,
    }

    impl Drop for LoopbackSession {
        fn drop(&mut self) {
            self.release_all();
        }
    }

    impl LoopbackSession {
        #[inline]
        pub(super) fn is_bound(&self) -> bool {
            self.capture_client.is_some() && self.mix_format.is_some()
        }

        pub(super) fn release_all(&mut self) {
            if self.started {
                if let Some(ref client) = self.audio_client {
                    unsafe {
                        let stop = client.vtable().stop;
                        let _ = stop(client.as_void());
                    }
                }
                self.started = false;
            }
            self.mix_format = None;
            self.bound_device_id = None;
            self.capture_client = None;
            self.audio_client = None;
            self.device = None;
            self.enumerator = None;
        }

        pub(super) fn try_bind(&mut self) -> bool {
            self.release_all();

            let mut enum_raw: *mut c_void = ptr::null_mut();
            let hr = unsafe {
                CoCreateInstance(
                    &CLSID_MMDEVICE_ENUMERATOR,
                    ptr::null_mut(),
                    CLSCTX_ALL,
                    &IID_IMMDEVICE_ENUMERATOR,
                    &mut enum_raw,
                )
            };
            if hr != S_OK {
                return false;
            }
            let Some(enumerator) = (unsafe {
                ComPtr::<IMMDeviceEnumeratorVTable>::from_raw(
                    enum_raw.cast::<ComObject<IMMDeviceEnumeratorVTable>>(),
                )
            }) else {
                return false;
            };

            let Some(device) = get_default_render_device(&enumerator) else {
                return false;
            };
            let device_id = get_device_id(&device);

            let mut client_raw: *mut c_void = ptr::null_mut();
            let hr = unsafe {
                let activate = device.vtable().activate;
                activate(
                    device.as_void(),
                    &IID_IAUDIO_CLIENT,
                    CLSCTX_ALL,
                    ptr::null_mut(),
                    &mut client_raw,
                )
            };
            if hr != S_OK {
                return false;
            }
            let Some(audio_client) = (unsafe {
                ComPtr::<IAudioClientVTable>::from_raw(
                    client_raw.cast::<ComObject<IAudioClientVTable>>(),
                )
            }) else {
                return false;
            };

            let mut mix_fmt_raw: *mut WaveFormatEx = ptr::null_mut();
            let hr = unsafe {
                let get_mix = audio_client.vtable().get_mix_format;
                get_mix(audio_client.as_void(), &mut mix_fmt_raw)
            };
            if hr != S_OK {
                return false;
            }
            let Some(mix_fmt_guard) = CoTaskMemGuard::new(mix_fmt_raw) else {
                return false;
            };
            let Some(fmt_info) = (unsafe { parse_mix_format(mix_fmt_guard.as_ptr()) }) else {
                return false;
            };

            let hr = unsafe {
                let init = audio_client.vtable().initialize;
                init(
                    audio_client.as_void(),
                    AUDCLNT_SHAREMODE_SHARED,
                    AUDCLNT_STREAMFLAGS_LOOPBACK,
                    BUFFER_DURATION_100NS,
                    0,
                    mix_fmt_guard.as_ptr(),
                    ptr::null(),
                )
            };
            drop(mix_fmt_guard);
            if hr < 0 {
                return false;
            }

            let mut capture_raw: *mut c_void = ptr::null_mut();
            let hr = unsafe {
                let get_service = audio_client.vtable().get_service;
                get_service(
                    audio_client.as_void(),
                    &IID_IAUDIO_CAPTURE_CLIENT,
                    &mut capture_raw,
                )
            };
            if hr != S_OK {
                return false;
            }
            let Some(capture_client) = (unsafe {
                ComPtr::<IAudioCaptureClientVTable>::from_raw(
                    capture_raw.cast::<ComObject<IAudioCaptureClientVTable>>(),
                )
            }) else {
                return false;
            };

            let hr = unsafe {
                let start = audio_client.vtable().start;
                start(audio_client.as_void())
            };
            if hr < 0 {
                return false;
            }

            self.bound_device_id = device_id;
            self.mix_format = Some(fmt_info);
            self.enumerator = Some(enumerator);
            self.device = Some(device);
            self.audio_client = Some(audio_client);
            self.capture_client = Some(capture_client);
            self.started = true;
            true
        }

        pub(super) fn has_default_device_changed(&self) -> bool {
            let Some(ref enumerator) = self.enumerator else {
                return true;
            };
            let Some(cur_dev) = get_default_render_device(enumerator) else {
                return true;
            };
            let Some(cur_id) = get_device_id(&cur_dev) else {
                return false;
            };
            match &self.bound_device_id {
                Some(bound_id) => !eq_utf16_ignore_ascii_case(bound_id, &cur_id),
                None => true,
            }
        }

        /// Drain available loopback capture packets into `analyzer`.
        /// Returns `Ok(true)` if at least one packet was processed, `Ok(false)` if idle.
        pub(super) fn drain_packets(
            &self,
            analyzer: &mut FftAnalyzer,
            mono_buf: &mut Vec<f32>,
        ) -> Result<bool, i32> {
            let (Some(ref capture), Some(fmt)) = (&self.capture_client, self.mix_format) else {
                return Ok(false);
            };

            let mut drained_any = false;
            for _ in 0..MAX_PACKETS_PER_DRAIN {
                let mut next_frames: u32 = 0;
                let hr = unsafe {
                    let get_next = capture.vtable().get_next_packet_size;
                    get_next(capture.as_void(), &mut next_frames)
                };
                if hr < 0 {
                    return Err(hr);
                }
                if next_frames == 0 {
                    break;
                }

                let mut data_ptr: *mut u8 = ptr::null_mut();
                let mut frames_read: u32 = 0;
                let mut flags: u32 = 0;
                let mut dev_pos: u64 = 0;
                let mut qpc_pos: u64 = 0;

                let hr = unsafe {
                    let get_buf = capture.vtable().get_buffer;
                    get_buf(
                        capture.as_void(),
                        &mut data_ptr,
                        &mut frames_read,
                        &mut flags,
                        &mut dev_pos,
                        &mut qpc_pos,
                    )
                };
                if hr == AUDCLNT_S_BUFFER_EMPTY {
                    break;
                }
                if hr < 0 {
                    return Err(hr);
                }

                let is_silent = (flags & AUDCLNT_BUFFERFLAGS_SILENT) != 0 || data_ptr.is_null();
                let peak = if !is_silent && frames_read > 0 {
                    let bytes_per_sample = match fmt.sample_format {
                        SampleFormat::I16 => 2usize,
                        SampleFormat::I24 => 3usize,
                        SampleFormat::F32 | SampleFormat::I32 => 4usize,
                    };
                    let total_bytes = (frames_read as usize)
                        .checked_mul(fmt.channels)
                        .and_then(|n| n.checked_mul(bytes_per_sample))
                        .unwrap_or(0);
                    if total_bytes > 0 {
                        let raw_slice = unsafe { core::slice::from_raw_parts(data_ptr, total_bytes) };
                        mix_bytes_to_mono(raw_slice, frames_read as usize, fmt, mono_buf)
                    } else {
                        0.0
                    }
                } else {
                    0.0
                };

                // Always release the WASAPI buffer immediately after copying.
                let rel_hr = unsafe {
                    let release_buf = capture.vtable().release_buffer;
                    release_buf(capture.as_void(), frames_read)
                };
                if rel_hr < 0 {
                    return Err(rel_hr);
                }

                if frames_read == 0 {
                    break;
                }
                drained_any = true;

                let packet_dt = frames_read as f32 / fmt.sample_rate as f32;
                if is_silent || peak < SILENCE_PEAK_THRESHOLD {
                    let _ = analyzer.push_silent(packet_dt);
                } else {
                    let _ = analyzer.push_samples(mono_buf, fmt.sample_rate);
                }
            }

            Ok(drained_any)
        }
    }

    fn get_default_render_device(
        enumerator: &ComPtr<IMMDeviceEnumeratorVTable>,
    ) -> Option<ComPtr<IMMDeviceVTable>> {
        let mut dev_raw: *mut ComObject<IMMDeviceVTable> = ptr::null_mut();
        let hr = unsafe {
            let get_default = enumerator.vtable().get_default_audio_endpoint;
            get_default(enumerator.as_void(), E_RENDER, E_CONSOLE, &mut dev_raw)
        };
        if hr != S_OK {
            return None;
        }
        unsafe { ComPtr::from_raw(dev_raw) }
    }

    fn get_device_id(device: &ComPtr<IMMDeviceVTable>) -> Option<Vec<u16>> {
        let mut id_ptr: *mut u16 = ptr::null_mut();
        let hr = unsafe {
            let get_id = device.vtable().get_id;
            get_id(device.as_void(), &mut id_ptr)
        };
        if hr != S_OK || id_ptr.is_null() {
            return None;
        }

        let mut len = 0usize;
        unsafe {
            while len < MAX_DEVICE_ID_LEN && *id_ptr.add(len) != 0 {
                len += 1;
            }
            let slice = core::slice::from_raw_parts(id_ptr, len);
            let out = slice.to_vec();
            CoTaskMemFree(id_ptr.cast::<c_void>());
            Some(out)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use core::mem::size_of;

    fn sine_samples(freq_hz: f32, sample_rate: u32, amp: f32, len: usize, start_idx: usize) -> Vec<f32> {
        let mut out = Vec::with_capacity(len);
        let sr = sample_rate as f32;
        for i in 0..len {
            let t = (start_idx + i) as f32 / sr;
            out.push(amp * (TAU * freq_hz * t).sin());
        }
        out
    }

    #[test]
    fn com_guids_and_waveformat_abi_layout() {
        assert_eq!(
            IID_IAUDIO_CLIENT,
            Guid {
                data1: 0x1CB9_AD4C,
                data2: 0xDBFA,
                data3: 0x4C32,
                data4: [0xB1, 0x78, 0xC2, 0xF5, 0x68, 0xA7, 0x03, 0xB2],
            }
        );
        assert_eq!(
            IID_IAUDIO_CAPTURE_CLIENT,
            Guid {
                data1: 0xC8AD_BD64,
                data2: 0xE71E,
                data3: 0x48A0,
                data4: [0xA4, 0xDE, 0x18, 0x5C, 0x39, 0x5C, 0xD3, 0x17],
            }
        );
        assert_eq!(size_of::<WaveFormatEx>(), 18);
        assert_eq!(size_of::<WaveFormatExtensible>(), 40);

        let wf_ext = WaveFormatExtensible {
            format: WaveFormatEx {
                w_format_tag: WAVE_FORMAT_EXTENSIBLE,
                n_channels: 2,
                n_samples_per_sec: 48_000,
                n_avg_bytes_per_sec: 48_000 * 8,
                n_block_align: 8,
                w_bits_per_sample: 32,
                cb_size: 22,
            },
            w_valid_bits_per_sample: 32,
            dw_channel_mask: 3,
            sub_format: KSDATAFORMAT_SUBTYPE_IEEE_FLOAT,
        };
        let parsed = unsafe { parse_mix_format(core::ptr::addr_of!(wf_ext.format)) };
        assert_eq!(
            parsed,
            Some(MixFormatInfo {
                sample_rate: 48_000,
                channels: 2,
                sample_format: SampleFormat::F32,
            })
        );
    }

    #[test]
    fn bass_80hz_pulse_train_triggers_bass_and_beat_not_speech() {
        let mut analyzer = FftAnalyzer::new();
        let sr = 48_000u32;
        let chunk = 256usize;
        let total_samples = (sr as f32 * 2.5) as usize;

        let mut max_bass = 0.0f32;
        let mut max_beat = 0.0f32;
        let mut ever_speech = false;
        let mut idx = 0usize;

        while idx < total_samples {
            let n = chunk.min(total_samples - idx);
            let mut buf = Vec::with_capacity(n);
            for i in 0..n {
                let t = (idx + i) as f32 / sr as f32;
                let phase_in_beat = t % 0.50;
                let env = if phase_in_beat < 0.09 {
                    let attack = (phase_in_beat / 0.008).min(1.0);
                    let release = ((0.09 - phase_in_beat) / 0.015).min(1.0);
                    attack * release
                } else {
                    0.0
                };
                buf.push(0.65 * env * (TAU * 80.0 * t).sin());
            }
            let snap = analyzer.push_samples(&buf, sr);
            max_bass = max_bass.max(snap.bass_energy);
            max_beat = max_beat.max(snap.bass_beat_impulse);
            if snap.is_speech_like {
                ever_speech = true;
            }
            idx += n;
        }

        assert!(max_bass > 0.55, "expected high bass_energy, got {max_bass}");
        assert!(
            max_beat > 0.40,
            "expected strong bass_beat_impulse, got {max_beat}"
        );
        assert!(!ever_speech, "80 Hz bass pulses must never classify as speech");
    }

    #[test]
    fn steady_600hz_sine_yields_high_mid_smoothness() {
        let mut analyzer = FftAnalyzer::new();
        let sr = 48_000u32;
        let chunk = 256usize;
        let total_samples = (sr as f32 * 1.5) as usize;
        let mut snap = AudioFftSnapshot::default();

        let mut idx = 0usize;
        while idx < total_samples {
            let n = chunk.min(total_samples - idx);
            let buf = sine_samples(600.0, sr, 0.45, n, idx);
            snap = analyzer.push_samples(&buf, sr);
            idx += n;
        }

        assert!(
            snap.mid_energy > 0.55,
            "expected high mid_energy, got {}",
            snap.mid_energy
        );
        assert!(
            snap.mid_smoothness > 0.75,
            "expected high mid_smoothness for steady 600 Hz tone, got {}",
            snap.mid_smoothness
        );
        assert!(
            snap.bass_energy < 0.15,
            "600 Hz tone should not leak into bass, got {}",
            snap.bass_energy
        );
        assert!(
            !snap.is_speech_like,
            "steady unmodulated 600 Hz sine must not trigger speech detection"
        );
    }

    #[test]
    fn short_5000hz_burst_triggers_treble_sparkle() {
        let mut analyzer = FftAnalyzer::new();
        let sr = 48_000u32;

        // Establish quiet baseline first.
        let _ = analyzer.push_silent(0.30);

        // Feed a crisp 35 ms 5000 Hz transient burst.
        let burst_len = (sr as f32 * 0.035) as usize;
        let mut max_treble = 0.0f32;
        let mut max_sparkle = 0.0f32;
        let mut idx = 0usize;
        while idx < burst_len {
            let n = 256usize.min(burst_len - idx);
            let buf = sine_samples(5000.0, sr, 0.50, n, idx);
            let snap = analyzer.push_samples(&buf, sr);
            max_treble = max_treble.max(snap.treble_energy);
            max_sparkle = max_sparkle.max(snap.treble_sparkle);
            idx += n;
        }

        assert!(
            max_treble > 0.45,
            "expected high treble_energy, got {max_treble}"
        );
        assert!(
            max_sparkle > 0.50,
            "expected strong treble_sparkle on 5000 Hz burst, got {max_sparkle}"
        );
    }

    #[test]
    fn modulated_speech_band_with_pauses_detected_as_speech_like() {
        let mut analyzer = FftAnalyzer::new();
        let sr = 48_000u32;
        let chunk = 256usize;
        let total_samples = (sr as f32 * 2.8) as usize;
        let mut snap = AudioFftSnapshot::default();

        let mut idx = 0usize;
        while idx < total_samples {
            let n = chunk.min(total_samples - idx);
            let mut buf = Vec::with_capacity(n);
            for i in 0..n {
                let t = (idx + i) as f32 / sr as f32;
                // Alternating 220 ms syllabic utterance + 130 ms inter-word pause.
                let cycle = t % 0.35;
                let word_gate = if cycle < 0.22 {
                    let syllable = 0.35 + 0.65 * (0.5 + 0.5 * (TAU * 4.5 * t).sin());
                    syllable
                } else {
                    0.0
                };
                // Formants strictly inside 300..3400 Hz with zero bass drum energy.
                let formants = 0.28 * (TAU * 420.0 * t).sin()
                    + 0.20 * (TAU * 1050.0 * t).sin()
                    + 0.12 * (TAU * 2200.0 * t).sin();
                buf.push(word_gate * formants);
            }
            snap = analyzer.push_samples(&buf, sr);
            idx += n;
        }

        assert!(
            snap.is_speech_like,
            "expected modulated 300..3400 Hz speech with pauses to set is_speech_like=true (mid={}, bass={})",
            snap.mid_energy,
            snap.bass_energy
        );
    }

    #[test]
    fn all_zero_silence_skips_fft_and_decays_to_zero() {
        let mut analyzer = FftAnalyzer::new();
        let sr = 48_000u32;

        // Warm up with audible audio so energy & fft_runs are non-zero.
        let warm = sine_samples(600.0, sr, 0.50, 24_000, 0);
        for chunk in warm.chunks(256) {
            let _ = analyzer.push_samples(chunk, sr);
        }
        let runs_before = analyzer.fft_runs();
        assert!(runs_before > 0);
        assert!(analyzer.snapshot().mid_energy > 0.5);

        // Feed 4.0 seconds of exact zeros: FFT must NEVER run during silence.
        let zeros = [0.0f32; 256];
        let mut snap = AudioFftSnapshot::default();
        let silent_chunks = (sr as usize * 4) / zeros.len();
        for _ in 0..silent_chunks {
            snap = analyzer.push_samples(&zeros, sr);
        }

        assert_eq!(
            analyzer.fft_runs(),
            runs_before,
            "silence must skip FFT completely (0 FFT runs)"
        );
        assert_eq!(snap.rms_energy, 0.0);
        assert_eq!(snap.bass_energy, 0.0);
        assert_eq!(snap.bass_beat_impulse, 0.0);
        assert_eq!(snap.mid_energy, 0.0);
        assert_eq!(snap.mid_smoothness, 0.0);
        assert_eq!(snap.treble_energy, 0.0);
        assert_eq!(snap.treble_sparkle, 0.0);
        assert_eq!(snap.vibe_fade, 0.0);
        assert!(!snap.is_active);
        assert!(!snap.is_speech_like);
    }

    #[test]
    fn sample_rate_44100_and_48000_band_mapping_consistency() {
        assert!((FftAnalyzer::bin_hz(44_100) - (44_100.0 / 256.0)).abs() < 1e-5);
        assert!((FftAnalyzer::bin_hz(48_000) - (48_000.0 / 256.0)).abs() < 1e-5);

        let run_tone = |freq_hz: f32, sr: u32| -> AudioFftSnapshot {
            let mut analyzer = FftAnalyzer::new();
            let total = (sr as f32 * 0.8) as usize;
            let mut snap = AudioFftSnapshot::default();
            let mut idx = 0usize;
            while idx < total {
                let n = 256usize.min(total - idx);
                let buf = sine_samples(freq_hz, sr, 0.45, n, idx);
                snap = analyzer.push_samples(&buf, sr);
                idx += n;
            }
            snap
        };

        let bass_44 = run_tone(80.0, 44_100);
        let bass_48 = run_tone(80.0, 48_000);
        assert!(bass_44.bass_energy > 0.60 && bass_48.bass_energy > 0.60);
        assert!(
            (bass_44.bass_energy - bass_48.bass_energy).abs() < 0.08,
            "80 Hz bass mismatch: 44.1k={} vs 48k={}",
            bass_44.bass_energy,
            bass_48.bass_energy
        );

        let mid_44 = run_tone(600.0, 44_100);
        let mid_48 = run_tone(600.0, 48_000);
        assert!(mid_44.mid_energy > 0.60 && mid_48.mid_energy > 0.60);
        assert!(
            (mid_44.mid_energy - mid_48.mid_energy).abs() < 0.08,
            "600 Hz mid mismatch: 44.1k={} vs 48k={}",
            mid_44.mid_energy,
            mid_48.mid_energy
        );

        let treble_44 = run_tone(5000.0, 44_100);
        let treble_48 = run_tone(5000.0, 48_000);
        assert!(treble_44.treble_energy > 0.60 && treble_48.treble_energy > 0.60);
        assert!(
            (treble_44.treble_energy - treble_48.treble_energy).abs() < 0.08,
            "5000 Hz treble mismatch: 44.1k={} vs 48k={}",
            treble_44.treble_energy,
            treble_48.treble_energy
        );
    }

    #[test]
    fn downmix_formats_and_atomic_snapshot_roundtrip() {
        let mut mono = Vec::new();
        // Stereo 16-bit PCM: L=+16384 (+0.5), R=-16384 (-0.5) => mono=0.0; frame 2: L=R=+16384 => +0.5
        let mut pcm16 = Vec::new();
        for s in [16384i16, -16384i16, 16384i16, 16384i16] {
            pcm16.extend_from_slice(&s.to_le_bytes());
        }
        let peak = mix_bytes_to_mono(
            &pcm16,
            2,
            MixFormatInfo {
                sample_rate: 48_000,
                channels: 2,
                sample_format: SampleFormat::I16,
            },
            &mut mono,
        );
        assert_eq!(mono.len(), 2);
        assert!(mono[0].abs() < 1e-6);
        assert!((mono[1] - 0.5).abs() < 1e-4);
        assert!((peak - 0.5).abs() < 1e-4);

        let slot = AtomicAudioFftSnapshot::new();
        let expected = AudioFftSnapshot::sanitized(
            0.42, 0.61, 0.85, 0.37, 0.72, 0.29, 0.44, true, 0.91, true,
        );
        slot.store(expected);
        assert_eq!(slot.load(), expected);

        let a: Vec<u16> = "{0.0.0.00000000}.{ABCDEF-1234}".encode_utf16().collect();
        let b: Vec<u16> = "{0.0.0.00000000}.{abcdef-1234}".encode_utf16().collect();
        assert!(eq_utf16_ignore_ascii_case(&a, &b));
    }
}
