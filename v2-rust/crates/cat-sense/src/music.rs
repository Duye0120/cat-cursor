//! Zero-permission Windows Core Audio output peak watcher (Music Vibe Companion).
//!
//! - Uses a minimal hand-written COM vtable FFI over `ole32` (`CoInitializeEx`,
//!   `CoCreateInstance`, `CoTaskMemFree`, `CoUninitialize`) — zero extra crates or
//!   `windows` feature flags required.
//! - Monitors **only** the default playback endpoint (`eRender` / `eMultimedia`) peak
//!   level via `IAudioMeterInformation::GetPeakValue`. Zero microphone access, zero
//!   loopback recording, zero audio capture permissions.
//! - Automatically detects default playback device hot-switches (~1s check) and
//!   recovers from `AUDCLNT_E_DEVICE_INVALIDATED` or missing audio endpoints.
//! - All signal smoothing, beat-pulse extraction, and 2.2s activation / 2.0s fade-out
//!   hysteresis live in [`MusicVibeTracker`] (pure deterministic math, unit-tested).
//! - UI threads read [`MusicOutputWatcher::snapshot`] wait-free via a bounded atomic
//!   seqlock — never blocking on COM or worker locks.

use std::sync::atomic::{fence, AtomicBool, AtomicU32, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

#[cfg(windows)]
use core::ffi::c_void;
#[cfg(windows)]
use core::ptr::{self, NonNull};

/// Windows COM GUID representation (`#[repr(C)]`, identical ABI to `GUID` / `CLSID` / `IID`).
#[repr(C)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Guid {
    pub data1: u32,
    pub data2: u16,
    pub data3: u16,
    pub data4: [u8; 8],
}

/// `CLSID_MMDeviceEnumerator`: `BCDE0395-E52F-467C-8E3D-C4579291692E`.
pub const CLSID_MMDEVICE_ENUMERATOR: Guid = Guid {
    data1: 0xBCDE_0395,
    data2: 0xE52F,
    data3: 0x467C,
    data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
};

/// `IID_IMMDeviceEnumerator`: `A95664D2-9614-4F35-A746-DE8DB63617E6`.
pub const IID_IMMDEVICE_ENUMERATOR: Guid = Guid {
    data1: 0xA956_64D2,
    data2: 0x9614,
    data3: 0x4F35,
    data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
};

/// `IID_IAudioMeterInformation`: `C02216F6-8C67-4B5B-9D00-D008E73E0064`.
///
/// NOTE: Last byte is `0x64` (NOT `0x66`).
pub const IID_IAUDIO_METER_INFORMATION: Guid = Guid {
    data1: 0xC022_16F6,
    data2: 0x8C67,
    data3: 0x4B5B,
    data4: [0x9D, 0x00, 0xD0, 0x08, 0xE7, 0x3E, 0x00, 0x64],
};

/// `AUDCLNT_E_DEVICE_INVALIDATED` (`0x88890004`).
pub const AUDCLNT_E_DEVICE_INVALIDATED: i32 = 0x8889_0004_u32 as i32;

const SOUND_ON_THRESHOLD: f32 = 0.015;
const SILENCE_OFF_THRESHOLD: f32 = 0.012;
const ACTIVATE_AFTER_SECS: f32 = 2.2;
const DEACTIVATE_AFTER_SECS: f32 = 2.0;
const ACTIVE_FADE_THRESHOLD: f32 = 0.08;

const POLL_INTERVAL: Duration = Duration::from_millis(35);
const DEVICE_CHECK_INTERVAL: Duration = Duration::from_millis(1000);
const REBIND_RETRY_INTERVAL: Duration = Duration::from_millis(2000);
const MAX_DT_SECS: f32 = 0.25;
const TAU: f32 = core::f32::consts::TAU;

/// Wait-free snapshot of the current music output level and vibe state.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
pub struct MusicVibeSnapshot {
    /// Instantaneous sanitized output peak (`0.0..=1.0`).
    pub raw_peak: f32,
    /// Asymmetric attack/release smoothed volume envelope (`0.0..=1.0`).
    pub smooth_level: f32,
    /// Gentle elastic beat pulse combining slow groove + transient accents (`0.0..=1.0`).
    pub beat_pulse: f32,
    /// Sustained-music fade factor (`0.0..=1.0`): ramps up after `> 2.2s`, fades after `> 2.0s` silence.
    pub vibe_fade: f32,
    /// `true` when `vibe_fade > 0.08`.
    pub is_active: bool,
}

