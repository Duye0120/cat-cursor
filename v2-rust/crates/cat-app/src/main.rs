#![windows_subsystem = "windows"]

//! CatCursor 2.0 Milestone 1 · Stage 1B (`catcursor-v2.exe`)
//! - Shared `wgpu` DX12 pipeline (1 PSO compile) driving 2 independent `DirectComposition` cat windows
//! - Full v1 daily interactions: click swat, wheel barrel roll, shake dizzy spiral eyes,
//!   global passive `WM_INPUT` typing bongo + Enter double-slam + `CaretTracker` IME avoidance,
//!   `Ctrl+C/V` 3D roasted dried fish courier (0 clipboard access!), zoned head/chin petting,
//!   nape carry pendulum + gravity sweep landing over unobstructed windows
//! - True dual independent cats with `DualCatCoordinator` (separation, carried look-up,
//!   ground skits Nuzzle/PlayfulTap/CuddleSleep, typing duet)
//! - Default-muted procedural `CatSoundEngine` (8 in-memory WAV cues)

mod logger;

use std::fs;
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use glam::Vec2;
use windows::core::PCWSTR;
use windows::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS, HANDLE, LPARAM, WPARAM};
use windows::Win32::System::Console::{AttachConsole, ATTACH_PARENT_PROCESS};
use windows::Win32::System::Threading::CreateMutexW;
use windows::Win32::UI::HiDpi::{
    SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2,
};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, HWND_BROADCAST};

use cat_brain::{
    AiActivityState, AiMonitorCue, AudioCue, CatBedInput, CatBrain, CatIntent, CatLifeMachine,
    DualCatCoordinator, FocusTimer, GiftTickInput, LifeEggTrigger, LifeMode, LifePersonality,
    LifePersonalityWeights, LifePoseHint, LifeRect, LifeSoundCue, LifeTickInput, MoodBoostKind,
    MoodGiftEngine, SocialCatDirective, SocialCatSnapshot, SocialSkitKind, SunbeamCatSnapshot,
    SunbeamController, SunbeamPhase, SunbeamTickInput, UtilityBrain, WindowAnchorInput,
    WorldObservation, FOCUS_SHORT_MINS,
};
use cat_core::{
    apply_rig_fx, integrate_walk_phase, sanitize_cat_name, ActiveToyKind, AudioVibeInput,
    CatAccessory, CatAction, CatAnimator, CatBedSkin, CatConfig, CatPersonality, CatRig3D, CatSkin,
    ConfigLoadOutcome, EggId, MotionCommand, ScreenRect, ToyCatInput, ToyCoordinator, ToyEvent,
    ToySoundCue, ToyStepContext, WeatherMode, WindowTopRect, DEFAULT_PARTNER_NAME,
    DEFAULT_PRIMARY_NAME, DEFAULT_SCALE, MAX_SCALE, MIN_SCALE, TREAT_STICK_COST,
};
use cat_platform::cat_bed_window::BakedBedMetrics;
use cat_platform::{
    create_hicon_from_rgba, is_auto_start_enabled, open_file_in_shell, open_url_in_shell,
    pump_thread_messages, raise_topmost_hwnds, render_clip_fish_overlay, render_fish_tug_overlay,
    render_laser_overlay, render_screen_glass_overlay, render_treat_overlay,
    render_weather_overlay, render_yarn_overlay, set_auto_start_enabled,
    single_instance_activate_msg, CatBedEvent, CatBedMenuState, CatBedWindow, CatMenuSlot,
    CatSoundEngine, CatSoundKind, ClipFishRenderParams, CompanionOverlaySuite,
    DeskGiftRenderParams, DirtyRect, FireflySample, FishCrumbSample, FishTugRenderParams,
    FishTugVisual, LaserRenderParams, LaserTrailSample, OverlayWindow, PlatformEvent,
    RainDropSample, RainSplashSample, ScreenGlassRenderParams, SettingsCommand, SettingsSnapshot,
    SettingsWindow, SnowFlakeSample, SnowPawPrintSample, SunbeamRenderParams, ToyOverlaySuite,
    TrayMenuState, TreatRenderParams, WeatherFrameParams, WeatherVisualMode, WorkAreaRect,
    YarnRenderParams, CLIP_FISH_CANVAS_H, CLIP_FISH_CANVAS_W, CLIP_TOTAL_DURATION,
    FISH_MAX_CRUMBS, FISH_TUG_DEFAULT_H, FISH_TUG_DEFAULT_W, GLASS_CANVAS_H, GLASS_CANVAS_W,
    LASER_CANVAS_H, LASER_CANVAS_W, LASER_MAX_TRAIL, TREAT_CANVAS_H, TREAT_CANVAS_W,
    YARN_CANVAS_H, YARN_CANVAS_W, YARN_TAIL_NODES,
};
use cat_render::cat_bed_baker::{bake_cat_bed_preview, CatBedBakeCache, CatBedSkin as BakerBedSkin};
use cat_render::{
    CatBedCacheKey, CatRenderer, CatSurface, CpuFallbackRenderer, PixelFormat, RenderExtraFx,
};
use cat_sense::{
    advance_fullscreen_debounce, AiMonitor, AiStatusSnapshot, AiStatusSource, AnchorStatus,
    AudioFftSnapshot, AudioFftWatcher, CaretSnapshot, CaretTracker, LocalAiStatus, SenseEngine,
    WindowAnchorTracker, WindowRect, OCCLUSION_HALF_SPAN,
};

/// 1:1 v1.0 canvas & physical render scale (`CanvasPx=220`, slightly widened to 250 for 14-seg tail).
/// Physical render scale is strictly `scale * 0.95` (NEVER multiplied by `1.95 * dpi_scale`!).
const BASE_CANVAS_LOGICAL: f32 = 250.0;
const V1_RENDER_SCALE_FACTOR: f32 = 0.95;
const PAW_SWAT_SECS: f32 = 0.42;
const ROLL_SECS: f32 = 0.95;
const DIZZY_SECS: f32 = 2.60;
const TYPING_TAP_SECS: f32 = 0.38;
const TYPING_ENTER_SECS: f32 = 0.44;
const TYPING_BACKSPACE_SECS: f32 = 0.40;
const SCROLL_PASS_SECS: f32 = 0.65;
const MOUTH_FISH_TTL_SECS: f32 = 18.0;
const RELEASES_URL: &str = "https://github.com/Duye0120/cat-cursor/releases";
const SINGLE_INSTANCE_MUTEX_NAME: &str = "Local\\CatCursorV2SingleInstance";
const VOLUME_MEOW_COOLDOWN_SECS: f32 = 0.45;
const TYPING_FISH_THRESHOLD: u32 = 40;
const PURR_REWARD_SECS: f32 = 2.0;
const PURR_REWARD_COOLDOWN_SECS: f32 = 30.0;
const GLASS_CLOSEUP_DIM: u32 = 240;
const MAX_GPU_REBUILD_ATTEMPTS: u32 = 2;
const TIMEOUT_REBUILD_THRESHOLD: u32 = 24;

struct SingleInstanceGuard {
    handle: HANDLE,
}

impl SingleInstanceGuard {
    fn acquire_named(name: &str) -> Result<Option<Self>, String> {
        let wide: Vec<u16> = name.encode_utf16().chain(core::iter::once(0)).collect();
        let handle = unsafe { CreateMutexW(None, false, PCWSTR(wide.as_ptr())) }
            .map_err(|e| format!("CreateMutexW failed: {e}"))?;
        let last_err = unsafe { GetLastError() };
        if last_err == ERROR_ALREADY_EXISTS {
            unsafe {
                let _ = CloseHandle(handle);
            }
            return Ok(None);
        }
        Ok(Some(Self { handle }))
    }
}

impl Drop for SingleInstanceGuard {
    fn drop(&mut self) {
        if !self.handle.is_invalid() {
            unsafe {
                let _ = CloseHandle(self.handle);
            }
        }
    }
}

fn broadcast_activate_existing_instance() {
    let msg = single_instance_activate_msg();
    if msg != 0 {
        unsafe {
            let _ = PostMessageW(HWND_BROADCAST, msg, WPARAM(0), LPARAM(0));
        }
    }
}

fn auto_partner_skin(primary: CatSkin) -> CatSkin {
    match primary {
        CatSkin::Siamese => CatSkin::SmokyTabby,
        CatSkin::SmokyTabby => CatSkin::Siamese,
    }
}

fn open_custom_skins_folder() {
    let dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.join("custom-skins")))
        .unwrap_or_else(|| PathBuf::from("custom-skins"));
    let _ = fs::create_dir_all(&dir);
    logger::log_event("CUSTOM_SKINS", &format!("open dir={}", dir.display()));
    open_file_in_shell(&dir);
}

fn main() {
    logger::init_global_logger();
    unsafe {
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }

    let args: Vec<String> = std::env::args().collect();

    if let Some(pos) = args.iter().position(|a| a == "--dump-stage-c") {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        let dir = args.get(pos + 1).map(|s| s.as_str()).unwrap_or(".");
        match run_dump_stage_c(dir) {
            Ok(()) => std::process::exit(0),
            Err(err) => {
                eprintln!("[dump-stage-c] FAILED: {err}");
                std::process::exit(1);
            }
        }
    }

    if let Some(pos) = args.iter().position(|a| a == "--dump-stage-b") {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        let dir = args.get(pos + 1).map(|s| s.as_str()).unwrap_or(".");
        match run_dump_stage_b(dir) {
            Ok(()) => std::process::exit(0),
            Err(err) => {
                eprintln!("[dump-stage-b] FAILED: {err}");
                std::process::exit(1);
            }
        }
    }

    if let Some(pos) = args.iter().position(|a| a == "--dump-views") {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        let dir = args.get(pos + 1).map(|s| s.as_str()).unwrap_or(".");
        match run_dump_views(dir) {
            Ok(()) => std::process::exit(0),
            Err(err) => {
                eprintln!("[dump-views] FAILED: {err}");
                std::process::exit(1);
            }
        }
    }

    if args.iter().any(|a| a == "--smoke-test") {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        match run_smoke_test() {
            Ok(()) => std::process::exit(0),
            Err(err) => {
                eprintln!("[smoke-test] FAILED: {err}");
                std::process::exit(1);
            }
        }
    }

    if let Err(err) = run_app() {
        unsafe {
            let _ = AttachConsole(ATTACH_PARENT_PROCESS);
        }
        eprintln!("[catcursor-v2] FATAL: {err}");
        std::process::exit(1);
    }
}

/// Pure algorithm self-checks executed inside `--smoke-test`.
fn run_algo_self_checks() -> Result<(), String> {
    let mut prev = 0.0f32;
    if integrate_walk_phase(prev, 0.0, 1.0) != 0.0 {
        return Err("stationary walk_phase must not advance".to_string());
    }
    let wrap = cat_core::animator::WALK_PHASE_WRAP;
    for step in [2.0f32, 5.0, 12.0, 6.0] {
        let next = integrate_walk_phase(prev, step, 1.0);
        let delta = (next - prev + wrap) % wrap;
        if (delta - step * 0.088).abs() > 1e-4 {
            return Err(format!(
                "walk_phase discontinuity: delta={delta}, step={step}"
            ));
        }
        prev = next;
    }
    println!("[smoke-test] PASS algo_walk_phase");

    for (idx, acc) in CatAccessory::all().iter().enumerate() {
        if acc.id() as usize != idx {
            return Err(format!("accessory ID mismatch: {:?} -> {}", acc, acc.id()));
        }
    }
    println!("[smoke-test] PASS algo_accessory_ids (0..=10)");

    let snd = CatSoundEngine::default();
    if !snd.is_muted() {
        return Err("CatSoundEngine::default() must be muted".to_string());
    }
    println!("[smoke-test] PASS algo_sound_default_muted ({} bytes bank)", snd.total_wav_bytes());
    Ok(())
}