impl MusicVibeSnapshot {
    #[inline]
    fn from_fields(raw_peak: f32, smooth_level: f32, beat_pulse: f32, vibe_fade: f32) -> Self {
        let raw_peak = sanitize_unit(raw_peak);
        let smooth_level = sanitize_unit(smooth_level);
        let beat_pulse = sanitize_unit(beat_pulse);
        let vibe_fade = sanitize_unit(vibe_fade);
        Self {
            raw_peak,
            smooth_level,
            beat_pulse,
            vibe_fade,
            is_active: vibe_fade > ACTIVE_FADE_THRESHOLD,
        }
    }
}

/// Pure, deterministic music vibe envelope & hysteresis state machine.
#[derive(Debug, Clone)]
pub struct MusicVibeTracker {
    sound_timer: f32,
    silence_timer: f32,
    vibe_engaged: bool,
    vibe_fade: f32,
    smooth_level: f32,
    slow_level: f32,
    beat_env: f32,
    beat_pulse: f32,
    beat_cooldown: f32,
    beat_phase: f32,
}

impl Default for MusicVibeTracker {
    fn default() -> Self {
        Self::new()
    }
}

impl MusicVibeTracker {
    pub const fn new() -> Self {
        Self {
            sound_timer: 0.0,
            silence_timer: 0.0,
            vibe_engaged: false,
            vibe_fade: 0.0,
            smooth_level: 0.0,
            slow_level: 0.0,
            beat_env: 0.0,
            beat_pulse: 0.0,
            beat_cooldown: 0.0,
            beat_phase: 0.0,
        }
    }

    /// Advance the tracker with a new output peak reading and elapsed delta seconds.
    pub fn update(&mut self, raw_peak: f32, dt: f32) -> MusicVibeSnapshot {
        let peak = sanitize_unit(raw_peak);
        let dt = sanitize_dt(dt);

        if peak > SOUND_ON_THRESHOLD {
            self.sound_timer += dt;
            self.silence_timer = 0.0;
            if !self.vibe_engaged && self.sound_timer >= ACTIVATE_AFTER_SECS {
                self.vibe_engaged = true;
            }
        } else if peak <= SILENCE_OFF_THRESHOLD {
            self.silence_timer += dt;
            self.sound_timer = (self.sound_timer - dt * 0.5).max(0.0);
            if self.vibe_engaged && self.silence_timer >= DEACTIVATE_AFTER_SECS {
                self.vibe_engaged = false;
                self.sound_timer = 0.0;
            }
        } else {
            // Hysteresis band (0.012 < peak <= 0.015): hold state without tripping either timer.
            self.silence_timer = 0.0;
        }

        let target_fade = if self.vibe_engaged { 1.0 } else { 0.0 };
        let fade_rate = if self.vibe_engaged { 2.2 } else { 1.4 };
        self.vibe_fade += (target_fade - self.vibe_fade) * exp_alpha(fade_rate, dt);
        if !self.vibe_engaged && self.vibe_fade < 0.002 {
            self.vibe_fade = 0.0;
        }
        self.vibe_fade = sanitize_unit(self.vibe_fade);

        // Typical desktop music peaks hover around 0.10..0.45 even at moderate volume.
        let norm_peak = ((peak - 0.01) / 0.35).clamp(0.0, 1.0);
        let env_rate = if norm_peak > self.smooth_level { 10.0 } else { 3.2 };
        self.smooth_level += (norm_peak - self.smooth_level) * exp_alpha(env_rate, dt);
        if norm_peak == 0.0 && self.smooth_level < 0.0005 {
            self.smooth_level = 0.0;
        }
        self.smooth_level = sanitize_unit(self.smooth_level);

        // Slower baseline tracks song loudness so transient accents detect real beats cleanly.
        let slow_rate = if norm_peak > self.slow_level { 2.2 } else { 1.4 };
        self.slow_level += (norm_peak - self.slow_level) * exp_alpha(slow_rate, dt);
        if norm_peak == 0.0 && self.slow_level < 0.0005 {
            self.slow_level = 0.0;
        }
        self.slow_level = sanitize_unit(self.slow_level);

        // Soft beat transient impulse with >=240ms cooldown (caps at ~250 BPM, never jittery).
        self.beat_cooldown = (self.beat_cooldown - dt).max(0.0);
        let onset = norm_peak - self.slow_level;
        if self.vibe_engaged && onset > 0.07 && self.beat_cooldown <= 0.0 {
            let strength = (onset * 2.4).clamp(0.25, 1.0);
            self.beat_env = self.beat_env.max(strength);
            self.beat_cooldown = 0.24;
        }
        self.beat_env *= (-5.5 * dt).exp();
        if self.beat_env < 0.0005 {
            self.beat_env = 0.0;
        }

        // Steady gentle groove carrier so soft acoustic/ambient music still bobs smoothly.
        let groove = if self.vibe_fade > 0.0 {
            self.beat_phase += 4.8 * dt;
            if self.beat_phase >= TAU * 100.0 {
                self.beat_phase -= TAU * 100.0;
            }
            let wave = 0.5 + 0.5 * self.beat_phase.sin();
            let shaped = wave * (0.25 + 0.75 * wave);
            shaped * (0.20 + 0.35 * self.smooth_level)
        } else {
            self.beat_phase = 0.0;
            0.0
        };

        let target_pulse = (self.beat_env.max(groove) * self.vibe_fade).clamp(0.0, 1.0);
        let pulse_rate = if target_pulse > self.beat_pulse { 18.0 } else { 6.5 };
        self.beat_pulse += (target_pulse - self.beat_pulse) * exp_alpha(pulse_rate, dt);
        if target_pulse == 0.0 && self.beat_pulse < 0.0005 {
            self.beat_pulse = 0.0;
        }
        self.beat_pulse = sanitize_unit(self.beat_pulse);

        MusicVibeSnapshot::from_fields(peak, self.smooth_level, self.beat_pulse, self.vibe_fade)
    }