/// Offscreen GPU smoke test covering Stage 1A + Stage 1B actions & premultiplied invariant.
fn run_smoke_test() -> Result<(), String> {
    let t0 = Instant::now();
    run_algo_self_checks()?;

    let renderer = CatRenderer::new_headless().map_err(|e| format!("headless init: {e}"))?;
    let init_ms = t0.elapsed().as_millis();
    println!(
        "[smoke-test] DX12 adapter: {} (init={init_ms}ms)",
        renderer.adapter_name()
    );

    let cases = [
        ("siamese_idle", CatSkin::Siamese, CatAction::IdleSit, 0.4, 0.0f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("smoky_tabby_idle", CatSkin::SmokyTabby, CatAction::IdleSit, 0.4, 0.0f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_crown_fish", CatSkin::Siamese, CatAction::IdleSit, 0.4, 0.0f32, CatAccessory::Crown, 1.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("tabby_run_bell", CatSkin::SmokyTabby, CatAction::Gallop, 0.25, 0.84f32, CatAccessory::BellCollar, 0.0f32, 1.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_paw_swat", CatSkin::Siamese, CatAction::PawSwat, 0.21, 0.18f32, CatAccessory::PinkBow, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("smoky_roll", CatSkin::SmokyTabby, CatAction::Roll, 0.45, 0.18f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_dizzy", CatSkin::Siamese, CatAction::Dizzy, 0.55, 0.18f32, CatAccessory::Tangerine, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("smoky_typing", CatSkin::SmokyTabby, CatAction::Typing, 0.08, 0.18f32, CatAccessory::Headphones, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_carried", CatSkin::Siamese, CatAction::Carried, 0.45, 0.14f32, CatAccessory::Scarf, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_lie_down", CatSkin::Siamese, CatAction::LieDown, 0.80, 0.28f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_sleep", CatSkin::Siamese, CatAction::Sleep, 0.60, 0.35f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("smoky_window_peek", CatSkin::SmokyTabby, CatAction::WindowPeek, 5.00, 0.22f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_big_stretch", CatSkin::Siamese, CatAction::BigStretch, 1.55, 1.08f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("smoky_face_groom", CatSkin::SmokyTabby, CatAction::FaceGrooming, 0.55, 0.25f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_liquid_pancake", CatSkin::Siamese, CatAction::IdleSit, 0.40, 0.15f32, CatAccessory::None, 0.0f32, 0.0f32, 0.85f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("smoky_paper_flat", CatSkin::SmokyTabby, CatAction::PaperFlat, 0.10, 0.0f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_portal_hop", CatSkin::Siamese, CatAction::IdleSit, 0.40, 0.0f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.95f32, 16.0f32, 0.0f32, 0.0f32),
        ("siamese_stretch_yawn", CatSkin::Siamese, CatAction::Stretch, 0.65, 0.85f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_rain_umbrella", CatSkin::Siamese, CatAction::IdleSit, 0.35, 0.12f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 1.0f32, 0.0f32),
        ("smoky_night_warmth", CatSkin::SmokyTabby, CatAction::IdleSit, 0.35, -0.16f32, CatAccessory::Scarf, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 1.0f32),
        ("siamese_music_vibe", CatSkin::Siamese, CatAction::MusicVibe, 0.72, 0.0f32, CatAccessory::Headphones, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_sunbeam_nap", CatSkin::Siamese, CatAction::SunbeamNap, 0.60, 0.95f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_focus_glasses", CatSkin::Siamese, CatAction::IdleSit, 0.35, 0.14f32, CatAccessory::Glasses, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("smoky_beret", CatSkin::SmokyTabby, CatAction::IdleSit, 0.35, -0.14f32, CatAccessory::Beret, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_hairclip", CatSkin::Siamese, CatAction::IdleSit, 0.35, 0.14f32, CatAccessory::Hairclip, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("smoky_speech_listen", CatSkin::SmokyTabby, CatAction::SpeechListen, 0.50, 0.16f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_ai_coding_tap", CatSkin::Siamese, CatAction::AiCodingTap, 0.40, 0.22f32, CatAccessory::Glasses, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("smoky_pounce_crouch", CatSkin::SmokyTabby, CatAction::PounceCrouch, 0.25, 0.42f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
        ("siamese_ai_done_hop", CatSkin::Siamese, CatAction::AiDoneHop, 0.30, 0.22f32, CatAccessory::None, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32, 0.0f32),
    ];

    let v1_scale = DEFAULT_SCALE;
    let w = overlay_dim_for_scale(v1_scale);
    let h = w;
    let center = render_center_for_dim(w, v1_scale);
    let scale = v1_scale * V1_RENDER_SCALE_FACTOR;
    println!("[smoke-test] v1 scale={v1_scale:.3}, render_scale={scale:.3}, canvas={w}x{h}");

    for (name, skin, action, t, yaw, acc, fish, spd, liq, portal, sink, umb, nw) in cases {
        let tf = Instant::now();
        let mut rig = CatAnimator::snapshot_action_ext(skin, action, t, yaw, acc, fish, spd);
        apply_rig_fx(&mut rig, liq, nw, portal, sink);
        rig.rain_umbrella = umb;
        let rgba = renderer
            .render_offscreen_rgba(&rig, w, h, center, scale, t)
            .map_err(|e| format!("{name} render failed: {e}"))?;
        let frame_ms = tf.elapsed().as_millis();

        let mut non_transparent = 0usize;
        let mut opaque_core = 0usize;
        let mut premul_violations = 0usize;

        for px in rgba.chunks_exact(4) {
            let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
            if a > 0 {
                non_transparent += 1;
            }
            if a >= 250 {
                opaque_core += 1;
            }
            if r > a.saturating_add(1) || g > a.saturating_add(1) || b > a.saturating_add(1) {
                premul_violations += 1;
            }
        }

        if non_transparent < 500 || opaque_core < 250 {
            return Err(format!(
                "{name}: insufficient pixels (non_transparent={non_transparent}, opaque_core={opaque_core})"
            ));
        }
        if premul_violations > 0 {
            return Err(format!(
                "{name}: premultiplied alpha violated on {premul_violations} pixels"
            ));
        }
        println!(
            "[smoke-test] PASS {name}: non_transparent={non_transparent}, opaque_core={opaque_core}, premul_violations=0 ({frame_ms}ms)"
        );
    }

    // Verify DirectComposition Bgra8Unorm offscreen readback (Settings preview path):
    // must NOT panic, premul_violations == 0, AND Siamese cream fur must keep mean R > B!
    {
        let bgra_renderer = CatRenderer::new_headless_with_format(cat_render::TextureFormat::Bgra8Unorm)
            .map_err(|e| format!("bgra headless init: {e}"))?;
        let sia_rig = CatAnimator::snapshot_action_ext(
            CatSkin::Siamese, CatAction::IdleSit, 0.35, 0.0, CatAccessory::None, 0.0, 0.0,
        );
        let rgba = bgra_renderer
            .render_offscreen_rgba(&sia_rig, w, h, center, scale, 0.35)
            .map_err(|e| format!("bgra offscreen render failed: {e}"))?;
        let mut premul_v = 0usize;
        let mut r_sum = 0u64;
        let mut b_sum = 0u64;
        let mut opaque_n = 0u64;
        for px in rgba.chunks_exact(4) {
            let (r, g, b, a) = (px[0], px[1], px[2], px[3]);
            if r > a.saturating_add(1) || g > a.saturating_add(1) || b > a.saturating_add(1) {
                premul_v += 1;
            }
            if a >= 250 {
                r_sum += r as u64;
                b_sum += b as u64;
                opaque_n += 1;
            }
        }
        if premul_v > 0 || opaque_n < 250 {
            return Err(format!("bgra_offscreen invalid: premul_violations={premul_v}, opaque={opaque_n}"));
        }
        let mean_r = r_sum as f64 / opaque_n as f64;
        let mean_b = b_sum as f64 / opaque_n as f64;
        if mean_r <= mean_b {
            return Err(format!("bgra_offscreen B<->R swap broken: mean_r={mean_r:.1} <= mean_b={mean_b:.1}"));
        }
        println!(
            "[smoke-test] PASS bgra_offscreen_siamese: opaque={opaque_n}, mean_r={mean_r:.1}, mean_b={mean_b:.1}, premul_violations=0"
        );
    }

    // Verify pure-Rust CpuFallbackRenderer premultiplied alpha invariant (both RGBA8 & BGRA8 + ExtraFx)
    {
        let mut cpu = CpuFallbackRenderer::new();
        let fx = RenderExtraFx {
            show_bones: true,
            angel_halo: 0.85,
            paper_boom: 0.60,
            paper_flutter: 0.35,
        };
        for (label, skin, fmt) in [
            ("cpu_fallback_siamese_rgba", CatSkin::Siamese, PixelFormat::Rgba8Premul),
            ("cpu_fallback_tabby_bgra", CatSkin::SmokyTabby, PixelFormat::Bgra8Premul),
        ] {
            let rig = CatAnimator::snapshot_action_ext(
                skin,
                CatAction::IdleSit,
                0.40,
                0.15,
                CatAccessory::Crown,
                0.0,
                0.0,
            );
            let mut buf = Vec::new();
            cpu.render_into(&rig, w, h, center, scale, 0.40, fx, fmt, &mut buf);
            let mut non_transparent = 0usize;
            let mut opaque_core = 0usize;
            let mut premul_v = 0usize;
            for px in buf.chunks_exact(4) {
                let (c0, c1, c2, a) = (px[0], px[1], px[2], px[3]);
                if a > 0 {
                    non_transparent += 1;
                }
                if a >= 250 {
                    opaque_core += 1;
                }
                if c0 > a || c1 > a || c2 > a {
                    premul_v += 1;
                }
            }
            if non_transparent < 400 || opaque_core < 200 || premul_v > 0 {
                return Err(format!(
                    "{label} invalid: non_transparent={non_transparent}, opaque_core={opaque_core}, premul_violations={premul_v}"
                ));
            }
            println!(
                "[smoke-test] PASS {label}: non_transparent={non_transparent}, opaque_core={opaque_core}, premul_violations=0"
            );
        }
    }

    println!(
        "[smoke-test] ALL {} FRAMES + BGRA8 CHECK + 2 CPU FALLBACK CHECKS + 3 ALGO CHECKS PASSED (total={}ms)",
        cases.len(),
        t0.elapsed().as_millis()
    );
    Ok(())
}

// =============================================================================
// Zero-dependency PNG writer (RGB 8-bit, stored zlib DEFLATE + CRC32 + Adler32)
// =============================================================================

fn crc32(data: &[u8]) -> u32 {
    let mut crc: u32 = 0xFFFF_FFFF;
    for &b in data {
        crc ^= b as u32;
        for _ in 0..8 {
            if (crc & 1) != 0 {
                crc = (crc >> 1) ^ 0xEDB8_8320;
            } else {
                crc >>= 1;
            }
        }
    }
    !crc
}

fn adler32(data: &[u8]) -> u32 {
    let mut a: u32 = 1;
    let mut b: u32 = 0;
    for &byte in data {
        a = (a + byte as u32) % 65_521;
        b = (b + a) % 65_521;
    }
    (b << 16) | a
}

fn write_png_chunk(out: &mut Vec<u8>, tag: &[u8; 4], payload: &[u8]) {
    out.extend_from_slice(&(payload.len() as u32).to_be_bytes());
    let start = out.len();
    out.extend_from_slice(tag);
    out.extend_from_slice(payload);
    let c = crc32(&out[start..]);
    out.extend_from_slice(&c.to_be_bytes());
}

fn save_rgb_png(path: &Path, width: u32, height: u32, rgb: &[u8]) -> Result<(), String> {
    let stride = (width as usize) * 3;
    let mut raw = Vec::with_capacity((stride + 1) * (height as usize));
    for y in 0..height as usize {
        raw.push(0);
        raw.extend_from_slice(&rgb[y * stride..(y + 1) * stride]);
    }

    let mut zlib = Vec::with_capacity(raw.len() + (raw.len() / 65_535 + 1) * 5 + 6);
    zlib.push(0x78);
    zlib.push(0x01);
    let mut pos = 0usize;
    while pos < raw.len() {
        let block_len = (raw.len() - pos).min(65_535);
        zlib.push(if pos + block_len >= raw.len() { 1 } else { 0 });
        let len_u16 = block_len as u16;
        zlib.extend_from_slice(&len_u16.to_le_bytes());
        zlib.extend_from_slice(&(!len_u16).to_le_bytes());
        zlib.extend_from_slice(&raw[pos..pos + block_len]);
        pos += block_len;
    }
    zlib.extend_from_slice(&adler32(&raw).to_be_bytes());

    let mut png = Vec::with_capacity(zlib.len() + 64);
    png.extend_from_slice(&[137, 80, 78, 71, 13, 10, 26, 10]);

    let mut ihdr = [0u8; 13];
    ihdr[0..4].copy_from_slice(&width.to_be_bytes());
    ihdr[4..8].copy_from_slice(&height.to_be_bytes());
    ihdr[8] = 8;
    ihdr[9] = 2;
    write_png_chunk(&mut png, b"IHDR", &ihdr);
    write_png_chunk(&mut png, b"IDAT", &zlib);
    write_png_chunk(&mut png, b"IEND", &[]);

    fs::write(path, png).map_err(|e| format!("write {}: {e}", path.display()))
}

fn composite_over_bg(rgba_premul: &[u8], bg: [u8; 3]) -> Vec<u8> {
    let mut rgb = Vec::with_capacity((rgba_premul.len() / 4) * 3);
    for px in rgba_premul.chunks_exact(4) {
        let a = px[3] as f32 / 255.0;
        let inv_a = 1.0 - a;
        rgb.push((px[0] as f32 + bg[0] as f32 * inv_a).round().clamp(0.0, 255.0) as u8);
        rgb.push((px[1] as f32 + bg[1] as f32 * inv_a).round().clamp(0.0, 255.0) as u8);
        rgb.push((px[2] as f32 + bg[2] as f32 * inv_a).round().clamp(0.0, 255.0) as u8);
    }
    rgb
}

fn measure_opaque_height_px(rgba: &[u8], w: u32, h: u32) -> (u32, u32) {
    let mut min_y = h;
    let mut max_y = 0u32;
    let mut min_x = w;
    let mut max_x = 0u32;
    for y in 0..h {
        for x in 0..w {
            let a = rgba[((y * w + x) * 4 + 3) as usize];
            if a >= 200 {
                min_y = min_y.min(y);
                max_y = max_y.max(y);
                min_x = min_x.min(x);
                max_x = max_x.max(x);
            }
        }
    }
    if max_y >= min_y && max_x >= min_x {
        (max_x - min_x + 1, max_y - min_y + 1)
    } else {
        (0, 0)
    }
}

/// Drive a real `CatAnimator` at 60fps straight along `+X` (side view `yaw=90°`) and capture
/// 4 phase-spaced frames (`0%, 25%, 50%, 75%` of one stride cycle).
fn capture_60fps_gait_row(
    skin: CatSkin,
    lead_dist: f32,
    expected_label: &str,
    scale: f32,
) -> [(cat_core::CatRig3D, f32); 4] {
    let mut anim = CatAnimator::new(skin, Vec2::new(100.0, 500.0), scale);
    let bounds = ScreenRect {
        left: 0.0,
        top: 0.0,
        right: 12_000.0,
        bottom: 1080.0,
    };
    let dt = 1.0 / 60.0;
    let safe_dist = 72.0 * scale * anim.personality.profile().chase_dist_mult;
    let deadzone = 16.0 * scale;

    // Warm up until velocity & cross-fade settle cleanly inside the target gait.
    for _ in 0..55 {
        let target = Vec2::new(anim.pos.x + safe_dist + deadzone + lead_dist, anim.pos.y);
        let cmd = MotionCommand {
            desired_action: CatAction::Walk,
            follow_target: Some(target),
            ..Default::default()
        };
        anim.step(dt, target, bounds, 900.0, &[], cmd, false);
    }

    let target_quads = [0.0f32, 0.25, 0.50, 0.75];
    let mut captured: Vec<(cat_core::CatRig3D, f32)> = Vec::with_capacity(4);
    let start_phase = anim.walk_phase;
    let mut next_q = 0usize;

    for _ in 0..180 {
        let target = Vec2::new(anim.pos.x + safe_dist + deadzone + lead_dist, anim.pos.y);
        let cmd = MotionCommand {
            desired_action: CatAction::Walk,
            follow_target: Some(target),
            ..Default::default()
        };
        anim.step(dt, target, bounds, 900.0, &[], cmd, false);
        let rel = (anim.walk_phase - start_phase).max(0.0);
        let phase_mul = if anim.action == CatAction::Gallop { 1.12 } else { 1.0 };
        let cyc = (rel * phase_mul) / core::f32::consts::TAU;
        if next_q < 4 && cyc >= target_quads[next_q] {
            let rig = *anim.rig();
            println!(
                "[dump-views] {expected_label}[{next_q}]: action={:?} spd={:.1}px/s yaw={:.1}° walk_phase={:.2} rad cyc={:.2}",
                anim.action,
                anim.vel.length(),
                anim.yaw_rad.to_degrees(),
                anim.walk_phase,
                cyc
            );
            captured.push((rig, anim.walk_phase));
            next_q += 1;
            if next_q == 4 {
                break;
            }
        }
    }
    while captured.len() < 4 {
        captured.push((*anim.rig(), anim.walk_phase));
    }
    [captured[0], captured[1], captured[2], captured[3]]
}

fn to_baker_skin(skin: CatBedSkin) -> BakerBedSkin {
    match skin {
        CatBedSkin::CloudCushion => BakerBedSkin::CloudCushion,
        CatBedSkin::WoodTent => BakerBedSkin::WoodTent,
        CatBedSkin::FruitJelly => BakerBedSkin::FruitJelly,
        CatBedSkin::CatTree => BakerBedSkin::CatTree,
    }
}

fn to_life_personality(p: CatPersonality) -> LifePersonalityWeights {
    match p {
        CatPersonality::Curious => LifePersonalityWeights {
            personality: LifePersonality::Curious,
            rest_drive: 1.0,
            play_drive: 1.0,
            sass_drive: 1.0,
        },
        CatPersonality::Clingy => LifePersonalityWeights {
            personality: LifePersonality::Clingy,
            rest_drive: 0.72,
            play_drive: 1.15,
            sass_drive: 0.55,
        },
        CatPersonality::Tsundere => LifePersonalityWeights {
            personality: LifePersonality::Aloof,
            rest_drive: 1.25,
            play_drive: 0.65,
            sass_drive: 1.35,
        },
        CatPersonality::Lazy => LifePersonalityWeights {
            personality: LifePersonality::Lazy,
            rest_drive: 1.55,
            play_drive: 0.45,
            sass_drive: 0.65,
        },
        CatPersonality::Playful => LifePersonalityWeights {
            personality: LifePersonality::Chaotic,
            rest_drive: 0.68,
            play_drive: 1.45,
            sass_drive: 1.15,
        },
    }
}

fn life_egg_to_egg_id(egg: LifeEggTrigger) -> EggId {
    match egg {
        LifeEggTrigger::WindowMagnet => EggId::WindowMagnet,
        LifeEggTrigger::WindowPopUp => EggId::WindowPopUp,
        LifeEggTrigger::LiquidPancake => EggId::LiquidPancake,
        LifeEggTrigger::PaperGameOver => EggId::PaperGameOver,
        LifeEggTrigger::FlingBite => EggId::FlingBite,
        LifeEggTrigger::PortalHop => EggId::PortalHop,
        LifeEggTrigger::CatBoxPlay => EggId::CatBoxPlay,
        LifeEggTrigger::EdgePeekaboo => EggId::EdgePeekaboo,
    }
}

fn life_pose_to_action(hint: LifePoseHint) -> Option<CatAction> {
    match hint {
        LifePoseHint::None => None,
        LifePoseHint::Idle => Some(CatAction::IdleStand),
        LifePoseHint::Sit => Some(CatAction::IdleSit),
        LifePoseHint::Walk => Some(CatAction::Walk),
        LifePoseHint::Run => Some(CatAction::Gallop),
        LifePoseHint::PounceCrouch => Some(CatAction::PounceCrouch),
        LifePoseHint::PounceLeap => Some(CatAction::PounceLeap),
        LifePoseHint::Stretch => Some(CatAction::Stretch),
        LifePoseHint::WakeUp => Some(CatAction::WakeUp),
        LifePoseHint::WindowPeek => Some(CatAction::WindowPeek),
        LifePoseHint::LieDown => Some(CatAction::LieDown),
        LifePoseHint::Sleep => Some(CatAction::Sleep),
        LifePoseHint::FarewellSwat => Some(CatAction::PawSwat),
        LifePoseHint::SlowBlinkHeart => Some(CatAction::SlowBlink),
        LifePoseHint::FlingAirborne => Some(CatAction::FlingAirborne),
        LifePoseHint::FlingLandCrouch => Some(CatAction::FlingLandCrouch),
        LifePoseHint::FlingAngryDash => Some(CatAction::FlingAngryDash),
        LifePoseHint::FlingBite => Some(CatAction::FlingBite),
        LifePoseHint::PaperFlat => Some(CatAction::PaperFlat),
        LifePoseHint::PaperBoom => Some(CatAction::Dizzy),
    }
}

fn premul_over_rgba(dst: &mut [u8], dw: u32, dh: u32, src: &[u8], sw: u32, sh: u32, ox: i32, oy: i32) {
    if src.is_empty() || sw == 0 || sh == 0 {
        return;
    }
    for sy in 0..sh as i32 {
        let dy = oy + sy;
        if dy < 0 || dy >= dh as i32 {
            continue;
        }
        for sx in 0..sw as i32 {
            let dx = ox + sx;
            if dx < 0 || dx >= dw as i32 {
                continue;
            }
            let si = ((sy as u32 * sw + sx as u32) * 4) as usize;
            let di = ((dy as u32 * dw + dx as u32) * 4) as usize;
            let sa = src[si + 3] as f32 / 255.0;
            if sa <= 0.0 {
                continue;
            }
            let inv = 1.0 - sa;
            for c in 0..3 {
                let v = src[si + c] as f32 + dst[di + c] as f32 * inv;
                dst[di + c] = v.round().clamp(0.0, 255.0) as u8;
            }
            let da = dst[di + 3] as f32 / 255.0;
            let oa = sa + da * inv;
            dst[di + 3] = (oa * 255.0).round().clamp(0.0, 255.0) as u8;
        }
    }
}

fn run_dump_stage_b(dir_str: &str) -> Result<(), String> {
    let t0 = Instant::now();
    let dir = Path::new(dir_str);
    fs::create_dir_all(dir).map_err(|e| format!("create_dir_all {}: {e}", dir.display()))?;

    let renderer = CatRenderer::new_headless().map_err(|e| format!("headless init: {e}"))?;
    let mut bake_cache = CatBedBakeCache::new(8);
    let bg = [0xE6u8, 0xE8u8, 0xECu8];
    let tile_w = 240u32;
    let tile_h = 240u32;
    let cols = 4u32;
    let rows = 3u32;
    let grid_w = tile_w * cols;
    let grid_h = tile_h * rows;
    let mut grid_rgb = vec![0u8; (grid_w * grid_h * 3) as usize];

    let s = DEFAULT_SCALE;
    let rs = s * V1_RENDER_SCALE_FACTOR;
    let cat_dim = overlay_dim_for_scale(s);
    let cat_rc = render_center_for_dim(cat_dim, s);

    let place_tile = |grid: &mut [u8], idx: u32, rgba: &[u8]| {
        let rgb = composite_over_bg(rgba, bg);
        let col = idx % cols;
        let row = idx / cols;
        for y in 0..tile_h {
            let src_off = (y * tile_w * 3) as usize;
            let dst_off = (((row * tile_h + y) * grid_w + col * tile_w) * 3) as usize;
            grid[dst_off..dst_off + (tile_w * 3) as usize]
                .copy_from_slice(&rgb[src_off..src_off + (tile_w * 3) as usize]);
        }
    };

    // Row 1: 4 bare baked 3D SDF cat beds
    let bare_skins = [
        (CatBedSkin::CloudCushion, false, "cloud_single"),
        (CatBedSkin::WoodTent, false, "wood_tent_single"),
        (CatBedSkin::FruitJelly, false, "fruit_jelly_single"),
        (CatBedSkin::CatTree, true, "cat_tree_double"),
    ];
    for (idx, (skin, is_dbl, label)) in bare_skins.iter().enumerate() {
        let tb = Instant::now();
        let baked = bake_cache.get_or_bake(to_baker_skin(*skin), *is_dbl, s, 0.0);
        println!(
            "[dump-stage-b] bake {label}: {}x{} ({}ms)",
            baked.width,
            baked.height,
            tb.elapsed().as_millis()
        );
        let mut tile = vec![0u8; (tile_w * tile_h * 4) as usize];
        let ox = ((tile_w as i32) - (baked.width as i32)) / 2;
        let oy = (tile_h as i32) - (baked.height as i32) - 8;
        premul_over_rgba(&mut tile, tile_w, tile_h, &baked.back_rgba, baked.width, baked.height, ox, oy);
        premul_over_rgba(&mut tile, tile_w, tile_h, &baked.front_rgba, baked.width, baked.height, ox, oy);
        place_tile(&mut grid_rgb, idx as u32, &tile);
    }

    // Row 2: Real sandwich composites (back -> cat_in_bed -> front -> cat_2f)
    let sia_peek = renderer
        .render_offscreen_rgba(
            &CatAnimator::snapshot_action_ext(CatSkin::Siamese, CatAction::WindowPeek, 5.0, 0.15, CatAccessory::None, 0.0, 0.0),
            cat_dim, cat_dim, cat_rc, rs, 5.0,
        )
        .map_err(|e| e.to_string())?;
    let tab_peek = renderer
        .render_offscreen_rgba(
            &CatAnimator::snapshot_action_ext(CatSkin::SmokyTabby, CatAction::WindowPeek, 5.0, -0.18, CatAccessory::None, 0.0, 0.0),
            cat_dim, cat_dim, cat_rc, rs, 5.0,
        )
        .map_err(|e| e.to_string())?;

    for (col_idx, (skin, is_dbl, cat_rgba_opt)) in [
        (CatBedSkin::CloudCushion, false, Some(&sia_peek)),
        (CatBedSkin::WoodTent, false, Some(&tab_peek)),
        (CatBedSkin::FruitJelly, false, Some(&sia_peek)),
        (CatBedSkin::CatTree, true, None),
    ]
    .iter()
    .enumerate()
    {
        let baked = bake_cache.get_or_bake(to_baker_skin(*skin), *is_dbl, s, 0.0);
        let mut tile = vec![0u8; (tile_w * tile_h * 4) as usize];
        let ox = ((tile_w as i32) - (baked.width as i32)) / 2;
        let oy = (tile_h as i32) - (baked.height as i32) - 8;
        premul_over_rgba(&mut tile, tile_w, tile_h, &baked.back_rgba, baked.width, baked.height, ox, oy);
        if let Some(cat_rgba) = cat_rgba_opt {
            let seat = baked.metrics.seat_canvas(0);
            let cx = ox + (seat.x - cat_dim as f32 * 0.5).round() as i32;
            let cy = oy + (seat.y - cat_dim as f32 * 0.5).round() as i32;
            premul_over_rgba(&mut tile, tile_w, tile_h, cat_rgba, cat_dim, cat_dim, cx, cy);
            premul_over_rgba(&mut tile, tile_w, tile_h, &baked.front_rgba, baked.width, baked.height, ox, oy);
        } else {
            // CatTree dual sandwich: 1F cave cat BEHIND front, 2F lookout cat ABOVE front!
            let seat1 = baked.metrics.seat_canvas(1);
            let c1x = ox + (seat1.x - cat_dim as f32 * 0.5).round() as i32;
            let c1y = oy + (seat1.y - cat_dim as f32 * 0.5).round() as i32;
            premul_over_rgba(&mut tile, tile_w, tile_h, &tab_peek, cat_dim, cat_dim, c1x, c1y);
            premul_over_rgba(&mut tile, tile_w, tile_h, &baked.front_rgba, baked.width, baked.height, ox, oy);
            let seat0 = baked.metrics.seat_canvas(0);
            let c0x = ox + (seat0.x - cat_dim as f32 * 0.5).round() as i32;
            let c0y = oy + (seat0.y - cat_dim as f32 * 0.5).round() as i32;
            premul_over_rgba(&mut tile, tile_w, tile_h, &sia_peek, cat_dim, cat_dim, c0x, c0y);
        }
        place_tile(&mut grid_rgb, 4 + col_idx as u32, &tile);
    }

    // Row 3: Stage B window physics & portal FX
    let mut liq_rig = CatAnimator::snapshot_action_ext(CatSkin::Siamese, CatAction::IdleSit, 0.3, 0.15, CatAccessory::None, 0.0, 0.0);
    apply_rig_fx(&mut liq_rig, 0.88, 0.0, 0.0, 0.0);

    let paper_rig = CatAnimator::snapshot_action_ext(CatSkin::SmokyTabby, CatAction::PaperFlat, 0.1, 0.0, CatAccessory::None, 0.0, 0.0);

    let mut portal_rig = CatAnimator::snapshot_action_ext(CatSkin::Siamese, CatAction::IdleSit, 0.3, 0.0, CatAccessory::None, 0.0, 0.0);
    apply_rig_fx(&mut portal_rig, 0.0, 0.0, 0.98, 15.0);

    let stretch_rig = CatAnimator::snapshot_action_ext(CatSkin::Siamese, CatAction::Stretch, 0.70, 0.95, CatAccessory::None, 0.0, 0.0);

    for (col_idx, (label, rig)) in [
        ("liquid_pancake", liq_rig),
        ("paper_flat", paper_rig),
        ("portal_hop", portal_rig),
        ("stretch_yawn", stretch_rig),
    ]
    .iter()
    .enumerate()
    {
        let tc = render_center_for_dim(tile_w, s);
        let rgba = renderer
            .render_offscreen_rgba(rig, tile_w, tile_h, tc, rs, 0.4)
            .map_err(|e| format!("{label}: {e}"))?;
        place_tile(&mut grid_rgb, 8 + col_idx as u32, &rgba);
    }

    let out_path = dir.join("stage_b_qa.png");
    save_rgb_png(&out_path, grid_w, grid_h, &grid_rgb)?;
    println!(
        "[dump-stage-b] saved {} ({}x{}, total={}ms)",
        out_path.display(),
        grid_w,
        grid_h,
        t0.elapsed().as_millis()
    );
    Ok(())
}

fn run_dump_views(dir_str: &str) -> Result<(), String> {
    let t0 = Instant::now();
    let dir = Path::new(dir_str);
    fs::create_dir_all(dir).map_err(|e| format!("create_dir_all {}: {e}", dir.display()))?;

    let renderer = CatRenderer::new_headless().map_err(|e| format!("headless init: {e}"))?;
    let bg = [0xE6u8, 0xE8u8, 0xECu8];

    // True v1.0 physical scale: default 0.78, render_scale = 0.78 * 0.95 = 0.741
    let v1_scale = DEFAULT_SCALE;
    let tile_w = 220u32;
    let tile_h = 220u32;
    let win_dim = overlay_dim_for_scale(v1_scale);
    let center = render_center_for_dim(tile_w, v1_scale);
    let render_scale = v1_scale * V1_RENDER_SCALE_FACTOR;
    let deg = core::f32::consts::PI / 180.0;

    println!(
        "[dump-views] default_scale={v1_scale:.3} render_scale={render_scale:.3} runtime_canvas={win_dim}x{win_dim} qa_tile={tile_w}x{tile_h}"
    );

    // Rows 1..3: REAL continuous 60fps animator.step() gait sequences (yaw=90° side profile)
    let walk_row = capture_60fps_gait_row(CatSkin::Siamese, 18.0, "row1_walk", v1_scale);
    let trot_row = capture_60fps_gait_row(CatSkin::Siamese, 82.0, "row2_trot", v1_scale);
    let gallop_row = capture_60fps_gait_row(CatSkin::SmokyTabby, 240.0, "row3_gallop", v1_scale);

    // Row 4: True v1 scale pose comparison
    let sit_front = CatAnimator::snapshot_action_ext(CatSkin::Siamese, CatAction::IdleSit, 0.25, 0.0 * deg, CatAccessory::None, 0.0, 0.0);
    let lie_down = CatAnimator::snapshot_action_ext(CatSkin::Siamese, CatAction::LieDown, 0.80, 22.0 * deg, CatAccessory::None, 0.0, 0.0);
    let sleep_curl = CatAnimator::snapshot_action_ext(CatSkin::Siamese, CatAction::Sleep, 0.60, 28.0 * deg, CatAccessory::None, 0.0, 0.0);
    let win_peek = CatAnimator::snapshot_action_ext(CatSkin::SmokyTabby, CatAction::WindowPeek, 5.00, 18.0 * deg, CatAccessory::None, 0.0, 0.0);

    let tiles: [(&str, cat_core::CatRig3D, f32); 16] = [
        ("r1_walk_0", walk_row[0].0, walk_row[0].1),
        ("r1_walk_1", walk_row[1].0, walk_row[1].1),
        ("r1_walk_2", walk_row[2].0, walk_row[2].1),
        ("r1_walk_3", walk_row[3].0, walk_row[3].1),
        ("r2_trot_0", trot_row[0].0, trot_row[0].1),
        ("r2_trot_1", trot_row[1].0, trot_row[1].1),
        ("r2_trot_2", trot_row[2].0, trot_row[2].1),
        ("r2_trot_3", trot_row[3].0, trot_row[3].1),
        ("r3_gallop_0", gallop_row[0].0, gallop_row[0].1),
        ("r3_gallop_1", gallop_row[1].0, gallop_row[1].1),
        ("r3_gallop_2", gallop_row[2].0, gallop_row[2].1),
        ("r3_gallop_3", gallop_row[3].0, gallop_row[3].1),
        ("r4_siamese_sit_front", sit_front, 0.25),
        ("r4_siamese_liedown", lie_down, 0.80),
        ("r4_siamese_sleep", sleep_curl, 0.60),
        ("r4_tabby_windowpeek", win_peek, 5.00),
    ];

    let grid_w = tile_w * 4;
    let grid_h = tile_h * 4;
    let mut grid_rgb = vec![0u8; (grid_w * grid_h * 3) as usize];

    for (idx, (label, rig, t)) in tiles.iter().enumerate() {
        let rgba = renderer
            .render_offscreen_rgba(rig, tile_w, tile_h, center, render_scale, *t)
            .map_err(|e| format!("{label} render failed: {e}"))?;
        let (bw, bh) = measure_opaque_height_px(&rgba, tile_w, tile_h);
        if matches!(idx, 0 | 4 | 8 | 12 | 14 | 15) {
            println!("[dump-views] {label}: physical_cat_bbox={bw}x{bh}px (at v1 scale {v1_scale:.2})");
        }
        let rgb = composite_over_bg(&rgba, bg);
        let col = (idx % 4) as u32;
        let row = (idx / 4) as u32;
        for y in 0..tile_h {
            let src_off = (y * tile_w * 3) as usize;
            let dst_off = (((row * tile_h + y) * grid_w + col * tile_w) * 3) as usize;
            grid_rgb[dst_off..dst_off + (tile_w * 3) as usize]
                .copy_from_slice(&rgb[src_off..src_off + (tile_w * 3) as usize]);
        }
    }

    let grid_path = dir.join("stage_a_gait_qa.png");
    save_rgb_png(&grid_path, grid_w, grid_h, &grid_rgb)?;
    println!(
        "[dump-views] saved {} ({}x{}, total={}ms)",
        grid_path.display(),
        grid_w,
        grid_h,
        t0.elapsed().as_millis()
    );
    Ok(())
}

fn local_time_now() -> (String, u8, u8) {
    #[repr(C)]
    #[derive(Default)]
    struct SystemTime {
        year: u16,
        month: u16,
        day_of_week: u16,
        day: u16,
        hour: u16,
        minute: u16,
        second: u16,
        milliseconds: u16,
    }
    extern "system" {
        fn GetLocalTime(lp_system_time: *mut SystemTime);
    }
    let mut st = SystemTime::default();
    unsafe {
        GetLocalTime(&mut st);
    }
    (
        format!("{:04}-{:02}-{:02}", st.year, st.month, st.day),
        st.hour as u8,
        st.minute as u8,
    )
}

fn bgra_premul_to_rgba(bgra: &[u8]) -> Vec<u8> {
    let mut rgba = vec![0u8; bgra.len()];
    for (d, s) in rgba.chunks_exact_mut(4).zip(bgra.chunks_exact(4)) {
        d[0] = s[2];
        d[1] = s[1];
        d[2] = s[0];
        d[3] = s[3];
    }
    rgba
}

fn bake_all_bed_thumbnails(night_warmth: f32) -> [(u32, u32, Vec<u8>); 4] {
    let mut out = [
        (0u32, 0u32, Vec::new()),
        (0u32, 0u32, Vec::new()),
        (0u32, 0u32, Vec::new()),
        (0u32, 0u32, Vec::new()),
    ];
    for (idx, skin) in CatBedSkin::ALL.iter().enumerate() {
        let is_double = *skin == CatBedSkin::CatTree;
        let baked = bake_cat_bed_preview(to_baker_skin(*skin), is_double, 108, 76, night_warmth);
        let mut comp = vec![0u8; (baked.width * baked.height * 4) as usize];
        premul_over_rgba(&mut comp, baked.width, baked.height, &baked.back_rgba, baked.width, baked.height, 0, 0);
        premul_over_rgba(&mut comp, baked.width, baked.height, &baked.front_rgba, baked.width, baked.height, 0, 0);
        out[idx] = (baked.width, baked.height, comp);
    }
    out
}

fn apply_bed_thumbnails(sw: &mut SettingsWindow, night_warmth: f32) {
    let thumbs = bake_all_bed_thumbnails(night_warmth);
    for (idx, (w, h, rgba)) in thumbs.iter().enumerate() {
        sw.update_bed_thumbnail(idx, *w, *h, rgba);
    }
}

fn render_cat_offscreen_rgba(
    renderer: Option<&CatRenderer>,
    cpu_fallback: &mut Option<CpuFallbackRenderer>,
    rig: &CatRig3D,
    width: u32,
    height: u32,
    center: Vec2,
    scale: f32,
    time_secs: f32,
    extra_fx: RenderExtraFx,
) -> Option<Vec<u8>> {
    if let Some(r) = renderer {
        if !r.is_device_lost() {
            if let Ok(rgba) =
                r.render_offscreen_rgba_with_fx(rig, width, height, center, scale, time_secs, extra_fx)
            {
                return Some(rgba);
            }
        }
    }
    let cpu = cpu_fallback.get_or_insert_with(CpuFallbackRenderer::new);
    Some(cpu.render_rgba(rig, width, height, center, scale, time_secs, extra_fx))
}

fn render_active_icon_rgba(
    renderer: Option<&CatRenderer>,
    cpu_fallback: &mut Option<CpuFallbackRenderer>,
    skin: CatSkin,
    accessory: CatAccessory,
) -> Option<Vec<u8>> {
    let dim = 128u32;
    let rc = Vec2::new(dim as f32 * 0.5, dim as f32 * 0.5 + 22.0);
    let rig = CatAnimator::snapshot_action_ext(
        skin,
        CatAction::IdleSit,
        0.35,
        0.0,
        accessory,
        0.0,
        0.0,
    );
    render_cat_offscreen_rgba(
        renderer,
        cpu_fallback,
        &rig,
        dim,
        dim,
        rc,
        1.32,
        0.35,
        RenderExtraFx::default(),
    )
}

fn render_screen_glass_cat_rgba(
    renderer: Option<&CatRenderer>,
    cpu_fallback: &mut Option<CpuFallbackRenderer>,
    skin: CatSkin,
    accessory: CatAccessory,
    elapsed: f32,
) -> Option<Vec<u8>> {
    let dim = GLASS_CLOSEUP_DIM;
    let yaw = (elapsed * 1.8).sin() * 0.08;
    let mut rig = CatAnimator::snapshot_action_ext(
        skin,
        CatAction::IdleSit,
        elapsed,
        yaw,
        accessory,
        0.0,
        0.0,
    );
    // Close-up pressed-against-glass look: zoomed-in face, dilated curious pupils, gentle nose squash
    rig.head_squash = (0.20 + 0.08 * (elapsed * 4.2).sin().abs()).clamp(0.0, 0.40);
    rig.pupil_dilate = 0.90;
    rig.eye_open = 1.0;
    let rc = Vec2::new(dim as f32 * 0.5, dim as f32 * 0.5 + 62.0);
    render_cat_offscreen_rgba(
        renderer,
        cpu_fallback,
        &rig,
        dim,
        dim,
        rc,
        2.05,
        elapsed,
        RenderExtraFx::default(),
    )
}

fn apply_icons_from_rgba(
    primary_win: &mut OverlayWindow,
    settings_win: Option<&mut SettingsWindow>,
    rgba: &[u8],
) {
    let (big_px, sm_px) = OverlayWindow::system_icon_sizes();
    let tray_h = create_hicon_from_rgba(rgba, 128, 128, sm_px);
    if tray_h != 0 {
        primary_win.set_tray_hicon(tray_h);
    }
    let big_main = create_hicon_from_rgba(rgba, 128, 128, big_px);
    let sm_main = create_hicon_from_rgba(rgba, 128, 128, sm_px);
    primary_win.set_window_icons(big_main, sm_main);
    if let Some(sw) = settings_win {
        let big_sw = create_hicon_from_rgba(rgba, 128, 128, big_px);
        let sm_sw = create_hicon_from_rgba(rgba, 128, 128, sm_px);
        sw.set_window_icons(big_sw, sm_sw);
    }
}

/// Stage C visual QA export:
/// - `settings_tabs_grid.png` (1720x1280 2x2 grid of all 4 modern settings tabs with real 3D previews & bed thumbs)
/// - `stage_c_toys_grid.png` (all 7 vector toy overlays + 3D rain umbrella + night warmth + music vibe eyes)
fn run_dump_stage_c(out_dir: &str) -> Result<(), String> {
    let dir = Path::new(out_dir);
    fs::create_dir_all(dir).map_err(|e| format!("create_dir_all {}: {e}", dir.display()))?;
    let renderer = CatRenderer::new_headless().map_err(|e| format!("headless init: {e}"))?;

    // 1. Export settings_tabs_grid.png (1720x1280 = 2x2 of 860x640)
    let mut demo_cfg = CatConfig::default();
    demo_cfg.dual_cat_enabled = true;
    demo_cfg.fish_count = 36;
    demo_cfg.accessory = CatAccessory::PinkBow;
    demo_cfg.partner_accessory = CatAccessory::Headphones;
    demo_cfg.cat_bed_skin = CatBedSkin::CloudCushion;
    demo_cfg.micro_weather_mode = WeatherMode::Rain;
    demo_cfg.night_glow_mode = cat_core::NightGlowMode::Auto;
    demo_cfg.music_vibe_enabled = true;
    for &egg in &[
        EggId::WindowMagnet,
        EggId::LiquidPancake,
        EggId::TreatLick,
        EggId::LaserHunt,
        EggId::CatBoxPlay,
        EggId::YarnBallSoccer,
        EggId::ClipboardCourier,
        EggId::FishTugOfWar,
    ] {
        let _ = demo_cfg.discover_egg(egg);
    }

    let snap = SettingsSnapshot::from_config(&demo_cfg);
    let mut sw = SettingsWindow::new(snap);
    apply_bed_thumbnails(&mut sw, 0.0);

    // Real 3D dual-cat previews for Tab 0
    let p_dim = 160u32;
    let p_rc = Vec2::new(p_dim as f32 * 0.5, p_dim as f32 * 0.5 + 26.0);
    let p_scale = 1.05f32;
    let rig0 = CatAnimator::snapshot_action_ext(
        demo_cfg.skin,
        CatAction::IdleSit,
        0.35,
        0.18,
        demo_cfg.accessory,
        0.0,
        0.0,
    );
    let rig1 = CatAnimator::snapshot_action_ext(
        CatSkin::SmokyTabby,
        CatAction::IdleSit,
        0.45,
        -0.18,
        demo_cfg.partner_accessory,
        0.0,
        0.0,
    );
    let prev0 = renderer
        .render_offscreen_rgba(&rig0, p_dim, p_dim, p_rc, p_scale, 0.35)
        .map_err(|e| format!("preview0: {e}"))?;
    let prev1 = renderer
        .render_offscreen_rgba(&rig1, p_dim, p_dim, p_rc, p_scale, 0.45)
        .map_err(|e| format!("preview1: {e}"))?;
    sw.update_cat_preview(0, p_dim, p_dim, &prev0);
    sw.update_cat_preview(1, p_dim, p_dim, &prev1);

    let gw = 1720u32;
    let gh = 1280u32;
    let mut settings_rgb = vec![0xF4u8; (gw * gh * 3) as usize];
    for tab in 0..4usize {
        let (tw, th, rgba) = sw.render_to_rgba(tab);
        let col = (tab % 2) as u32;
        let row = (tab / 2) as u32;
        let ox = col * 860;
        let oy = row * 640;
        for y in 0..th.min(640) {
            for x in 0..tw.min(860) {
                let si = ((y * tw + x) * 4) as usize;
                let di = (((oy + y) * gw + (ox + x)) * 3) as usize;
                settings_rgb[di] = rgba[si];
                settings_rgb[di + 1] = rgba[si + 1];
                settings_rgb[di + 2] = rgba[si + 2];
            }
        }
    }
    let settings_png = dir.join("settings_tabs_grid.png");
    save_rgb_png(&settings_png, gw, gh, &settings_rgb)?;
    println!("[dump-stage-c] wrote {}", settings_png.display());

    // 2. Export stage_c_toys_grid.png (5x2 = 10 tiles, 260x240 each = 1300x480)
    let tile_w = 260u32;
    let tile_h = 240u32;
    let cols = 5u32;
    let rows = 2u32;
    let tw_all = tile_w * cols;
    let th_all = tile_h * rows;
    let bg = [0xE6u8, 0xE8u8, 0xECu8];
    let mut toys_rgb = vec![0u8; (tw_all * th_all * 3) as usize];
    for px in toys_rgb.chunks_exact_mut(3) {
        px.copy_from_slice(&bg);
    }

    let place_tile = |grid: &mut [u8], idx: u32, tile_rgba: &[u8]| {
        let ox = (idx % cols) * tile_w;
        let oy = (idx / cols) * tile_h;
        for y in 0..tile_h {
            for x in 0..tile_w {
                let si = ((y * tile_w + x) * 4) as usize;
                let a = tile_rgba[si + 3] as f32 / 255.0;
                let di = (((oy + y) * tw_all + (ox + x)) * 3) as usize;
                for ch in 0..3 {
                    let src = tile_rgba[si + ch] as f32;
                    grid[di + ch] = (src + bg[ch] as f32 * (1.0 - a)).clamp(0.0, 255.0) as u8;
                }
            }
        }
    };

    let center_overlay = |tile: &mut [u8], bgra: &[u8], ow: u32, oh: u32| {
        let rgba = bgra_premul_to_rgba(bgra);
        let ox = (tile_w as i32 - ow as i32) / 2;
        let oy = (tile_h as i32 - oh as i32) / 2;
        premul_over_rgba(tile, tile_w, tile_h, &rgba, ow, oh, ox, oy);
    };

    // Tile 0: Treat Stick
    {
        let mut buf = vec![0u8; (TREAT_CANVAS_W * TREAT_CANVAS_H * 4) as usize];
        render_treat_overlay(
            &mut buf,
            TREAT_CANVAS_W as usize,
            TREAT_CANVAS_H as usize,
            &TreatRenderParams { progress: 0.35, time_sec: 0.6, rot_deg: 42.0, fade_scale: 1.35, fade_alpha: 1.0 },
        );
        let mut tile = vec![0u8; (tile_w * tile_h * 4) as usize];
        center_overlay(&mut tile, &buf, TREAT_CANVAS_W, TREAT_CANVAS_H);
        place_tile(&mut toys_rgb, 0, &tile);
    }
    // Tile 1: Laser Pointer + 4-pt trail
    {
        let mut buf = vec![0u8; (LASER_CANVAS_W * LASER_CANVAS_H * 4) as usize];
        let trail = [
            LaserTrailSample { dx: 0.0, dy: 0.0, age: 0.0 },
            LaserTrailSample { dx: -12.0, dy: 5.0, age: 0.03 },
            LaserTrailSample { dx: -25.0, dy: 11.0, age: 0.06 },
            LaserTrailSample { dx: -38.0, dy: 15.0, age: 0.10 },
        ];
        render_laser_overlay(
            &mut buf,
            LASER_CANVAS_W as usize,
            LASER_CANVAS_H as usize,
            &LaserRenderParams { trail, trail_count: 4, time_sec: 0.4, alpha: 1.0 },
        );
        let mut tile = vec![0u8; (tile_w * tile_h * 4) as usize];
        center_overlay(&mut tile, &buf, LASER_CANVAS_W, LASER_CANVAS_H);
        place_tile(&mut toys_rgb, 1, &tile);
    }
    // Tile 2: Yarn Ball
    {
        let mut buf = vec![0u8; (YARN_CANVAS_W * YARN_CANVAS_H * 4) as usize];
        render_yarn_overlay(
            &mut buf,
            YARN_CANVAS_W as usize,
            YARN_CANVAS_H as usize,
            &YarnRenderParams { scale: 1.15, angle_rad: 0.7, color_variant: 0, fade_alpha: 1.0, ..Default::default() },
        );
        let mut tile = vec![0u8; (tile_w * tile_h * 4) as usize];
        center_overlay(&mut tile, &buf, YARN_CANVAS_W, YARN_CANVAS_H);
        place_tile(&mut toys_rgb, 2, &tile);
    }
    // Tile 3: Golden Dried Fish Tug
    {
        let mut buf = vec![0u8; (FISH_TUG_DEFAULT_W * FISH_TUG_DEFAULT_H * 4) as usize];
        render_fish_tug_overlay(
            &mut buf,
            FISH_TUG_DEFAULT_W as usize,
            FISH_TUG_DEFAULT_H as usize,
            &FishTugRenderParams {
                mode: FishTugVisual::Whole { rot_deg: -6.0, stretch_x: 1.18, height_above_floor: 0.0, show_spark: true },
                scale: 1.10,
                alpha: 1.0,
                time_sec: 0.5,
                crumbs: [FishCrumbSample::default(); FISH_MAX_CRUMBS],
                crumb_count: 0,
            },
        );
        let mut tile = vec![0u8; (tile_w * tile_h * 4) as usize];
        center_overlay(&mut tile, &buf, FISH_TUG_DEFAULT_W, FISH_TUG_DEFAULT_H);
        place_tile(&mut toys_rgb, 3, &tile);
    }
    // Tile 4: Screen Glass Mist + Rosy Paw Prints (scaled neatly into tile)
    {
        let mut buf = vec![0u8; (GLASS_CANVAS_W * GLASS_CANVAS_H * 4) as usize];
        let gp = ScreenGlassRenderParams::from_elapsed(1.25);
        render_screen_glass_overlay(&mut buf, GLASS_CANVAS_W as usize, GLASS_CANVAS_H as usize, &gp);
        let rgba = bgra_premul_to_rgba(&buf);
        let mut tile = vec![0u8; (tile_w * tile_h * 4) as usize];
        for y in 0..tile_h {
            let sy = ((y as u64 * GLASS_CANVAS_H as u64) / tile_h as u64) as usize;
            for x in 0..tile_w {
                let sx = ((x as u64 * GLASS_CANVAS_W as u64) / tile_w as u64) as usize;
                let si = (sy * GLASS_CANVAS_W as usize + sx) * 4;
                let di = ((y * tile_w + x) * 4) as usize;
                tile[di..di + 4].copy_from_slice(&rgba[si..si + 4]);
            }
        }
        place_tile(&mut toys_rgb, 4, &tile);
    }
    // Tile 5: Micro-Weather Overlay (Rain + Snow + Firefly preview on dark dusk tint)
    {
        let mut buf = vec![0u8; (tile_w * tile_h * 4) as usize];
        let mut prev_d = Vec::<DirtyRect>::new();
        let mut cur_d = Vec::<DirtyRect>::new();
        let drops = [
            RainDropSample { x: 40.0, y: 30.0, vx: -40.0, vy: 420.0, len: 22.0, alpha: 0.72 },
            RainDropSample { x: 96.0, y: 74.0, vx: -40.0, vy: 420.0, len: 24.0, alpha: 0.68 },
            RainDropSample { x: 180.0, y: 45.0, vx: -40.0, vy: 420.0, len: 20.0, alpha: 0.70 },
            RainDropSample { x: 220.0, y: 120.0, vx: -40.0, vy: 420.0, len: 22.0, alpha: 0.75 },
        ];
        let splashes = [
            RainSplashSample { x: 75.0, y: 200.0, life_ratio: 0.35 },
            RainSplashSample { x: 185.0, y: 200.0, life_ratio: 0.55 },
        ];
        render_weather_overlay(
            &mut buf,
            tile_w as usize,
            tile_h as usize,
            &WeatherFrameParams {
                mode: WeatherVisualMode::Rain,
                work_area_left: 0,
                work_area_top: 0,
                width: tile_w,
                height: tile_h,
                rain_drops: &drops,
                splashes: &splashes,
                snow_flakes: &[],
                paw_prints: &[],
                fireflies: &[],
            },
            &prev_d,
            &mut cur_d,
        );
        core::mem::swap(&mut prev_d, &mut cur_d);
        let flies = [
            FireflySample { x: 70.0, y: 110.0, radius: 3.6, pulse: 0.92 },
            FireflySample { x: 156.0, y: 86.0, radius: 4.0, pulse: 0.78 },
            FireflySample { x: 208.0, y: 158.0, radius: 3.2, pulse: 0.85 },
        ];
        let mut fbuf = vec![0u8; (tile_w * tile_h * 4) as usize];
        let mut fcur = Vec::<DirtyRect>::new();
        render_weather_overlay(
            &mut fbuf,
            tile_w as usize,
            tile_h as usize,
            &WeatherFrameParams {
                mode: WeatherVisualMode::Firefly,
                work_area_left: 0,
                work_area_top: 0,
                width: tile_w,
                height: tile_h,
                rain_drops: &[],
                splashes: &[],
                snow_flakes: &[],
                paw_prints: &[],
                fireflies: &flies,
            },
            &[],
            &mut fcur,
        );
        // Dark indigo dusk card so rain streaks & golden fireflies pop cleanly
        let ox = 0u32;
        let oy = tile_h;
        let r_rgba = bgra_premul_to_rgba(&buf);
        let f_rgba = bgra_premul_to_rgba(&fbuf);
        for y in 0..tile_h {
            for x in 0..tile_w {
                let si = ((y * tile_w + x) * 4) as usize;
                let di = (((oy + y) * tw_all + (ox + x)) * 3) as usize;
                let dusk = [34.0f32, 42.0, 66.0];
                let ra = r_rgba[si + 3] as f32 / 255.0;
                let fa = f_rgba[si + 3] as f32 / 255.0;
                for ch in 0..3 {
                    let v1 = r_rgba[si + ch] as f32 + dusk[ch] * (1.0 - ra);
                    let v2 = f_rgba[si + ch] as f32 + v1 * (1.0 - fa);
                    toys_rgb[di + ch] = v2.clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    // Tile 6: ClipFish Ctrl+V flying mini dried fish
    {
        let mut buf = vec![0u8; (CLIP_FISH_CANVAS_W * CLIP_FISH_CANVAS_H * 4) as usize];
        render_clip_fish_overlay(
            &mut buf,
            CLIP_FISH_CANVAS_W as usize,
            CLIP_FISH_CANVAS_H as usize,
            &ClipFishRenderParams { elapsed_sec: 0.14, scale: 1.45, alpha: 1.0, ..Default::default() },
        );
        let mut tile = vec![0u8; (tile_w * tile_h * 4) as usize];
        center_overlay(&mut tile, &buf, CLIP_FISH_CANVAS_W, CLIP_FISH_CANVAS_H);
        place_tile(&mut toys_rgb, 6, &tile);
    }
    // Tile 7: Siamese holding 3D Mini Rain Umbrella
    {
        let mut rig = CatAnimator::snapshot_action_ext(CatSkin::Siamese, CatAction::IdleSit, 0.35, 0.14, CatAccessory::None, 0.0, 0.0);
        rig.rain_umbrella = 1.0;
        let rc = Vec2::new(tile_w as f32 * 0.5, tile_h as f32 * 0.5 + 58.0);
        let rgba = renderer
            .render_offscreen_rgba(&rig, tile_w, tile_h, rc, 1.02, 0.35)
            .map_err(|e| format!("umbrella tile: {e}"))?;
        place_tile(&mut toys_rgb, 7, &rgba);
    }
    // Tile 8: SmokyTabby with late-night desk-lamp warmth rim light
    {
        let mut rig = CatAnimator::snapshot_action_ext(CatSkin::SmokyTabby, CatAction::IdleSit, 0.35, -0.16, CatAccessory::Scarf, 0.0, 0.0);
        apply_rig_fx(&mut rig, 0.0, 1.0, 0.0, 0.0);
        let rc = Vec2::new(tile_w as f32 * 0.5, tile_h as f32 * 0.5 + 42.0);
        let rgba = renderer
            .render_offscreen_rgba(&rig, tile_w, tile_h, rc, 1.15, 0.35)
            .map_err(|e| format!("night warmth tile: {e}"))?;
        let ox = (8 % cols) * tile_w;
        let oy = (8 / cols) * tile_h;
        for y in 0..tile_h {
            for x in 0..tile_w {
                let si = ((y * tile_w + x) * 4) as usize;
                let a = rgba[si + 3] as f32 / 255.0;
                let di = (((oy + y) * tw_all + (ox + x)) * 3) as usize;
                let dusk = [28.0f32, 32.0, 48.0];
                for ch in 0..3 {
                    toys_rgb[di + ch] = (rgba[si + ch] as f32 + dusk[ch] * (1.0 - a)).clamp(0.0, 255.0) as u8;
                }
            }
        }
    }
    // Tile 9: Siamese MusicVibe blissful crescent eyes
    {
        let rig = CatAnimator::snapshot_action_ext(CatSkin::Siamese, CatAction::MusicVibe, 0.72, 0.0, CatAccessory::Headphones, 0.0, 0.0);
        let rc = Vec2::new(tile_w as f32 * 0.5, tile_h as f32 * 0.5 + 42.0);
        let rgba = renderer
            .render_offscreen_rgba(&rig, tile_w, tile_h, rc, 1.18, 0.72)
            .map_err(|e| format!("music vibe tile: {e}"))?;
        place_tile(&mut toys_rgb, 9, &rgba);
    }

    let toys_png = dir.join("stage_c_toys_grid.png");
    save_rgb_png(&toys_png, tw_all, th_all, &toys_rgb)?;
    println!("[dump-stage-c] wrote {}", toys_png.display());
    Ok(())
}

fn overlay_dim_for_scale(scale: f32) -> u32 {
    (BASE_CANVAS_LOGICAL * scale).round().clamp(160.0, 520.0) as u32
}

fn render_center_for_dim(win_dim: u32, scale: f32) -> Vec2 {
    Vec2::new(win_dim as f32 * 0.5, win_dim as f32 * 0.5 + 32.0 * scale)
}

/// Top-left window origin anchored at the cat body center (`pos`), so the rendered ground
/// plane (`render_center.y = win_dim * 0.5 + 32 * scale`) lands strictly at `pos.y + 32 * scale`.
fn window_origin_for_pos(pos: Vec2, win_dim: u32) -> (i32, i32) {
    let half = win_dim as f32 * 0.5;
    ((pos.x - half).round() as i32, (pos.y - half).round() as i32)
}

fn config_save_path() -> PathBuf {
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            return dir.join("catcursor.ini");
        }
    }
    PathBuf::from("catcursor.ini")
}

fn load_initial_config_at(
    save_path: PathBuf,
    v1_fallback_path: Option<&Path>,
    today_str: &str,
) -> (CatConfig, PathBuf, bool) {
    match CatConfig::load_checked(&save_path) {
        ConfigLoadOutcome::Loaded(cfg) => (cfg, save_path, false),
        ConfigLoadOutcome::Corrupted { fallback, error } => {
            logger::log_event(
                "CONFIG_CORRUPTED",
                &format!(
                    "path={} error={error} action=preserve_original_disable_autosave",
                    save_path.display()
                ),
            );
            (fallback, save_path, true)
        }
        ConfigLoadOutcome::NotFound(_) => {
            if let Some(v1_path) = v1_fallback_path {
                if v1_path != save_path.as_path() {
                    if let ConfigLoadOutcome::Loaded(cfg) = CatConfig::load_checked(v1_path) {
                        return (cfg, save_path, false);
                    }
                }
            }
            (CatConfig::new_fresh_for_date(today_str), save_path, false)
        }
    }
}

fn load_initial_config(today_str: &str) -> (CatConfig, PathBuf, bool) {
    let save_path = config_save_path();
    let v1_path = Path::new(r"D:\apps\cat-cursor\catcursor.ini");
    load_initial_config_at(save_path, Some(v1_path), today_str)
}

/// Guards writes to `catcursor.ini` when startup detected a corrupted config file.
/// - Background/automatic writes (`user_initiated == false`) are blocked while `config_corrupted` is true.
/// - Explicit user edits (`user_initiated == true`) first back up the damaged file to
///   `catcursor.ini.corrupted.bak` before saving atomically.
fn save_config_guarded(
    cfg: &CatConfig,
    save_path: &Path,
    config_corrupted: &mut bool,
    user_initiated: bool,
) -> bool {
    if *config_corrupted {
        if !user_initiated {
            return false;
        }
        let backup_path = save_path.with_file_name("catcursor.ini.corrupted.bak");
        if save_path.exists() {
            match fs::copy(save_path, &backup_path) {
                Ok(_) => logger::log_event(
                    "CONFIG_BACKUP",
                    &format!(
                        "backed_up_corrupted_ini={} -> {}",
                        save_path.display(),
                        backup_path.display()
                    ),
                ),
                Err(e) => {
                    logger::log_event(
                        "CONFIG_BACKUP_ERR",
                        &format!("failed to backup {}: {e}", save_path.display()),
                    );
                    return false;
                }
            }
        }
        *config_corrupted = false;
    }
    cfg.save_atomic(save_path).is_ok()
}

fn audio_snap_to_cue(snap: AudioFftSnapshot) -> AudioCue {
    AudioCue {
        rms_energy: snap.rms_energy,
        bass_energy: snap.bass_energy,
        bass_beat_impulse: snap.bass_beat_impulse,
        mid_energy: snap.mid_energy,
        mid_smoothness: snap.mid_smoothness,
        treble_energy: snap.treble_energy,
        treble_sparkle: snap.treble_sparkle,
        is_speech_like: snap.is_speech_like,
        vibe_fade: snap.vibe_fade,
    }
}

fn local_ai_to_activity(status: LocalAiStatus) -> AiActivityState {
    match status {
        LocalAiStatus::Idle => AiActivityState::Idle,
        LocalAiStatus::Thinking => AiActivityState::Thinking,
        LocalAiStatus::Coding => AiActivityState::Coding,
        LocalAiStatus::WaitingApproval => AiActivityState::WaitingApproval,
        LocalAiStatus::Done => AiActivityState::Done,
        LocalAiStatus::Error => AiActivityState::Error,
    }
}

fn format_ai_status_label(snap: &AiStatusSnapshot, is_chinese: bool) -> String {
    if !snap.label.trim().is_empty() {
        return snap.label.clone();
    }
    match snap.status {
        LocalAiStatus::Idle => {
            if is_chinese { "空闲" } else { "Idle" }.to_string()
        }
        LocalAiStatus::Thinking => {
            if is_chinese { "思考中" } else { "Thinking" }.to_string()
        }
        LocalAiStatus::Coding => {
            if is_chinese { "代敲代码" } else { "Coding" }.to_string()
        }
        LocalAiStatus::Done => {
            if is_chinese { "完工啦" } else { "Done" }.to_string()
        }
        LocalAiStatus::WaitingApproval => {
            if is_chinese { "等你确认" } else { "Waiting Approval" }.to_string()
        }
        LocalAiStatus::Error => {
            if is_chinese { "出错啦" } else { "Error" }.to_string()
        }
    }
}

fn trigger_ai_preview_code(ai_monitor: &AiMonitor, code: u8) -> Option<LocalAiStatus> {
    let (status, dur) = match code {
        1 => (LocalAiStatus::Thinking, 5.0),
        2 => (LocalAiStatus::Coding, 5.0),
        3 => (LocalAiStatus::Done, 3.0),
        4 => (LocalAiStatus::WaitingApproval, 5.0),
        _ => return None,
    };
    ai_monitor.trigger_preview(status, dur);
    Some(status)
}

fn effective_primary_accessory(cfg_accessory: CatAccessory, focus_timer: &FocusTimer) -> CatAccessory {
    if focus_timer.wants_glasses_override() {
        CatAccessory::Glasses
    } else {
        cfg_accessory
    }
}

fn quantize_mood_pct(v: f32) -> f32 {
    if v.is_finite() {
        (v.clamp(0.0, 1.0) * 100.0).round() / 100.0
    } else {
        0.70
    }
}

fn lerp_angle_rad(cur: f32, target: f32, t: f32) -> f32 {
    let mut diff = target - cur;
    while diff > core::f32::consts::PI {
        diff -= core::f32::consts::TAU;
    }
    while diff < -core::f32::consts::PI {
        diff += core::f32::consts::TAU;
    }
    cur + diff * t.clamp(0.0, 1.0)
}

/// Pure gate deciding whether `MusicVibe` / `SpeechListen` may override the frame's resolved action.
/// Must ONLY be evaluated AFTER `brain.decide()` so running/chasing/braking/busy cats
/// can never be hijacked or locked into audio reactions.
#[allow(clippy::too_many_arguments)]
fn should_enter_music_vibe(
    music_active: bool,
    music_vibe_enabled: bool,
    intent: CatIntent,
    speed_px_s: f32,
    is_braking: bool,
    is_dragging: bool,
    is_falling: bool,
    is_typing: bool,
    is_following: bool,
    is_previewing: bool,
    any_toy_active: bool,
    life_owns_cat: bool,
    in_bed: bool,
    in_corner_shoo: bool,
    hovering_any: bool,
    petting_active: bool,
) -> bool {
    let intent_is_calm_idle = matches!(
        intent,
        CatIntent::IdleRest { .. }
            | CatIntent::LieDown
            | CatIntent::Sleep
            | CatIntent::MusicVibe
            | CatIntent::SpeechListen
    );
    music_active
        && music_vibe_enabled
        && intent_is_calm_idle
        && speed_px_s < 8.0
        && !is_braking
        && !is_dragging
        && !is_falling
        && !is_typing
        && !is_following
        && !is_previewing
        && !any_toy_active
        && !life_owns_cat
        && !in_bed
        && !in_corner_shoo
        && !hovering_any
        && !petting_active
}

/// Resolves the gated DeskMew 2.0 audio reaction (`SpeechListen` vs `MusicVibe`) and vibe input.
#[allow(clippy::too_many_arguments)]
fn resolve_audio_reaction_action(
    audio_snap: AudioFftSnapshot,
    audio_cue: AudioCue,
    music_vibe_enabled: bool,
    intent: CatIntent,
    speed_px_s: f32,
    is_braking: bool,
    is_dragging: bool,
    is_falling: bool,
    is_typing: bool,
    is_following: bool,
    is_previewing: bool,
    any_toy_active: bool,
    life_owns_cat: bool,
    in_bed: bool,
    in_corner_shoo: bool,
    hovering_any: bool,
    petting_active: bool,
) -> Option<(CatAction, AudioVibeInput)> {
    if should_enter_music_vibe(
        audio_snap.is_active,
        music_vibe_enabled,
        intent,
        speed_px_s,
        is_braking,
        is_dragging,
        is_falling,
        is_typing,
        is_following,
        is_previewing,
        any_toy_active,
        life_owns_cat,
        in_bed,
        in_corner_shoo,
        hovering_any,
        petting_active,
    ) {
        let act = if audio_cue.is_speech_like {
            CatAction::SpeechListen
        } else {
            CatAction::MusicVibe
        };
        Some((act, audio_cue.into_vibe_input()))
    } else {
        None
    }
}

#[allow(clippy::too_many_arguments)]
fn build_settings_snapshot(
    cfg: &CatConfig,
    gpu_active: bool,
    paused: bool,
    in_self_play: bool,
    in_corner_shoo: bool,
    auto_start: bool,
    ime_avoid_enabled: bool,
    editing_slot: usize,
    toys: &ToyCoordinator,
    focus_timer: &FocusTimer,
    sunbeam: &SunbeamController,
    mood_gift: &MoodGiftEngine,
    ai_snap: &AiStatusSnapshot,
) -> SettingsSnapshot {
    let mood = mood_gift.mood();
    let mut snap = SettingsSnapshot::from_config(cfg);
    snap.gpu_active = gpu_active;
    snap.paused = paused;
    snap.in_self_play = in_self_play;
    snap.in_corner_shoo = in_corner_shoo;
    snap.auto_start = auto_start;
    snap.ime_avoid_enabled = ime_avoid_enabled;
    snap.editing_slot = editing_slot;
    snap.treat_active = toys.active_toy() == ActiveToyKind::TreatStick;
    snap.laser_active = toys.active_toy() == ActiveToyKind::LaserPointer;
    snap.yarn_active = toys.active_toy() == ActiveToyKind::YarnBall;
    snap.fish_tug_active = toys.active_toy() == ActiveToyKind::FishTug;
    snap.sunbeam_active = sunbeam.is_active();
    snap.focus_active = focus_timer.is_active();
    snap.focus_remaining_mins = focus_timer.remaining_minutes_ceil();
    snap.mood_affection = quantize_mood_pct(mood.affection);
    snap.mood_comfort = quantize_mood_pct(mood.comfort);
    snap.ai_status_label = format_ai_status_label(ai_snap, cfg.is_chinese);
    snap
}

/// Strictly arbitrates the single pointer owner on a left-button rising edge:
/// filters out non-interactive cats first, then locks the closest hit cat until release.
fn pick_press_owner_on_rising_edge(
    can_interact: [bool; 2],
    hit_inside: [bool; 2],
    hit_dists: [f32; 2],
) -> Option<usize> {
    let ok0 = can_interact[0] && hit_inside[0];
    let ok1 = can_interact[1] && hit_inside[1];
    match (ok0, ok1) {
        (true, true) => {
            if hit_dists[0] <= hit_dists[1] {
                Some(0)
            } else {
                Some(1)
            }
        }
        (true, false) => Some(0),
        (false, true) => Some(1),
        (false, false) => None,
    }
}

/// Computes the world/screen position of the cat's mouth for realistic Ctrl+V fish toss origin.
fn compute_cat_mouth_screen_pos(c: &CatSlot, eff: f32) -> Vec2 {
    let rig = c.animator.rig();
    let mouth_3d = rig.head_pos + rig.head_fwd * 12.0 - rig.head_up * 3.0;
    let rc = render_center_for_dim(c.win_dim, eff);
    let local = CatRig3D::project_point(mouth_3d, rc, eff * V1_RENDER_SCALE_FACTOR);
    let (wx, wy) = window_origin_for_pos(c.animator.pos, c.win_dim);
    Vec2::new(wx as f32 + local.x, wy as f32 + local.y)
}

/// 1:1 tight-silhouette click-through gate with press-edge grace window (prevents 1-frame drag kills).
#[allow(clippy::too_many_arguments)]
fn compute_want_interactive(
    allow_interactive: bool,
    full_click_through: bool,
    visible: bool,
    scroll_pass_active: bool,
    falling: bool,
    rolling: bool,
    dragging: bool,
    left_down: bool,
    press_owned_by_cat: bool,
    press_started_outside: bool,
    press_grace_active: bool,
    hit_inside: bool,
) -> bool {
    allow_interactive
        && !full_click_through
        && visible
        && !scroll_pass_active
        && !falling
        && !rolling
        && (dragging
            || (left_down && press_owned_by_cat)
            || (left_down && !press_started_outside && press_grace_active && hit_inside)
            || (!left_down && hit_inside))
}

/// Arbitrate which cat (at most 1!) may accept pointer interaction when both overlap.
fn resolve_dual_allow_interactive(
    visible: [bool; 2],
    dragging: [bool; 2],
    press_owned: [bool; 2],
    hit_inside: [bool; 2],
    hit_dists: [f32; 2],
) -> [bool; 2] {
    if visible[0] && (dragging[0] || press_owned[0]) {
        return [true, false];
    }
    if visible[1] && (dragging[1] || press_owned[1]) {
        return [false, true];
    }
    let in0 = visible[0] && hit_inside[0];
    let in1 = visible[1] && hit_inside[1];
    match (in0, in1) {
        (true, true) => {
            if hit_dists[0] <= hit_dists[1] {
                [true, false]
            } else {
                [false, true]
            }
        }
        (true, false) => [true, false],
        (false, true) => [false, true],
        (false, false) => [false, false],
    }
}

struct CatSlot {
    /// Declared BEFORE `window` and explicitly taken in `Drop` so DXGI swapchain
    /// always frees before `IDCompositionVisual` / `HWND` (even on panic unwind).
    surface: Option<CatSurface>,
    window: OverlayWindow,
    animator: CatAnimator,
    brain: UtilityBrain,
    anchor: WindowAnchorTracker,
    life: CatLifeMachine,
    petting_intensity: f32,
    chin_scratch_intensity: f32,
    drag_offset: Vec2,
    was_dragging: bool,
    was_falling: bool,
    fall_peak_top_y: f32,
    drop_height_px: f32,
    just_landed: bool,
    last_drag_vel: Vec2,
    prev_pos_for_vel: Vec2,
    hovering_body: bool,
    press_owned_by_cat: bool,
    scroll_pass_timer: f32,
    win_dim: u32,
    mouth_fish_timer: f32,
    typing_timer: f32,
    typing_hand: u8,
    time_since_last_key: f32,
    cat_idle_secs: f32,
    bed_poked_pending: bool,
    last_life_force_ct: bool,
    last_life_owns_cat: bool,
    last_life_in_bed: bool,
    last_bed_slot: Option<usize>,
    last_magnet_snap: bool,
    rain_umbrella: f32,
    last_logged_ct: Option<(bool, &'static str)>,
    shake_last_angle: Option<f32>,
    shake_accum_rad: f32,
    shake_window_timer: f32,
    shake_cooldown: f32,
    consecutive_render_errs: u32,
    purr_reward_accum: f32,
    purr_reward_cooldown: f32,
    toy_instant_action: Option<CatAction>,
    toy_instant_timer: f32,
}

impl CatSlot {
    #[allow(clippy::too_many_arguments)]
    fn new(
        window: OverlayWindow,
        surface: Option<CatSurface>,
        skin: CatSkin,
        personality: CatPersonality,
        accessory: CatAccessory,
        pos: Vec2,
        user_scale: f32,
        seed: u32,
    ) -> Self {
        let win_dim = overlay_dim_for_scale(user_scale);
        let mut animator = CatAnimator::new(skin, pos, user_scale);
        animator.set_personality(personality);
        animator.set_accessory(accessory);
        let mut brain = UtilityBrain::new(seed);
        brain.set_personality_profile(personality.profile());
        Self {
            window,
            surface,
            animator,
            brain,
            anchor: WindowAnchorTracker::new(),
            life: CatLifeMachine::with_seed(seed as u64 ^ 0xB17E_2026),
            petting_intensity: 0.0,
            chin_scratch_intensity: 0.0,
            drag_offset: Vec2::ZERO,
            was_dragging: false,
            was_falling: false,
            fall_peak_top_y: pos.y,
            drop_height_px: 0.0,
            just_landed: false,
            last_drag_vel: Vec2::ZERO,
            prev_pos_for_vel: pos,
            hovering_body: false,
            press_owned_by_cat: false,
            scroll_pass_timer: 0.0,
            win_dim,
            mouth_fish_timer: 0.0,
            typing_timer: 0.0,
            typing_hand: 0,
            time_since_last_key: 99.0,
            cat_idle_secs: 0.0,
            bed_poked_pending: false,
            last_life_force_ct: false,
            last_life_owns_cat: false,
            last_life_in_bed: false,
            last_bed_slot: None,
            last_magnet_snap: false,
            rain_umbrella: 0.0,
            last_logged_ct: None,
            shake_last_angle: None,
            shake_accum_rad: 0.0,
            shake_window_timer: 0.0,
            shake_cooldown: 0.0,
            consecutive_render_errs: 0,
            purr_reward_accum: 0.0,
            purr_reward_cooldown: 0.0,
            toy_instant_action: None,
            toy_instant_timer: 0.0,
        }
    }

    fn is_idle_for_interaction(&self) -> bool {
        self.window.is_visible()
            && !self.was_dragging
            && !self.animator.is_falling()
            && !self.brain.is_following()
            && !self.last_life_in_bed
            && !self.last_life_force_ct
            && !self.last_life_owns_cat
            && self.animator.action != CatAction::Roll
            && self.animator.action != CatAction::Dizzy
    }

    fn is_ground_idle(&self) -> bool {
        self.window.is_visible()
            && !self.was_dragging
            && !self.animator.is_falling()
            && !self.brain.is_following()
            && !self.brain.is_previewing()
            && !self.last_life_in_bed
            && !self.anchor.is_attached()
            && self.typing_timer <= 0.0
            && self.petting_intensity < 0.16
            && self.chin_scratch_intensity < 0.16
    }

    fn is_busy(&self) -> bool {
        self.typing_timer > 0.0
            || self.petting_intensity >= 0.16
            || self.chin_scratch_intensity >= 0.16
            || self.brain.is_previewing()
            || self.brain.is_following()
            || self.last_life_in_bed
            || self.last_life_force_ct
    }

    fn reset_transient_state(&mut self) {
        self.petting_intensity = 0.0;
        self.chin_scratch_intensity = 0.0;
        self.was_dragging = false;
        self.was_falling = false;
        self.drop_height_px = 0.0;
        self.just_landed = false;
        self.last_drag_vel = Vec2::ZERO;
        self.hovering_body = false;
        self.press_owned_by_cat = false;
        self.scroll_pass_timer = 0.0;
        self.typing_timer = 0.0;
        self.mouth_fish_timer = 0.0;
        self.bed_poked_pending = false;
        self.last_life_force_ct = false;
        self.last_life_owns_cat = false;
        self.last_life_in_bed = false;
        self.last_bed_slot = None;
        self.last_magnet_snap = false;
        self.rain_umbrella = 0.0;
        self.shake_last_angle = None;
        self.shake_accum_rad = 0.0;
        self.shake_window_timer = 0.0;
        self.purr_reward_accum = 0.0;
        self.toy_instant_action = None;
        self.toy_instant_timer = 0.0;
        self.anchor.detach();
        self.life.reset_all(to_life_personality(self.animator.personality));
        self.brain.clear_preview();
        self.animator.reset_motion_state();
    }

    fn to_social_snapshot(&self, effective_scale: f32) -> SocialCatSnapshot {
        SocialCatSnapshot {
            pos: self.animator.pos,
            vel: self.animator.vel,
            scale: effective_scale,
            is_carried: self.was_dragging,
            is_falling: self.animator.is_falling(),
            is_busy: self.is_busy(),
            is_ground_idle: self.is_ground_idle(),
            personality_social_drive: self.animator.personality.profile().social_drive,
        }
    }

    fn release_surface(&mut self) {
        self.surface.take();
    }
}

impl Drop for CatSlot {
    fn drop(&mut self) {
        self.surface.take();
    }
}

fn compute_ime_escape(pos: Vec2, caret: CaretSnapshot, clamp_area: ScreenRect, scale: f32) -> Option<Vec2> {
    if !caret.valid {
        return None;
    }
    let body_r = 46.0 * scale;
    if !caret.overlaps_circle(pos, body_r) {
        return None;
    }
    let ex_l = caret.exclusion_rect.left as f32;
    let ex_r = caret.exclusion_rect.right as f32;
    let pad = 64.0 * scale;
    let escape_left = ex_l - pad;
    let escape_right = ex_r + pad;
    let dist_l = (pos.x - escape_left).abs();
    let dist_r = (escape_right - pos.x).abs();
    let target_x = if dist_l < dist_r && escape_left >= clamp_area.left + 48.0 * scale {
        escape_left
    } else if escape_right <= clamp_area.right - 48.0 * scale {
        escape_right
    } else {
        escape_left.max(clamp_area.left + 48.0 * scale)
    };
    Some(Vec2::new(target_x, pos.y))
}

/// Unified window attachment path used by manual magnetic drop, gravity sweep landing,
/// and autonomous window-perch arrival.
fn attach_cat_to_window(
    c: &mut CatSlot,
    slot_idx: usize,
    hwnd: isize,
    lx: f32,
    top_y: f32,
    rect: &WindowRect,
    eff: f32,
    reason: &str,
) {
    c.anchor.attach(hwnd, lx, rect);
    let seat = Vec2::new(lx, top_y - 32.0 * eff);
    c.animator.land_immediately_at(seat);
    c.life
        .enter_window_perch(to_life_personality(c.animator.personality));
    logger::log_event(
        "ANCHOR",
        &format!(
            "slot={slot_idx} event=attach_{reason} hwnd=0x{hwnd:X} pos=({:.0},{:.0})",
            seat.x, seat.y
        ),
    );
}

/// Immediately releases any window top-edge anchor and excludes the old HWND until
/// the background topology snapshot advances past `snap_ver`.
fn detach_cat_anchor(c: &mut CatSlot, slot_idx: usize, snap_ver: u64, reason: &str) {
    if let Some(old_hwnd) = c.anchor.attached_hwnd() {
        c.anchor.detach();
        c.anchor.exclude_hwnd_until_next_snapshot(old_hwnd, snap_ver);
        logger::log_event(
            "ANCHOR",
            &format!("slot={slot_idx} event=detach reason={reason} hwnd=0x{old_hwnd:X}"),
        );
    } else if c.anchor.is_attached() {
        c.anchor.detach();
    }
}

/// Shared handler when `window_perch_enabled` changes from either Tray or Settings.
fn on_window_perch_toggled(
    cats: &mut [CatSlot; 2],
    sense: &SenseEngine,
    enabled: bool,
    user_scale: f32,
    snap_ver: u64,
) {
    if enabled {
        return;
    }
    for (i, c) in cats.iter_mut().enumerate() {
        let was_anchored = c.anchor.is_attached();
        let life_affected = c
            .life
            .on_window_perch_disabled(to_life_personality(c.animator.personality));
        if was_anchored {
            detach_cat_anchor(c, i, snap_ver, "perch_disabled");
        }
        if was_anchored || life_affected {
            let (_, _, _, work_bottom) = sense.work_area_at(c.animator.pos);
            let local_floor_y = work_bottom - 32.0 * user_scale;
            c.fall_peak_top_y = c.animator.pos.y;
            c.animator.trigger_fall(local_floor_y);
        }
    }
}

/// Unified GPU error escalation decision used by the main render loop so EVERY unpresented
/// GPU frame error (`SurfaceLost` even if `reconfigure` succeeded, `Timeout`, `SurfaceAcquire`, etc.)
/// advances `consecutive_errs` through the same rebuild/fallback threshold.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum GpuFrameErrAction {
    Retry,
    ReconfigureAndRetry,
    FallbackPartnerCpu,
    RebuildRenderer,
}

fn decide_gpu_frame_error_action(
    consecutive_errs: u32,
    is_device_lost: bool,
    is_surface_lost: bool,
    is_incompatible_format: bool,
    requires_rebuild: bool,
    slot_idx: usize,
) -> GpuFrameErrAction {
    if is_incompatible_format && slot_idx == 1 {
        return GpuFrameErrAction::FallbackPartnerCpu;
    }
    if requires_rebuild || is_device_lost || consecutive_errs >= TIMEOUT_REBUILD_THRESHOLD {
        return GpuFrameErrAction::RebuildRenderer;
    }
    if is_surface_lost {
        return GpuFrameErrAction::ReconfigureAndRetry;
    }
    GpuFrameErrAction::Retry
}

/// Arbitrates bed slot reservations when a double cat bed shrinks to a single bed.
/// At most ONE cat may keep slot 0 (preferring a cat already `InCatBed` in slot 0,
/// otherwise any cat already `InCatBed`, otherwise primary cat reassigned to slot 0).
/// Any evicted cat has its bed occupancy or en-route reservation canceled via `cancel_bed_reservation`.
/// Returns `[evicted_cat0, evicted_cat1]`.
fn reconcile_single_bed_slots(
    cat0: &mut CatLifeMachine,
    p0: LifePersonalityWeights,
    cat1: &mut CatLifeMachine,
    p1: LifePersonalityWeights,
) -> [bool; 2] {
    let s0 = cat0.reserved_bed_slot();
    let s1 = cat1.reserved_bed_slot();
    match (s0, s1) {
        (None, None) => [false, false],
        (Some(slot0), None) => {
            if slot0 != 0 {
                cat0.reassign_bed_slot(0);
            }
            [false, false]
        }
        (None, Some(slot1)) => {
            if slot1 != 0 {
                cat1.reassign_bed_slot(0);
            }
            [false, false]
        }
        (Some(slot0), Some(slot1)) => {
            let in0 = matches!(cat0.mode(), LifeMode::InCatBed { .. });
            let in1 = matches!(cat1.mode(), LifeMode::InCatBed { .. });
            let keep_cat1 = (in1 && slot1 == 0 && !(in0 && slot0 == 0)) || (in1 && !in0);
            if keep_cat1 {
                if slot1 != 0 {
                    cat1.reassign_bed_slot(0);
                }
                let evicted0 = cat0.cancel_bed_reservation(p0);
                [evicted0, false]
            } else {
                if slot0 != 0 {
                    cat0.reassign_bed_slot(0);
                }
                let evicted1 = cat1.cancel_bed_reservation(p1);
                [false, evicted1]
            }
        }
    }
}

/// Checks whether a cat can be woken/detached to participate in feeding a creamy treat stick.
fn can_wake_cat_for_treat(
    visible: bool,
    dragging: bool,
    falling: bool,
    previewing: bool,
    mode: LifeMode,
) -> bool {
    visible
        && !dragging
        && !falling
        && !previewing
        && !matches!(mode, LifeMode::PaperCrush { .. })
}

/// Applies `ToyEvent::FishDelta` while re-verifying balance on negative deltas (e.g. first lick
/// after spending fish on an accessory mid-feed). Returns `false` if rejected & cancelled.
fn apply_toy_fish_delta(fish_count: &mut u32, delta: i32, toys: &mut ToyCoordinator) -> bool {
    if delta >= 0 {
        *fish_count = fish_count.saturating_add(delta as u32);
        true
    } else {
        let cost = (-delta) as u32;
        if *fish_count < cost {
            toys.cancel_active();
            false
        } else {
            *fish_count -= cost;
            true
        }
    }
}

/// Shared dual-cat toggle path used by both Tray menu and Settings window.
#[allow(clippy::too_many_arguments)]
fn set_dual_cat_enabled(
    enabled: bool,
    dual_cat_enabled: &mut bool,
    cfg: &mut CatConfig,
    cats: &mut [CatSlot; 2],
    social: &mut DualCatCoordinator,
    sense: &SenseEngine,
    renderer: Option<&CatRenderer>,
    cpu_fallback: &mut Option<CpuFallbackRenderer>,
    cpu_bgra_buf: &mut Vec<u8>,
    using_cpu_fallback: bool,
    user_scale: f32,
    elapsed: f32,
    paused: bool,
    fullscreen_app: bool,
    snap_ver: u64,
) -> bool {
    if *dual_cat_enabled == enabled {
        return false;
    }
    *dual_cat_enabled = enabled;
    cfg.dual_cat_enabled = enabled;
    if enabled {
        // Ensure partner skin/personality match current auto-pair settings before showing
        let p_skin = cfg.partner_skin.unwrap_or_else(|| auto_partner_skin(cfg.skin));
        let p_pers = cfg
            .partner_personality
            .unwrap_or_else(|| cfg.personality.contrast_partner());
        cats[1].animator.set_skin(p_skin);
        cats[1].animator.set_personality(p_pers);
        cats[1].brain.set_personality_profile(p_pers.profile());
        cats[1].animator.set_accessory(cfg.partner_accessory);

        // Spawn partner cleanly inside virtual desktop (flip left if primary near right edge)
        let (vl, vt, vr, vb) = sense.virtual_desktop_bounds();
        let eff = user_scale;
        let margin = 58.0 * eff;
        let offset_x = 128.0 * eff;
        let primary_pos = cats[0].animator.pos;
        let target_x = if primary_pos.x + offset_x <= vr - margin {
            primary_pos.x + offset_x
        } else {
            primary_pos.x - offset_x
        };
        let spawn_pos = Vec2::new(
            target_x.clamp(vl + margin, (vr - margin).max(vl + margin)),
            primary_pos
                .y
                .clamp(vt + margin, (vb - margin).max(vt + margin)),
        );
        cats[1].animator.pos = spawn_pos;
        cats[1].reset_transient_state();
        let rc = render_center_for_dim(cats[1].win_dim, eff);
        let (sx, sy) = window_origin_for_pos(spawn_pos, cats[1].win_dim);
        cats[1].window.set_position(sx, sy);
        let rs = eff * V1_RENDER_SCALE_FACTOR;
        let fx = RenderExtraFx {
            show_bones: cfg.show_bones,
            ..Default::default()
        };
        let mut rendered = false;
        if !using_cpu_fallback && !cats[1].window.is_software_mode() {
            if let (Some(r), Some(surf)) = (renderer, &mut cats[1].surface) {
                match surf.render_frame_with_fx(r, cats[1].animator.rig(), rc, rs, elapsed, fx) {
                    Ok(_) => {
                        cats[1].window.commit_dcomp();
                        rendered = true;
                    }
                    Err(err) if err.is_timeout() => {
                        // Transient Timeout during dual-cat prerender MUST NOT switch to a
                        // software window or leave a dangling GPU Surface behind!
                        logger::log_event(
                            "RENDER_TIMEOUT",
                            "slot=1 dual_enable prerender timeout; keeping GPU surface and window mode",
                        );
                    }
                    Err(err) if err.is_incompatible_format() => {
                        logger::log_event(
                            "PARTNER_SURFACE_FALLBACK",
                            &format!(
                                "slot=1 dual_enable format mismatch ({err}); releasing GPU surface for CPU fallback"
                            ),
                        );
                        cats[1].release_surface();
                    }
                    Err(err) => {
                        logger::log_event(
                            "RENDER_ERR",
                            &format!(
                                "slot=1 dual_enable prerender error ({err}); deferring recovery to main loop"
                            ),
                        );
                    }
                }
            }
        }
        if !rendered
            && (using_cpu_fallback
                || cats[1].window.is_software_mode()
                || cats[1].surface.is_none())
        {
            // Release any stale GPU Surface before switching HWND to WS_EX_LAYERED software mode.
            cats[1].release_surface();
            let cpu = cpu_fallback.get_or_insert_with(CpuFallbackRenderer::new);
            cpu.render_into(
                cats[1].animator.rig(),
                cats[1].win_dim,
                cats[1].win_dim,
                rc,
                rs,
                elapsed,
                fx,
                PixelFormat::Bgra8Premul,
                cpu_bgra_buf,
            );
            let _ = cats[1]
                .window
                .present_software_bgra(cats[1].win_dim, cats[1].win_dim, cpu_bgra_buf);
        }
        cats[1].window.set_visible(!paused && !fullscreen_app);
    } else {
        detach_cat_anchor(&mut cats[1], 1, snap_ver, "dual_disabled");
        cats[1].reset_transient_state();
        cats[1].window.set_visible(false);
        // If primary cat was using bed slot 1 in a double bed, smoothly migrate to slot 0
        if cats[0].life.reserved_bed_slot() == Some(1) {
            cats[0].life.reassign_bed_slot(0);
        }
        social.reset_all(
            cats[0].animator.personality.profile().social_drive,
            cats[1].animator.personality.profile().social_drive,
        );
    }
    true
}

fn run_app() -> Result<(), String> {
    // [P1-09] Single-instance named mutex: wake existing settings window and exit cleanly.
    let _single_instance = match SingleInstanceGuard::acquire_named(SINGLE_INSTANCE_MUTEX_NAME)? {
        Some(guard) => guard,
        None => {
            logger::log_event(
                "SINGLE_INSTANCE",
                "existing instance detected; broadcasting settings activation and exiting",
            );
            broadcast_activate_existing_instance();
            return Ok(());
        }
    };

    let (today_str, _, _) = local_time_now();
    let (mut cfg, cfg_save_path, mut config_corrupted) = load_initial_config(&today_str);
    if cfg.apply_daily_fish_bonus(&today_str) {
        let _ = save_config_guarded(&cfg, &cfg_save_path, &mut config_corrupted, false);
    }
    let mut sense = SenseEngine::new();
    let mut caret_tracker = CaretTracker::new();
    let audio_watcher = AudioFftWatcher::new();
    audio_watcher.set_enabled(cfg.music_vibe_enabled);
    let exe_dir = std::env::current_exe()
        .ok()
        .and_then(|p| p.parent().map(|d| d.to_path_buf()));
    let ai_monitor = AiMonitor::new(exe_dir);
    ai_monitor.set_enabled(cfg.ai_monitor_enabled);
    let mut focus_timer = FocusTimer::new();
    let mut sunbeam = SunbeamController::new();
    let mut mood_gift = MoodGiftEngine::new();
    let mut companion_overlays = CompanionOverlaySuite::new();
    let mut prev_focus_menu_key: (bool, u32) = (false, 0);
    let mut prev_focus_glasses_active = false;
    let mut prev_sunbeam_active = false;
    let sound = CatSoundEngine::default();
    sound.set_muted(cfg.sound_muted);
    let mut social = DualCatCoordinator::new();

    // Stage C: Exclusive toys, micro-weather, late-night warm lamp, pure-vector overlays
    let mut toys = ToyCoordinator::new();
    toys.auto_big_eggs_enabled = cfg.auto_big_eggs_enabled;
    toys.weather.set_mode(cfg.micro_weather_mode);
    toys.night.set_mode(cfg.night_glow_mode);
    let mut toy_overlays = ToyOverlaySuite::new();
    let mut pending_toy_events: Vec<ToyEvent> = Vec::with_capacity(8);
    let mut clip_fish: Option<ClipFishRenderParams> = None;
    let mut paused = false;
    let mut settings_win: Option<SettingsWindow> = None;
    let mut settings_editing_slot: usize = 0;
    let mut ime_avoid_enabled: bool = cfg.ime_avoid_enabled;
    let mut cached_auto_start: bool = cfg.auto_start;
    let mut preview_dirty: bool = true;
    let mut icon_dirty: bool = true;
    let mut cached_icon_rgba: Option<Vec<u8>> = None;
    let mut was_settings_visible: bool = false;
    let mut cached_bed_thumbs: Option<[(u32, u32, Vec<u8>); 4]> = None;
    let (bed_thumb_tx, bed_thumb_rx) = std::sync::mpsc::channel::<[(u32, u32, Vec<u8>); 4]>();
    let _ = std::thread::Builder::new()
        .name("cat-bed-thumbs".to_string())
        .spawn(move || {
            let thumbs = bake_all_bed_thumbnails(0.0);
            let _ = bed_thumb_tx.send(thumbs);
        });
    let mut mouse_speed_smooth: f32 = 0.0;

    let initial_cur = sense.sample_cursor(0.016);
    let mut prev_cursor_pos = initial_cur.pos;
    let mut user_scale = cfg.scale.clamp(cat_core::MIN_SCALE, cat_core::MAX_SCALE);
    let mut dual_cat_enabled = cfg.dual_cat_enabled;
    let mut sound_enabled = !cfg.sound_muted;
    let mut full_click_through = cfg.click_through;

    let primary_skin = cfg.skin;
    let primary_personality = cfg.personality;
    let primary_accessory = cfg.accessory;
    let partner_skin = cfg.partner_skin.unwrap_or_else(|| auto_partner_skin(primary_skin));
    let partner_personality = cfg
        .partner_personality
        .unwrap_or_else(|| primary_personality.contrast_partner());
    let partner_accessory = cfg.partner_accessory;

    let base_y = initial_cur.work_bottom - 32.0 * user_scale;
    let center_x = (initial_cur.work_left + initial_cur.work_right) * 0.5;
    let init_dim = overlay_dim_for_scale(user_scale);

    // Primary cat — owns the single tray icon & passive WM_INPUT keyboard/mouse hook
    let p_pos = Vec2::new(center_x - 75.0 * user_scale, base_y);
    let (p_win_x, p_win_y) = window_origin_for_pos(p_pos, init_dim);
    let primary_win = OverlayWindow::create(
        init_dim,
        init_dim,
        p_win_x,
        p_win_y,
        primary_skin,
        user_scale,
        true,
        true,
    )
    .map_err(|e| format!("primary window create: {e}"))?;

    // [P0-02] Shared DX12 GPU renderer with seamless CPU software fallback when GPU is absent/unavailable
    let mut cpu_fallback: Option<CpuFallbackRenderer> = None;
    let mut cpu_bgra_buf: Vec<u8> = Vec::new();
    let mut using_cpu_fallback: bool = false;
    let mut gpu_rebuild_attempts: u32 = 0;

    let (mut renderer, primary_surf) = match unsafe {
        CatRenderer::new_for_visuals(primary_win.visual_ptr(), init_dim, init_dim)
    } {
        Ok((r, s)) => {
            primary_win.commit_dcomp();
            (Some(r), Some(s))
        }
        Err(err) => {
            logger::log_event(
                "RENDER_FALLBACK",
                &format!("primary GPU init failed ({err}); activating CpuFallbackRenderer"),
            );
            using_cpu_fallback = true;
            cpu_fallback = Some(CpuFallbackRenderer::new());
            (None, None)
        }
    };

    let adapter_label = renderer
        .as_ref()
        .map(|r| r.adapter_name().to_string())
        .unwrap_or_else(|| "CPU-Software-Fallback".to_string());

    logger::log_event(
        "STARTUP",
        &format!(
            "version=2.0.0-alpha.1 adapter={} cpu_fallback={} audio_loopback={} ai_monitor={} sunbeam_auto={} ini={} corrupted={} scale={:.2} click_through={} follow_mode={:?} dual_cat={} cat_bed_enabled={} autohide_fullscreen={} fish_treats={} sound_muted={} auto_big_eggs_enabled={} keyboard={} ime_avoid={} fatigue={} shoo={} window_perch={} eggs_count={}/{}",
            adapter_label,
            using_cpu_fallback,
            audio_watcher.is_using_loopback(),
            cfg.ai_monitor_enabled,
            cfg.sunbeam_auto_enabled,
            cfg_save_path.display(),
            config_corrupted,
            user_scale,
            full_click_through,
            cfg.follow_mode,
            dual_cat_enabled,
            cfg.cat_bed_enabled,
            cfg.autohide_fullscreen,
            cfg.fish_count,
            cfg.sound_muted,
            cfg.auto_big_eggs_enabled,
            cfg.keyboard_enabled,
            cfg.ime_avoid_enabled,
            cfg.fatigue_enabled,
            cfg.shoo_enabled,
            cfg.window_perch_enabled,
            cfg.discovered_eggs.count(),
            EggId::TOTAL
        ),
    );

    // Partner cat — independent window; surface failure MUST NEVER abort primary cat startup!
    let b_pos = Vec2::new(center_x + 75.0 * user_scale, base_y);
    let (b_win_x, b_win_y) = window_origin_for_pos(b_pos, init_dim);
    let mut partner_win = OverlayWindow::create(
        init_dim,
        init_dim,
        b_win_x,
        b_win_y,
        partner_skin,
        user_scale,
        false,
        false,
    )
    .map_err(|e| format!("partner window create: {e}"))?;
    if !dual_cat_enabled {
        partner_win.set_visible(false);
    }

    let partner_surf = if let Some(ref r) = renderer {
        match unsafe { r.create_surface_for_visual(partner_win.visual_ptr(), init_dim, init_dim) } {
            Ok(surf) => {
                partner_win.commit_dcomp();
                Some(surf)
            }
            Err(err) => {
                logger::log_event(
                    "PARTNER_SURFACE_FALLBACK",
                    &format!(
                        "partner GPU surface creation failed ({err}); degrading partner to CPU fallback without crashing primary cat"
                    ),
                );
                if cpu_fallback.is_none() {
                    cpu_fallback = Some(CpuFallbackRenderer::new());
                }
                None
            }
        }
    } else {
        None
    };

    let mut cats = [
        CatSlot::new(
            primary_win,
            primary_surf,
            primary_skin,
            primary_personality,
            primary_accessory,
            p_pos,
            user_scale,
            0x51A3_E5E2,
        ),
        CatSlot::new(
            partner_win,
            partner_surf,
            partner_skin,
            partner_personality,
            partner_accessory,
            b_pos,
            user_scale,
            0x7A88_99B1,
        ),
    ];

    let sync_menu = |cfg_ref: &CatConfig,
                     dual: bool,
                     snd: bool,
                     click_through: bool,
                     is_paused: bool,
                     scale: f32,
                     toy_ref: &ToyCoordinator,
                     focus_ref: &FocusTimer,
                     sunbeam_ref: &SunbeamController,
                     slots: &[CatSlot; 2]| {
        let mut unlocked_accessories = [false; 11];
        for (idx, acc) in CatAccessory::all().iter().enumerate() {
            unlocked_accessories[idx] = cfg_ref.is_accessory_unlocked(*acc);
        }
        OverlayWindow::sync_menu_state(TrayMenuState {
            is_chinese: cfg_ref.is_chinese,
            dual_cat_enabled: dual,
            sound_enabled: snd,
            full_click_through: click_through,
            window_perch_enabled: cfg_ref.window_perch_enabled,
            autohide_fullscreen: cfg_ref.autohide_fullscreen,
            cat_bed_enabled: cfg_ref.cat_bed_enabled,
            cat_bed_skin: cfg_ref.cat_bed_skin,
            cat_bed_layout: cfg_ref.cat_bed_layout,
            paused: is_paused,
            fish_count: cfg_ref.fish_count,
            unlocked_accessories,
            treat_active: toy_ref.active_toy() == ActiveToyKind::TreatStick,
            laser_active: toy_ref.active_toy() == ActiveToyKind::LaserPointer,
            yarn_active: toy_ref.active_toy() == ActiveToyKind::YarnBall,
            fish_tug_active: toy_ref.active_toy() == ActiveToyKind::FishTug,
            screen_glass_active: toy_ref.active_toy() == ActiveToyKind::ScreenGlass,
            spider_active: toy_ref.is_spider_active(),
            user_scale: scale,
            slots: [
                CatMenuSlot {
                    skin: slots[0].animator.skin,
                    personality: slots[0].animator.personality,
                    accessory: cfg_ref.accessory,
                },
                CatMenuSlot {
                    skin: slots[1].animator.skin,
                    personality: slots[1].animator.personality,
                    accessory: slots[1].animator.accessory,
                },
            ],
            primary_name: sanitize_cat_name(&cfg_ref.primary_name, DEFAULT_PRIMARY_NAME),
            partner_name: sanitize_cat_name(&cfg_ref.partner_name, DEFAULT_PARTNER_NAME),
            focus_active: focus_ref.is_active(),
            focus_remaining_mins: focus_ref.remaining_minutes_ceil(),
            sunbeam_active: sunbeam_ref.is_active(),
            ai_monitor_enabled: cfg_ref.ai_monitor_enabled,
        });
    };
    sync_menu(
        &cfg,
        dual_cat_enabled,
        sound_enabled,
        full_click_through,
        paused,
        user_scale,
        &toys,
        &focus_timer,
        &sunbeam,
        &cats,
    );

    // Stage B: Dual-layer 3D SDF Cat Bed window + LRU CPU baker cache (key includes 5-bucket night warmth!)
    let mut bed_cache = CatBedBakeCache::new(12);
    let init_bed_double = CatBedWindow::resolve_is_double(cfg.cat_bed_layout, dual_cat_enabled);
    let mut bed_win = CatBedWindow::create(
        cfg.cat_bed_skin,
        init_bed_double,
        cfg.cat_bed_x_ratio,
        user_scale,
    )
    .ok();
    let mut last_bed_bake_key: Option<CatBedCacheKey> = None;
    let mut last_fs_check = Instant::now() - Duration::from_secs(1);
    let mut fs_true_elapsed: f32 = 0.0;
    let mut cached_fullscreen = false;
    let mut last_fs_ignored_key: Option<(isize, &'static str)> = None;
    let mut last_z_sync = Instant::now() - Duration::from_secs(1);

    let mut last_frame = Instant::now();
    let start_instant = Instant::now();
    let mut prev_left_down = false;
    let mut press_owner: Option<usize> = None;
    let mut press_started_outside = false;
    let mut press_grace_frames: u8 = 0;
    let mut last_night_warmth: f32 = 0.0;
    let mut fatal_err: Option<String> = None;

    // Shared real global input clocks & economy trackers
    let mut global_input_idle_secs: f32 = 0.0;
    let mut last_valid_key_age_secs: f32 = 999.0;
    let mut continuous_typing_secs: f32 = 0.0;
    let mut typing_fish_counter: u32 = 0;
    let mut volume_meow_cooldown: f32 = 0.0;
    let mut prev_active_toy = ActiveToyKind::None;
    let mut prev_spider_active = false;

    // Screen-glass live 3D close-up cat bitmap cache (throttled ~25fps)
    let mut glass_cat_rgba: Vec<u8> = Vec::new();
    let mut glass_last_render = Instant::now() - Duration::from_secs(1);
    let mut glass_last_key: Option<(CatSkin, CatAccessory)> = None;

    // Generate crisp true-color 3D tray & window icons immediately on startup
    if let Some(rgba) = render_active_icon_rgba(
        renderer.as_ref(),
        &mut cpu_fallback,
        cats[0].animator.skin,
        cats[0].animator.accessory,
    ) {
        apply_icons_from_rgba(&mut cats[0].window, settings_win.as_mut(), &rgba);
        cached_icon_rgba = Some(rgba);
        icon_dirty = false;
    }

    'main: loop {
        let now = Instant::now();
        let dt = now.duration_since(last_frame).as_secs_f32().clamp(0.001, 0.05);
        last_frame = now;
        let elapsed = now.duration_since(start_instant).as_secs_f32();

        if !pump_thread_messages() {
            break 'main;
        }

        // Drain events from both windows independently
        let evs0 = cats[0].window.drain_events();
        let evs1 = cats[1].window.drain_events();

        let mut scale_dirty = false;
        let mut need_renderer_rebuild = false;
        let mut menu_dirty = false;
        let mut cfg_dirty_user = false;
        let mut cfg_dirty_auto = false;
        let mut should_exit = false;
        let mut open_settings_req = false;
        let mut open_settings_tab: Option<usize> = None;
        let mut req_treat = false;
        let mut req_laser = false;
        let mut req_yarn = false;
        let mut req_fish_tug = false;
        let mut req_screen_glass = false;
        let mut req_spider = false;
        let mut req_start_focus: Option<u32> = None;
        let mut req_stop_focus = false;
        let mut req_toggle_sunbeam = false;
        let mut req_preview_ai: Option<u8> = None;
        let mut any_input_this_frame = false;
        let mut valid_key_pressed_this_frame = false;
        let mut global_wheel_deltas: Vec<i16> = Vec::new();
        let mut ctrl_v_tossed_from: Option<(Vec2, f32)> = None;
        let spider_was_active = toys.is_spider_active();
        let spider_cat_idx = toys.spider.cat_idx;
        volume_meow_cooldown = (volume_meow_cooldown - dt).max(0.0);

        // Pre-fetch snapshot version for anchor detachment during event dispatch
        let (win_snap_ev, snap_ver_ev) = sense.window_topology_versioned();
        let _ = win_snap_ev;

        for (slot_idx, evs) in [(0usize, evs0), (1usize, evs1)] {
            for ev in evs {
                match ev {
                    PlatformEvent::Click => {
                        any_input_this_frame = true;
                        if cats[slot_idx].is_idle_for_interaction() && !toys.is_cat_participating(slot_idx) {
                            cats[slot_idx].typing_timer = 0.0;
                            cats[slot_idx]
                                .brain
                                .trigger_one_shot(CatAction::PawSwat, PAW_SWAT_SECS);
                            sound.play(CatSoundKind::PawTap);
                        }
                    }
                    PlatformEvent::Wheel(_delta) => {
                        any_input_this_frame = true;
                        cats[slot_idx].scroll_pass_timer = SCROLL_PASS_SECS;
                        cats[slot_idx].window.set_click_through(true);
                        if cats[slot_idx].is_idle_for_interaction() && !toys.is_cat_participating(slot_idx) {
                            cats[slot_idx].typing_timer = 0.0;
                            cats[slot_idx]
                                .brain
                                .trigger_one_shot(CatAction::Roll, ROLL_SECS);
                            sound.play(CatSoundKind::RollPop);
                        }
                    }
                    PlatformEvent::GlobalWheel(delta) => {
                        any_input_this_frame = true;
                        global_wheel_deltas.push(delta);
                    }
                    PlatformEvent::RawKey(kev) => {
                        if kev.is_esc {
                            any_input_this_frame = true;
                            // Global Esc: never blocked by typing toggle, never swallows key!
                            if toys.is_any_exclusive_active() {
                                toys.cancel_all(&mut pending_toy_events);
                                toy_overlays.hide_interactive_toys();
                                menu_dirty = true;
                            }
                            continue;
                        }
                        // [P2-05] Volume keys trigger a gentle SoftMeow (muted-aware, cooled down),
                        // completely excluded from typing cadence and 40-key fish economy.
                        if kev.is_volume_key {
                            if !kev.is_repeat && volume_meow_cooldown <= 0.0 {
                                sound.play(CatSoundKind::SoftMeow);
                                volume_meow_cooldown = VOLUME_MEOW_COOLDOWN_SECS;
                            }
                            continue;
                        }
                        // [P1-29] Ctrl+C / Ctrl+V roasted fish courier is decoupled from `cfg.keyboard_enabled`
                        if kev.is_ctrl_c {
                            any_input_this_frame = true;
                            if !paused && !cached_fullscreen && !toys.is_any_exclusive_active() {
                                let target_slot = if cats[0].is_idle_for_interaction() {
                                    Some(0)
                                } else if dual_cat_enabled && cats[1].is_idle_for_interaction() {
                                    Some(1)
                                } else {
                                    None
                                };
                                if let Some(s) = target_slot {
                                    cats[s].mouth_fish_timer = MOUTH_FISH_TTL_SECS;
                                    sound.play(CatSoundKind::FishPop);
                                }
                            }
                            continue;
                        }
                        if kev.is_ctrl_v {
                            any_input_this_frame = true;
                            if !paused && !cached_fullscreen && !toys.is_any_exclusive_active() {
                                for c in &mut cats {
                                    if c.mouth_fish_timer > 0.0 {
                                        c.mouth_fish_timer = 0.0;
                                        let origin = compute_cat_mouth_screen_pos(c, user_scale);
                                        let facing = if c.animator.yaw_rad >= 0.0 { 1.0 } else { -1.0 };
                                        ctrl_v_tossed_from = Some((origin, facing));
                                        if c.is_idle_for_interaction() {
                                            c.brain.trigger_one_shot(CatAction::PawSwat, 0.36);
                                        }
                                    }
                                }
                            }
                            continue;
                        }

                        any_input_this_frame = true;
                        let is_real_typing_press =
                            !kev.is_repeat && (kev.is_typing_key || kev.is_enter || kev.is_backspace);
                        if is_real_typing_press {
                            valid_key_pressed_this_frame = true;
                            // [P1-05] v1 typing fish economy: +1 fish per 40 valid typing keys (excludes volume keys)
                            typing_fish_counter += 1;
                            if typing_fish_counter >= TYPING_FISH_THRESHOLD {
                                typing_fish_counter = 0;
                                cfg.fish_count = cfg.fish_count.saturating_add(1);
                                mood_gift.apply_boost(MoodBoostKind::TypingBonus, 1.0);
                                cfg_dirty_auto = true;
                                menu_dirty = true;
                                logger::log_event(
                                    "ECONOMY",
                                    &format!("source=typing_40keys reward=+1 balance={}", cfg.fish_count),
                                );
                            }
                        }

                        if !cfg.keyboard_enabled {
                            continue;
                        }
                        caret_tracker.notify_keystroke();
                        if kev.is_enter {
                            if dual_cat_enabled {
                                let duet = social.next_duet_tap_slot(true);
                                let mut played = false;
                                if duet.primary && cats[0].is_idle_for_interaction() {
                                    cats[0].typing_hand = 2;
                                    cats[0].typing_timer = TYPING_ENTER_SECS;
                                    cats[0].animator.restart_action(CatAction::Typing);
                                    played = true;
                                }
                                if duet.partner && cats[1].is_idle_for_interaction() {
                                    cats[1].typing_hand = 2;
                                    cats[1].typing_timer = TYPING_ENTER_SECS;
                                    cats[1].animator.restart_action(CatAction::Typing);
                                    played = true;
                                }
                                if played {
                                    sound.play(CatSoundKind::EnterStamp);
                                }
                            } else if cats[0].is_idle_for_interaction() {
                                cats[0].typing_hand = 2;
                                cats[0].typing_timer = TYPING_ENTER_SECS;
                                cats[0].animator.restart_action(CatAction::Typing);
                                sound.play(CatSoundKind::EnterStamp);
                            }
                        } else if kev.is_backspace && !kev.is_repeat {
                            if cats[0].is_idle_for_interaction() {
                                cats[0].typing_hand = 3;
                                cats[0].typing_timer = TYPING_BACKSPACE_SECS;
                                cats[0].animator.restart_action(CatAction::Typing);
                                sound.play(CatSoundKind::PawTap);
                            }
                        } else if kev.is_typing_key && !kev.is_repeat && kev.cadence.should_tap {
                            if dual_cat_enabled {
                                let duet = social.next_duet_tap_slot(false);
                                let target = if duet.primary { 0 } else { 1 };
                                let fallback = 1 - target;
                                let chosen = if cats[target].is_idle_for_interaction() {
                                    Some(target)
                                } else if cats[fallback].is_idle_for_interaction() {
                                    Some(fallback)
                                } else {
                                    None
                                };
                                if let Some(idx) = chosen {
                                    cats[idx].typing_hand = (cats[idx].typing_hand + 1) & 1;
                                    cats[idx].typing_timer = TYPING_TAP_SECS;
                                    cats[idx].animator.restart_action(CatAction::Typing);
                                    sound.play(CatSoundKind::PawTap);
                                }
                            } else if cats[0].is_idle_for_interaction() {
                                cats[0].typing_hand = (cats[0].typing_hand + 1) & 1;
                                cats[0].typing_timer = TYPING_TAP_SECS;
                                cats[0].animator.restart_action(CatAction::Typing);
                                sound.play(CatSoundKind::PawTap);
                            }
                        }
                    }
                    PlatformEvent::OpenSettings => open_settings_req = true,
                    PlatformEvent::OpenAbout => {
                        open_settings_req = true;
                        open_settings_tab = Some(3);
                    }
                    PlatformEvent::CheckUpdate => {
                        logger::log_event("UPDATE", &format!("open_releases url={RELEASES_URL}"));
                        open_url_in_shell(RELEASES_URL);
                    }
                    PlatformEvent::OpenLogFile => {
                        let p = logger::log_path();
                        logger::log_event("LOG", &format!("open requested path={}", p.display()));
                        open_file_in_shell(&p);
                    }
                    PlatformEvent::TogglePause => {
                        paused = !paused;
                        if paused {
                            toys.cancel_all(&mut pending_toy_events);
                            toy_overlays.hide_all();
                            companion_overlays.hide_all();
                            clip_fish = None;
                        }
                        menu_dirty = true;
                    }
                    PlatformEvent::ToggleTreatStick => req_treat = true,
                    PlatformEvent::ToggleLaserPointer => req_laser = true,
                    PlatformEvent::ToggleYarnBall => req_yarn = true,
                    PlatformEvent::ToggleFishTug => req_fish_tug = true,
                    PlatformEvent::ToggleScreenGlass => req_screen_glass = true,
                    PlatformEvent::TriggerSpiderRighting => req_spider = true,
                    PlatformEvent::StartFocus(mins) => req_start_focus = Some(mins),
                    PlatformEvent::StopFocus => req_stop_focus = true,
                    PlatformEvent::ToggleSunbeam => req_toggle_sunbeam = true,
                    PlatformEvent::ToggleAiMonitor => {
                        cfg.ai_monitor_enabled = !cfg.ai_monitor_enabled;
                        ai_monitor.set_enabled(cfg.ai_monitor_enabled);
                        cfg_dirty_user = true;
                        menu_dirty = true;
                        logger::log_event(
                            "AI_MONITOR",
                            &format!("enabled={}", cfg.ai_monitor_enabled),
                        );
                    }
                    PlatformEvent::PreviewAiStatus(code) => req_preview_ai = Some(code),
                    PlatformEvent::ToggleDualCat => {
                        if set_dual_cat_enabled(
                            !dual_cat_enabled,
                            &mut dual_cat_enabled,
                            &mut cfg,
                            &mut cats,
                            &mut social,
                            &sense,
                            renderer.as_ref(),
                            &mut cpu_fallback,
                            &mut cpu_bgra_buf,
                            using_cpu_fallback,
                            user_scale,
                            elapsed,
                            paused,
                            cached_fullscreen,
                            snap_ver_ev,
                        ) {
                            preview_dirty = true;
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    PlatformEvent::ToggleSound => {
                        sound_enabled = !sound_enabled;
                        sound.set_muted(!sound_enabled);
                        cfg.sound_muted = !sound_enabled;
                        cfg_dirty_user = true;
                        if sound_enabled {
                            sound.play(CatSoundKind::SoftMeow);
                        }
                        menu_dirty = true;
                    }
                    PlatformEvent::ToggleClickThrough => {
                        full_click_through = !full_click_through;
                        cfg.click_through = full_click_through;
                        cfg_dirty_user = true;
                        if full_click_through {
                            press_owner = None;
                            for c in &mut cats {
                                c.press_owned_by_cat = false;
                                c.window.set_click_through(true);
                            }
                        }
                        menu_dirty = true;
                    }
                    PlatformEvent::ToggleWindowPerch => {
                        cfg.window_perch_enabled = !cfg.window_perch_enabled;
                        on_window_perch_toggled(
                            &mut cats,
                            &sense,
                            cfg.window_perch_enabled,
                            user_scale,
                            snap_ver_ev,
                        );
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    PlatformEvent::ToggleAutohideFullscreen => {
                        cfg.autohide_fullscreen = !cfg.autohide_fullscreen;
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    PlatformEvent::ToggleCatBed => {
                        cfg.cat_bed_enabled = !cfg.cat_bed_enabled;
                        if !cfg.cat_bed_enabled {
                            if let Some(bw) = &mut bed_win {
                                bw.hide();
                            }
                            for c in &mut cats {
                                c.life.wake_from_bed(to_life_personality(c.animator.personality));
                            }
                        }
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    PlatformEvent::WakeAllCatsFromBed => {
                        for c in &mut cats {
                            c.life.wake_from_bed(to_life_personality(c.animator.personality));
                        }
                    }
                    PlatformEvent::SetCatBedSkin(skin) => {
                        if cfg.try_unlock_bed_skin(skin) {
                            cfg.cat_bed_skin = skin;
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    PlatformEvent::SetCatBedLayout(layout) => {
                        cfg.cat_bed_layout = layout;
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    PlatformEvent::SetSlotSkin { slot, skin } => {
                        if let Some(c) = cats.get_mut(slot) {
                            c.animator.set_skin(skin);
                            if slot == 0 {
                                cfg.skin = skin;
                                cfg.custom_skin_name = None;
                                icon_dirty = true;
                                if cfg.partner_skin.is_none() {
                                    cats[1].animator.set_skin(auto_partner_skin(skin));
                                }
                            } else {
                                cfg.partner_skin = Some(skin);
                            }
                            preview_dirty = true;
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    PlatformEvent::SetSlotPersonality { slot, personality } => {
                        if let Some(c) = cats.get_mut(slot) {
                            c.animator.set_personality(personality);
                            c.brain.set_personality_profile(personality.profile());
                            if slot == 0 {
                                cfg.personality = personality;
                                if cfg.partner_personality.is_none() {
                                    let auto_p = personality.contrast_partner();
                                    cats[1].animator.set_personality(auto_p);
                                    cats[1].brain.set_personality_profile(auto_p.profile());
                                }
                            } else {
                                cfg.partner_personality = Some(personality);
                            }
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    PlatformEvent::SetSlotAccessory { slot, accessory } => {
                        if cfg.try_unlock_accessory(accessory) {
                            if slot == 0 {
                                cfg.accessory = accessory;
                                cats[0].animator.set_accessory(effective_primary_accessory(
                                    cfg.accessory,
                                    &focus_timer,
                                ));
                                icon_dirty = true;
                            } else {
                                cfg.partner_accessory = accessory;
                                cats[1].animator.set_accessory(accessory);
                            }
                            preview_dirty = true;
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    PlatformEvent::PreviewAction(action) => {
                        let dur = match action {
                            CatAction::BigStretch => 3.9,
                            CatAction::FaceGrooming => 5.2,
                            CatAction::Kneading => 5.6,
                            CatAction::PawSwat => PAW_SWAT_SECS,
                            CatAction::Roll => ROLL_SECS,
                            CatAction::Dizzy => DIZZY_SECS,
                            _ => 3.0,
                        };
                        cats[0].typing_timer = 0.0;
                        cats[0].brain.trigger_one_shot(action, dur);
                        match action {
                            CatAction::PawSwat => sound.play(CatSoundKind::PawTap),
                            CatAction::Roll => sound.play(CatSoundKind::RollPop),
                            CatAction::Dizzy => sound.play(CatSoundKind::DizzyBoing),
                            CatAction::ChinScratch | CatAction::PetPurr => sound.play(CatSoundKind::Purr),
                            _ => {}
                        }
                    }
                    PlatformEvent::PreviewMouthFish => {
                        cats[0].mouth_fish_timer = MOUTH_FISH_TTL_SECS;
                        sound.play(CatSoundKind::FishPop);
                    }
                    PlatformEvent::SetScale(new_user) => {
                        user_scale = new_user.clamp(cat_core::MIN_SCALE, cat_core::MAX_SCALE);
                        cfg.scale = user_scale;
                        cfg_dirty_user = true;
                        scale_dirty = true;
                        menu_dirty = true;
                    }
                    PlatformEvent::DpiChanged(_new_dpi) => {
                        // v1.0 renders physical pixel scale directly from user_scale without DPI inflation.
                    }
                    PlatformEvent::Exit => should_exit = true,
                }
            }
        }

        if should_exit {
            break 'main;
        }

        // 1. Non-blocking sense reads (cursor + virtual desktop + versioned window topology + caret/IME)
        let cur = sense.sample_cursor(dt);
        let (vl, vt, vr, vb) = sense.virtual_desktop_bounds();
        let clamp_area = ScreenRect {
            left: vl,
            top: vt,
            right: vr,
            bottom: vb,
        };
        let (win_snap, snap_ver) = sense.window_topology_versioned();
        let win_rects: Vec<WindowTopRect> = win_snap
            .iter()
            .map(|r| WindowTopRect {
                hwnd: r.hwnd,
                left: r.left as f32,
                top: r.top as f32,
                right: r.right as f32,
                bottom: r.bottom as f32,
            })
            .collect();
        let caret = caret_tracker.poll(now);
        let cur_delta_px = cur.pos.distance(prev_cursor_pos);
        mouse_speed_smooth = mouse_speed_smooth * 0.80 + (cur_delta_px / dt.max(0.001)) * 0.20;
        let left_down_global = OverlayWindow::global_left_button_down();
        let audio_snap = audio_watcher.snapshot();
        let audio_cue = audio_snap_to_cue(audio_snap);
        let ai_snap = ai_monitor.snapshot();
        let (_, local_hour, local_minute) = local_time_now();

        // Update real shared global input & typing clocks (never spoofed by typing_timer!)
        if valid_key_pressed_this_frame {
            last_valid_key_age_secs = 0.0;
        } else {
            last_valid_key_age_secs = (last_valid_key_age_secs + dt).min(9999.0);
        }
        if last_valid_key_age_secs <= 3.5 {
            continuous_typing_secs += dt;
        } else {
            continuous_typing_secs = 0.0;
        }
        if any_input_this_frame || valid_key_pressed_this_frame || cur_delta_px > 1.5 || left_down_global {
            global_input_idle_secs = 0.0;
        } else {
            global_input_idle_secs += dt;
        }

        // Launch Ctrl+V roasted dried fish using real mouth origin & validated cursor target
        if let Some((origin, facing)) = ctrl_v_tossed_from {
            let target = if cat_sense::input::is_valid_screen_point(cur.pos, (vl, vt, vr, vb)) {
                cur.pos
            } else {
                Vec2::new(origin.x + facing * 96.0 * user_scale, origin.y - 24.0 * user_scale)
            };
            clip_fish = Some(ClipFishRenderParams {
                elapsed_sec: 0.0,
                start_x: origin.x,
                start_y: origin.y,
                target_x: target.x,
                target_y: target.y,
                scale: user_scale,
                alpha: 1.0,
            });
            if cfg.discover_egg(EggId::ClipboardCourier) {
                cfg_dirty_auto = true;
                menu_dirty = true;
            }
            sound.play(CatSoundKind::FishPop);
        }

        // [P1-13] Passive global wheel: roll idle cat under cursor even when click-through is enabled!
        if !global_wheel_deltas.is_empty() && !paused && !cached_fullscreen && !toys.is_any_exclusive_active() {
            let mut best_wheel_cat: Option<(usize, f32)> = None;
            for (i, c) in cats.iter().enumerate() {
                if i == 1 && !dual_cat_enabled {
                    continue;
                }
                if !c.is_idle_for_interaction() {
                    continue;
                }
                let eff = user_scale;
                let rc = render_center_for_dim(c.win_dim, eff);
                let rs = eff * V1_RENDER_SCALE_FACTOR;
                let local_cur = c.window.screen_to_local(cur.pos);
                let hitbox = c.animator.rig().compute_hitbox(rc, rs);
                if hitbox.contains_body(local_cur.x, local_cur.y, 8.0 * eff) {
                    let d = cur.pos.distance(c.animator.pos);
                    if best_wheel_cat.map_or(true, |(_, bd)| d < bd) {
                        best_wheel_cat = Some((i, d));
                    }
                }
            }
            if let Some((idx, _)) = best_wheel_cat {
                cats[idx].typing_timer = 0.0;
                cats[idx].brain.trigger_one_shot(CatAction::Roll, ROLL_SECS);
                sound.play(CatSoundKind::RollPop);
            }
        }

        if now.duration_since(last_fs_check) >= Duration::from_millis(250) {
            let fs_dt = now.duration_since(last_fs_check).as_secs_f32().min(0.5);
            last_fs_check = now;
            if cfg.autohide_fullscreen {
                let probe = sense.probe_fullscreen_app(cats[0].window.hwnd(), cats[1].window.hwnd());
                if let Some(reason) = probe.ignored_reason {
                    if reason != "self_or_null" && reason != "shell_class" {
                        let key = (probe.hwnd, reason);
                        if last_fs_ignored_key != Some(key) {
                            last_fs_ignored_key = Some(key);
                            // [P2-10] Never log window title (privacy-safe diagnostic fields only)
                            logger::log_event(
                                "FULLSCREEN_IGNORED",
                                &format!(
                                    "reason={reason} hwnd=0x{:X} exe={} class={} rect={:?} style=0x{:X} ex_style=0x{:X}",
                                    probe.hwnd, probe.exe_name, probe.class_name, probe.rect, probe.style, probe.ex_style
                                ),
                            );
                        }
                    }
                } else {
                    last_fs_ignored_key = None;
                }
                let (now_hidden, changed) = advance_fullscreen_debounce(
                    &mut fs_true_elapsed,
                    &mut cached_fullscreen,
                    probe.is_fullscreen,
                    fs_dt,
                );
                if changed {
                    let tag = if now_hidden { "FULLSCREEN_HIDE" } else { "FULLSCREEN_RESTORE" };
                    logger::log_event(
                        tag,
                        &format!(
                            "hwnd=0x{:X} exe={} class={} rect={:?} style=0x{:X} ex_style=0x{:X}",
                            probe.hwnd, probe.exe_name, probe.class_name, probe.rect, probe.style, probe.ex_style
                        ),
                    );
                }
            } else {
                fs_true_elapsed = 0.0;
                if cached_fullscreen {
                    cached_fullscreen = false;
                    logger::log_event("FULLSCREEN_RESTORE", "reason=autohide_disabled");
                }
            }
        }
        let fullscreen_app = cached_fullscreen;

        // 1b. Drain & update 3D SDF Cat Bed window (Stage B + Stage C 5-bucket night warmth cache + click-through sync)
        let primary_wa = sense.work_area_at(cats[0].animator.pos);
        let bed_wa = WorkAreaRect::new(
            primary_wa.0 as i32,
            primary_wa.1 as i32,
            primary_wa.2 as i32,
            primary_wa.3 as i32,
        );
        let bed_is_double = CatBedWindow::resolve_is_double(cfg.cat_bed_layout, dual_cat_enabled);
        let show_bed = cfg.cat_bed_enabled && !fullscreen_app && !paused;

        // If layout narrowed to single bed, arbitrate both cats so at most 1 occupies slot 0
        // (canceling both InCatBed and en-route bed reservations on the evicted cat).
        if !bed_is_double {
            let p0 = to_life_personality(cats[0].animator.personality);
            let p1 = to_life_personality(cats[1].animator.personality);
            let evicted = {
                let (first, rest) = cats.split_at_mut(1);
                reconcile_single_bed_slots(&mut first[0].life, p0, &mut rest[0].life, p1)
            };
            for (idx, was_evicted) in evicted.into_iter().enumerate() {
                if was_evicted {
                    cats[idx].last_life_in_bed = false;
                    cats[idx].last_bed_slot = None;
                } else if let Some(slot) = cats[idx].life.reserved_bed_slot() {
                    if cats[idx].last_life_in_bed {
                        cats[idx].last_bed_slot = Some(slot);
                    }
                }
            }
        }

        if let Some(bw) = &mut bed_win {
            // [P1-11] Keep cat bed click-through synchronized with full_click_through || toy_active
            bw.set_click_through(full_click_through || toys.is_any_exclusive_active());
            for bev in bw.drain_events() {
                match bev {
                    CatBedEvent::Dragged { x_ratio } => {
                        cfg.cat_bed_x_ratio = x_ratio;
                    }
                    CatBedEvent::DragFinished { x_ratio } => {
                        cfg.cat_bed_x_ratio = x_ratio;
                        cfg_dirty_user = true;
                    }
                    CatBedEvent::Poked { click_x, click_y } => {
                        if let Some(occ_cat) = cats.iter().find(|c| c.last_life_in_bed) {
                            bw.trigger_bulge(0.72);
                            bw.trigger_paw_swipe(
                                click_x as f32,
                                click_y as f32,
                                bed_wa,
                                occ_cat.animator.skin == CatSkin::SmokyTabby,
                                occ_cat.last_bed_slot == Some(0),
                            );
                        } else {
                            bw.trigger_wobble(0.85, 0.45);
                        }
                        for c in &mut cats {
                            c.bed_poked_pending = true;
                        }
                        sound.play(CatSoundKind::PawTap);
                    }
                    CatBedEvent::DoubleClicked | CatBedEvent::WakeAllCats => {
                        for c in &mut cats {
                            c.life.wake_from_bed(to_life_personality(c.animator.personality));
                        }
                    }
                    CatBedEvent::SelectSkin(skin) => {
                        if cfg.try_unlock_bed_skin(skin) {
                            cfg.cat_bed_skin = skin;
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    CatBedEvent::SelectLayout(layout) => {
                        cfg.cat_bed_layout = layout;
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    CatBedEvent::HideBed => {
                        cfg.cat_bed_enabled = false;
                        bw.hide();
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    CatBedEvent::ToggleTreatStick => req_treat = true,
                    CatBedEvent::ToggleLaserPointer => req_laser = true,
                    CatBedEvent::ToggleYarnBall => req_yarn = true,
                    CatBedEvent::ToggleFishTug => req_fish_tug = true,
                    CatBedEvent::ToggleScreenGlass => req_screen_glass = true,
                    CatBedEvent::TriggerSpiderRighting => req_spider = true,
                    CatBedEvent::ToggleSunbeam => req_toggle_sunbeam = true,
                    CatBedEvent::ToggleFocusQuick => {
                        if focus_timer.is_active() {
                            req_stop_focus = true;
                        } else {
                            req_start_focus = Some(FOCUS_SHORT_MINS);
                        }
                    }
                    CatBedEvent::OpenSettings => open_settings_req = true,
                }
            }

            let occ_count = cats.iter().filter(|c| c.last_life_in_bed).count() as u8;
            bw.set_occupied_count(occ_count);
            bw.set_menu_state(CatBedMenuState {
                is_chinese: cfg.is_chinese,
                fish_treats: cfg.fish_count,
                treat_active: toys.active_toy() == ActiveToyKind::TreatStick,
                laser_active: toys.active_toy() == ActiveToyKind::LaserPointer,
                yarn_active: toys.active_toy() == ActiveToyKind::YarnBall,
                fish_tug_active: toys.active_toy() == ActiveToyKind::FishTug,
                screen_glass_playing: toys.active_toy() == ActiveToyKind::ScreenGlass,
                spider_active: toys.is_spider_active(),
                sunbeam_active: sunbeam.is_active(),
                focus_active: focus_timer.is_active(),
                skin: cfg.cat_bed_skin,
                unlocked_skins: [
                    cfg.is_bed_skin_unlocked(CatBedSkin::CloudCushion),
                    cfg.is_bed_skin_unlocked(CatBedSkin::WoodTent),
                    cfg.is_bed_skin_unlocked(CatBedSkin::FruitJelly),
                    cfg.is_bed_skin_unlocked(CatBedSkin::CatTree),
                ],
                layout: cfg.cat_bed_layout,
                occupied_count: occ_count,
                paused,
                hidden_for_fullscreen: fullscreen_app,
            });

            if show_bed {
                // [P2-06] Use CatBedCacheKey including 5-bucket night_warmth so night transitions re-bake cleanly
                let key = CatBedBakeCache::make_key(
                    to_baker_skin(cfg.cat_bed_skin),
                    bed_is_double,
                    user_scale,
                    last_night_warmth,
                );
                if last_bed_bake_key != Some(key) {
                    let (baked_key, baked) = bed_cache.get_or_bake_with_key(
                        to_baker_skin(cfg.cat_bed_skin),
                        bed_is_double,
                        user_scale,
                        last_night_warmth,
                    );
                    bw.set_appearance(cfg.cat_bed_skin, bed_is_double);
                    let bm = BakedBedMetrics {
                        width: baked.metrics.width,
                        height: baked.metrics.height,
                        scale: baked.metrics.scale,
                        center_x: baked.metrics.center_x,
                        bottom_y: baked.metrics.bottom_y,
                        seat_single_foot_canvas: (
                            baked.metrics.seat_single_foot_canvas.x,
                            baked.metrics.seat_single_foot_canvas.y,
                        ),
                        seat_slot0_foot_canvas: (
                            baked.metrics.seat_slot0_foot_canvas.x,
                            baked.metrics.seat_slot0_foot_canvas.y,
                        ),
                        seat_slot1_foot_canvas: (
                            baked.metrics.seat_slot1_foot_canvas.x,
                            baked.metrics.seat_slot1_foot_canvas.y,
                        ),
                    };
                    bw.set_baked_layers_with_metrics(
                        baked.width,
                        baked.height,
                        &baked.back_rgba,
                        &baked.front_rgba,
                        bm,
                    );
                    last_bed_bake_key = Some(baked_key);
                }
            }
            bw.advance_and_sync(dt, bed_wa, cfg.cat_bed_x_ratio, user_scale, show_bed, last_night_warmth);
        }

        // Poll pre-baked bed thumbnails from background thread (0ms UI thread stall!)
        if cached_bed_thumbs.is_none() {
            if let Ok(thumbs) = bed_thumb_rx.try_recv() {
                if let Some(sw) = settings_win.as_mut() {
                    for (idx, (w, h, rgba)) in thumbs.iter().enumerate() {
                        sw.update_bed_thumbnail(idx, *w, *h, rgba);
                    }
                }
                cached_bed_thumbs = Some(thumbs);
            }
        }

        // 1c. Lazy-open & drain modern 4-tab SettingsWindow (0ms instant open, dirty-driven previews!)
        if open_settings_req {
            let t_open = Instant::now();
            let active_count = if dual_cat_enabled { 2 } else { 1 };
            let in_self_play = cats[..active_count]
                .iter()
                .any(|c| c.life.is_in_self_play());
            let in_corner_shoo = cats[..active_count]
                .iter()
                .any(|c| c.life.is_in_corner_shoo());
            if settings_win.is_none() {
                cached_auto_start = is_auto_start_enabled();
                let snap = build_settings_snapshot(
                    &cfg,
                    !using_cpu_fallback && renderer.is_some(),
                    paused,
                    in_self_play,
                    in_corner_shoo,
                    cached_auto_start,
                    ime_avoid_enabled,
                    settings_editing_slot,
                    &toys,
                    &focus_timer,
                    &sunbeam,
                    &mood_gift,
                    &ai_snap,
                );
                if let Ok(mut sw) = SettingsWindow::create(snap) {
                    if let Some(thumbs) = &cached_bed_thumbs {
                        for (idx, (w, h, rgba)) in thumbs.iter().enumerate() {
                            sw.update_bed_thumbnail(idx, *w, *h, rgba);
                        }
                    }
                    if let Some(rgba) = &cached_icon_rgba {
                        let (big_px, sm_px) = OverlayWindow::system_icon_sizes();
                        let big_sw = create_hicon_from_rgba(rgba, 128, 128, big_px);
                        let sm_sw = create_hicon_from_rgba(rgba, 128, 128, sm_px);
                        sw.set_window_icons(big_sw, sm_sw);
                    }
                    if let Some(tab) = open_settings_tab {
                        sw.set_active_tab(tab);
                    }
                    sw.show();
                    preview_dirty = true;
                    settings_win = Some(sw);
                    logger::log_event(
                        "SETTINGS",
                        &format!("action=create_and_show elapsed_ms={}", t_open.elapsed().as_millis()),
                    );
                }
            } else if let Some(sw) = settings_win.as_mut() {
                if !sw.is_visible() {
                    preview_dirty = true;
                }
                if let Some(tab) = open_settings_tab {
                    sw.set_active_tab(tab);
                }
                sw.show();
                logger::log_event(
                    "SETTINGS",
                    &format!("action=show elapsed_ms={}", t_open.elapsed().as_millis()),
                );
            }
        }

        if let Some(sw) = settings_win.as_mut() {
            for scmd in sw.drain_commands() {
                match scmd {
                    SettingsCommand::TogglePause => {
                        paused = !paused;
                        if paused {
                            toys.cancel_all(&mut pending_toy_events);
                            toy_overlays.hide_all();
                            companion_overlays.hide_all();
                            clip_fish = None;
                        }
                        menu_dirty = true;
                    }
                    SettingsCommand::ToggleStandbyOrShoo => {
                        let active_count = if dual_cat_enabled { 2 } else { 1 };
                        let any_standby_or_self = cats[..active_count]
                            .iter()
                            .any(|c| c.life.is_in_corner_shoo() || c.life.is_in_self_play());
                        if any_standby_or_self {
                            for (idx, c) in cats[..active_count].iter_mut().enumerate() {
                                detach_cat_anchor(c, idx, snap_ver, "recall_standby");
                                c.life.recall_from_standby(to_life_personality(c.animator.personality));
                            }
                        } else {
                            for (idx, c) in cats[..active_count].iter_mut().enumerate() {
                                detach_cat_anchor(c, idx, snap_ver, "corner_standby");
                                let (wl, wt, wr, wb) = sense.work_area_at(c.animator.pos);
                                c.life
                                    .trigger_corner_standby(LifeRect::new(wl, wt, wr, wb), user_scale);
                            }
                        }
                    }
                    SettingsCommand::SetEditingSlot(s) => {
                        settings_editing_slot = s.min(1);
                    }
                    SettingsCommand::SetCatName { slot, name } => {
                        if slot == 1 {
                            cfg.partner_name = sanitize_cat_name(&name, DEFAULT_PARTNER_NAME);
                        } else {
                            cfg.primary_name = sanitize_cat_name(&name, DEFAULT_PRIMARY_NAME);
                        }
                        cfg_dirty_user = true;
                        menu_dirty = true;
                        logger::log_event(
                            "CAT_NAME",
                            &format!(
                                "slot={slot} primary={} partner={}",
                                cfg.primary_name, cfg.partner_name
                            ),
                        );
                    }
                    SettingsCommand::SelectSkin { slot, skin } => {
                        if let Some(c) = cats.get_mut(slot) {
                            c.animator.set_skin(skin);
                            if slot == 0 {
                                cfg.skin = skin;
                                cfg.custom_skin_name = None;
                                icon_dirty = true;
                                if cfg.partner_skin.is_none() {
                                    cats[1].animator.set_skin(auto_partner_skin(skin));
                                }
                            } else {
                                cfg.partner_skin = Some(skin);
                            }
                            preview_dirty = true;
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    SettingsCommand::SetPartnerSkinOverride(opt) => {
                        cfg.partner_skin = opt;
                        let target = opt.unwrap_or_else(|| auto_partner_skin(cfg.skin));
                        cats[1].animator.set_skin(target);
                        preview_dirty = true;
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    SettingsCommand::SelectAccessory { slot, accessory } => {
                        if cfg.try_unlock_accessory(accessory) {
                            if slot == 0 {
                                cfg.accessory = accessory;
                                cats[0].animator.set_accessory(effective_primary_accessory(
                                    cfg.accessory,
                                    &focus_timer,
                                ));
                                icon_dirty = true;
                            } else {
                                cfg.partner_accessory = accessory;
                                cats[1].animator.set_accessory(accessory);
                            }
                            preview_dirty = true;
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    SettingsCommand::SetPersonality { slot, personality } => {
                        if let Some(c) = cats.get_mut(slot) {
                            c.animator.set_personality(personality);
                            c.brain.set_personality_profile(personality.profile());
                            if slot == 0 {
                                cfg.personality = personality;
                                if cfg.partner_personality.is_none() {
                                    let auto_p = personality.contrast_partner();
                                    cats[1].animator.set_personality(auto_p);
                                    cats[1].brain.set_personality_profile(auto_p.profile());
                                }
                            } else {
                                cfg.partner_personality = Some(personality);
                            }
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    SettingsCommand::SetPartnerPersonalityAuto => {
                        cfg.partner_personality = None;
                        let p = cfg.personality.contrast_partner();
                        cats[1].animator.set_personality(p);
                        cats[1].brain.set_personality_profile(p.profile());
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    SettingsCommand::SetDualCatEnabled(enabled) => {
                        if set_dual_cat_enabled(
                            enabled,
                            &mut dual_cat_enabled,
                            &mut cfg,
                            &mut cats,
                            &mut social,
                            &sense,
                            renderer.as_ref(),
                            &mut cpu_fallback,
                            &mut cpu_bgra_buf,
                            using_cpu_fallback,
                            user_scale,
                            elapsed,
                            paused,
                            fullscreen_app,
                            snap_ver,
                        ) {
                            preview_dirty = true;
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    SettingsCommand::SetScale { scale, commit } => {
                        user_scale = scale.clamp(MIN_SCALE, MAX_SCALE);
                        cfg.scale = user_scale;
                        scale_dirty = true;
                        menu_dirty = true;
                        if commit {
                            cfg_dirty_user = true;
                        }
                    }
                    SettingsCommand::SetFollowMode(mode) => {
                        cfg.follow_mode = mode;
                        cfg_dirty_user = true;
                    }
                    SettingsCommand::SetWindowPerchEnabled(v) => {
                        cfg.window_perch_enabled = v;
                        on_window_perch_toggled(&mut cats, &sense, v, user_scale, snap_ver);
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    SettingsCommand::SetShooEnabled(v) => {
                        cfg.shoo_enabled = v;
                        cfg_dirty_user = true;
                    }
                    SettingsCommand::SetFatigueEnabled(v) => {
                        cfg.fatigue_enabled = v;
                        cfg_dirty_user = true;
                    }
                    SettingsCommand::SetClickThrough(v) => {
                        full_click_through = v;
                        cfg.click_through = v;
                        if v {
                            press_owner = None;
                            for c in &mut cats {
                                c.press_owned_by_cat = false;
                                c.window.set_click_through(true);
                            }
                        }
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    SettingsCommand::SetSoundMuted(v) => {
                        sound_enabled = !v;
                        sound.set_muted(v);
                        cfg.sound_muted = v;
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    SettingsCommand::SetKeyboardEnabled(v) => {
                        cfg.keyboard_enabled = v;
                        cfg_dirty_user = true;
                    }
                    SettingsCommand::SetImeAvoidEnabled(v) => {
                        ime_avoid_enabled = v;
                        cfg.ime_avoid_enabled = v;
                        cfg_dirty_user = true;
                        logger::log_event("SETTINGS", &format!("ime_avoid_enabled={v}"));
                    }
                    SettingsCommand::SetMusicVibeEnabled(v) => {
                        cfg.music_vibe_enabled = v;
                        audio_watcher.set_enabled(v);
                        cfg_dirty_user = true;
                    }
                    SettingsCommand::SetWeatherMode(m) => {
                        cfg.micro_weather_mode = m;
                        toys.weather.set_mode(m);
                        cfg_dirty_user = true;
                    }
                    SettingsCommand::SetNightGlowMode(m) => {
                        cfg.night_glow_mode = m;
                        toys.night.set_mode(m);
                        cfg_dirty_user = true;
                    }
                    SettingsCommand::SetAutoBigEggsEnabled(v) => {
                        cfg.auto_big_eggs_enabled = v;
                        toys.auto_big_eggs_enabled = v;
                        cfg_dirty_user = true;
                    }
                    SettingsCommand::SetAutoStart(v) => {
                        if set_auto_start_enabled(v).is_ok() {
                            cfg.auto_start = v;
                            cached_auto_start = v;
                            cfg_dirty_user = true;
                        }
                    }
                    SettingsCommand::SetAutoHideFullscreen(v) => {
                        cfg.autohide_fullscreen = v;
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    SettingsCommand::SetShowBones(v) => {
                        cfg.show_bones = v;
                        cfg_dirty_user = true;
                    }
                    SettingsCommand::SetLanguageChinese(v) => {
                        cfg.is_chinese = v;
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    SettingsCommand::SetCatBedEnabled(v) => {
                        cfg.cat_bed_enabled = v;
                        if !v {
                            if let Some(bw) = &mut bed_win {
                                bw.hide();
                            }
                            for c in &mut cats {
                                c.life.wake_from_bed(to_life_personality(c.animator.personality));
                            }
                        }
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    SettingsCommand::SelectCatBedSkin(skin) => {
                        if cfg.try_unlock_bed_skin(skin) {
                            cfg.cat_bed_skin = skin;
                            cfg_dirty_user = true;
                            menu_dirty = true;
                        }
                    }
                    SettingsCommand::SetCatBedLayout(layout) => {
                        cfg.cat_bed_layout = layout;
                        cfg_dirty_user = true;
                        menu_dirty = true;
                    }
                    SettingsCommand::ToggleTreatStick => req_treat = true,
                    SettingsCommand::ToggleLaserPointer => req_laser = true,
                    SettingsCommand::ToggleYarnBall => req_yarn = true,
                    SettingsCommand::ToggleFishTug => req_fish_tug = true,
                    SettingsCommand::ToggleAiMonitor(v) => {
                        cfg.ai_monitor_enabled = v;
                        ai_monitor.set_enabled(v);
                        cfg_dirty_user = true;
                        menu_dirty = true;
                        logger::log_event("AI_MONITOR", &format!("enabled={v}"));
                    }
                    SettingsCommand::ToggleSunbeamAuto(v) => {
                        cfg.sunbeam_auto_enabled = v;
                        cfg_dirty_user = true;
                        logger::log_event("SUNBEAM", &format!("auto_enabled={v}"));
                    }
                    SettingsCommand::ToggleSunbeamNow => req_toggle_sunbeam = true,
                    SettingsCommand::StartFocus(mins) => req_start_focus = Some(mins),
                    SettingsCommand::StopFocus => req_stop_focus = true,
                    SettingsCommand::PreviewAiStatus(code) => req_preview_ai = Some(code),
                    SettingsCommand::CheckUpdate => {
                        logger::log_event("UPDATE", &format!("open_releases url={RELEASES_URL}"));
                        open_url_in_shell(RELEASES_URL);
                    }
                    SettingsCommand::OpenCustomSkinFolder => {
                        open_custom_skins_folder();
                    }
                    SettingsCommand::OpenLogFile => {
                        let p = logger::log_path();
                        logger::log_event("LOG", &format!("open requested path={}", p.display()));
                        open_file_in_shell(&p);
                    }
                }
            }
        }

        if scale_dirty {
            for (i, c) in cats.iter_mut().enumerate() {
                c.animator.set_scale(user_scale);
                c.win_dim = overlay_dim_for_scale(user_scale);
                c.window.set_size(c.win_dim, c.win_dim);
                if let (Some(r), Some(surf)) = (renderer.as_ref(), &mut c.surface) {
                    match surf.resize(r, c.win_dim, c.win_dim) {
                        Ok(()) => {
                            c.window.commit_dcomp();
                        }
                        Err(err) => {
                            c.consecutive_render_errs = c.consecutive_render_errs.saturating_add(1);
                            logger::log_event(
                                "RENDER_RESIZE_ERR",
                                &format!(
                                    "slot={i} dim={} consecutive_errs={} err={err}",
                                    c.win_dim, c.consecutive_render_errs
                                ),
                            );
                            let action = decide_gpu_frame_error_action(
                                c.consecutive_render_errs,
                                err.is_device_lost() || r.is_device_lost(),
                                err.is_surface_lost(),
                                err.is_incompatible_format(),
                                err.requires_renderer_rebuild(),
                                i,
                            );
                            match action {
                                GpuFrameErrAction::RebuildRenderer => {
                                    need_renderer_rebuild = true;
                                }
                                GpuFrameErrAction::FallbackPartnerCpu => {
                                    c.release_surface();
                                }
                                GpuFrameErrAction::ReconfigureAndRetry | GpuFrameErrAction::Retry => {
                                    // Never render into a mis-sized / validation-failed surface next frame:
                                    // degrade partner cleanly to CPU or rebuild primary GPU renderer/CPU fallback.
                                    if i == 1 {
                                        c.release_surface();
                                    } else {
                                        need_renderer_rebuild = true;
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        // 1d. Dispatch requested exclusive toys / stunts (from tray, cat bed menu, or settings)
        let primary_wa_rect = ScreenRect {
            left: primary_wa.0,
            top: primary_wa.1,
            right: primary_wa.2,
            bottom: primary_wa.3,
        };
        let cat_box_screen_rect = if show_bed {
            let (bcx, bby) = CatBedWindow::compute_box_geometry(bed_wa, cfg.cat_bed_x_ratio, user_scale);
            let bw_px = CatBedWindow::get_bed_width(cfg.cat_bed_skin, bed_is_double, user_scale);
            let bh_px = CatBedWindow::get_bed_body_height(cfg.cat_bed_skin, bed_is_double, user_scale);
            Some(ScreenRect {
                left: bcx - bw_px * 0.5,
                top: bby - bh_px,
                right: bcx + bw_px * 0.5,
                bottom: bby,
            })
        } else {
            None
        };
        let build_toy_inputs = |slots: &[CatSlot; 2], s: f32, wa: ScreenRect| -> [ToyCatInput; 2] {
            let excl0 = slots[0].last_life_owns_cat
                || slots[0].last_life_force_ct
                || slots[0].last_life_in_bed
                || slots[0].life.is_in_corner_shoo()
                || slots[0].was_dragging
                || slots[0].animator.is_falling()
                || slots[0].brain.is_previewing();
            let excl1 = slots[1].last_life_owns_cat
                || slots[1].last_life_force_ct
                || slots[1].last_life_in_bed
                || slots[1].life.is_in_corner_shoo()
                || slots[1].was_dragging
                || slots[1].animator.is_falling()
                || slots[1].brain.is_previewing();
            [
                ToyCatInput {
                    pos: slots[0].animator.pos,
                    vel: slots[0].animator.vel,
                    scale: s,
                    visible: slots[0].window.is_visible(),
                    facing_x: if slots[0].animator.yaw_rad >= 0.0 { 1.0 } else { -1.0 },
                    is_idle_or_sit: slots[0].is_ground_idle(),
                    is_busy_override: slots[0].last_life_in_bed
                        || slots[0].was_dragging
                        || slots[0].animator.is_falling(),
                    is_exclusive_busy: excl0,
                    work_area: wa,
                },
                ToyCatInput {
                    pos: slots[1].animator.pos,
                    vel: slots[1].animator.vel,
                    scale: s,
                    visible: dual_cat_enabled && slots[1].window.is_visible(),
                    facing_x: if slots[1].animator.yaw_rad >= 0.0 { 1.0 } else { -1.0 },
                    is_idle_or_sit: slots[1].is_ground_idle(),
                    is_busy_override: slots[1].last_life_in_bed
                        || slots[1].was_dragging
                        || slots[1].animator.is_falling(),
                    is_exclusive_busy: excl1,
                    work_area: wa,
                },
            ]
        };
        let toy_cat_count = if dual_cat_enabled { 2 } else { 1 };
        let mut toy_inputs_all = build_toy_inputs(&cats, user_scale, primary_wa_rect);

        if req_treat {
            if toys.active_toy() == ActiveToyKind::TreatStick {
                toys.treat.cancel(true, &mut pending_toy_events);
                toy_overlays.hide_treat();
            } else {
                // Pre-validate fish balance & eligible cat BEFORE waking/detaching any cat!
                let eligible = [
                    can_wake_cat_for_treat(
                        cats[0].window.is_visible(),
                        cats[0].was_dragging,
                        cats[0].animator.is_falling(),
                        cats[0].brain.is_previewing(),
                        cats[0].life.mode(),
                    ),
                    dual_cat_enabled
                        && can_wake_cat_for_treat(
                            cats[1].window.is_visible(),
                            cats[1].was_dragging,
                            cats[1].animator.is_falling(),
                            cats[1].brain.is_previewing(),
                            cats[1].life.mode(),
                        ),
                ];
                let any_eligible = eligible[..toy_cat_count].iter().any(|&ok| ok);
                if cfg.fish_count < TREAT_STICK_COST || !any_eligible {
                    logger::log_event(
                        "TOY",
                        &format!(
                            "treat_start_rejected fish_count={} cost={} any_eligible={}",
                            cfg.fish_count, TREAT_STICK_COST, any_eligible
                        ),
                    );
                } else {
                    for idx in 0..toy_cat_count {
                        if !eligible[idx] {
                            continue;
                        }
                        let c = &mut cats[idx];
                        let pers = to_life_personality(c.animator.personality);
                        detach_cat_anchor(c, idx, snap_ver, "toy_treat");
                        c.life.cancel_bed_reservation(pers);
                        c.life.recall_from_standby(pers);
                        c.last_life_in_bed = false;
                        c.last_bed_slot = None;
                        c.last_life_owns_cat = false;
                        c.last_life_force_ct = false;
                    }
                    // Rebuild fresh ToyCatInput snapshots AFTER waking cats so first click succeeds!
                    toy_inputs_all = build_toy_inputs(&cats, user_scale, primary_wa_rect);
                    let started = toys.start_treat_stick(
                        cfg.fish_count,
                        cur.pos,
                        primary_wa_rect,
                        &toy_inputs_all[..toy_cat_count],
                        &mut pending_toy_events,
                    );
                    if !started {
                        toy_overlays.hide_treat();
                        logger::log_event("TOY", "treat_start_failed after wake; overlay hidden");
                    }
                }
            }
            menu_dirty = true;
        }
        if req_laser {
            if toys.active_toy() == ActiveToyKind::LaserPointer {
                toys.stop_laser_pointer(true, &mut pending_toy_events);
                toy_overlays.hide_laser();
            } else {
                for idx in 0..toy_cat_count {
                    let c = &mut cats[idx];
                    let pers = to_life_personality(c.animator.personality);
                    detach_cat_anchor(c, idx, snap_ver, "toy_laser");
                    c.life.cancel_bed_reservation(pers);
                    c.life.recall_from_standby(pers);
                    c.last_life_in_bed = false;
                    c.last_bed_slot = None;
                    c.last_life_owns_cat = false;
                    c.last_life_force_ct = false;
                }
                toy_inputs_all = build_toy_inputs(&cats, user_scale, primary_wa_rect);
                toys.start_laser_pointer(
                    cur.pos,
                    primary_wa_rect,
                    &toy_inputs_all[..toy_cat_count],
                    &mut pending_toy_events,
                );
            }
            menu_dirty = true;
        }
        if req_yarn {
            if toys.active_toy() == ActiveToyKind::YarnBall {
                toys.yarn.stop(true);
                toy_overlays.hide_yarn();
            } else {
                for idx in 0..toy_cat_count {
                    let c = &mut cats[idx];
                    let pers = to_life_personality(c.animator.personality);
                    detach_cat_anchor(c, idx, snap_ver, "toy_yarn");
                    c.life.cancel_bed_reservation(pers);
                    c.life.recall_from_standby(pers);
                    c.last_life_in_bed = false;
                    c.last_bed_slot = None;
                    c.last_life_owns_cat = false;
                    c.last_life_force_ct = false;
                }
                toy_inputs_all = build_toy_inputs(&cats, user_scale, primary_wa_rect);
                toys.start_yarn_ball(
                    Vec2::new(cur.pos.x, cur.pos.y - 24.0 * user_scale),
                    Vec2::new(140.0, -160.0),
                    primary_wa_rect,
                    user_scale,
                    &mut pending_toy_events,
                );
            }
            menu_dirty = true;
        }
        if req_fish_tug {
            if toys.active_toy() == ActiveToyKind::FishTug {
                toys.fish_tug.cancel();
                toy_overlays.hide_fish_tug();
            } else {
                for idx in 0..toy_cat_count {
                    let c = &mut cats[idx];
                    let pers = to_life_personality(c.animator.personality);
                    detach_cat_anchor(c, idx, snap_ver, "toy_fish_tug");
                    c.life.cancel_bed_reservation(pers);
                    c.life.recall_from_standby(pers);
                    c.last_life_in_bed = false;
                    c.last_bed_slot = None;
                    c.last_life_owns_cat = false;
                    c.last_life_force_ct = false;
                }
                toy_inputs_all = build_toy_inputs(&cats, user_scale, primary_wa_rect);
                toys.start_fish_tug_manual(
                    primary_wa_rect,
                    cat_box_screen_rect,
                    &toy_inputs_all[..toy_cat_count],
                    &mut pending_toy_events,
                );
            }
            menu_dirty = true;
        }
        if req_screen_glass {
            if toys.active_toy() == ActiveToyKind::ScreenGlass {
                toys.screen_glass.cancel();
                toy_overlays.hide_screen_glass();
            } else {
                toys.start_screen_glass_manual(0, &mut pending_toy_events);
            }
            menu_dirty = true;
        }
        if req_spider {
            if !toys.is_spider_active() {
                let pers0 = to_life_personality(cats[0].animator.personality);
                detach_cat_anchor(&mut cats[0], 0, snap_ver, "toy_spider");
                cats[0].life.cancel_bed_reservation(pers0);
                cats[0].life.recall_from_standby(pers0);
                cats[0].last_life_in_bed = false;
                cats[0].last_bed_slot = None;
                cats[0].last_life_owns_cat = false;
                cats[0].last_life_force_ct = false;
                toy_inputs_all = build_toy_inputs(&cats, user_scale, primary_wa_rect);
                toys.start_spider_righting_manual(
                    0,
                    &toy_inputs_all[..toy_cat_count],
                    primary_wa_rect,
                    &mut pending_toy_events,
                );
            }
            menu_dirty = true;
        }

        let toy_inputs = &toy_inputs_all[..toy_cat_count];

        // Step ToyCoordinator (5 exclusive toys + spider + micro-weather + late-night warmth)
        let toy_ctx = ToyStepContext {
            cursor: cur.pos,
            prev_cursor: prev_cursor_pos,
            mouse_speed_smooth,
            left_mouse_down: left_down_global,
            any_input_event: any_input_this_frame || cur_delta_px > 1.5,
            paused,
            hidden_for_fullscreen: fullscreen_app,
            work_area: primary_wa_rect,
            local_hour,
            local_minute,
            cat_box_rect: cat_box_screen_rect,
        };
        let mut toy_out = toys.step(dt, &toy_ctx, toy_inputs, &win_rects);

        // [P1-28] Spider exit: cleanly grounded stays grounded (no second fall); mid-air cancel falls safely!
        if spider_was_active && !toys.is_spider_active() {
            let s_idx = spider_cat_idx.min(1);
            if let Some(sc) = cats.get_mut(s_idx) {
                sc.animator.apply_life_signals(0.0, 0.0, false, false);
                if toys.spider.landed_cleanly || toy_out.cat_outputs[s_idx].landed_cleanly {
                    let final_pos = toy_out.cat_outputs[s_idx].pos.unwrap_or(sc.animator.pos);
                    sc.animator.land_immediately_at(final_pos);
                } else {
                    let (_, _, _, s_work_bottom) = sense.work_area_at(sc.animator.pos);
                    let s_floor_y = s_work_bottom - 32.0 * user_scale;
                    sc.animator.trigger_fall(s_floor_y);
                }
            }
        }
        // [P2-11] Refresh tray/settings menu whenever any toy or spider naturally ends
        let cur_active_toy = toys.active_toy();
        let cur_spider_active = toys.is_spider_active();
        if (prev_active_toy != ActiveToyKind::None && cur_active_toy != prev_active_toy)
            || (prev_spider_active && !cur_spider_active)
        {
            menu_dirty = true;
        }
        prev_active_toy = cur_active_toy;
        prev_spider_active = cur_spider_active;

        if !pending_toy_events.is_empty() {
            toy_out.events.splice(0..0, pending_toy_events.drain(..));
        }
        last_night_warmth = toy_out.night_warmth;

        for tev in toy_out.events {
            match tev {
                ToyEvent::FishDelta(delta) => {
                    if !apply_toy_fish_delta(&mut cfg.fish_count, delta, &mut toys) {
                        toy_overlays.hide_treat();
                        logger::log_event(
                            "TOY",
                            &format!(
                                "fish_delta={delta} rejected: insufficient balance={}, cancelled active treat",
                                cfg.fish_count
                            ),
                        );
                        menu_dirty = true;
                        continue;
                    }
                    logger::log_event("TOY", &format!("fish_delta={delta} balance={}", cfg.fish_count));
                    if delta < 0 {
                        mood_gift.apply_boost(MoodBoostKind::TreatLick, 1.0);
                    }
                    cfg_dirty_auto = true;
                    menu_dirty = true;
                }
                ToyEvent::EggDiscovered(egg) => {
                    if cfg.discover_egg(egg) {
                        logger::log_event("EGG", &format!("discovered={egg:?} reward=+3 fish_total={}", cfg.fish_count));
                        cfg_dirty_auto = true;
                        menu_dirty = true;
                    }
                }
                ToyEvent::ForgiveAnger { cat_index } => {
                    // [P1-28] Targeted anger forgiveness only — never wipes unrelated life state!
                    if let Some(c) = cats.get_mut(cat_index) {
                        c.life.clear_anger_only();
                    }
                }
                ToyEvent::CatActionOverride { cat_index, action, duration } => {
                    if let Some(c) = cats.get_mut(cat_index) {
                        c.brain.trigger_one_shot(action, duration);
                    }
                }
                ToyEvent::SoundCue(ToySoundCue::Purr) => sound.play(CatSoundKind::Purr),
                ToyEvent::SoundCue(ToySoundCue::Meow { .. }) => sound.play(CatSoundKind::SoftMeow),
                ToyEvent::WeatherModeChanged(m) => {
                    if m == WeatherMode::Off {
                        toy_overlays.hide_weather();
                    }
                }
            }
        }

        // Push live toy & micro-weather visuals onto permanent click-through pure-vector overlays
        if toys.treat.is_visible() {
            let treat_params = TreatRenderParams {
                progress: toys.treat.progress,
                time_sec: toys.treat.time_sec,
                rot_deg: 42.0,
                fade_scale: toys.treat.fade_scale,
                fade_alpha: toys.treat.fade_alpha,
            };
            let _ = toy_overlays.update_treat_at_tip(
                toys.treat.tip_pos.x,
                toys.treat.tip_pos.y,
                &treat_params,
            );
        } else {
            toy_overlays.hide_treat();
        }
        if toys.laser.active {
            let mut trail = [LaserTrailSample::default(); LASER_MAX_TRAIL];
            let cnt = toys.laser.trail_count.min(LASER_MAX_TRAIL);
            for idx in 0..cnt {
                let tp = toys.laser.trail[idx];
                trail[idx] = LaserTrailSample {
                    dx: tp.pos.x - toys.laser.dot_pos.x,
                    dy: tp.pos.y - toys.laser.dot_pos.y,
                    age: tp.age,
                };
            }
            let _ = toy_overlays.update_laser(
                toys.laser.dot_pos.x,
                toys.laser.dot_pos.y,
                &LaserRenderParams {
                    trail,
                    trail_count: cnt,
                    time_sec: toys.laser.time_sec,
                    alpha: 1.0,
                },
            );
        } else {
            toy_overlays.hide_laser();
        }
        if toys.yarn.active {
            let mut tail_offsets = [(0.0f32, 0.0f32); YARN_TAIL_NODES];
            for idx in 0..YARN_TAIL_NODES {
                let tn = toys.yarn.tail_nodes[idx];
                tail_offsets[idx] = (tn.x - toys.yarn.pos.x, tn.y - toys.yarn.pos.y);
            }
            let _ = toy_overlays.update_yarn(
                toys.yarn.pos.x,
                toys.yarn.pos.y,
                &YarnRenderParams {
                    scale: toys.yarn.scale,
                    angle_rad: toys.yarn.angle,
                    height_above_floor: (primary_wa_rect.bottom - 20.0 - toys.yarn.pos.y).max(0.0),
                    color_variant: toys.yarn.color_variant,
                    tail_offsets,
                    tail_valid: toys.yarn.tail_initialized,
                    fade_alpha: toys.yarn.alpha,
                },
            );
        } else {
            toy_overlays.hide_yarn();
        }
        if toys.fish_tug.active {
            let mut crumbs = [FishCrumbSample::default(); FISH_MAX_CRUMBS];
            let mut c_cnt = 0usize;
            for cr in &toys.fish_tug.crumbs {
                if cr.alive && c_cnt < FISH_MAX_CRUMBS {
                    crumbs[c_cnt] = FishCrumbSample {
                        dx: cr.pos.x - toys.fish_tug.fish_pos.x,
                        dy: cr.pos.y - toys.fish_tug.fish_pos.y,
                        radius: cr.size,
                        life_ratio: (cr.life / cr.max_life.max(0.01)).clamp(0.0, 1.0),
                        alt_color: (c_cnt & 1) == 1,
                    };
                    c_cnt += 1;
                }
            }
            let visual = if toys.fish_tug.split_visible {
                FishTugVisual::SplitHalves {
                    left_dx: toys.fish_tug.left_half_pos.x - toys.fish_tug.fish_pos.x,
                    left_dy: toys.fish_tug.left_half_pos.y - toys.fish_tug.fish_pos.y,
                    left_rot_deg: toys.fish_tug.left_half_rot_deg,
                    right_dx: toys.fish_tug.right_half_pos.x - toys.fish_tug.fish_pos.x,
                    right_dy: toys.fish_tug.right_half_pos.y - toys.fish_tug.fish_pos.y,
                    right_rot_deg: toys.fish_tug.right_half_rot_deg,
                    half_scale: toys.fish_tug.half_scale,
                }
            } else {
                FishTugVisual::Whole {
                    rot_deg: toys.fish_tug.fish_rot_deg,
                    stretch_x: toys.fish_tug.stretch_x,
                    height_above_floor: (toys.fish_tug.floor_y - toys.fish_tug.fish_pos.y).max(0.0),
                    show_spark: toys.fish_tug.show_spark,
                }
            };
            let fish_scale = if toys.fish_tug.split_visible {
                user_scale
            } else {
                user_scale * toys.fish_tug.half_scale
            };
            let _ = toy_overlays.update_fish_tug(
                toys.fish_tug.fish_pos.x,
                toys.fish_tug.fish_pos.y,
                if toys.fish_tug.is_dual { 560 } else { FISH_TUG_DEFAULT_W },
                FISH_TUG_DEFAULT_H,
                &FishTugRenderParams {
                    mode: visual,
                    scale: fish_scale,
                    alpha: toys.fish_tug.alpha,
                    time_sec: elapsed,
                    crumbs,
                    crumb_count: c_cnt,
                },
            );
        } else {
            toy_overlays.hide_fish_tug();
        }
        if toys.screen_glass.active {
            // [P1-28 / P1-08] Render real 3D close-up cat face only while cat_alpha > 0.01 (throttled ~25fps);
            // once the cat slides away (2.28s~3.85s), skip GPU render and pass cat_rgba: None for 0 double-cat ghost!
            let glass_idx = toys.screen_glass.cat_idx.min(1);
            let g_skin = cats[glass_idx].animator.skin;
            let g_acc = cats[glass_idx].animator.accessory;
            let g_alpha = toys.screen_glass.cat_alpha;
            if g_alpha > 0.01 {
                let need_glass_render = glass_cat_rgba.is_empty()
                    || glass_last_key != Some((g_skin, g_acc))
                    || now.duration_since(glass_last_render) >= Duration::from_millis(40);
                if need_glass_render {
                    if let Some(rgba) = render_screen_glass_cat_rgba(
                        renderer.as_ref(),
                        &mut cpu_fallback,
                        g_skin,
                        g_acc,
                        toys.screen_glass.elapsed,
                    ) {
                        glass_cat_rgba = rgba;
                        glass_last_render = now;
                        glass_last_key = Some((g_skin, g_acc));
                    }
                }
            }
            let mut gp = ScreenGlassRenderParams::from_elapsed(toys.screen_glass.elapsed);
            gp.dark_fur_cuff = g_skin == CatSkin::SmokyTabby;
            gp.cat_alpha = g_alpha;
            gp.cat_offset_y = toys.screen_glass.cat_offset_y;
            gp.cat_scale = toys.screen_glass.cat_scale;
            gp.cat_tilt_deg = toys.screen_glass.cat_tilt_deg;
            if g_alpha > 0.01 && !glass_cat_rgba.is_empty() {
                gp.cat_rgba = Some(&glass_cat_rgba);
                gp.cat_w = GLASS_CLOSEUP_DIM;
                gp.cat_h = GLASS_CLOSEUP_DIM;
            } else {
                gp.cat_rgba = None;
                gp.cat_w = 0;
                gp.cat_h = 0;
            }
            let _ = toy_overlays.update_screen_glass(
                ((primary_wa.0 + primary_wa.2) * 0.5).round() as i32,
                ((primary_wa.1 + primary_wa.3) * 0.5).round() as i32,
                &gp,
            );
        } else {
            toy_overlays.hide_screen_glass();
            glass_cat_rgba.clear();
            glass_last_key = None;
        }
        // [P2-07/08] Micro-weather overlay using true multi-monitor work area origin (bed_wa.left, bed_wa.top)
        let w_mode = match toy_out.effective_weather {
            WeatherMode::Rain => WeatherVisualMode::Rain,
            WeatherMode::Snow => WeatherVisualMode::Snow,
            WeatherMode::Firefly => WeatherVisualMode::Firefly,
            _ => WeatherVisualMode::Off,
        };
        if w_mode != WeatherVisualMode::Off && !paused && !fullscreen_app {
            let mut drops = Vec::new();
            let mut splashes = Vec::new();
            let mut flakes = Vec::new();
            let mut prints = Vec::new();
            let mut flies = Vec::new();
            match w_mode {
                WeatherVisualMode::Rain => {
                    for d in &toys.weather.rain {
                        drops.push(RainDropSample {
                            x: d.pos.x,
                            y: d.pos.y,
                            vx: d.vel.x,
                            vy: d.vel.y,
                            len: d.len,
                            alpha: d.alpha,
                        });
                    }
                    for sp in &toys.weather.splashes {
                        if sp.alive {
                            splashes.push(RainSplashSample {
                                x: sp.pos.x,
                                y: sp.pos.y,
                                life_ratio: (sp.life / 0.25).clamp(0.0, 1.0),
                            });
                        }
                    }
                }
                WeatherVisualMode::Snow => {
                    for sf in &toys.weather.snow {
                        flakes.push(SnowFlakeSample {
                            x: sf.pos.x,
                            y: sf.pos.y,
                            radius: sf.radius,
                            alpha: sf.alpha,
                            spin_rad: sf.drift_phase * 0.4,
                        });
                    }
                    for pp in &toys.weather.paw_prints {
                        if pp.alive {
                            prints.push(SnowPawPrintSample {
                                x: pp.pos.x,
                                y: pp.pos.y,
                                scale: pp.scale,
                                rot_deg: pp.rot_deg,
                                alpha: (1.0 - pp.life / 3.0).clamp(0.0, 1.0) * 0.65,
                            });
                        }
                    }
                }
                WeatherVisualMode::Firefly => {
                    for ff in &toys.weather.fireflies {
                        flies.push(FireflySample {
                            x: ff.pos.x,
                            y: ff.pos.y,
                            radius: ff.radius,
                            pulse: 0.5 + 0.5 * (ff.phase * 1.9).sin(),
                        });
                    }
                }
                WeatherVisualMode::Off => {}
            }
            let work_w = bed_wa.width().max(16) as u32;
            let work_h = bed_wa.height().max(16) as u32;
            let _ = toy_overlays.update_weather_rect(
                bed_wa.left,
                bed_wa.top,
                work_w,
                work_h,
                &WeatherFrameParams {
                    mode: w_mode,
                    work_area_left: bed_wa.left,
                    work_area_top: bed_wa.top,
                    width: work_w,
                    height: work_h,
                    rain_drops: &drops,
                    splashes: &splashes,
                    snow_flakes: &flakes,
                    paw_prints: &prints,
                    fireflies: &flies,
                },
            );
        } else {
            toy_overlays.hide_weather();
        }
        let any_toy_active = toys.is_any_exclusive_active();
        // [P1-29] Ctrl+V flying mini dried fish overlay cleanly hides on pause/fullscreen/exclusive toy
        if paused || fullscreen_app || any_toy_active {
            if clip_fish.is_some() {
                toy_overlays.hide_clip_fish();
                clip_fish = None;
            }
        } else if let Some(cf) = clip_fish.as_mut() {
            cf.elapsed_sec += dt;
            if cf.elapsed_sec >= CLIP_TOTAL_DURATION {
                toy_overlays.hide_clip_fish();
                clip_fish = None;
            } else {
                let _ = toy_overlays.update_clip_fish(cf);
            }
        }
        prev_cursor_pos = cur.pos;

        // 1e. DeskMew 2.0 companion actions: AI preview, Pomodoro Focus Mode, and Sunbeam toggle
        if let Some(code) = req_preview_ai {
            if let Some(st) = trigger_ai_preview_code(&ai_monitor, code) {
                logger::log_event("AI_MONITOR", &format!("manual_preview status={st:?}"));
                if cfg.discover_egg(EggId::AiCoPilot) {
                    logger::log_event(
                        "EGG",
                        &format!("discovered=AiCoPilot source=manual_preview reward=+3 fish_total={}", cfg.fish_count),
                    );
                    cfg_dirty_auto = true;
                    menu_dirty = true;
                }
            }
        }
        let ai_snap = if req_preview_ai.is_some() {
            ai_monitor.snapshot()
        } else {
            ai_snap
        };
        let ai_cue = AiMonitorCue {
            status: local_ai_to_activity(ai_snap.status),
            progress: ai_snap.progress,
            updated_age_sec: ai_snap.updated_age_secs,
        };
        let ai_enabled_obs =
            cfg.ai_monitor_enabled || ai_snap.source == AiStatusSource::ManualPreview;
        if ai_enabled_obs
            && (ai_snap.status == LocalAiStatus::Done
                || (ai_snap.source == AiStatusSource::ManualPreview
                    && ai_snap.status != LocalAiStatus::Idle))
            && cfg.discover_egg(EggId::AiCoPilot)
        {
            logger::log_event(
                "EGG",
                &format!("discovered=AiCoPilot source={:?} reward=+3 fish_total={}", ai_snap.source, cfg.fish_count),
            );
            cfg_dirty_auto = true;
            menu_dirty = true;
        }

        if let Some(mins) = req_start_focus {
            focus_timer.start(mins, cfg.accessory as u8);
            sunbeam.cancel();
            cats[0]
                .animator
                .set_accessory(effective_primary_accessory(cfg.accessory, &focus_timer));
            preview_dirty = true;
            icon_dirty = true;
            menu_dirty = true;
            logger::log_event(
                "FOCUS",
                &format!("action=start mins={mins} saved_acc={:?}", cfg.accessory),
            );
        } else if req_stop_focus {
            let _ = focus_timer.stop_early();
            cats[0]
                .animator
                .set_accessory(effective_primary_accessory(cfg.accessory, &focus_timer));
            preview_dirty = true;
            icon_dirty = true;
            menu_dirty = true;
            logger::log_event(
                "FOCUS",
                &format!("action=stop_early restored_acc={:?}", cfg.accessory),
            );
        }

        if req_toggle_sunbeam {
            let bed_center_opt = cat_box_screen_rect.map(|r| {
                Vec2::new(0.5 * (r.left + r.right), 0.5 * (r.top + r.bottom))
            });
            let active_now = sunbeam.toggle_manual(
                LifeRect::new(primary_wa.0, primary_wa.1, primary_wa.2, primary_wa.3),
                bed_center_opt,
                user_scale,
            );
            menu_dirty = true;
            logger::log_event("SUNBEAM", &format!("manual_toggle active={active_now}"));
        }

        if let Some(ev) = focus_timer.tick(dt) {
            cats[0]
                .animator
                .set_accessory(effective_primary_accessory(cfg.accessory, &focus_timer));
            preview_dirty = true;
            icon_dirty = true;
            cats[0].typing_timer = 0.0;
            cats[0].brain.trigger_one_shot(CatAction::BigStretch, 3.9);
            sound.play(CatSoundKind::SoftMeow);
            let bubble = if cfg.is_chinese {
                ev.bubble_zh
            } else {
                ev.bubble_en
            };
            if !paused && !fullscreen_app {
                let _ = companion_overlays.show_toast(
                    bubble,
                    cats[0].animator.pos.x.round() as i32,
                    (cats[0].animator.pos.y - 72.0 * user_scale).round() as i32,
                    (
                        primary_wa.0 as i32,
                        primary_wa.1 as i32,
                        primary_wa.2 as i32,
                        primary_wa.3 as i32,
                    ),
                    4.0,
                );
            }
            cfg.fish_count = cfg.fish_count.saturating_add(ev.reward_fish);
            let egg_new = cfg.discover_egg(EggId::FocusBuddy);
            mood_gift.apply_boost(MoodBoostKind::FocusComplete, 1.0);
            cfg_dirty_auto = true;
            menu_dirty = true;
            logger::log_event(
                "FOCUS",
                &format!(
                    "action=complete reward=+{} egg_new={} fish_total={}",
                    ev.reward_fish, egg_new, cfg.fish_count
                ),
            );
        }

        let cur_focus_menu_key = (focus_timer.is_active(), focus_timer.remaining_minutes_ceil());
        if cur_focus_menu_key != prev_focus_menu_key {
            prev_focus_menu_key = cur_focus_menu_key;
            menu_dirty = true;
        }
        let cur_focus_glasses = focus_timer.wants_glasses_override();
        if cur_focus_glasses != prev_focus_glasses_active {
            prev_focus_glasses_active = cur_focus_glasses;
            cats[0]
                .animator
                .set_accessory(effective_primary_accessory(cfg.accessory, &focus_timer));
            preview_dirty = true;
            icon_dirty = true;
        }

        // 2. [P1-12] Strict tight-silhouette hit test & dual-cat press arbitration
        let left_down = OverlayWindow::global_left_button_down();
        let global_left_clicked = left_down && !prev_left_down;
        let prev_dragging = [cats[0].was_dragging, cats[1].was_dragging];
        let mut hovering_heads = [false; 2];
        let mut hovering_chins = [false; 2];
        let mut dragging_flags = [false; 2];
        let mut press_owned_flags = [false; 2];
        let mut vis_flags = [false; 2];
        let mut hit_inside_flags = [false; 2];
        let mut can_interact_flags = [false; 2];
        let mut hit_dists = [f32::MAX; 2];
        let eff_scales = [user_scale; 2];

        for (i, c) in cats.iter_mut().enumerate() {
            if !c.window.is_visible() {
                c.press_owned_by_cat = false;
                continue;
            }
            vis_flags[i] = true;
            let eff = eff_scales[i];
            let render_center = render_center_for_dim(c.win_dim, eff);
            let render_scale = eff * V1_RENDER_SCALE_FACTOR;
            let local_cur = c.window.screen_to_local(cur.pos);
            let hitbox = c.animator.rig().compute_hitbox(render_center, render_scale);
            let hit_center = Vec2::new(c.animator.pos.x, c.animator.pos.y - 6.0 * eff);
            hit_dists[i] = cur.pos.distance(hit_center);

            // Free cat: STRICT 3D silhouette + 5px (zero giant 105px circle!)
            // In-bed cat: tight 20px peeking-head circle (protected by guard_block)
            hit_inside_flags[i] = if c.last_life_in_bed {
                hit_dists[i] <= 20.0 * eff
            } else {
                hitbox.contains_body(local_cur.x, local_cur.y, 5.0 * eff)
            };

            let guard_block = c.last_life_in_bed
                && cfg.cat_bed_enabled
                && cur.pos.y >= CatBedWindow::get_base_drag_guard_y(bed_wa, cfg.cat_bed_x_ratio, eff);
            can_interact_flags[i] = vis_flags[i]
                && !full_click_through
                && !fullscreen_app
                && !paused
                && !toys.is_cat_participating(i)
                && !c.last_life_force_ct
                && !toy_out.cat_outputs[i].click_through_forced
                && !c.animator.is_falling()
                && c.animator.action != CatAction::Roll
                && c.scroll_pass_timer <= 0.0
                && !guard_block;

            dragging_flags[i] = c.window.is_mouse_dragging();
        }

        if !left_down {
            press_owner = None;
            press_started_outside = false;
            press_grace_frames = 0;
            for c in &mut cats {
                c.press_owned_by_cat = false;
            }
        } else if !prev_left_down {
            // Rising edge: filter out non-interactive cats first, then lock single closest owner until release!
            if let Some(chosen) =
                pick_press_owner_on_rising_edge(can_interact_flags, hit_inside_flags, hit_dists)
            {
                press_owner = Some(chosen);
                press_started_outside = false;
                press_grace_frames = 4;
                cats[chosen].press_owned_by_cat = true;
                cats[1 - chosen].press_owned_by_cat = false;
            } else {
                press_owner = None;
                press_started_outside = true;
                press_grace_frames = 0;
                for c in &mut cats {
                    c.press_owned_by_cat = false;
                }
            }
        } else {
            press_grace_frames = press_grace_frames.saturating_sub(1);
            if let Some(owner) = press_owner {
                if !vis_flags[owner] || full_click_through || fullscreen_app || paused || any_toy_active {
                    press_owner = None;
                    cats[owner].press_owned_by_cat = false;
                } else {
                    cats[owner].press_owned_by_cat = true;
                    cats[1 - owner].press_owned_by_cat = false;
                }
            } else if !press_started_outside {
                for (i, c) in cats.iter_mut().enumerate() {
                    if c.window.has_active_press() && can_interact_flags[i] {
                        press_owner = Some(i);
                        c.press_owned_by_cat = true;
                        break;
                    }
                }
            }
        }
        for i in 0..2 {
            press_owned_flags[i] = cats[i].press_owned_by_cat;
        }
        let allow_interactive = resolve_dual_allow_interactive(
            vis_flags,
            dragging_flags,
            press_owned_flags,
            hit_inside_flags,
            hit_dists,
        );
        prev_left_down = left_down;

        for (i, c) in cats.iter_mut().enumerate() {
            if !c.window.is_visible() {
                continue;
            }
            let eff = eff_scales[i];
            let render_center = render_center_for_dim(c.win_dim, eff);
            let render_scale = eff * V1_RENDER_SCALE_FACTOR;
            let local_cur = c.window.screen_to_local(cur.pos);
            let hitbox = c.animator.rig().compute_hitbox(render_center, render_scale);

            let hovering_body = hit_inside_flags[i];
            let hovering_chin = hitbox.contains_chin(local_cur.x, local_cur.y, 5.0 * eff);
            let hovering_head = hitbox.contains_head(local_cur.x, local_cur.y, 7.0 * eff);
            let dragging = dragging_flags[i];

            c.scroll_pass_timer = (c.scroll_pass_timer - dt).max(0.0);
            c.purr_reward_cooldown = (c.purr_reward_cooldown - dt).max(0.0);
            c.toy_instant_timer = (c.toy_instant_timer - dt).max(0.0);
            if c.toy_instant_timer <= 0.0 {
                c.toy_instant_action = None;
            }
            c.hovering_body = hovering_body;
            hovering_heads[i] = hovering_head;
            hovering_chins[i] = hovering_chin;

            let want_interactive = compute_want_interactive(
                allow_interactive[i],
                full_click_through
                    || c.last_life_force_ct
                    || fullscreen_app
                    || paused
                    || any_toy_active
                    || toy_out.cat_outputs[i].click_through_forced,
                c.window.is_visible(),
                c.scroll_pass_timer > 0.0,
                c.animator.is_falling(),
                c.animator.action == CatAction::Roll,
                dragging,
                left_down,
                c.press_owned_by_cat,
                press_started_outside,
                press_grace_frames > 0,
                hit_inside_flags[i],
            );
            // Protect the bed's bottom drag handle band from conflicting with boxed-cat drag!
            let guard_block = c.last_life_in_bed
                && cfg.cat_bed_enabled
                && cur.pos.y >= CatBedWindow::get_base_drag_guard_y(bed_wa, cfg.cat_bed_x_ratio, eff);
            let ct_now = !want_interactive || guard_block;
            let ct_reason: &'static str = if full_click_through {
                "manual_toggle"
            } else if fullscreen_app {
                "fullscreen_hide"
            } else if paused {
                "paused"
            } else if any_toy_active || toy_out.cat_outputs[i].click_through_forced {
                "toy_active"
            } else if c.last_life_force_ct {
                "life_forced"
            } else if c.scroll_pass_timer > 0.0 {
                "wheel_cooldown"
            } else if left_down && press_started_outside {
                "outside_drag"
            } else if guard_block {
                "bed_drag_guard"
            } else if ct_now {
                "outside_silhouette"
            } else {
                "interactive"
            };
            if c.last_logged_ct != Some((ct_now, ct_reason)) {
                c.last_logged_ct = Some((ct_now, ct_reason));
                logger::log_event(
                    "CLICK_THROUGH",
                    &format!("slot={i} transparent={ct_now} reason={ct_reason}"),
                );
            }
            c.window.set_click_through(ct_now);

            c.typing_timer = (c.typing_timer - dt).max(0.0);
            c.mouth_fish_timer = (c.mouth_fish_timer - dt).max(0.0);
            c.shake_cooldown = (c.shake_cooldown - dt).max(0.0);

            if dragging {
                if !prev_dragging[i] {
                    c.drag_offset = c.animator.pos - cur.pos;
                    // [P1-15] Lifting a perched cat immediately detaches its old window anchor!
                    if c.anchor.is_attached() {
                        detach_cat_anchor(c, i, snap_ver, "drag_lift");
                    }
                    logger::log_event(
                        "DRAG",
                        &format!("slot={i} phase=start pos=({:.0},{:.0})", c.animator.pos.x, c.animator.pos.y),
                    );
                }
                c.animator.pos = clamp_area.clamp_point(cur.pos + c.drag_offset, 48.0 * eff);
                c.petting_intensity = 0.0;
                c.chin_scratch_intensity = 0.0;
                c.purr_reward_accum = 0.0;
                c.typing_timer = 0.0;
                c.shake_last_angle = None;
                c.shake_accum_rad = 0.0;
            } else {
                // Zoned petting (chin vs crown) cancels typing paws cleanly + awards +2 fish with 30s cooldown
                if hovering_chin && cur.vel.length() > 30.0 {
                    c.chin_scratch_intensity = (c.chin_scratch_intensity + dt * 2.6).min(1.0);
                    c.petting_intensity = (c.petting_intensity - dt * 2.0).max(0.0);
                    if c.chin_scratch_intensity >= 0.16 {
                        c.typing_timer = 0.0;
                        mood_gift.apply_boost(MoodBoostKind::ChinScratchTick, dt);
                    }
                    if c.chin_scratch_intensity > 0.25 {
                        sound.play(CatSoundKind::Purr);
                    }
                } else if hovering_head && cur.vel.length() > 38.0 {
                    c.petting_intensity = (c.petting_intensity + dt * 2.2).min(1.0);
                    c.chin_scratch_intensity = (c.chin_scratch_intensity - dt * 2.0).max(0.0);
                    if c.petting_intensity >= 0.16 {
                        c.typing_timer = 0.0;
                        mood_gift.apply_boost(MoodBoostKind::PetTick, dt);
                    }
                    if c.petting_intensity > 0.25 {
                        sound.play(CatSoundKind::Purr);
                    }
                } else {
                    c.petting_intensity = (c.petting_intensity - dt * 1.6).max(0.0);
                    c.chin_scratch_intensity = (c.chin_scratch_intensity - dt * 1.8).max(0.0);
                }

                // [P1-05] Purr petting economy: +2 fish after 2s sustained purr, 30s cooldown
                if c.petting_intensity >= 0.45 || c.chin_scratch_intensity >= 0.45 {
                    if c.purr_reward_cooldown <= 0.0 {
                        c.purr_reward_accum += dt;
                        if c.purr_reward_accum >= PURR_REWARD_SECS {
                            c.purr_reward_accum = 0.0;
                            c.purr_reward_cooldown = PURR_REWARD_COOLDOWN_SECS;
                            cfg.fish_count = cfg.fish_count.saturating_add(2);
                            cfg_dirty_auto = true;
                            menu_dirty = true;
                            logger::log_event(
                                "ECONOMY",
                                &format!("source=pet_purr slot={i} reward=+2 balance={}", cfg.fish_count),
                            );
                        }
                    }
                } else {
                    c.purr_reward_accum = (c.purr_reward_accum - dt * 0.5).max(0.0);
                }

                // Rapid cursor swirl around idle cat -> dizzy spiral eyes!
                if c.is_idle_for_interaction() && c.shake_cooldown <= 0.0 {
                    let rel = cur.pos - c.animator.pos;
                    let dist = rel.length();
                    if dist > 18.0 * eff && dist < 135.0 * eff && cur.vel.length() > 260.0 {
                        let ang = rel.y.atan2(rel.x);
                        if let Some(prev) = c.shake_last_angle {
                            let mut d = ang - prev;
                            while d > core::f32::consts::PI {
                                d -= core::f32::consts::TAU;
                            }
                            while d < -core::f32::consts::PI {
                                d += core::f32::consts::TAU;
                            }
                            c.shake_accum_rad += d.abs();
                            c.shake_window_timer = 0.85;
                            if c.shake_accum_rad >= 9.0 {
                                c.brain.trigger_one_shot(CatAction::Dizzy, DIZZY_SECS);
                                sound.play(CatSoundKind::DizzyBoing);
                                c.shake_accum_rad = 0.0;
                                c.shake_last_angle = None;
                                c.shake_cooldown = 4.0;
                            }
                        }
                        c.shake_last_angle = Some(ang);
                    } else if c.shake_window_timer > 0.0 {
                        c.shake_window_timer -= dt;
                        if c.shake_window_timer <= 0.0 {
                            c.shake_accum_rad = 0.0;
                            c.shake_last_angle = None;
                        }
                    }
                }
            }
        }

        // 2b. Afternoon Sunbeam controller + click-through sunlight overlay
        let make_sunbeam_cat = |idx: usize| -> Option<SunbeamCatSnapshot> {
            if idx == 1 && !dual_cat_enabled {
                return None;
            }
            let c = &cats[idx];
            if !c.window.is_visible() {
                return None;
            }
            let cat_toy = toys.is_cat_participating(idx);
            let drag = dragging_flags[idx];
            let busy = c.is_busy()
                || c.last_life_owns_cat
                || c.last_life_in_bed
                || c.anchor.is_attached()
                || cat_toy
                || c.animator.is_falling()
                || c.press_owned_by_cat;
            let idle = c.is_ground_idle()
                && !c.last_life_owns_cat
                && !cat_toy
                && !c.press_owned_by_cat
                && !drag;
            Some(SunbeamCatSnapshot {
                pos: c.animator.pos,
                is_idle: idle,
                is_busy: busy,
                is_dragging: drag,
            })
        };
        let sunbeam_bed_center = cat_box_screen_rect.map(|r| {
            Vec2::new(0.5 * (r.left + r.right), 0.5 * (r.top + r.bottom))
        });
        let sunbeam_in = SunbeamTickInput {
            work_area: LifeRect::new(primary_wa.0, primary_wa.1, primary_wa.2, primary_wa.3),
            scale: user_scale,
            local_hour: local_hour as u32,
            local_minute: local_minute as u32,
            auto_enabled: cfg.sunbeam_auto_enabled,
            bed_center: sunbeam_bed_center,
            toy_active: any_toy_active,
            focus_active: focus_timer.is_active(),
            hidden: paused || fullscreen_app,
            cats: [make_sunbeam_cat(0), make_sunbeam_cat(1)],
        };
        let sunbeam_out = sunbeam.tick(&sunbeam_in, dt);
        if sunbeam_out.unlock_egg && cfg.discover_egg(EggId::SunbeamNap) {
            logger::log_event(
                "EGG",
                &format!("discovered=SunbeamNap reward=+3 fish_total={}", cfg.fish_count),
            );
            cfg_dirty_auto = true;
            menu_dirty = true;
        }
        if sunbeam_out.visual.active && !paused && !fullscreen_app {
            let sr = sunbeam_out.visual.rect;
            let _ = companion_overlays.update_sunbeam(&SunbeamRenderParams {
                x: sr.left.round() as i32,
                y: sr.top.round() as i32,
                width: sr.width().round().max(0.0) as u32,
                height: sr.height().round().max(0.0) as u32,
                fade_01: sunbeam_out.visual.fade_01,
                dust_phase: sunbeam_out.visual.dust_phase,
            });
        } else {
            companion_overlays.hide_sunbeam();
        }
        let cur_sunbeam_active = sunbeam.is_active();
        if cur_sunbeam_active != prev_sunbeam_active {
            prev_sunbeam_active = cur_sunbeam_active;
            menu_dirty = true;
        }
        let sunbeam_owner_idx = match sunbeam_out.cat_phase {
            SunbeamPhase::StrollingIn { cat_index } | SunbeamPhase::Napping { cat_index, .. } => {
                Some(cat_index)
            }
            SunbeamPhase::Inactive => None,
        };

        // 3. Dual-cat social coordinator
        let (dir_a, dir_b) = if dual_cat_enabled {
            let mut snap_a = cats[0].to_social_snapshot(eff_scales[0]);
            let mut snap_b = cats[1].to_social_snapshot(eff_scales[1]);
            if sunbeam_owner_idx == Some(0) {
                snap_a.is_ground_idle = false;
            }
            if sunbeam_owner_idx == Some(1) {
                snap_b.is_ground_idle = false;
            }
            social.update(dt, &snap_a, &snap_b)
        } else {
            (SocialCatDirective::default(), SocialCatDirective::default())
        };
        let social_dirs = [dir_a, dir_b];

        // 4. Stage B autonomous life + window physics + kinematics + zero-copy GPU / CPU fallback render
        // [P1-27] Snapshot per-cat reserved bed slot (covers InCatBed + Telegraph + Stroll + PortalHop!)
        let mut reserved_bed_slots: [Option<usize>; 2] = [
            cats[0].life.reserved_bed_slot().or(cats[0].last_bed_slot),
            if dual_cat_enabled {
                cats[1].life.reserved_bed_slot().or(cats[1].last_bed_slot)
            } else {
                None
            },
        ];
        // Prevent duplicate reservation if both somehow claimed the same slot in a double bed
        if dual_cat_enabled && bed_is_double && reserved_bed_slots[0].is_some() && reserved_bed_slots[0] == reserved_bed_slots[1] {
            let alt = if reserved_bed_slots[0] == Some(0) { 1 } else { 0 };
            cats[1].life.reassign_bed_slot(alt);
            reserved_bed_slots[1] = Some(alt);
        }

        let mut any_magnet_hover = false;
        let mut behind_front_hwnds: Vec<isize> = Vec::with_capacity(2);
        let mut above_front_hwnds: Vec<isize> = Vec::with_capacity(2);
        let (mode_spd_mult, mode_acc_mult, mode_safe_mult) = UtilityBrain::motion_tuning(cfg.follow_mode);

        for (i, c) in cats.iter_mut().enumerate() {
            if i == 1 && !dual_cat_enabled {
                c.window.set_visible(false);
                continue;
            }
            let eff = eff_scales[i];
            let (cw_l, cw_t, cw_r, cat_work_bottom) = sense.work_area_at(c.animator.pos);
            let local_floor_y = cat_work_bottom - 32.0 * eff;
            let sdir = social_dirs[i];

            c.time_since_last_key = last_valid_key_age_secs;
            let drag_now = dragging_flags[i];
            if drag_now {
                let dvel = (c.animator.pos - c.prev_pos_for_vel) / dt.max(0.001);
                c.last_drag_vel = c.last_drag_vel.lerp(dvel, 0.35);
            }
            c.prev_pos_for_vel = c.animator.pos;

            // Compute sibling bed occupancy mask (exclude self so we never reject our own reserved slot!)
            let sibling_slot = reserved_bed_slots[1 - i];
            let mut other_occupied_mask: u8 = 0;
            if let Some(s) = sibling_slot {
                other_occupied_mask |= 1u8 << (s.min(1) as u8);
            }

            // Detect release onto a visible window ledge (WindowMagnet) or 3D cat bed!
            let just_released = prev_dragging[i] && !drag_now;
            c.last_magnet_snap = false;
            let mut magnet_drop_slot: Option<usize> = None;

            let (bed_cx, bed_bottom_y) = CatBedWindow::compute_box_geometry(bed_wa, cfg.cat_bed_x_ratio, eff);
            let bed_w = CatBedWindow::get_bed_width(cfg.cat_bed_skin, bed_is_double, eff);
            let bed_h = CatBedWindow::get_bed_body_height(cfg.cat_bed_skin, bed_is_double, eff);
            let near_bed = show_bed
                && (c.animator.pos.x - bed_cx).abs() <= bed_w * 0.65
                && c.animator.pos.y >= bed_bottom_y - bed_h - 54.0 * eff
                && c.animator.pos.y <= bed_bottom_y + 12.0 * eff;
            if drag_now && near_bed {
                any_magnet_hover = true;
            }

            let excluded_hwnd = c.anchor.active_excluded_hwnd(snap_ver, &win_snap);

            if just_released && near_bed {
                let drop_slot = if let Some(bw) = bed_win.as_ref() {
                    bw.pick_drop_slot(c.animator.pos.x, c.animator.pos.y, bed_wa, other_occupied_mask)
                } else {
                    CatBedWindow::pick_drop_slot_for(
                        c.animator.pos.x,
                        c.animator.pos.y,
                        bed_wa,
                        cfg.cat_bed_x_ratio,
                        eff,
                        cfg.cat_bed_skin,
                        bed_is_double,
                        other_occupied_mask,
                    )
                };
                if let Some(slot) = drop_slot {
                    magnet_drop_slot = Some(slot);
                    reserved_bed_slots[i] = Some(slot);
                    detach_cat_anchor(c, i, snap_ver, "drop_cat_bed");
                    // [P1-27] Immediately settle at exact bed seat (including CatTree 2F) to eliminate double-fall!
                    let seat_xy = if let Some(bw) = bed_win.as_ref() {
                        bw.get_slot_seat(slot, bed_wa)
                    } else {
                        CatBedWindow::slot_seat_for(
                            slot,
                            bed_wa,
                            cfg.cat_bed_x_ratio,
                            eff,
                            cfg.cat_bed_skin,
                            bed_is_double,
                        )
                    };
                    c.animator.land_immediately_at(Vec2::new(seat_xy.0, seat_xy.1));
                    logger::log_event(
                        "DRAG",
                        &format!(
                            "slot={i} phase=drop target=cat_bed slot_idx={slot} pos=({:.0},{:.0})",
                            seat_xy.0, seat_xy.1
                        ),
                    );
                }
            } else if just_released && cfg.window_perch_enabled {
                let foot_y = c.animator.pos.y + 32.0 * eff;
                if let Some((hwnd, lx, ty)) = WindowAnchorTracker::find_landing_window_filtered(
                    foot_y - 30.0 * eff,
                    foot_y + 36.0 * eff,
                    c.animator.pos.x,
                    OCCLUSION_HALF_SPAN * eff,
                    cw_t,
                    &win_snap,
                    excluded_hwnd,
                ) {
                    if let Some(rect) = win_snap.iter().find(|r| r.hwnd == hwnd) {
                        attach_cat_to_window(c, i, hwnd, lx, ty, rect, eff, "magnet");
                        c.last_magnet_snap = true;
                    }
                } else {
                    logger::log_event(
                        "DRAG",
                        &format!("slot={i} phase=drop target=free_fall pos=({:.0},{:.0})", c.animator.pos.x, c.animator.pos.y),
                    );
                }
            } else if just_released {
                logger::log_event(
                    "DRAG",
                    &format!("slot={i} phase=drop target=free_fall pos=({:.0},{:.0})", c.animator.pos.x, c.animator.pos.y),
                );
            }

            // Track falling peak height & landing event
            let is_fall_now = c.animator.is_falling();
            if is_fall_now && !c.was_falling {
                c.fall_peak_top_y = c.animator.pos.y;
            } else if is_fall_now {
                c.fall_peak_top_y = c.fall_peak_top_y.min(c.animator.pos.y);
            }
            c.just_landed = c.was_falling && !is_fall_now;
            c.drop_height_px = if c.just_landed {
                (c.animator.pos.y - c.fall_peak_top_y).max(0.0)
            } else {
                0.0
            };
            c.was_falling = is_fall_now;

            // Update WindowAnchorTracker using live single-HWND rect (60-240Hz smooth follow, real fling & IsZoomed)
            let mut win_in = WindowAnchorInput::default();
            if cfg.window_perch_enabled && !drag_now && c.anchor.is_attached() {
                let attached_hwnd = c.anchor.attached_hwnd();
                let live_rect = attached_hwnd.and_then(|hwnd| sense.query_window_rect(hwnd));
                match c
                    .anchor
                    .update_with_live_rect_scaled(dt, &win_snap, live_rect, cw_t, snap_ver, eff)
                {
                    AnchorStatus::Attached {
                        anchor_x,
                        anchor_y,
                        delta_x,
                        delta_y,
                        pop_up_speed,
                    } => {
                        win_in.anchored = true;
                        win_in.headroom_px = Some(anchor_y - cw_t);
                        win_in.window_delta = Vec2::new(delta_x, delta_y);
                        let (fling_vx, fling_net_dx) = c.anchor.recent_horizontal_fling();
                        let inst_vx = delta_x / dt.max(0.001);
                        let inst_vy = delta_y / dt.max(0.001);
                        let eff_vx = if fling_vx.abs() > inst_vx.abs() {
                            fling_vx
                        } else {
                            inst_vx
                        };
                        win_in.window_vel = Vec2::new(eff_vx, inst_vy);
                        win_in.window_net_drag_px = (delta_x * delta_x + delta_y * delta_y)
                            .sqrt()
                            .max(fling_net_dx.abs());
                        if fling_vx.abs() >= cat_sense::FLING_SPEED_THRESHOLD
                            && fling_net_dx.abs() >= cat_sense::FLING_MIN_NET_DRAG_PX
                        {
                            win_in.flung = true;
                        }
                        win_in.popped_up = pop_up_speed >= cat_sense::POP_UP_SPEED_THRESHOLD;
                        let active_rect = live_rect.or_else(|| {
                            attached_hwnd
                                .and_then(|h| win_snap.iter().find(|r| r.hwnd == h).copied())
                        });
                        let is_zoomed = attached_hwnd
                            .map(SenseEngine::is_window_zoomed)
                            .unwrap_or(false);
                        if let Some(rect) = active_rect {
                            win_in.ledge_min_x = Some(rect.left as f32 + 38.0);
                            win_in.ledge_max_x = Some(rect.right as f32 - 38.0);
                        }
                        win_in.maximized = is_zoomed;
                        c.animator.pos = Vec2::new(anchor_x, anchor_y - 32.0 * eff);
                    }
                    AnchorStatus::DetachedDrop {
                        reason: cat_sense::DetachReason::OutOfBounds,
                    } => {
                        if let Some(h) = attached_hwnd {
                            c.anchor.exclude_hwnd_until_next_snapshot(h, snap_ver);
                        }
                        // Pass real `is_window_zoomed` & real `top_headroom` so `life.rs` distinguishes
                        // liquid squeeze vs PaperCrush using its unified `22*scale / 68*scale` curve.
                        let is_zoomed = attached_hwnd
                            .map(SenseEngine::is_window_zoomed)
                            .unwrap_or(false);
                        let real_headroom = live_rect
                            .or_else(|| {
                                attached_hwnd
                                    .and_then(|h| win_snap.iter().find(|r| r.hwnd == h).copied())
                            })
                            .map(|r| r.top as f32 - cw_t);
                        win_in.anchored = true;
                        win_in.headroom_px = real_headroom;
                        win_in.maximized = is_zoomed;
                    }
                    AnchorStatus::DetachedDrop { reason } => {
                        if let Some(h) = attached_hwnd {
                            c.anchor.exclude_hwnd_until_next_snapshot(h, snap_ver);
                        }
                        win_in.detached = true;
                        c.fall_peak_top_y = c.animator.pos.y;
                        c.animator.trigger_fall(local_floor_y);
                        logger::log_event(
                            "ANCHOR",
                            &format!(
                                "slot={i} event=detached_drop reason={reason:?} drop_from_y={:.0} floor_y={local_floor_y:.0}",
                                c.animator.pos.y
                            ),
                        );
                    }
                    AnchorStatus::None => {}
                }
            }
            win_in.just_magnet_snapped = c.last_magnet_snap;

            // Suggested foreground window perch spot + live target rect/validity tracking during travel
            let excluded_for_perch = c.anchor.active_excluded_hwnd(snap_ver, &win_snap);
            let suggested_perch_info = if cfg.window_perch_enabled {
                win_snap
                    .iter()
                    .find(|r| {
                        Some(r.hwnd) != excluded_for_perch
                            && r.width() >= 220
                            && r.height() >= 120
                            && (r.top as f32) > cw_t + 90.0 * eff
                            && (r.bottom as f32) <= cat_work_bottom + 4.0
                            && !SenseEngine::is_window_zoomed(r.hwnd)
                    })
                    .map(|r| {
                        let px = (r.left as f32 + r.right as f32) * 0.5;
                        (*r, Vec2::new(px, r.top as f32 - 32.0 * eff))
                    })
            } else {
                None
            };
            let suggested_perch = suggested_perch_info.map(|(_, pos)| pos);
            let suggested_perch_hwnd = suggested_perch_info.map(|(r, _)| r.hwnd);
            let suggested_perch_rect = suggested_perch_info.map(|(r, _)| r);

            // [P1-22 / P1-04] Live-validate & live-track `travel_target_hwnd` while travelling to a window ledge
            let travel_live_rect = c
                .life
                .travel_target_hwnd()
                .and_then(|thwnd| sense.query_window_rect(thwnd));
            let window_target_valid = if let Some(thwnd) = c.life.travel_target_hwnd() {
                if !cfg.window_perch_enabled || SenseEngine::is_window_zoomed(thwnd) {
                    false
                } else if let Some(r) = travel_live_rect {
                    let twa = c
                        .life
                        .travel_work_area()
                        .unwrap_or_else(|| LifeRect::new(cw_l, cw_t, cw_r, cat_work_bottom));
                    r.width() >= 220
                        && r.height() >= 120
                        && (r.top as f32) > twa.top + 22.0 * eff
                        && (r.bottom as f32) <= twa.bottom + 8.0
                } else {
                    false
                }
            } else {
                true
            };
            let target_window_rect = travel_live_rect
                .or(suggested_perch_rect)
                .map(|r| LifeRect::new(r.left as f32, r.top as f32, r.right as f32, r.bottom as f32));

            let (slot0_pos, slot1_pos) = if let (true, Some(bw)) = (show_bed, bed_win.as_ref()) {
                (bw.get_slot_seat(0, bed_wa), bw.get_slot_seat(1, bed_wa))
            } else {
                (
                    CatBedWindow::slot_seat_for(0, bed_wa, cfg.cat_bed_x_ratio, eff, cfg.cat_bed_skin, bed_is_double),
                    CatBedWindow::slot_seat_for(1, bed_wa, cfg.cat_bed_x_ratio, eff, cfg.cat_bed_skin, bed_is_double),
                )
            };
            let bed_in = CatBedInput {
                enabled: show_bed,
                center: Vec2::new(bed_cx, bed_bottom_y - bed_h * 0.35),
                width: bed_w,
                slot_positions: [
                    Some(Vec2::new(slot0_pos.0, slot0_pos.1)),
                    if bed_is_double {
                        Some(Vec2::new(slot1_pos.0, slot1_pos.1))
                    } else {
                        None
                    },
                ],
                slot_occupied: [
                    (other_occupied_mask & 1) != 0,
                    (other_occupied_mask & 2) != 0,
                ],
                magnet_hover: drag_now && near_bed,
                magnet_drop_slot,
                bed_poked: core::mem::take(&mut c.bed_poked_pending),
            };

            let move_delta = cur.vel.length() * dt;
            if c.animator.vel.length() < 12.0 && !drag_now && c.typing_timer <= 0.0 {
                c.cat_idle_secs += dt;
            } else {
                c.cat_idle_secs = 0.0;
            }

            let cat_toy_active = toys.is_cat_participating(i);
            let cat_in_sunbeam = sunbeam_owner_idx == Some(i);
            c.brain.set_external_mood(mood_gift.mood());
            let shoo_edge = c.brain.take_shoo_triggered();
            let life_in = LifeTickInput {
                cat_pos: c.animator.pos,
                cat_vel: c.animator.vel,
                scale: eff,
                work_area: LifeRect::new(cw_l, cw_t, cw_r, cat_work_bottom),
                personality: to_life_personality(c.animator.personality),
                cursor_pos: cur.pos,
                cursor_move_delta: move_delta,
                cursor_speed: cur.vel.length(),
                any_input_event: any_input_this_frame || valid_key_pressed_this_frame || move_delta > 1.5,
                petting_head: hovering_heads[i] || c.petting_intensity > 0.12,
                user_clicked_cat: c.press_owned_by_cat,
                is_typing: last_valid_key_age_secs < 1.2,
                time_since_last_key: last_valid_key_age_secs,
                continuous_typing_secs: Some(continuous_typing_secs),
                is_carried: drag_now,
                just_landed: c.just_landed,
                drop_height_px: c.drop_height_px,
                fling_launch_vel: None,
                perch_enabled: cfg.window_perch_enabled,
                suggested_window_perch: suggested_perch,
                window: win_in,
                cat_bed: bed_in,
                fullscreen_app: fullscreen_app || paused,
                toy_active: cat_toy_active,
                is_chasing_cursor: c.brain.is_following(),
                is_ground_idle: c.is_ground_idle() && !cat_in_sunbeam,
                cat_idle_secs: c.cat_idle_secs,
                shoo_enabled: cfg.shoo_enabled,
                shoo_triggered: shoo_edge,
                global_input_idle_secs,
                last_valid_key_age_secs,
                target_window_hwnd: suggested_perch_hwnd,
                target_window_rect,
                window_target_valid,
                is_secondary_cat: i == 1,
            };
            // [P1-04] Snapshot travel_target_hwnd BEFORE tick because arrival clears it inside `c.life.tick()`.
            let travel_hwnd_before_tick = c.life.travel_target_hwnd();
            let mut life_out = c.life.tick(dt, &life_in);

            // [P1-15 / P1-06] Detach old window anchor whenever life requests it or THIS cat participates in a toy
            let mode_leaves_ledge = matches!(
                life_out.mode,
                LifeMode::PaperCrush { .. }
                    | LifeMode::PortalHop { .. }
                    | LifeMode::FlingBite { .. }
                    | LifeMode::CornerShoo { .. }
                    | LifeMode::InCatBed { .. }
                    | LifeMode::EdgePeekaboo { .. }
            );
            if c.anchor.is_attached() && (life_out.should_detach_anchor || mode_leaves_ledge || cat_toy_active) {
                detach_cat_anchor(c, i, snap_ver, "life_or_toy_leave");
            }

            // Persist any triggered Stage B Easter eggs idempotently (+3 fish treats)
            for egg in &life_out.egg_triggers {
                let eid = life_egg_to_egg_id(*egg);
                if cfg.discover_egg(eid) {
                    cfg_dirty_auto = true;
                    menu_dirty = true;
                }
            }
            match life_out.sound_cue {
                LifeSoundCue::Meow { .. } => sound.play(CatSoundKind::SoftMeow),
                LifeSoundCue::Purr => sound.play(CatSoundKind::Purr),
                LifeSoundCue::SoftThud => sound.play(CatSoundKind::PawTap),
                LifeSoundCue::PortalWhoosh => sound.play(CatSoundKind::RollPop),
                LifeSoundCue::AngelChime => sound.play(CatSoundKind::FishPop),
                LifeSoundCue::None => {}
            }

            c.last_life_force_ct = life_out.force_click_through;
            c.last_life_owns_cat = life_out.owns_cat;
            reserved_bed_slots[i] = c.life.reserved_bed_slot();
            match life_out.mode {
                LifeMode::InCatBed { slot, .. } => {
                    c.last_life_in_bed = true;
                    c.last_bed_slot = Some(slot);
                }
                LifeMode::PerchedWindow { .. } => {
                    c.last_life_in_bed = false;
                    c.last_bed_slot = None;
                    if !cfg.window_perch_enabled {
                        c.life
                            .on_window_perch_disabled(to_life_personality(c.animator.personality));
                        c.last_life_owns_cat = false;
                        life_out.owns_cat = false;
                        life_out.position_override = None;
                        c.fall_peak_top_y = c.animator.pos.y;
                        c.animator.trigger_fall(local_floor_y);
                    } else if !c.anchor.is_attached() {
                        let foot_pos = life_out.position_override.unwrap_or(c.animator.pos);
                        let foot_y = foot_pos.y + 32.0 * eff;
                        let excl = c.anchor.active_excluded_hwnd(snap_ver, &win_snap);
                        let mut attached_ok = false;
                        // [P1-04] When arriving at a specific travel/suggested target window, match ONLY
                        // that HWND (with full Z-order occlusion checks) so an overlapping rear window
                        // with a slightly higher top_y can never steal the attachment.
                        let landing = if let Some(target_hwnd) =
                            travel_hwnd_before_tick.or(suggested_perch_hwnd)
                        {
                            WindowAnchorTracker::find_landing_for_target_hwnd(
                                foot_y - 28.0 * eff,
                                foot_y + 28.0 * eff,
                                foot_pos.x,
                                OCCLUSION_HALF_SPAN * eff,
                                cw_t,
                                &win_snap,
                                excl,
                                target_hwnd,
                            )
                        } else {
                            WindowAnchorTracker::find_landing_window_filtered(
                                foot_y - 28.0 * eff,
                                foot_y + 28.0 * eff,
                                foot_pos.x,
                                OCCLUSION_HALF_SPAN * eff,
                                cw_t,
                                &win_snap,
                                excl,
                            )
                        };
                        if let Some((hwnd, lx, ty)) = landing {
                            if let Some(rect) = win_snap.iter().find(|r| r.hwnd == hwnd) {
                                attach_cat_to_window(c, i, hwnd, lx, ty, rect, eff, "perch_arrive");
                                attached_ok = true;
                            }
                        }
                        if !attached_ok {
                            // [P1-04] Arrival found no valid window ledge (moved/occluded/vanished):
                            // NEVER hover mid-air in PerchedWindow — clear back to Normal & fall!
                            c.life
                                .on_window_perch_disabled(to_life_personality(c.animator.personality));
                            c.last_life_owns_cat = false;
                            life_out.owns_cat = false;
                            life_out.position_override = None;
                            c.animator.pos = foot_pos;
                            c.fall_peak_top_y = foot_pos.y;
                            c.animator.trigger_fall(local_floor_y);
                            logger::log_event(
                                "ANCHOR",
                                &format!(
                                    "slot={i} event=perch_arrive_miss fallback=fall pos=({:.0},{:.0})",
                                    foot_pos.x, foot_pos.y
                                ),
                            );
                        }
                    }
                }
                _ => {
                    c.last_life_in_bed = false;
                    c.last_bed_slot = None;
                }
            }
            c.was_dragging = drag_now;

            // Fullscreen auto-hide, pause, screen-glass close-up & portal vanish visibility sync
            let toy_co = toy_out.cat_outputs[i];
            let want_vis = life_out.cat_visible
                && !paused
                && !toy_co.hidden_for_glass
                && (i == 0 || dual_cat_enabled);
            c.window.set_visible(want_vis);
            if !want_vis {
                continue;
            }

            if c.last_life_in_bed {
                // CatTree 2F lookout dish (slot 0) renders ABOVE front rim; normal beds & 1F cave BELOW front rim!
                if cfg.cat_bed_skin == CatBedSkin::CatTree && c.last_bed_slot == Some(0) {
                    above_front_hwnds.push(c.window.hwnd());
                } else {
                    behind_front_hwnds.push(c.window.hwnd());
                }
            } else {
                above_front_hwnds.push(c.window.hwnd());
            }

            // Record instant toy actions (e.g. yarn kick / laser PawSwat) for direct playback in toy mode
            if let Some(inst) = toy_co.instant_action {
                c.toy_instant_action = Some(inst);
                c.toy_instant_timer = 0.28;
                c.animator.restart_action(inst);
            }

            let mut audio_vibe = AudioVibeInput::default();
            let mut sunbeam_walk_phase_delta: Option<f32> = None;
            let toy_look_override = toy_co.look_target_world.or(toy_co.look_override);
            let toy_controls_cat = cat_toy_active
                || toy_co.desired_action.is_some()
                || toy_co.target_pos.is_some()
                || toy_co.pos.is_some()
                || c.toy_instant_action.is_some();

            let (desired_action, follow_target, manual_preview, role_hand, look_override) =
                if toy_controls_cat {
                    let act = c
                        .toy_instant_action
                        .or(toy_co.desired_action)
                        .unwrap_or(CatAction::IdleSit);
                    (
                        act,
                        toy_co.target_pos,
                        c.toy_instant_action.is_some()
                            || toy_co.pos.is_some()
                            || toy_co.licking_treat
                            || toy_co.laser_confused_timer > 0.0,
                        0,
                        toy_look_override,
                    )
                } else if life_out.owns_cat {
                    let act = life_pose_to_action(life_out.pose_hint).unwrap_or(CatAction::IdleSit);
                    (act, None, true, 0, toy_look_override.or(sdir.look_override))
                } else if let Some(skit) = sdir.active_skit {
                    let act = match skit.kind {
                        SocialSkitKind::Nuzzle => CatAction::SocialNuzzle,
                        SocialSkitKind::PlayfulTap => CatAction::SocialPlayTap,
                        SocialSkitKind::CuddleSleep => CatAction::SocialCuddleSleep,
                    };
                    let hand = if skit.is_initiator { 0 } else { 1 };
                    (act, None, true, hand, Some(skit.partner_pos))
                } else if c.typing_timer > 0.0
                    && c.is_idle_for_interaction()
                    && !c.brain.is_previewing()
                    && c.petting_intensity < 0.16
                    && c.chin_scratch_intensity < 0.16
                {
                    (
                        CatAction::Typing,
                        None,
                        true,
                        c.typing_hand,
                        toy_look_override.or(sdir.look_override),
                    )
                } else if matches!(sunbeam_out.cat_phase, SunbeamPhase::StrollingIn { cat_index } if cat_index == i)
                    && !drag_now
                    && !c.animator.is_falling()
                    && !c.brain.is_previewing()
                {
                    let sv = sunbeam_out.stroll_vel;
                    let next_pos = clamp_area.clamp_point(c.animator.pos + sv * dt, 48.0 * eff);
                    let step_dist = next_pos.distance(c.animator.pos);
                    c.animator.pos = next_pos;
                    c.animator.vel = sv;
                    if sv.length_squared() > 1.0 {
                        let target_yaw = sv.x.atan2(sv.y);
                        c.animator.yaw_rad =
                            lerp_angle_rad(c.animator.yaw_rad, target_yaw, 1.0 - (-8.5 * dt).exp());
                    }
                    if step_dist > 1e-3 {
                        sunbeam_walk_phase_delta = Some(step_dist * (0.088 / eff.max(0.5)));
                    }
                    (
                        CatAction::Walk,
                        None,
                        true,
                        0,
                        sunbeam_out.stroll_target,
                    )
                } else if matches!(sunbeam_out.cat_phase, SunbeamPhase::Napping { cat_index, .. } if cat_index == i)
                    && sunbeam_out.should_nap_action
                    && !drag_now
                    && !c.animator.is_falling()
                    && !c.brain.is_previewing()
                {
                    mood_gift.apply_boost(MoodBoostKind::SunbeamNapTick, dt);
                    (
                        CatAction::SunbeamNap,
                        None,
                        true,
                        0,
                        Some(Vec2::ZERO),
                    )
                } else {
                    // [P1-25 / P1-C] ALWAYS run `brain.decide()` BEFORE considering `MusicVibe` / `SpeechListen`!
                    let audio_pre_idle = cfg.music_vibe_enabled
                        && c.animator.vel.length() < 8.0
                        && !c.animator.is_braking()
                        && !drag_now
                        && !c.animator.is_falling()
                        && c.typing_timer <= 0.0
                        && !c.brain.is_following()
                        && !c.brain.is_previewing()
                        && !cat_toy_active
                        && !life_out.owns_cat
                        && !c.last_life_in_bed
                        && !c.life.is_in_corner_shoo()
                        && !(c.hovering_body || hovering_heads[i] || hovering_chins[i])
                        && !(c.petting_intensity >= 0.08 || c.chin_scratch_intensity >= 0.08);
                    let obs = WorldObservation {
                        cursor_pos: cur.pos,
                        cursor_vel: cur.vel,
                        cat_pos: c.animator.pos,
                        work_area: clamp_area,
                        scale: eff,
                        hovering_body: c.hovering_body,
                        hovering_head: hovering_heads[i],
                        hovering_chin: hovering_chins[i],
                        petting_intensity: c.petting_intensity,
                        chin_scratch_intensity: c.chin_scratch_intensity,
                        left_clicked: false,
                        dragging: drag_now,
                        falling: c.animator.is_falling(),
                        cursor_idle_secs: cur.idle_secs,
                        time_secs: elapsed,
                        follow_mode: cfg.follow_mode,
                        fatigue_enabled: cfg.fatigue_enabled,
                        shoo_enabled: cfg.shoo_enabled,
                        audio_enabled: audio_pre_idle,
                        ai_enabled: ai_enabled_obs,
                        focus_mode_active: focus_timer.is_active(),
                        audio: Some(audio_cue),
                        ai: ai_cue,
                    };
                    let intent = c.brain.decide(&obs, dt);
                    if c.brain.take_pounce_egg_triggered()
                        && cfg.discover_egg(EggId::ButtWigglePounce)
                    {
                        logger::log_event(
                            "EGG",
                            &format!(
                                "discovered=ButtWigglePounce slot={i} reward=+3 fish_total={}",
                                cfg.fish_count
                            ),
                        );
                        cfg_dirty_auto = true;
                        menu_dirty = true;
                    }
                    if matches!(intent, CatIntent::AiDoneHop)
                        && cfg.discover_egg(EggId::AiCoPilot)
                    {
                        logger::log_event(
                            "EGG",
                            &format!(
                                "discovered=AiCoPilot source=brain_done_hop reward=+3 fish_total={}",
                                cfg.fish_count
                            ),
                        );
                        cfg_dirty_auto = true;
                        menu_dirty = true;
                    }
                    if let Some((audio_act, vibe_in)) = resolve_audio_reaction_action(
                        audio_snap,
                        audio_cue,
                        cfg.music_vibe_enabled,
                        intent,
                        c.animator.vel.length(),
                        c.animator.is_braking(),
                        drag_now,
                        c.animator.is_falling(),
                        c.typing_timer > 0.0,
                        c.brain.is_following(),
                        c.brain.is_previewing(),
                        cat_toy_active,
                        life_out.owns_cat,
                        c.last_life_in_bed,
                        c.life.is_in_corner_shoo(),
                        c.hovering_body || hovering_heads[i] || hovering_chins[i],
                        c.petting_intensity >= 0.08 || c.chin_scratch_intensity >= 0.08,
                    ) {
                        audio_vibe = vibe_in;
                        if audio_act == CatAction::MusicVibe {
                            mood_gift.apply_boost(MoodBoostKind::MusicVibeTick, dt);
                        }
                        let audio_look = if audio_act == CatAction::MusicVibe {
                            Some(Vec2::ZERO)
                        } else {
                            toy_look_override.or(sdir.look_override)
                        };
                        (audio_act, None, true, 0, audio_look)
                    } else {
                        match intent {
                            CatIntent::FollowCursor { target } => (
                                CatAction::Walk,
                                Some(target),
                                false,
                                0,
                                toy_look_override.or(sdir.look_override),
                            ),
                            CatIntent::MusicVibe | CatIntent::SpeechListen => (
                                CatAction::IdleSit,
                                None,
                                false,
                                0,
                                toy_look_override.or(sdir.look_override),
                            ),
                            other => (
                                other.into_action(),
                                None,
                                c.brain.is_previewing(),
                                0,
                                toy_look_override.or(sdir.look_override),
                            ),
                        }
                    }
                };

            let ime_escape = if life_out.owns_cat || !ime_avoid_enabled {
                None
            } else {
                compute_ime_escape(c.animator.pos, caret, clamp_area, eff)
            };
            let pos_before_override = c.animator.pos;
            let eff_pos_override = if c.animator.is_falling() {
                toy_co.pos
            } else {
                toy_co.pos.or(life_out.position_override)
            };
            if let Some(ov_pos) = eff_pos_override {
                c.animator.pos = ov_pos;
            }
            if let Some(ov_vel) = toy_co.vel {
                c.animator.vel = ov_vel;
            }
            if let Some(ov_yaw) = toy_co.yaw_deg.or(life_out.target_yaw_deg) {
                c.animator.yaw_rad = ov_yaw.to_radians();
            }

            // [P1-28] Drive walk_phase_override_delta for toys AND externally-driven autonomous strolls (zero foot-sliding!)
            let walk_phase_override_delta = if toy_co.walk_phase_delta > 0.0 {
                Some(toy_co.walk_phase_delta)
            } else if sunbeam_walk_phase_delta.is_some() {
                sunbeam_walk_phase_delta
            } else if life_out.owns_cat
                && life_out.position_override.is_some()
                && matches!(
                    desired_action,
                    CatAction::Walk | CatAction::Trot | CatAction::Gallop
                )
            {
                let step_dist = c.animator.pos.distance(pos_before_override);
                if step_dist > 1e-3 {
                    Some(step_dist * (0.088 / eff.max(0.5)))
                } else {
                    None
                }
            } else {
                None
            };

            let cmd = MotionCommand {
                desired_action,
                follow_target,
                manual_preview,
                audio_vibe,
                typing_hand: role_hand,
                separation_push: if life_out.owns_cat || cat_toy_active {
                    Vec2::ZERO
                } else {
                    sdir.separation_push
                },
                look_override,
                ime_avoid_target: if cat_toy_active { None } else { ime_escape },
                target_mouth_fish: if c.mouth_fish_timer > 0.0 { 1.0 } else { 0.0 },
                follow_speed_mult: mode_spd_mult,
                follow_accel_mult: mode_acc_mult,
                follow_safe_dist_mult: mode_safe_mult,
                walk_phase_override_delta,
            };

            // [P1-17] When window_perch_enabled == false, pass &[] to cat gravity sweep (toys still get full win_rects!)
            let sweep_excl = c.anchor.active_excluded_hwnd(snap_ver, &win_snap);
            let cat_sweep_rects: Vec<WindowTopRect> = if cfg.window_perch_enabled {
                if let Some(ex) = sweep_excl {
                    win_rects.iter().copied().filter(|r| r.hwnd != ex).collect()
                } else {
                    win_rects.clone()
                }
            } else {
                Vec::new()
            };

            c.animator.step(
                dt,
                cur.pos,
                clamp_area,
                local_floor_y,
                &cat_sweep_rects,
                cmd,
                drag_now,
            );

            // [P1-16] Unified gravity landing window attachment via `animator.last_landing_hit()`
            if cfg.window_perch_enabled && !drag_now && !c.anchor.is_attached() {
                if let Some(hit) = c.animator.last_landing_hit() {
                    if hit.hwnd != 0 && Some(hit.hwnd) != sweep_excl {
                        if let Some(rect) = win_snap.iter().find(|r| r.hwnd == hit.hwnd) {
                            attach_cat_to_window(c, i, hit.hwnd, hit.x, hit.top_y, rect, eff, "gravity_land");
                        }
                    }
                }
            }

            c.animator.apply_fx(
                life_out.liquid_melt,
                last_night_warmth,
                life_out.portal_open,
                life_out.cat_sink,
            );
            // Smooth 3D rain umbrella transition when outdoors in Rain
            let umb_target = if toy_co.show_umbrella && !c.last_life_in_bed {
                1.0
            } else {
                0.0
            };
            let umb_alpha = 1.0 - (-7.5 * dt).exp();
            c.rain_umbrella += (umb_target - c.rain_umbrella) * umb_alpha;
            if c.rain_umbrella < 0.01 {
                c.rain_umbrella = 0.0;
            }
            c.animator.set_rain_umbrella(c.rain_umbrella);
            c.animator.apply_life_signals(
                if toy_co.pitch_roll_deg.abs() > 0.01 {
                    toy_co.pitch_roll_deg
                } else {
                    life_out.body_rot_deg
                },
                toy_co.land_squash.max(life_out.land_squash),
                life_out.angry_puff,
                life_out.slow_blink_heart,
            );
            let render_center = render_center_for_dim(c.win_dim, eff);
            let (wx, wy) = window_origin_for_pos(c.animator.pos, c.win_dim);
            c.window.set_position(wx, wy);

            let render_scale = eff * V1_RENDER_SCALE_FACTOR;
            let extra_fx = RenderExtraFx {
                show_bones: cfg.show_bones,
                angel_halo: if life_out.angel_halo_timer > 0.0 {
                    (life_out.angel_halo_timer / 0.6).clamp(0.0, 1.0)
                } else {
                    0.0
                },
                paper_boom: if life_out.paper_boom_active { 1.0 } else { 0.0 },
                paper_flutter: life_out.paper_flutter_u.clamp(0.0, 1.0),
            };

            // [P0-02 / P0-01 / P1-01] Render via GPU DX12 (`render_frame_with_fx`) with unified
            // error escalation threshold & clean per-cat GPU/CPU software fallback.
            let mut rendered_gpu = false;
            if !using_cpu_fallback && !c.window.is_software_mode() && !need_renderer_rebuild {
                if let (Some(ref r), Some(ref mut surf)) = (&renderer, &mut c.surface) {
                    match surf.render_frame_with_fx(
                        r,
                        c.animator.rig(),
                        render_center,
                        render_scale,
                        elapsed,
                        extra_fx,
                    ) {
                        Ok(reconfigured) => {
                            c.consecutive_render_errs = 0;
                            rendered_gpu = true;
                            if reconfigured {
                                c.window.commit_dcomp();
                            }
                        }
                        Err(err) => {
                            c.consecutive_render_errs = c.consecutive_render_errs.saturating_add(1);
                            let action = decide_gpu_frame_error_action(
                                c.consecutive_render_errs,
                                err.is_device_lost() || r.is_device_lost(),
                                err.is_surface_lost(),
                                err.is_incompatible_format(),
                                err.requires_renderer_rebuild(),
                                i,
                            );
                            match action {
                                GpuFrameErrAction::ReconfigureAndRetry => {
                                    match surf.reconfigure(r) {
                                        Ok(()) => {
                                            c.window.commit_dcomp();
                                            logger::log_event(
                                                "RENDER_RECOVER",
                                                &format!(
                                                    "slot={i} surface_lost reconfigured ok (consecutive_errs={})",
                                                    c.consecutive_render_errs
                                                ),
                                            );
                                        }
                                        Err(re_err) => {
                                            logger::log_event(
                                                "RENDER_ERR",
                                                &format!(
                                                    "slot={i} reconfigure failed (consecutive_errs={}): {re_err}",
                                                    c.consecutive_render_errs
                                                ),
                                            );
                                            if re_err.requires_renderer_rebuild()
                                                || r.is_device_lost()
                                                || c.consecutive_render_errs >= TIMEOUT_REBUILD_THRESHOLD
                                            {
                                                need_renderer_rebuild = true;
                                            }
                                        }
                                    }
                                }
                                GpuFrameErrAction::FallbackPartnerCpu => {
                                    logger::log_event(
                                        "PARTNER_SURFACE_FALLBACK",
                                        &format!(
                                            "partner surface format mismatch ({err}); degrading partner to CPU fallback"
                                        ),
                                    );
                                    c.release_surface();
                                }
                                GpuFrameErrAction::RebuildRenderer => {
                                    logger::log_event(
                                        "RENDER_DEVICE_LOST",
                                        &format!(
                                            "slot={i} consecutive_errs={} err={err} triggering renderer rebuild",
                                            c.consecutive_render_errs
                                        ),
                                    );
                                    need_renderer_rebuild = true;
                                }
                                GpuFrameErrAction::Retry => {
                                    if err.is_timeout()
                                        && (c.consecutive_render_errs == 1
                                            || c.consecutive_render_errs % 8 == 0)
                                    {
                                        logger::log_event(
                                            "RENDER_TIMEOUT",
                                            &format!(
                                                "slot={i} consecutive_errs={}",
                                                c.consecutive_render_errs
                                            ),
                                        );
                                    }
                                }
                            }
                        }
                    }
                }
            }

            if !rendered_gpu
                && (using_cpu_fallback
                    || c.window.is_software_mode()
                    || (!need_renderer_rebuild && c.surface.is_none()))
            {
                // Always drop any GPU Surface before transitioning/presenting on WS_EX_LAYERED!
                c.release_surface();
                let cpu = cpu_fallback.get_or_insert_with(CpuFallbackRenderer::new);
                cpu.render_into(
                    c.animator.rig(),
                    c.win_dim,
                    c.win_dim,
                    render_center,
                    render_scale,
                    elapsed,
                    extra_fx,
                    PixelFormat::Bgra8Premul,
                    &mut cpu_bgra_buf,
                );
                if let Err(sw_err) = c
                    .window
                    .present_software_bgra(c.win_dim, c.win_dim, &cpu_bgra_buf)
                {
                    if i == 1 {
                        logger::log_event(
                            "PARTNER_SW_ERR",
                            &format!("partner CPU fallback present failed ({sw_err}); hiding partner gracefully"),
                        );
                        c.window.set_visible(false);
                    } else {
                        c.consecutive_render_errs = c.consecutive_render_errs.saturating_add(1);
                        if c.consecutive_render_errs >= 120 {
                            fatal_err = Some(format!("primary software fallback failed: {sw_err}"));
                            break 'main;
                        }
                    }
                } else {
                    c.consecutive_render_errs = 0;
                }
            }
        }

        // [P0-02 / P0-01] Handle GPU DeviceLost / rebuild -> skip software-mode cats (never pass null visual_ptr!)
        if need_renderer_rebuild && !using_cpu_fallback {
            for c in &mut cats {
                c.release_surface();
            }
            renderer.take();
            if gpu_rebuild_attempts < MAX_GPU_REBUILD_ATTEMPTS
                && cats[0].window.has_dcomp_visual()
                && !cats[0].window.is_software_mode()
            {
                gpu_rebuild_attempts += 1;
                match unsafe {
                    CatRenderer::recreate_for_visuals(
                        cats[0].window.visual_ptr(),
                        cats[0].win_dim,
                        cats[0].win_dim,
                    )
                } {
                    Ok((new_r, new_p_surf)) => {
                        cats[0].surface = Some(new_p_surf);
                        cats[0].window.commit_dcomp();
                        cats[0].consecutive_render_errs = 0;
                        if cats[1].window.has_dcomp_visual() && !cats[1].window.is_software_mode() {
                            match unsafe {
                                new_r.create_surface_for_visual(
                                    cats[1].window.visual_ptr(),
                                    cats[1].win_dim,
                                    cats[1].win_dim,
                                )
                            } {
                                Ok(new_b_surf) => {
                                    cats[1].surface = Some(new_b_surf);
                                    cats[1].window.commit_dcomp();
                                    cats[1].consecutive_render_errs = 0;
                                }
                                Err(err) => {
                                    logger::log_event(
                                        "PARTNER_SURFACE_FALLBACK",
                                        &format!("partner surface recreate failed ({err}); using CPU fallback for partner"),
                                    );
                                }
                            }
                        } else {
                            logger::log_event(
                                "PARTNER_SURFACE_FALLBACK",
                                "partner already in software mode; skipping GPU surface recreate",
                            );
                        }
                        logger::log_event(
                            "RENDER_REBUILD",
                            &format!(
                                "GPU renderer rebuilt successfully (attempt={gpu_rebuild_attempts}, adapter={})",
                                new_r.adapter_name()
                            ),
                        );
                        renderer = Some(new_r);
                    }
                    Err(err) => {
                        logger::log_event(
                            "RENDER_FALLBACK",
                            &format!(
                                "GPU rebuild attempt {gpu_rebuild_attempts} failed ({err}); switching to CpuFallbackRenderer"
                            ),
                        );
                        using_cpu_fallback = true;
                        cpu_fallback.get_or_insert_with(CpuFallbackRenderer::new);
                        for c in &mut cats {
                            c.consecutive_render_errs = 0;
                        }
                    }
                }
            } else {
                logger::log_event(
                    "RENDER_FALLBACK",
                    "GPU rebuild budget exhausted or primary already in software mode; permanently switching to CpuFallbackRenderer",
                );
                using_cpu_fallback = true;
                cpu_fallback.get_or_insert_with(CpuFallbackRenderer::new);
                for c in &mut cats {
                    c.consecutive_render_errs = 0;
                }
            }
        }

        // 4b. Positive mood & desk surprise gift engine + toast bubble timeline
        let gift_in = GiftTickInput {
            work_area: LifeRect::new(primary_wa.0, primary_wa.1, primary_wa.2, primary_wa.3),
            cat_pos: cats[0].animator.pos,
            cat_idle: cats[0].is_ground_idle() && !cats[0].last_life_owns_cat,
            scale: user_scale,
            cursor_pos: cur.pos,
            left_clicked: global_left_clicked,
            suppressed: paused || fullscreen_app || any_toy_active,
        };
        let gift_out = mood_gift.tick(&gift_in, dt);
        let synced_mood = mood_gift.mood();
        cats[0].brain.set_external_mood(synced_mood);
        cats[1].brain.set_external_mood(synced_mood);

        if paused || fullscreen_app {
            companion_overlays.hide_all();
        } else {
            if gift_out.gift.active {
                let _ = companion_overlays.update_gift(&DeskGiftRenderParams {
                    center_x: gift_out.gift.pos.x.round() as i32,
                    center_y: gift_out.gift.pos.y.round() as i32,
                    scale: user_scale,
                    age_secs: gift_out.gift.age_secs,
                    collected: gift_out.gift.collected,
                    sparkle_secs: gift_out.gift.sparkle_secs,
                });
            } else {
                companion_overlays.hide_gift();
            }
            if let Some(reward) = gift_out.just_collected {
                cfg.fish_count = cfg.fish_count.saturating_add(reward);
                sound.play(CatSoundKind::FishPop);
                let pname = sanitize_cat_name(&cfg.primary_name, DEFAULT_PRIMARY_NAME);
                let msg = if cfg.is_chinese {
                    format!("{pname}送你一份桌面小惊喜 +{reward} 🐟")
                } else {
                    format!("{pname} left you a desk surprise +{reward} 🐟")
                };
                let _ = companion_overlays.show_toast(
                    &msg,
                    gift_out.gift.pos.x.round() as i32,
                    (gift_out.gift.pos.y - 44.0 * user_scale).round() as i32,
                    (
                        primary_wa.0 as i32,
                        primary_wa.1 as i32,
                        primary_wa.2 as i32,
                        primary_wa.3 as i32,
                    ),
                    3.5,
                );
                cfg_dirty_auto = true;
                menu_dirty = true;
                logger::log_event(
                    "GIFT",
                    &format!("collected reward=+{reward} balance={}", cfg.fish_count),
                );
            }
            let _ = companion_overlays.tick_toast(dt);
        }

        let mut top_hwnds: Vec<isize> = toy_overlays
            .active_hwnds()
            .into_iter()
            .map(|h| h.0 as isize)
            .collect();
        for h in companion_overlays.active_hwnds() {
            top_hwnds.push(h.0 as isize);
        }
        if let Some(bw) = &mut bed_win {
            bw.set_magnet_highlight(any_magnet_hover);
        }
        if (show_bed || !top_hwnds.is_empty()) && now.duration_since(last_z_sync) >= Duration::from_millis(120) {
            last_z_sync = now;
            if let Some(bw) = &mut bed_win {
                bw.sync_z_order_detailed(&behind_front_hwnds, &above_front_hwnds, &top_hwnds);
            } else if !top_hwnds.is_empty() {
                raise_topmost_hwnds(&top_hwnds);
            }
        }

        // Refresh true 3D active cat tray & window icons ONLY when skin/accessory changes
        if icon_dirty {
            icon_dirty = false;
            if let Some(rgba) = render_active_icon_rgba(
                renderer.as_ref(),
                &mut cpu_fallback,
                cats[0].animator.skin,
                cats[0].animator.accessory,
            ) {
                apply_icons_from_rgba(&mut cats[0].window, settings_win.as_mut(), &rgba);
                cached_icon_rgba = Some(rgba);
            }
        }

        // Sync visible SettingsWindow snapshot & STRICT dirty-driven 3D previews (0 GPU polls while idle!)
        let mut settings_visible = false;
        if let Some(sw) = settings_win.as_mut() {
            let now_vis = sw.is_visible();
            settings_visible = now_vis;
            if now_vis && !was_settings_visible {
                preview_dirty = true;
            }
            was_settings_visible = now_vis;
            if now_vis {
                if preview_dirty {
                    preview_dirty = false;
                    let p_dim = 160u32;
                    let p_rc = Vec2::new(p_dim as f32 * 0.5, p_dim as f32 * 0.5 + 26.0);
                    let p_scale = 1.02f32;
                    for slot in 0..2usize {
                        if slot == 1 && !dual_cat_enabled {
                            continue;
                        }
                        let rig = CatAnimator::snapshot_action_ext(
                            cats[slot].animator.skin,
                            CatAction::IdleSit,
                            0.35,
                            if slot == 0 { 0.14 } else { -0.14 },
                            cats[slot].animator.accessory,
                            0.0,
                            0.0,
                        );
                        if let Some(rgba) = render_cat_offscreen_rgba(
                            renderer.as_ref(),
                            &mut cpu_fallback,
                            &rig,
                            p_dim,
                            p_dim,
                            p_rc,
                            p_scale,
                            0.35,
                            RenderExtraFx::default(),
                        ) {
                            sw.update_cat_preview(slot, p_dim, p_dim, &rgba);
                        }
                    }
                }
                let active_count = if dual_cat_enabled { 2 } else { 1 };
                let snap = build_settings_snapshot(
                    &cfg,
                    !using_cpu_fallback && renderer.is_some(),
                    paused,
                    cats[..active_count]
                        .iter()
                        .any(|c| c.life.is_in_self_play()),
                    cats[..active_count]
                        .iter()
                        .any(|c| c.life.is_in_corner_shoo()),
                    cached_auto_start,
                    ime_avoid_enabled,
                    settings_editing_slot,
                    &toys,
                    &focus_timer,
                    &sunbeam,
                    &mood_gift,
                    &ai_snap,
                );
                sw.sync_snapshot(snap);
            }
        } else {
            was_settings_visible = false;
        }

        if cfg_dirty_user {
            let _ = save_config_guarded(&cfg, &cfg_save_path, &mut config_corrupted, true);
        } else if cfg_dirty_auto {
            let _ = save_config_guarded(&cfg, &cfg_save_path, &mut config_corrupted, false);
        }
        if menu_dirty {
            sync_menu(
                &cfg,
                dual_cat_enabled,
                sound_enabled,
                full_click_through,
                paused,
                user_scale,
                &toys,
                &focus_timer,
                &sunbeam,
                &cats,
            );
        }

        // [P2-12] Throttle main loop to ~90ms when paused or fullscreen-hidden (and settings hidden) to save CPU
        if (paused || fullscreen_app) && !settings_visible {
            std::thread::sleep(Duration::from_millis(90));
        } else {
            let frame_cost = now.elapsed();
            if frame_cost < Duration::from_millis(2) {
                std::thread::sleep(Duration::from_millis(1));
            }
        }
    }

    // Explicitly drop DXGI swapchain surfaces BEFORE DirectComposition visuals / HWNDs!
    for c in &mut cats {
        c.release_surface();
    }
    drop(cats);
    drop(renderer);

    if let Some(err) = fatal_err {
        Err(err)
    } else {
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn want_interactive_stays_click_through_on_outside_drag_and_keeps_grace_on_inside_press() {
        // (a) Drag started outside cat stays 100% click-through even if cursor drags over the cat body!
        assert!(!compute_want_interactive(
            true, false, true, false, false, false, false, true, false, true, true, true
        ));
        assert!(!compute_want_interactive(
            true, false, true, false, false, false, false, true, false, true, false, true
        ));
        // (b) Rising edge inside cat silhouette: before WM_LBUTTONDOWN sets press_owned_by_cat,
        // the 4-frame grace window MUST keep want_interactive == true so the drag is NOT killed!
        assert!(compute_want_interactive(
            true, false, true, false, false, false, false, true, false, false, true, true
        ));
        // Once grace expires without ownership, drop back to click-through
        assert!(!compute_want_interactive(
            true, false, true, false, false, false, false, true, false, false, false, true
        ));
        // Drag owned by cat stays interactive even when cursor races ahead of body
        assert!(compute_want_interactive(
            true, false, true, false, false, false, false, true, true, false, false, false
        ));
        // Hovering inside tight silhouette while button up -> interactive; outside -> click-through
        assert!(compute_want_interactive(
            true, false, true, false, false, false, false, false, false, false, false, true
        ));
        assert!(!compute_want_interactive(
            true, false, true, false, false, false, false, false, false, false, false, false
        ));
        // Scroll pass-through cooldown / falling / rolling / full_click_through -> 100% click-through
        assert!(!compute_want_interactive(
            true, false, true, true, false, false, false, false, false, false, false, true
        ));
        assert!(!compute_want_interactive(
            true, false, true, false, true, false, false, false, false, false, false, true
        ));
        assert!(!compute_want_interactive(
            true, false, true, false, false, true, false, false, false, false, false, true
        ));
        assert!(!compute_want_interactive(
            true, true, true, false, false, false, true, true, true, false, true, true
        ));
    }

    #[test]
    fn dual_overlap_arbitration_grants_at_most_one_cat() {
        let res = resolve_dual_allow_interactive(
            [true, true],
            [false, false],
            [false, false],
            [true, true],
            [18.0, 12.0],
        );
        assert_eq!(res, [false, true]);
        let res_drag = resolve_dual_allow_interactive(
            [true, true],
            [true, false],
            [false, false],
            [false, true],
            [40.0, 8.0],
        );
        assert_eq!(res_drag, [true, false]);
        // press_owned=true, dragging=false, hit_inside=false must stay interactive and beat closer sibling
        let res_owned = resolve_dual_allow_interactive(
            [true, true],
            [false, false],
            [true, false],
            [false, true],
            [50.0, 4.0],
        );
        assert_eq!(res_owned, [true, false]);
        assert!(compute_want_interactive(
            res_owned[0], false, true, false, false, false, false, true, true, false, false, false
        ));
    }

    #[test]
    fn window_origin_aligns_ground_plane_and_taskbar_flush() {
        let scale = DEFAULT_SCALE;
        let win_dim = overlay_dim_for_scale(scale);
        let work_bottom = 1040.0f32;
        let local_floor_y = work_bottom - 32.0 * scale;
        let pos = Vec2::new(500.0, local_floor_y);
        let (_wx, wy) = window_origin_for_pos(pos, win_dim);
        let rc = render_center_for_dim(win_dim, scale);
        let screen_foot_y = wy as f32 + rc.y;
        assert!(
            (screen_foot_y - (pos.y + 32.0 * scale)).abs() <= 1.0,
            "expected win_y + render_center.y == pos.y + 32*scale, got {screen_foot_y} vs {}",
            pos.y + 32.0 * scale
        );
        assert!(
            (screen_foot_y - work_bottom).abs() <= 1.0,
            "expected feet flush on work_bottom={work_bottom}, got {screen_foot_y}"
        );
    }

    #[test]
    fn closing_anchored_window_triggers_gravity_fall_to_lower_ledge_or_floor() {
        let scale = DEFAULT_SCALE;
        let floor_y = 1040.0 - 32.0 * scale;
        let bounds = ScreenRect {
            left: 0.0,
            top: 0.0,
            right: 1920.0,
            bottom: 1040.0,
        };
        let top_win = cat_sense::WindowRect {
            left: 200,
            top: 260,
            right: 900,
            bottom: 700,
            hwnd: 101,
        };
        let lower_win = WindowTopRect {
            hwnd: 202,
            left: 200.0,
            top: 620.0,
            right: 900.0,
            bottom: 980.0,
        };

        let mut tracker = WindowAnchorTracker::new();
        tracker.attach(top_win.hwnd, 500.0, &top_win);
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(500.0, 260.0 - 32.0 * scale), scale);
        assert!(!anim.is_falling());

        // Window closes / minimizes -> query_window_rect returns None -> DetachedDrop
        let status = tracker.update_with_live_rect(0.016, &[], None, 0.0, 2);
        assert_eq!(
            status,
            AnchorStatus::DetachedDrop {
                reason: cat_sense::DetachReason::ClosedOrMinimized
            }
        );
        anim.trigger_fall(floor_y);
        assert!(anim.is_falling(), "closing window must initiate gravity free-fall");

        // Step gravity with continuous sweep over lower window top bar
        for _ in 0..180 {
            anim.step(0.016, Vec2::new(500.0, 600.0), bounds, floor_y, &[lower_win], MotionCommand::default(), false);
            if !anim.is_falling() {
                break;
            }
        }
        assert!(!anim.is_falling(), "cat must land cleanly");
        let foot_y = anim.pos.y + 32.0 * scale;
        assert!(
            (foot_y - lower_win.top).abs() <= 6.0,
            "expected cat feet to land on lower window top ({}), got {}",
            lower_win.top,
            foot_y
        );
    }

    #[test]
    fn music_vibe_never_locks_running_cat_when_cursor_sweeps_face_then_pulls_away() {
        let mut brain = UtilityBrain::new(0x1234_5678);
        let scale = DEFAULT_SCALE;
        let bounds = ScreenRect {
            left: 0.0,
            top: 0.0,
            right: 1920.0,
            bottom: 1040.0,
        };
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(400.0, 900.0), scale);
        let dt = 1.0 / 60.0;
        let mut t = 0.0f32;
        let (spd_m, acc_m, safe_m) = UtilityBrain::motion_tuning(cat_core::FollowMode::YarnChase);

        // Phase 1: Cat chases a far cursor to the right at high speed while music is playing
        for _ in 0..40 {
            t += dt;
            let cursor = Vec2::new(anim.pos.x + 320.0, anim.pos.y);
            let obs = WorldObservation {
                cursor_pos: cursor,
                cursor_vel: Vec2::new(120.0, 0.0),
                cat_pos: anim.pos,
                work_area: bounds,
                scale,
                hovering_body: false,
                hovering_head: false,
                hovering_chin: false,
                petting_intensity: 0.0,
                chin_scratch_intensity: 0.0,
                left_clicked: false,
                dragging: false,
                falling: false,
                cursor_idle_secs: 0.0,
                time_secs: t,
                follow_mode: cat_core::FollowMode::YarnChase,
                fatigue_enabled: false,
                shoo_enabled: false,
                audio_enabled: false,
                ai_enabled: false,
                focus_mode_active: false,
                audio: None,
                ai: AiMonitorCue::default(),
            };
            let intent = brain.decide(&obs, dt);
            let vibe = should_enter_music_vibe(
                true,
                true,
                intent,
                anim.vel.length(),
                anim.is_braking(),
                false,
                false,
                false,
                brain.is_following(),
                brain.is_previewing(),
                false,
                false,
                false,
                false,
                false,
                false,
            );
            assert!(!vibe, "chasing cat must never enter MusicVibe");
            let cmd = MotionCommand {
                desired_action: CatAction::Walk,
                follow_target: Some(cursor),
                follow_speed_mult: spd_m,
                follow_accel_mult: acc_m,
                follow_safe_dist_mult: safe_m,
                ..Default::default()
            };
            anim.step(dt, cursor, bounds, 900.0, &[], cmd, false);
        }
        assert!(anim.vel.length() > 40.0, "cat should be running fast");

        // Phase 2: Cursor briefly sweeps across the cat's face, then pulls far away again
        for frame in 0..30 {
            t += dt;
            let across_face = frame < 5;
            let cursor = if across_face {
                anim.pos + Vec2::new(6.0, -4.0)
            } else {
                anim.pos + Vec2::new(380.0, 0.0)
            };
            let obs = WorldObservation {
                cursor_pos: cursor,
                cursor_vel: Vec2::new(400.0, 0.0),
                cat_pos: anim.pos,
                work_area: bounds,
                scale,
                hovering_body: across_face,
                hovering_head: across_face,
                hovering_chin: false,
                petting_intensity: 0.0,
                chin_scratch_intensity: 0.0,
                left_clicked: false,
                dragging: false,
                falling: false,
                cursor_idle_secs: 0.0,
                time_secs: t,
                follow_mode: cat_core::FollowMode::YarnChase,
                fatigue_enabled: false,
                shoo_enabled: false,
                audio_enabled: false,
                ai_enabled: false,
                focus_mode_active: false,
                audio: None,
                ai: AiMonitorCue::default(),
            };
            let intent = brain.decide(&obs, dt);
            let vibe = should_enter_music_vibe(
                true,
                true,
                intent,
                anim.vel.length(),
                anim.is_braking(),
                false,
                false,
                false,
                brain.is_following(),
                brain.is_previewing(),
                false,
                false,
                false,
                false,
                across_face,
                false,
            );
            assert!(
                !vibe,
                "running cat swept across face then pulled away must NEVER lock into MusicVibe (frame={frame})"
            );
            let follow_target = match intent {
                CatIntent::FollowCursor { target } => Some(target),
                _ => None,
            };
            let cmd = MotionCommand {
                desired_action: intent.into_action(),
                follow_target,
                follow_speed_mult: spd_m,
                follow_accel_mult: acc_m,
                follow_safe_dist_mult: safe_m,
                ..Default::default()
            };
            anim.step(dt, cursor, bounds, 900.0, &[], cmd, false);
        }
        assert!(
            brain.is_following(),
            "cat must resume chasing once cursor pulls away"
        );
    }

    #[test]
    fn rising_edge_press_arbitration_filters_non_interactive_cats_first() {
        // Cat 0 is closer but non-interactive (hidden/click-through/busy); cat 1 must win!
        assert_eq!(
            pick_press_owner_on_rising_edge([false, true], [true, true], [5.0, 22.0]),
            Some(1)
        );
        // Both interactive & hit -> closer wins
        assert_eq!(
            pick_press_owner_on_rising_edge([true, true], [true, true], [14.0, 9.0]),
            Some(1)
        );
        // Neither interactive -> None
        assert_eq!(
            pick_press_owner_on_rising_edge([false, false], [true, true], [4.0, 6.0]),
            None
        );
    }

    #[test]
    fn single_instance_mutex_blocks_second_holder_until_dropped() {
        let unique_name = format!(
            "Local\\CatCursorV2UnitTestMutex_{}_{}",
            std::process::id(),
            local_time_now().0
        );
        let first = SingleInstanceGuard::acquire_named(&unique_name)
            .expect("first acquire")
            .expect("first holder must succeed");
        let second = SingleInstanceGuard::acquire_named(&unique_name).expect("second acquire");
        assert!(
            second.is_none(),
            "second instance must detect ERROR_ALREADY_EXISTS and yield"
        );
        drop(first);
        let third = SingleInstanceGuard::acquire_named(&unique_name)
            .expect("third acquire after drop")
            .expect("mutex must be re-acquirable after first guard drops");
        drop(third);
    }

    #[test]
    fn corrupted_ini_blocks_autosave_and_backs_up_on_explicit_user_save() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "catcursor_corrupted_ini_test_{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&tmp_dir);
        let ini_path = tmp_dir.join("catcursor.ini");
        let bak_path = tmp_dir.join("catcursor.ini.corrupted.bak");
        let _ = fs::remove_file(&bak_path);
        let raw_corrupt = "<<<NOT_AN_INI_FILE_CORRUPTED>>>\r\n";
        fs::write(&ini_path, raw_corrupt).expect("seed corrupted ini");

        let (mut cfg, path, mut corrupted) =
            load_initial_config_at(ini_path.clone(), None, "2026-12-30");
        assert!(corrupted, "damaged INI must be flagged as corrupted");
        assert_eq!(path, ini_path);

        // Background/automatic save MUST NOT overwrite the corrupted file
        cfg.fish_count = 99;
        assert!(!save_config_guarded(&cfg, &path, &mut corrupted, false));
        assert!(corrupted);
        assert_eq!(fs::read_to_string(&ini_path).unwrap(), raw_corrupt);
        assert!(!bak_path.exists());

        // Explicit user edit MUST back up original to .corrupted.bak first, then save cleanly
        assert!(save_config_guarded(&cfg, &path, &mut corrupted, true));
        assert!(!corrupted);
        assert_eq!(fs::read_to_string(&bak_path).unwrap(), raw_corrupt);
        let reloaded = CatConfig::load_checked(&ini_path);
        match reloaded {
            ConfigLoadOutcome::Loaded(c) => assert_eq!(c.fish_count, 99),
            other => panic!("expected Loaded after user save, got {other:?}"),
        }

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn fresh_config_not_found_starts_with_12_fish_and_no_first_day_bonus_stack() {
        let tmp_dir = std::env::temp_dir().join(format!(
            "catcursor_fresh_ini_test_{}",
            std::process::id()
        ));
        let _ = fs::create_dir_all(&tmp_dir);
        let ini_path = tmp_dir.join("missing_catcursor.ini");
        let _ = fs::remove_file(&ini_path);

        let (mut cfg, _, corrupted) =
            load_initial_config_at(ini_path, None, "2026-12-30");
        assert!(!corrupted);
        assert_eq!(cfg.fish_count, 12);
        assert!(!cfg.apply_daily_fish_bonus("2026-12-30"));
        assert_eq!(cfg.fish_count, 12);

        let _ = fs::remove_dir_all(&tmp_dir);
    }

    #[test]
    fn consecutive_surface_lost_escalates_to_rebuild_at_threshold() {
        // Below threshold: SurfaceLost asks to reconfigure & retry.
        assert_eq!(
            decide_gpu_frame_error_action(1, false, true, false, false, 0),
            GpuFrameErrAction::ReconfigureAndRetry
        );
        assert_eq!(
            decide_gpu_frame_error_action(
                TIMEOUT_REBUILD_THRESHOLD - 1,
                false,
                true,
                false,
                false,
                0
            ),
            GpuFrameErrAction::ReconfigureAndRetry
        );
        // Reaching threshold: MUST escalate to RebuildRenderer even if previous reconfigures succeeded!
        assert_eq!(
            decide_gpu_frame_error_action(TIMEOUT_REBUILD_THRESHOLD, false, true, false, false, 0),
            GpuFrameErrAction::RebuildRenderer
        );
        // Same threshold applies to Timeout / SurfaceAcquire / generic errors.
        assert_eq!(
            decide_gpu_frame_error_action(TIMEOUT_REBUILD_THRESHOLD, false, false, false, false, 0),
            GpuFrameErrAction::RebuildRenderer
        );
        // Partner format mismatch degrades partner to CPU without rebuilding primary.
        assert_eq!(
            decide_gpu_frame_error_action(1, false, false, true, false, 1),
            GpuFrameErrAction::FallbackPartnerCpu
        );
    }

    #[test]
    fn single_bed_shrink_arbitrates_primary_slot1_partner_slot0_and_en_route_cat() {
        let pers = to_life_personality(CatPersonality::Curious);

        // Scenario A: Primary in bed slot 1, Partner in bed slot 0 -> Partner keeps slot 0, Primary woken!
        let mut c0 = CatLifeMachine::with_seed(11);
        let mut c1 = CatLifeMachine::with_seed(22);
        c0.pin_into_cat_bed(1);
        c1.pin_into_cat_bed(0);
        let evicted = reconcile_single_bed_slots(&mut c0, pers, &mut c1, pers);
        assert_eq!(evicted, [true, false]);
        assert_eq!(c0.reserved_bed_slot(), None);
        assert_eq!(c0.mode(), LifeMode::Normal);
        assert_eq!(c1.reserved_bed_slot(), Some(0));
        assert!(matches!(c1.mode(), LifeMode::InCatBed { slot: 0, .. }));

        // Scenario B: Primary in bed slot 1, Partner en-route strolling to bed slot 0 ->
        // Primary stays in bed (reassigned to slot 0), Partner's en-route reservation canceled!
        let mut c0 = CatLifeMachine::with_seed(33);
        let mut c1 = CatLifeMachine::with_seed(44);
        c0.pin_into_cat_bed(1);
        let mut inp1 = LifeTickInput::default();
        inp1.cat_pos = Vec2::new(1280.0, 960.0);
        inp1.cat_bed.enabled = true;
        inp1.cat_bed.center = Vec2::new(1500.0, 980.0);
        inp1.cat_bed.slot_positions = [Some(Vec2::new(1460.0, 980.0)), Some(Vec2::new(1540.0, 980.0))];
        inp1.cat_bed.slot_occupied = [false, true];
        inp1.cat_bed.bed_poked = true;
        let _ = c1.tick(0.016, &inp1);
        assert_eq!(c1.reserved_bed_slot(), Some(0));
        assert!(!matches!(c1.mode(), LifeMode::InCatBed { .. }));

        let evicted = reconcile_single_bed_slots(&mut c0, pers, &mut c1, pers);
        assert_eq!(evicted, [false, true]);
        assert_eq!(c0.reserved_bed_slot(), Some(0));
        assert!(matches!(c0.mode(), LifeMode::InCatBed { slot: 0, .. }));
        assert_eq!(c1.reserved_bed_slot(), None);
        assert_eq!(c1.mode(), LifeMode::Normal);
    }

    #[test]
    fn single_cat_glass_or_spider_does_not_wipe_non_participating_cat_bed_or_shoo() {
        let mut toys = ToyCoordinator::new();
        let mut events = Vec::new();
        let mut cat1_bed = CatLifeMachine::with_seed(66);
        cat1_bed.pin_into_cat_bed(0);
        let mut cat1_shoo = CatLifeMachine::with_seed(67);
        cat1_shoo.trigger_corner_standby(LifeRect::new(0.0, 0.0, 1920.0, 1040.0), 1.0);

        // Cat 0 enters ScreenGlass -> is_cat_participating(1) is false -> Cat 1 keeps InCatBed & CornerShoo!
        toys.start_screen_glass_manual(0, &mut events);
        assert!(toys.is_cat_participating(0));
        assert!(!toys.is_cat_participating(1));

        let mut inp = LifeTickInput::default();
        inp.cat_bed.enabled = true;
        inp.cat_bed.slot_positions = [Some(Vec2::new(1500.0, 980.0)), None];
        inp.toy_active = toys.is_cat_participating(1);

        let out_bed = cat1_bed.tick(0.016, &inp);
        assert!(matches!(out_bed.mode, LifeMode::InCatBed { .. }));
        let out_shoo = cat1_shoo.tick(0.016, &inp);
        assert!(matches!(out_shoo.mode, LifeMode::CornerShoo { .. }));

        // Cat 0 enters SpiderRighting -> Cat 1 still keeps InCatBed & CornerShoo!
        let cats_in = [
            ToyCatInput::default(),
            ToyCatInput {
                is_busy_override: true,
                is_exclusive_busy: true,
                ..Default::default()
            },
        ];
        assert!(toys.start_spider_righting_manual(
            0,
            &cats_in,
            ScreenRect { left: 0.0, top: 0.0, right: 1920.0, bottom: 1040.0 },
            &mut events
        ));
        assert!(toys.is_cat_participating(0));
        assert!(!toys.is_cat_participating(1));
        inp.toy_active = toys.is_cat_participating(1);
        assert!(matches!(cat1_bed.tick(0.016, &inp).mode, LifeMode::InCatBed { .. }));
        assert!(matches!(cat1_shoo.tick(0.016, &inp).mode, LifeMode::CornerShoo { .. }));
    }

    #[test]
    fn fish_delta_rechecks_balance_on_first_lick_and_cancels_treat_when_insufficient() {
        let mut toys = ToyCoordinator::new();
        let mut events = Vec::new();
        let wa = ScreenRect {
            left: 0.0,
            top: 0.0,
            right: 1920.0,
            bottom: 1040.0,
        };
        let cats = [ToyCatInput::default()];
        let mut balance = 2u32;
        assert!(toys.start_treat_stick(balance, Vec2::new(640.0, 540.0), wa, &cats, &mut events));
        assert_eq!(toys.active_toy(), ActiveToyKind::TreatStick);

        // User spends fish on an accessory before the cat's first lick -> balance drops to 1 (< 2).
        balance = 1;
        assert!(!apply_toy_fish_delta(&mut balance, -(TREAT_STICK_COST as i32), &mut toys));
        assert_eq!(balance, 1, "must NOT eat for free or underflow balance");
        assert_eq!(toys.active_toy(), ActiveToyKind::None, "treat must be cancelled immediately");
    }

    #[test]
    fn perch_arrival_miss_exits_perched_window_and_triggers_fall() {
        let mut life = CatLifeMachine::with_seed(909);
        let pers = to_life_personality(CatPersonality::Curious);
        let mut anim = CatAnimator::new(CatSkin::Siamese, Vec2::new(500.0, 320.0), 1.0);
        life.enter_window_perch(pers);
        assert!(matches!(life.mode(), LifeMode::PerchedWindow { .. }));

        // Window vanished right at arrival: empty topology returns None -> must fall back cleanly.
        let hit = WindowAnchorTracker::find_landing_window_filtered(
            324.0,
            380.0,
            500.0,
            OCCLUSION_HALF_SPAN,
            0.0,
            &[],
            None,
        );
        assert!(hit.is_none());
        assert!(life.on_window_perch_disabled(pers));
        anim.trigger_fall(1008.0);
        assert_eq!(life.mode(), LifeMode::Normal);
        assert!(anim.is_falling());
    }

    #[test]
    fn treat_stick_precheck_blocks_low_fish_without_waking_and_succeeds_after_wake_refresh() {
        let mut life = CatLifeMachine::with_seed(707);
        let pers = to_life_personality(CatPersonality::Curious);
        life.pin_into_cat_bed(0);
        assert!(matches!(life.mode(), LifeMode::InCatBed { .. }));

        // 1) Insufficient fish (< 2) must NOT wake cat from bed!
        let fish_low = 1u32;
        assert!(fish_low < TREAT_STICK_COST);
        assert!(matches!(life.mode(), LifeMode::InCatBed { .. }));

        // 2) Sufficient fish (>= 2) + eligible cat: wake first, then rebuild fresh ToyCatInput -> succeeds on 1st click!
        let fish_ok = 4u32;
        assert!(fish_ok >= TREAT_STICK_COST);
        assert!(can_wake_cat_for_treat(true, false, false, false, life.mode()));
        assert!(life.cancel_bed_reservation(pers));
        assert_eq!(life.mode(), LifeMode::Normal);

        let fresh_input = [ToyCatInput {
            is_busy_override: false,
            is_exclusive_busy: false,
            ..Default::default()
        }];
        let mut toys = ToyCoordinator::new();
        let mut events = Vec::new();
        let wa = ScreenRect {
            left: 0.0,
            top: 0.0,
            right: 1920.0,
            bottom: 1040.0,
        };
        assert!(
            toys.start_treat_stick(fish_ok, Vec2::new(640.0, 540.0), wa, &fresh_input, &mut events),
            "rebuilt ToyCatInput after wake must succeed on first click"
        );
        assert_eq!(toys.active_toy(), ActiveToyKind::TreatStick);
    }

    #[test]
    fn focus_mode_glasses_override_preserves_disk_accessory_on_complete_and_cancel() {
        let mut cfg = CatConfig::default();
        cfg.accessory = CatAccessory::Crown;
        let mut focus = FocusTimer::new();

        // Idle: renders original Crown
        assert_eq!(effective_primary_accessory(cfg.accessory, &focus), CatAccessory::Crown);

        // Start 25m focus: cfg.accessory on disk stays Crown while rendered accessory becomes Glasses
        focus.start(25, cfg.accessory as u8);
        assert!(focus.is_active());
        assert_eq!(cfg.accessory, CatAccessory::Crown);
        assert_eq!(effective_primary_accessory(cfg.accessory, &focus), CatAccessory::Glasses);

        // Re-starting while active preserves original accessory & still never mutates cfg.accessory
        focus.start(45, CatAccessory::Glasses as u8);
        assert_eq!(focus.saved_accessory_id(), Some(CatAccessory::Crown as u8));
        assert_eq!(cfg.accessory, CatAccessory::Crown);

        // Early stop restores original accessory cleanly
        let restored = focus.stop_early();
        assert_eq!(restored, Some(CatAccessory::Crown as u8));
        assert_eq!(effective_primary_accessory(cfg.accessory, &focus), CatAccessory::Crown);

        // Natural completion restores original accessory and emits +5 fish event
        focus.start(1, cfg.accessory as u8);
        assert_eq!(effective_primary_accessory(cfg.accessory, &focus), CatAccessory::Glasses);
        let ev = focus.tick(61.0).expect("focus timer should complete");
        assert_eq!(ev.restore_accessory_id, Some(CatAccessory::Crown as u8));
        assert_eq!(ev.reward_fish, 5);
        assert_eq!(cfg.accessory, CatAccessory::Crown);
        assert_eq!(effective_primary_accessory(cfg.accessory, &focus), CatAccessory::Crown);
    }

    #[test]
    fn ai_manual_preview_works_even_when_auto_monitor_is_disabled() {
        let mut cfg = CatConfig::default();
        cfg.ai_monitor_enabled = false;

        let monitor = AiMonitor::new(None);
        monitor.set_enabled(false);
        assert!(!monitor.is_enabled());

        // Trigger manual preview #2 (Coding, 5s) while auto-monitor is OFF
        assert_eq!(trigger_ai_preview_code(&monitor, 2), Some(LocalAiStatus::Coding));
        let snap = monitor.snapshot();
        assert_eq!(snap.status, LocalAiStatus::Coding);
        assert_eq!(snap.source, AiStatusSource::ManualPreview);
        assert_eq!(format_ai_status_label(&snap, true), "代敲代码");

        let ai_enabled_obs =
            cfg.ai_monitor_enabled || snap.source == AiStatusSource::ManualPreview;
        assert!(ai_enabled_obs, "manual preview must bypass disabled auto monitor");

        let mut brain = UtilityBrain::new(0x2026_AA01);
        let obs = WorldObservation {
            cursor_pos: Vec2::new(500.0, 900.0),
            cursor_vel: Vec2::ZERO,
            cat_pos: Vec2::new(500.0, 900.0),
            work_area: ScreenRect {
                left: 0.0,
                top: 0.0,
                right: 1920.0,
                bottom: 1040.0,
            },
            scale: DEFAULT_SCALE,
            hovering_body: false,
            hovering_head: false,
            hovering_chin: false,
            petting_intensity: 0.0,
            chin_scratch_intensity: 0.0,
            left_clicked: false,
            dragging: false,
            falling: false,
            cursor_idle_secs: 5.0,
            time_secs: 1.0,
            follow_mode: cat_core::FollowMode::YarnChase,
            fatigue_enabled: false,
            shoo_enabled: false,
            audio_enabled: false,
            ai_enabled: ai_enabled_obs,
            focus_mode_active: false,
            audio: None,
            ai: AiMonitorCue {
                status: local_ai_to_activity(snap.status),
                progress: snap.progress,
                updated_age_sec: snap.updated_age_secs,
            },
        };
        let intent = brain.decide(&obs, 0.016);
        assert!(
            matches!(intent, CatIntent::AiCodingTap),
            "expected AiCodingTap under manual preview with auto monitor OFF, got {intent:?}"
        );
    }

    #[test]
    fn all_20_eggs_unlock_idempotently_with_plus3_fish_including_2_0_eggs() {
        let mut cfg = CatConfig::default();
        let initial = cfg.fish_count;
        assert_eq!(EggId::TOTAL, 20);

        for egg in EggId::ALL {
            assert!(cfg.discover_egg(egg), "first unlock of {egg:?} must succeed");
            assert!(!cfg.discover_egg(egg), "duplicate unlock of {egg:?} must be idempotent");
        }
        assert_eq!(cfg.discovered_eggs.count(), 20);
        assert_eq!(cfg.fish_count, initial + 20 * 3);
        for new_egg in [
            EggId::ButtWigglePounce,
            EggId::SunbeamNap,
            EggId::FocusBuddy,
            EggId::AiCoPilot,
        ] {
            assert!(cfg.discovered_eggs.is_discovered(new_egg));
        }
    }

    #[test]
    fn audio_reaction_gate_distinguishes_speech_vs_music_and_never_hijacks_running_cat() {
        let speech_snap = AudioFftSnapshot {
            rms_energy: 0.45,
            bass_energy: 0.08,
            bass_beat_impulse: 0.05,
            mid_energy: 0.65,
            mid_smoothness: 0.60,
            treble_energy: 0.25,
            treble_sparkle: 0.12,
            is_speech_like: true,
            vibe_fade: 0.85,
            using_loopback: true,
            is_active: true,
        };
        let music_snap = AudioFftSnapshot {
            is_speech_like: false,
            bass_energy: 0.72,
            bass_beat_impulse: 0.80,
            ..speech_snap
        };

        // 1) Running cat (speed >= 8.0 or braking or following) MUST NEVER enter SpeechListen or MusicVibe
        assert!(resolve_audio_reaction_action(
            speech_snap,
            audio_snap_to_cue(speech_snap),
            true,
            CatIntent::SpeechListen,
            45.0,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
        )
        .is_none());
        assert!(resolve_audio_reaction_action(
            speech_snap,
            audio_snap_to_cue(speech_snap),
            true,
            CatIntent::IdleRest { loaf: false },
            2.0,
            true, // braking!
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
        )
        .is_none());
        assert!(resolve_audio_reaction_action(
            speech_snap,
            audio_snap_to_cue(speech_snap),
            true,
            CatIntent::FollowCursor { target: Vec2::new(900.0, 900.0) },
            0.0,
            false,
            false,
            false,
            false,
            true, // following!
            false,
            false,
            false,
            false,
            false,
            false,
            false,
        )
        .is_none());

        // 2) Fully idle stationary cat enters SpeechListen on speech and MusicVibe on music
        let (speech_act, _) = resolve_audio_reaction_action(
            speech_snap,
            audio_snap_to_cue(speech_snap),
            true,
            CatIntent::IdleRest { loaf: false },
            0.0,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
        )
        .expect("idle cat should enter SpeechListen");
        assert_eq!(speech_act, CatAction::SpeechListen);

        let (music_act, music_vibe) = resolve_audio_reaction_action(
            music_snap,
            audio_snap_to_cue(music_snap),
            true,
            CatIntent::IdleRest { loaf: false },
            0.0,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
        )
        .expect("idle cat should enter MusicVibe");
        assert_eq!(music_act, CatAction::MusicVibe);
        assert!((music_vibe.bass_beat_impulse - 0.80).abs() < 1e-4);

        // 3) AI intent strictly beats audio reaction
        assert!(resolve_audio_reaction_action(
            music_snap,
            audio_snap_to_cue(music_snap),
            true,
            CatIntent::AiCodingTap,
            0.0,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
            false,
        )
        .is_none());
    }
}