    /// Fade smoothly to exact zero when the watcher is disabled by the user.
    pub fn update_disabled(&mut self, dt: f32) -> MusicVibeSnapshot {
        let dt = sanitize_dt(dt);
        self.sound_timer = 0.0;
        self.silence_timer = 0.0;
        self.vibe_engaged = false;
        self.beat_cooldown = 0.0;

        self.vibe_fade *= (-2.6 * dt).exp();
        if self.vibe_fade < 0.002 {
            self.vibe_fade = 0.0;
        }
        self.smooth_level *= (-4.0 * dt).exp();
        if self.smooth_level < 0.0005 {
            self.smooth_level = 0.0;
        }
        self.slow_level *= (-3.0 * dt).exp();
        if self.slow_level < 0.0005 {
            self.slow_level = 0.0;
        }
        self.beat_env *= (-6.5 * dt).exp();
        if self.beat_env < 0.0005 {
            self.beat_env = 0.0;
        }
        self.beat_pulse *= (-6.5 * dt).exp();
        if self.beat_pulse < 0.0005 {
            self.beat_pulse = 0.0;
        }
        if self.vibe_fade == 0.0 {
            self.beat_phase = 0.0;
        }

        MusicVibeSnapshot::from_fields(0.0, self.smooth_level, self.beat_pulse, self.vibe_fade)
    }

    /// Returns `true` when all envelopes and fades have reached exact zero (safe to park worker).
    pub fn is_settled_zero(&self) -> bool {
        !self.vibe_engaged
            && self.vibe_fade == 0.0
            && self.smooth_level == 0.0
            && self.slow_level == 0.0
            && self.beat_env == 0.0
            && self.beat_pulse == 0.0
    }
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

/// Bounded wait-free seqlock holding the four `f32` snapshot fields atomically.
struct AtomicMusicSnapshot {
    seq: AtomicUsize,
    raw_peak: AtomicU32,
    smooth_level: AtomicU32,
    beat_pulse: AtomicU32,
    vibe_fade: AtomicU32,
}

impl AtomicMusicSnapshot {
    const fn new() -> Self {
        Self {
            seq: AtomicUsize::new(0),
            raw_peak: AtomicU32::new(0),
            smooth_level: AtomicU32::new(0),
            beat_pulse: AtomicU32::new(0),
            vibe_fade: AtomicU32::new(0),
        }
    }

    fn store(&self, snap: MusicVibeSnapshot) {
        let s = self.seq.load(Ordering::Relaxed);
        self.seq.store(s.wrapping_add(1), Ordering::Relaxed);
        fence(Ordering::Release);
        self.raw_peak
            .store(snap.raw_peak.to_bits(), Ordering::Relaxed);
        self.smooth_level
            .store(snap.smooth_level.to_bits(), Ordering::Relaxed);
        self.beat_pulse
            .store(snap.beat_pulse.to_bits(), Ordering::Relaxed);
        self.vibe_fade
            .store(snap.vibe_fade.to_bits(), Ordering::Relaxed);
        self.seq.store(s.wrapping_add(2), Ordering::Release);
    }

    fn load(&self) -> MusicVibeSnapshot {
        let mut last = MusicVibeSnapshot::default();
        for _ in 0..4 {
            let s1 = self.seq.load(Ordering::Acquire);
            let raw_peak = f32::from_bits(self.raw_peak.load(Ordering::Relaxed));
            let smooth_level = f32::from_bits(self.smooth_level.load(Ordering::Relaxed));
            let beat_pulse = f32::from_bits(self.beat_pulse.load(Ordering::Relaxed));
            let vibe_fade = f32::from_bits(self.vibe_fade.load(Ordering::Relaxed));
            fence(Ordering::Acquire);
            let s2 = self.seq.load(Ordering::Relaxed);
            last = MusicVibeSnapshot::from_fields(raw_peak, smooth_level, beat_pulse, vibe_fade);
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

/// Background WASAPI output-peak watcher exposing wait-free [`MusicVibeSnapshot`] reads.
pub struct MusicOutputWatcher {
    shared: Arc<AtomicMusicSnapshot>,
    enabled_flag: Arc<AtomicBool>,
    stop_flag: Arc<AtomicBool>,
    wake: Arc<(Mutex<WakeState>, Condvar)>,
    worker: Option<JoinHandle<()>>,
}

impl MusicOutputWatcher {
    /// Start a background watcher thread. When `enabled` is `false`, the worker parks at 0% CPU
    /// without binding any audio endpoint until [`Self::set_enabled`] is called with `true`.
    pub fn new(enabled: bool) -> Self {
        let shared = Arc::new(AtomicMusicSnapshot::new());
        let enabled_flag = Arc::new(AtomicBool::new(enabled));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let wake = Arc::new((
            Mutex::new(WakeState {
                enabled,
                stop: false,
            }),
            Condvar::new(),
        ));

        let shared_bg = Arc::clone(&shared);
        let stop_bg = Arc::clone(&stop_flag);
        let wake_bg = Arc::clone(&wake);
        let worker = thread::Builder::new()
            .name("cat-sense-music".to_string())
            .spawn(move || worker_loop(shared_bg, stop_bg, wake_bg))
            .ok();

        Self {
            shared,
            enabled_flag,
            stop_flag,
            wake,
            worker,
        }
    }

    /// Enable or disable polling. Disabling releases COM endpoints, fades `vibe_fade -> 0.0`,
    /// and parks the background thread at 0% CPU.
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

    /// Wait-free, non-blocking snapshot of the latest audio vibe state.
    pub fn snapshot(&self) -> MusicVibeSnapshot {
        self.shared.load()
    }
}

impl Drop for MusicOutputWatcher {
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
    shared: Arc<AtomicMusicSnapshot>,
    stop_flag: Arc<AtomicBool>,
    wake: Arc<(Mutex<WakeState>, Condvar)>,
) {
    // Declare ComGuard BEFORE AudioSession so Rust drops all COM objects strictly
    // before calling CoUninitialize().
    #[cfg(windows)]
    let _com_guard = com::ComGuard::init_mta();
    #[cfg(windows)]
    let mut session = com::AudioSession::default();

    let mut tracker = MusicVibeTracker::new();
    let mut last_tick = Instant::now();
    let mut last_retry: Option<Instant> = None;
    let mut last_device_check: Option<Instant> = None;
    let mut was_enabled = false;

    let (lock, cvar) = &*wake;

    loop {
        let enabled = {
            let mut guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            while !guard.stop && !guard.enabled && !was_enabled && tracker.is_settled_zero() {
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
                session.release_all();
                last_retry = None;
                last_device_check = None;
                was_enabled = false;
            }
            let snap = tracker.update_disabled(dt);
            shared.store(snap);
            if tracker.is_settled_zero() {
                continue;
            }
            let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
            if !guard.stop && !guard.enabled {
                let _ = cvar.wait_timeout(guard, POLL_INTERVAL);
            }
            continue;
        }

        if !was_enabled {
            was_enabled = true;
            last_retry = None;
            last_device_check = None;
        }

        #[cfg(windows)]
        let raw_peak = {
            if !session.is_bound() {
                if last_retry.map_or(true, |t| now.duration_since(t) >= REBIND_RETRY_INTERVAL) {
                    last_retry = Some(now);
                    last_device_check = Some(now);
                    session.try_bind();
                }
            } else if last_device_check
                .map_or(true, |t| now.duration_since(t) >= DEVICE_CHECK_INTERVAL)
            {
                last_device_check = Some(now);
                if session.has_default_device_changed() {
                    session.release_all();
                    last_retry = Some(now);
                    session.try_bind();
                }
            }

            if session.is_bound() {
                match session.read_peak() {
                    Ok(peak) => peak,
                    Err(hr) => {
                        let _ = hr == AUDCLNT_E_DEVICE_INVALIDATED;
                        session.release_all();
                        last_retry = Some(now);
                        0.0
                    }
                }
            } else {
                0.0
            }
        };

        #[cfg(not(windows))]
        let raw_peak = {
            let _ = (&mut last_retry, &mut last_device_check);
            0.0_f32
        };

        let snap = tracker.update(raw_peak, dt);
        shared.store(snap);

        let guard = lock.lock().unwrap_or_else(|e| e.into_inner());
        if !guard.stop && guard.enabled {
            let _ = cvar.wait_timeout(guard, POLL_INTERVAL);
        }
    }

    shared.store(MusicVibeSnapshot::default());
}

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

    const COINIT_MULTITHREADED: u32 = 0x0;
    const CLSCTX_ALL: u32 = 23;
    const E_RENDER: i32 = 0;
    const E_MULTIMEDIA: i32 = 1;
    const S_OK: i32 = 0;
    const S_FALSE: i32 = 1;
    const MAX_DEVICE_ID_LEN: usize = 4096;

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

    /// `IMMDeviceEnumerator` vtable slots (0..=4).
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

    /// `IMMDevice` vtable slots (0..=5): slot 3 `Activate`, slot 4 `OpenPropertyStore`, slot 5 `GetId`.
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

    /// `IAudioMeterInformation` vtable slots (0..=3): slot 3 `GetPeakValue`.
    #[repr(C)]
    struct IAudioMeterInformationVTable {
        base: IUnknownVTable,
        get_peak_value: unsafe extern "system" fn(this: *mut c_void, pf_peak: *mut f32) -> i32,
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

    impl HasIUnknownVTable for IAudioMeterInformationVTable {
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
        /// Wrap a non-null raw COM pointer, taking ownership of one reference count.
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

    /// Holds the bound Core Audio COM interfaces in reverse-drop order:
    /// `meter` drops first, then `device`, then `enumerator`.
    #[derive(Default)]
    pub(super) struct AudioSession {
        meter: Option<ComPtr<IAudioMeterInformationVTable>>,
        device: Option<ComPtr<IMMDeviceVTable>>,
        enumerator: Option<ComPtr<IMMDeviceEnumeratorVTable>>,
        bound_device_id: Option<Vec<u16>>,
    }

    impl AudioSession {
        #[inline]
        pub(super) fn is_bound(&self) -> bool {
            self.meter.is_some()
        }

        pub(super) fn release_all(&mut self) {
            self.bound_device_id = None;
            self.meter = None;
            self.device = None;
            self.enumerator = None;
        }

        pub(super) fn try_bind(&mut self) {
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
                return;
            }
            let Some(enumerator) = (unsafe {
                ComPtr::<IMMDeviceEnumeratorVTable>::from_raw(
                    enum_raw.cast::<ComObject<IMMDeviceEnumeratorVTable>>(),
                )
            }) else {
                return;
            };

            let Some(device) = get_default_render_device(&enumerator) else {
                return;
            };
            let device_id = get_device_id(&device);

            let mut meter_raw: *mut c_void = ptr::null_mut();
            let hr = unsafe {
                let activate = device.vtable().activate;
                activate(
                    device.as_void(),
                    &IID_IAUDIO_METER_INFORMATION,
                    CLSCTX_ALL,
                    ptr::null_mut(),
                    &mut meter_raw,
                )
            };
            if hr != S_OK {
                return;
            }
            let Some(meter) = (unsafe {
                ComPtr::<IAudioMeterInformationVTable>::from_raw(
                    meter_raw.cast::<ComObject<IAudioMeterInformationVTable>>(),
                )
            }) else {
                return;
            };

            self.bound_device_id = device_id;
            self.enumerator = Some(enumerator);
            self.device = Some(device);
            self.meter = Some(meter);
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

        pub(super) fn read_peak(&self) -> Result<f32, i32> {
            let Some(ref meter) = self.meter else {
                return Ok(0.0);
            };
            let mut peak: f32 = 0.0;
            let hr = unsafe {
                let get_peak = meter.vtable().get_peak_value;
                get_peak(meter.as_void(), &mut peak)
            };
            if hr == S_OK {
                Ok(sanitize_unit(peak))
            } else {
                Err(hr)
            }
        }
    }

    fn get_default_render_device(
        enumerator: &ComPtr<IMMDeviceEnumeratorVTable>,
    ) -> Option<ComPtr<IMMDeviceVTable>> {
        let mut dev_raw: *mut ComObject<IMMDeviceVTable> = ptr::null_mut();
        let hr = unsafe {
            let get_default = enumerator.vtable().get_default_audio_endpoint;
            get_default(enumerator.as_void(), E_RENDER, E_MULTIMEDIA, &mut dev_raw)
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

    fn step_for(tracker: &mut MusicVibeTracker, peak: f32, secs: f32) -> MusicVibeSnapshot {
        let dt = 0.035;
        let steps = (secs / dt).ceil() as usize;
        let mut snap = MusicVibeSnapshot::default();
        for _ in 0..steps {
            snap = tracker.update(peak, dt);
        }
        snap
    }

    #[test]
    fn com_guids_match_windows_sdk() {
        assert_eq!(
            CLSID_MMDEVICE_ENUMERATOR,
            Guid {
                data1: 0xBCDE_0395,
                data2: 0xE52F,
                data3: 0x467C,
                data4: [0x8E, 0x3D, 0xC4, 0x57, 0x92, 0x91, 0x69, 0x2E],
            }
        );
        assert_eq!(
            IID_IMMDEVICE_ENUMERATOR,
            Guid {
                data1: 0xA956_64D2,
                data2: 0x9614,
                data3: 0x4F35,
                data4: [0xA7, 0x46, 0xDE, 0x8D, 0xB6, 0x36, 0x17, 0xE6],
            }
        );
        assert_eq!(
            IID_IAUDIO_METER_INFORMATION,
            Guid {
                data1: 0xC022_16F6,
                data2: 0x8C67,
                data3: 0x4B5B,
                data4: [0x9D, 0x00, 0xD0, 0x08, 0xE7, 0x3E, 0x00, 0x64],
            }
        );
        // Guard against the historical 0x66 typo.
        assert_eq!(IID_IAUDIO_METER_INFORMATION.data4[7], 0x64);
        assert_ne!(IID_IAUDIO_METER_INFORMATION.data4[7], 0x66);
    }

    #[test]
    fn short_notification_chime_is_filtered() {
        let mut tracker = MusicVibeTracker::new();
        // Simulate a 0.4s WeChat notification chime followed by silence.
        let during_chime = step_for(&mut tracker, 0.50, 0.40);
        assert_eq!(during_chime.vibe_fade, 0.0);
        assert!(!during_chime.is_active);
        assert_eq!(during_chime.beat_pulse, 0.0);

        let after_chime = step_for(&mut tracker, 0.0, 1.0);
        assert_eq!(after_chime.vibe_fade, 0.0);
        assert!(!after_chime.is_active);
        assert_eq!(tracker.sound_timer_for_test(), 0.0);
    }

    #[test]
    fn sustained_music_activates_after_2_2s_and_fades_after_2_0s_silence() {
        let mut tracker = MusicVibeTracker::new();

        // Still inactive just before 2.2s.
        let before = step_for(&mut tracker, 0.35, 2.0);
        assert_eq!(before.vibe_fade, 0.0);
        assert!(!before.is_active);

        // Crosses 2.2s and ramps smoothly toward 1.0.
        let active = step_for(&mut tracker, 0.35, 2.5);
        assert!(active.is_active);
        assert!(active.vibe_fade > 0.95);
        assert!(active.beat_pulse > 0.0 && active.beat_pulse <= 1.0);

        // Brief pause (< 2.0s) keeps vibe active.
        let brief_pause = step_for(&mut tracker, 0.0, 1.5);
        assert!(brief_pause.is_active);
        assert!(brief_pause.vibe_fade > 0.9);

        // Continued silence past 2.0s smoothly fades back to 0.0.
        let fading = step_for(&mut tracker, 0.0, 1.2);
        assert!(fading.vibe_fade < 0.7);

        let settled = step_for(&mut tracker, 0.0, 4.5);
        assert_eq!(settled.vibe_fade, 0.0);
        assert!(!settled.is_active);
        assert_eq!(settled.beat_pulse, 0.0);
    }

    #[test]
    fn envelope_smooths_asymmetric_attack_release_and_sanitizes_peaks() {
        let mut tracker = MusicVibeTracker::new();

        let bad_nan = tracker.update(f32::NAN, 0.035);
        assert_eq!(bad_nan.raw_peak, 0.0);
        let bad_inf = tracker.update(f32::INFINITY, 0.035);
        assert_eq!(bad_inf.raw_peak, 0.0);
        let clamped_hi = tracker.update(2.5, 0.035);
        assert_eq!(clamped_hi.raw_peak, 1.0);
        let clamped_lo = tracker.update(-0.5, 0.035);
        assert_eq!(clamped_lo.raw_peak, 0.0);

        let mut atk = MusicVibeTracker::new();
        let rose = atk.update(0.40, 0.10).smooth_level;
        let fell = atk.update(0.0, 0.10).smooth_level;
        assert!(rose > 0.5);
        // Release (3.2) is slower than attack (10.0), so level stays meaningfully positive.
        assert!(fell > rose * 0.65 && fell < rose);
    }

    #[test]
    fn disable_fades_out_to_settled_zero() {
        let mut tracker = MusicVibeTracker::new();
        let active = step_for(&mut tracker, 0.40, 3.5);
        assert!(active.is_active);

        let mut snap = active;
        for _ in 0..120 {
            snap = tracker.update_disabled(0.035);
        }
        assert_eq!(snap.vibe_fade, 0.0);
        assert_eq!(snap.smooth_level, 0.0);
        assert_eq!(snap.beat_pulse, 0.0);
        assert!(!snap.is_active);
        assert!(tracker.is_settled_zero());
    }

    #[test]
    fn atomic_snapshot_roundtrip_and_device_id_compare() {
        let slot = AtomicMusicSnapshot::new();
        let input = MusicVibeSnapshot::from_fields(0.42, 0.31, 0.18, 0.85);
        slot.store(input);
        assert_eq!(slot.load(), input);

        let a: Vec<u16> = "{0.0.0.00000000}.{ABCDEF-1234}".encode_utf16().collect();
        let b: Vec<u16> = "{0.0.0.00000000}.{abcdef-1234}".encode_utf16().collect();
        let c: Vec<u16> = "{0.0.0.00000000}.{abcdef-5678}".encode_utf16().collect();
        assert!(eq_utf16_ignore_ascii_case(&a, &b));
        assert!(!eq_utf16_ignore_ascii_case(&a, &c));
    }

    impl MusicVibeTracker {
        fn sound_timer_for_test(&self) -> f32 {
            self.sound_timer
        }
    }
}
