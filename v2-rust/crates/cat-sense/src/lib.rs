//! Non-blocking Windows sensory subsystem.
//!
//! - Main thread: lock-free cursor position/velocity + virtual desktop / monitor work-area query.
//! - Background thread: DWM-aware async window topology snapshot (`DWMWA_CLOAKED`,
//!   `DWMWA_EXTENDED_FRAME_BOUNDS`, self-PID excluded, Z-order preserved, 0 UI `EnumWindows`).
//! - Input subsystem (`input.rs`): throttled `CaretTracker` + IME exclusion zone + passive
//!   `RawKeyboardMonitor` (`WM_INPUT`, zero keylogging, zero clipboard reads).
//! - Audio FFT subsystem (`audio_fft.rs`): WASAPI loopback 256-pt Hann FFT with peak-meter
//!   fallback (`music.rs`) and speech-vs-music discrimination.
//! - Local AI monitor (`ai_monitor.rs`): privacy-preserving dual-source (`ai-status.json` +
//!   directory `mtime` pulse) activity sensing.

pub mod ai_monitor;
pub mod anchor;
pub mod audio_fft;
pub mod input;
pub mod music;

pub use ai_monitor::{
    ActivityPulseTracker, AiMonitor, AiStatusSnapshot, AiStatusSource, LocalAiStatus,
    ParsedAiJson, AI_JSON_STALE_SECS,
};
pub use anchor::{
    AnchorStatus, DetachReason, WindowAnchorTracker, FLING_MIN_NET_DRAG_PX, FLING_SPEED_THRESHOLD,
    FLING_WINDOW_MAX_DT, HEADROOM_CRUSH_LINE, LANDING_EDGE_MARGIN, MIN_WINDOW_HEIGHT,
    MIN_WINDOW_WIDTH, OCCLUSION_HALF_SPAN, POP_UP_SPEED_THRESHOLD,
};
pub use audio_fft::{AudioFftSnapshot, AudioFftWatcher, FftAnalyzer};
pub use input::{
    parse_raw_mouse_wheel_fields, parse_wm_input, parse_wm_input_mouse_wheel,
    register_raw_keyboard, register_raw_mouse, CaretSnapshot, CaretTracker, KeyboardEvent,
    KeyboardMonitorState, ModifierState, RawKeyboardMonitor, RawMouseWheelEvent, TypingCadence,
    RIM_TYPEMOUSE, RI_MOUSE_WHEEL, VK_VOLUME_DOWN, VK_VOLUME_UP,
};
pub use music::{MusicOutputWatcher, MusicVibeSnapshot, MusicVibeTracker};

use core::ffi::c_void;
use core::mem::size_of;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, RwLock};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use glam::Vec2;
use windows::Win32::Foundation::{CloseHandle, BOOL, HWND, LPARAM, POINT, RECT};
use windows::Win32::Graphics::Dwm::{
    DwmGetWindowAttribute, DWMWA_CLOAKED, DWMWA_EXTENDED_FRAME_BOUNDS,
};
use windows::Win32::Graphics::Gdi::{
    GetMonitorInfoW, MonitorFromPoint, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST,
};
use windows::Win32::System::Threading::{
    GetCurrentProcessId, OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_FORMAT,
    PROCESS_QUERY_LIMITED_INFORMATION,
};
use windows::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows::Win32::UI::WindowsAndMessaging::{
    EnumWindows, GetClassNameW, GetCursorPos, GetForegroundWindow, GetLayeredWindowAttributes,
    GetSystemMetrics, GetWindow, GetWindowLongW, GetWindowRect, GetWindowTextW,
    GetWindowThreadProcessId, IsIconic, IsWindow, IsWindowVisible, IsZoomed, GWL_EXSTYLE,
    GWL_STYLE, GW_OWNER, LWA_ALPHA, SM_CXVIRTUALSCREEN, SM_CYVIRTUALSCREEN, SM_XVIRTUALSCREEN,
    SM_YVIRTUALSCREEN, WS_CAPTION, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_TOOLWINDOW,
    WS_EX_TRANSPARENT, WS_THICKFRAME,
};

/// Sustained confirmation window before hiding cats for a fullscreen game/video.
pub const FULLSCREEN_CONFIRM_SECS: f32 = 1.2;

/// Structured fullscreen probe payload used for anti-false-positive filtering and edge logging.
#[derive(Debug, Clone, Default)]
pub struct FullscreenProbe {
    pub is_fullscreen: bool,
    pub ignored_reason: Option<&'static str>,
    pub hwnd: isize,
    pub exe_name: String,
    pub class_name: String,
    pub title: String,
    pub rect: (i32, i32, i32, i32),
    pub style: u32,
    pub ex_style: u32,
}

/// Pure filter deciding whether a full-monitor foreground window is a screenshot/capture/overlay mask.
pub fn should_ignore_fullscreen_window(
    exe_name: &str,
    class_name: &str,
    _style: u32,
    ex_style: u32,
) -> Option<&'static str> {
    if (ex_style & WS_EX_LAYERED.0) != 0 {
        return Some("WS_EX_LAYERED");
    }
    if (ex_style & WS_EX_TOOLWINDOW.0) != 0 {
        return Some("WS_EX_TOOLWINDOW");
    }
    let exe_l = exe_name.to_ascii_lowercase();
    const SCREENSHOT_EXES: &[&str] = &[
        "screenclippinghost.exe",
        "snippingtool.exe",
        "snipaste.exe",
        "pixpin.exe",
        "sharex.exe",
        "fscapture.exe",
        "faststonecapture.exe",
        "greenshot.exe",
        "lightshot.exe",
        "flameshot.exe",
        "picpick.exe",
        "snagit32.exe",
        "snagit64.exe",
        "snagitcapture.exe",
        "gyazo.exe",
        "monosnap.exe",
        "wechatappex.exe",
        "qqscreenshot.exe",
        "dingtalkscreenshot.exe",
        "feishuscreenshot.exe",
    ];
    if SCREENSHOT_EXES.iter().any(|&p| exe_l == p) {
        return Some("screenshot_exe");
    }
    let cls_l = class_name.to_ascii_lowercase();
    const SHELL_CLASSES: &[&str] = &[
        "progman",
        "workerw",
        "shell_traywnd",
        "shell_secondarytraywnd",
    ];
    if SHELL_CLASSES.iter().any(|&c| cls_l == c) {
        return Some("shell_class");
    }
    const SCREENSHOT_CLASS_SUBSTRS: &[&str] = &[
        "screencapture",
        "snapshot",
        "snipping",
        "screenclip",
        "capturemask",
        "screenshot",
        "clipping",
        "wechatcapture",
    ];
    if SCREENSHOT_CLASS_SUBSTRS.iter().any(|&sub| cls_l.contains(sub)) {
        return Some("screenshot_class");
    }
    None
}

/// Pure single-monitor fullscreen boundary check comparing a window's visible rect against
/// its hosting monitor's `rcMonitor` and `rcWork`.
pub fn is_rect_fullscreen_on_monitor(
    rect: (i32, i32, i32, i32),
    monitor_rect: (i32, i32, i32, i32),
    work_rect: (i32, i32, i32, i32),
    style: u32,
) -> bool {
    let (r_l, r_t, r_r, r_b) = rect;
    let (m_l, m_t, m_r, m_b) = monitor_rect;
    let (w_l, w_t, w_r, w_b) = work_rect;
    if r_r <= r_l || r_b <= r_t || m_r <= m_l || m_b <= m_t {
        return false;
    }

    let covers_monitor = r_l <= m_l + 2 && r_t <= m_t + 2 && r_r >= m_r - 2 && r_b >= m_b - 2;
    if !covers_monitor {
        return false;
    }

    let has_caption = (style & WS_CAPTION.0) == WS_CAPTION.0;
    let has_thick = (style & WS_THICKFRAME.0) != 0;
    if !has_caption || !has_thick {
        return true;
    }

    // Window retains caption + sizing frame: only fullscreen if it actually covers a taskbar band.
    (w_b < m_b - 4) || (w_t > m_t + 4) || (w_l > m_l + 4) || (w_r < m_r - 4)
}

/// Pure debounce helper requiring continuous true-fullscreen detection for `FULLSCREEN_CONFIRM_SECS`.
pub fn advance_fullscreen_debounce(
    elapsed_true_secs: &mut f32,
    currently_hidden: &mut bool,
    probe_is_fullscreen: bool,
    dt: f32,
) -> (bool, bool) {
    let was_hidden = *currently_hidden;
    if probe_is_fullscreen {
        *elapsed_true_secs += dt.clamp(0.0, 0.5);
        if *elapsed_true_secs >= FULLSCREEN_CONFIRM_SECS {
            *currently_hidden = true;
        }
    } else {
        *elapsed_true_secs = 0.0;
        *currently_hidden = false;
    }
    (*currently_hidden, *currently_hidden != was_hidden)
}

/// Placeholder AI status enum (local AI monitor paused for Milestone 1).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum AiStatus {
    #[default]
    Idle,
    Thinking,
    Coding,
    WaitingApproval,
    Done,
    Error,
}

/// Placeholder snapshot for future audio FFT re-enablement.
#[derive(Debug, Clone, Copy, Default)]
pub struct AudioSpectrumFrame;

/// Placeholder snapshot for future local AI monitor re-enablement.
#[derive(Debug, Clone, Copy, Default)]
pub struct AiMonitorState {
    pub status: AiStatus,
}

/// Visible top-level desktop window rect in top-to-bottom Z order (DWM extended frame bounds).
#[derive(Debug, Clone, Copy, Default)]
pub struct WindowRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
    pub hwnd: isize,
}

impl WindowRect {
    pub fn width(&self) -> i32 {
        (self.right - self.left).max(0)
    }
    pub fn height(&self) -> i32 {
        (self.bottom - self.top).max(0)
    }
}

/// Non-blocking snapshot of the desktop cursor and monitor work area.
#[derive(Debug, Clone, Copy)]
pub struct CursorSnapshot {
    pub pos: Vec2,
    pub vel: Vec2,
    pub idle_secs: f32,
    pub work_left: f32,
    pub work_top: f32,
    pub work_right: f32,
    pub work_bottom: f32,
}

/// Tracks global cursor state on the UI thread and manages all background sensory workers.
pub struct SenseEngine {
    last_pos: Option<Vec2>,
    smooth_vel: Vec2,
    last_move_time: Instant,
    cached_work_area: RECT,
    last_work_query: Instant,

    windows_snapshot: Arc<RwLock<(Arc<Vec<WindowRect>>, u64)>>,
    stop_flag: Arc<AtomicBool>,
    worker: Option<JoinHandle<()>>,
}

impl SenseEngine {
    pub fn new() -> Self {
        let now = Instant::now();
        let cursor = query_cursor_pos().unwrap_or(Vec2::new(640.0, 360.0));
        let work = query_work_area_at(cursor);
        let windows_snapshot = Arc::new(RwLock::new((Arc::new(Vec::new()), 0u64)));
        let stop_flag = Arc::new(AtomicBool::new(false));
        let self_pid = unsafe { GetCurrentProcessId() };

        let snap_bg = Arc::clone(&windows_snapshot);
        let stop_bg = Arc::clone(&stop_flag);
        let worker = thread::Builder::new()
            .name("cat-sense-topology".to_string())
            .spawn(move || topology_worker(snap_bg, stop_bg, self_pid))
            .ok();

        Self {
            last_pos: Some(cursor),
            smooth_vel: Vec2::ZERO,
            last_move_time: now,
            cached_work_area: work,
            last_work_query: now,
            windows_snapshot,
            stop_flag,
            worker,
        }
    }

    /// Zero-blocking per-frame cursor & work-area sample on the main thread.
    pub fn sample_cursor(&mut self, dt: f32) -> CursorSnapshot {
        let now = Instant::now();
        let pos = query_cursor_pos().unwrap_or_else(|| self.last_pos.unwrap_or(Vec2::ZERO));
        let dt_safe = dt.clamp(0.001, 0.1);

        if let Some(prev) = self.last_pos {
            let delta = pos - prev;
            if delta.length_squared() > 2.25 {
                self.last_move_time = now;
            }
            let inst_vel = delta / dt_safe;
            let alpha = 1.0 - (-12.0 * dt_safe).exp();
            self.smooth_vel = self.smooth_vel.lerp(inst_vel, alpha);
        }
        self.last_pos = Some(pos);

        if now.duration_since(self.last_work_query) >= Duration::from_millis(250) {
            self.cached_work_area = query_work_area_at(pos);
            self.last_work_query = now;
        }

        CursorSnapshot {
            pos,
            vel: self.smooth_vel,
            idle_secs: now.duration_since(self.last_move_time).as_secs_f32(),
            work_left: self.cached_work_area.left as f32,
            work_top: self.cached_work_area.top as f32,
            work_right: self.cached_work_area.right as f32,
            work_bottom: self.cached_work_area.bottom as f32,
        }
    }

    /// Virtual desktop union bounds covering all monitors (prevents cross-monitor teleport clamps).
    pub fn virtual_desktop_bounds(&self) -> (f32, f32, f32, f32) {
        unsafe {
            let l = GetSystemMetrics(SM_XVIRTUALSCREEN);
            let t = GetSystemMetrics(SM_YVIRTUALSCREEN);
            let w = GetSystemMetrics(SM_CXVIRTUALSCREEN);
            let h = GetSystemMetrics(SM_CYVIRTUALSCREEN);
            if w > 0 && h > 0 {
                (l as f32, t as f32, (l + w) as f32, (t + h) as f32)
            } else {
                (
                    self.cached_work_area.left as f32,
                    self.cached_work_area.top as f32,
                    self.cached_work_area.right as f32,
                    self.cached_work_area.bottom as f32,
                )
            }
        }
    }

    /// Query the monitor work area containing an arbitrary point (e.g. the cat's own monitor).
    pub fn work_area_at(&self, pos: Vec2) -> (f32, f32, f32, f32) {
        let r = query_work_area_at(pos);
        (r.left as f32, r.top as f32, r.right as f32, r.bottom as f32)
    }

    /// Wait-free read of the latest Z-ordered background window-topology snapshot.
    pub fn window_topology(&self) -> Arc<Vec<WindowRect>> {
        self.windows_snapshot
            .read()
            .map(|g| Arc::clone(&g.0))
            .unwrap_or_else(|_| Arc::new(Vec::new()))
    }

    /// Wait-free atomic read of the latest Z-ordered topology snapshot and its monotonic version.
    /// Single `RwLock` eliminates any race between reading the snapshot and its version.
    pub fn window_topology_versioned(&self) -> (Arc<Vec<WindowRect>>, u64) {
        self.windows_snapshot
            .read()
            .map(|g| (Arc::clone(&g.0), g.1))
            .unwrap_or_else(|_| (Arc::new(Vec::new()), 0))
    }

    /// Returns `true` if `hwnd` is a valid, currently maximized Win32 window (`IsZoomed`).
    pub fn is_window_zoomed(hwnd: isize) -> bool {
        if hwnd == 0 {
            return false;
        }
        unsafe {
            let h = HWND(hwnd as *mut c_void);
            IsWindow(h).as_bool() && IsZoomed(h).as_bool()
        }
    }

    /// Ultra-light single-HWND live rect query (0 `EnumWindows`) used strictly for the
    /// 1 currently anchored window to achieve smooth 60–240Hz tracking and immediate
    /// detection of closed, minimized, cloaked (virtual-desktop / UWP suspended), or offscreen windows.
    ///
    /// Prefers `DWMWA_EXTENDED_FRAME_BOUNDS` (accurate visible outer frame without Win10/11
    /// invisible shadow borders) with automatic fallback to `GetWindowRect`.
    pub fn query_window_rect(&self, hwnd_raw: isize) -> Option<WindowRect> {
        if hwnd_raw == 0 {
            return None;
        }
        unsafe {
            let hwnd = HWND(hwnd_raw as *mut c_void);
            if !IsWindow(hwnd).as_bool()
                || !IsWindowVisible(hwnd).as_bool()
                || IsIconic(hwnd).as_bool()
            {
                return None;
            }
            let mut cloaked: u32 = 0;
            if DwmGetWindowAttribute(
                hwnd,
                DWMWA_CLOAKED,
                (&mut cloaked as *mut u32) as *mut c_void,
                size_of::<u32>() as u32,
            )
            .is_ok()
                && cloaked != 0
            {
                return None;
            }
            let mut r = RECT::default();
            let got_rect = DwmGetWindowAttribute(
                hwnd,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut r as *mut RECT) as *mut c_void,
                size_of::<RECT>() as u32,
            )
            .is_ok()
                || GetWindowRect(hwnd, &mut r).is_ok();
            if !got_rect {
                return None;
            }
            let w = r.right - r.left;
            let h = r.bottom - r.top;
            if r.left <= -20000 || r.top <= -20000 || w < 120 || h < 60 {
                return None;
            }
            Some(WindowRect {
                left: r.left,
                top: r.top,
                right: r.right,
                bottom: r.bottom,
                hwnd: hwnd_raw,
            })
        }
    }

    /// Non-blocking fullscreen game / video detection returning structured probe info for logging.
    pub fn probe_fullscreen_app(&self, ignore_hwnd_1: isize, ignore_hwnd_2: isize) -> FullscreenProbe {
        probe_foreground_fullscreen(ignore_hwnd_1, ignore_hwnd_2)
    }

    /// Non-blocking fullscreen game / video detection (1:1 port with screenshot-mask filtering).
    pub fn is_fullscreen_app_active(&self, ignore_hwnd_1: isize, ignore_hwnd_2: isize) -> bool {
        probe_foreground_fullscreen(ignore_hwnd_1, ignore_hwnd_2).is_fullscreen
    }

    /// Placeholder returning default frame while audio FFT is paused.
    pub fn audio_snapshot(&self) -> AudioSpectrumFrame {
        AudioSpectrumFrame
    }

    /// Placeholder returning idle state while local AI monitor is paused.
    pub fn ai_snapshot(&self) -> AiMonitorState {
        AiMonitorState::default()
    }
}

impl Default for SenseEngine {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for SenseEngine {
    fn drop(&mut self) {
        self.stop_flag.store(true, Ordering::Release);
        if let Some(handle) = self.worker.take() {
            let _ = handle.join();
        }
    }
}

fn query_cursor_pos() -> Option<Vec2> {
    let mut pt = POINT::default();
    unsafe { GetCursorPos(&mut pt).ok()? };
    Some(Vec2::new(pt.x as f32, pt.y as f32))
}

fn query_work_area_at(pos: Vec2) -> RECT {
    let pt = POINT {
        x: pos.x as i32,
        y: pos.y as i32,
    };
    unsafe {
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if GetMonitorInfoW(hmon, &mut info).as_bool() {
            info.rcWork
        } else {
            RECT {
                left: 0,
                top: 0,
                right: 1920,
                bottom: 1080,
            }
        }
    }
}

struct EnumCtx {
    list: Vec<WindowRect>,
    self_pid: u32,
}

/// Low-overhead background thread refreshing DWM-visible top-level window rects every 500ms.
fn topology_worker(
    slot: Arc<RwLock<(Arc<Vec<WindowRect>>, u64)>>,
    stop: Arc<AtomicBool>,
    self_pid: u32,
) {
    while !stop.load(Ordering::Acquire) {
        let mut ctx = EnumCtx {
            list: Vec::with_capacity(32),
            self_pid,
        };
        let ptr = (&mut ctx as *mut EnumCtx) as isize;
        unsafe {
            let _ = EnumWindows(Some(enum_win_cb), LPARAM(ptr));
        }
        if let Ok(mut guard) = slot.write() {
            let next_ver = guard.1.wrapping_add(1);
            *guard = (Arc::new(ctx.list), next_ver);
        }
        for _ in 0..10 {
            if stop.load(Ordering::Acquire) {
                break;
            }
            thread::sleep(Duration::from_millis(50));
        }
    }
}

fn contains_ascii_ignore_case(haystack: &str, needle: &str) -> bool {
    let hb = haystack.as_bytes();
    let nb = needle.as_bytes();
    if nb.is_empty() || nb.len() > hb.len() {
        return false;
    }
    hb.windows(nb.len())
        .any(|w| w.eq_ignore_ascii_case(nb))
}

unsafe fn window_class_name(hwnd: HWND) -> String {
    let mut buf = [0u16; 128];
    let len = GetClassNameW(hwnd, &mut buf);
    if len <= 0 {
        return String::new();
    }
    let n = (len as usize).min(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

unsafe fn is_shell_desktop_class(hwnd: HWND) -> bool {
    let cls = window_class_name(hwnd);
    cls.eq_ignore_ascii_case("Progman")
        || cls.eq_ignore_ascii_case("WorkerW")
        || cls.eq_ignore_ascii_case("Shell_TrayWnd")
        || cls.eq_ignore_ascii_case("Shell_SecondaryTrayWnd")
}

/// 1:1 port of v1 `Native.IsShadowOrOverlayShell`.
unsafe fn is_shadow_or_overlay_shell(hwnd: HWND) -> bool {
    if is_shell_desktop_class(hwnd) {
        return true;
    }
    let ex_style = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
    if (ex_style & (WS_EX_TRANSPARENT.0 | WS_EX_NOACTIVATE.0 | WS_EX_TOOLWINDOW.0)) != 0 {
        return true;
    }
    let cls = window_class_name(hwnd);
    if contains_ascii_ignore_case(&cls, "Shadow") {
        return true;
    }
    let is_shadow_like_name = contains_ascii_ignore_case(&cls, "Popup")
        || contains_ascii_ignore_case(&cls, "ToolTip");

    if (ex_style & WS_EX_LAYERED.0) != 0 {
        let mut cr_key = windows::Win32::Foundation::COLORREF(0);
        let mut b_alpha = 0u8;
        let mut flags = windows::Win32::UI::WindowsAndMessaging::LAYERED_WINDOW_ATTRIBUTES_FLAGS(0);
        if GetLayeredWindowAttributes(hwnd, Some(&mut cr_key), Some(&mut b_alpha), Some(&mut flags))
            .is_ok()
        {
            if (flags.0 & LWA_ALPHA.0) != 0 && b_alpha < 20 {
                return true;
            }
        } else {
            let style = GetWindowLongW(hwnd, GWL_STYLE) as u32;
            if (style & WS_CAPTION.0) != WS_CAPTION.0 && (style & WS_THICKFRAME.0) == 0 {
                let has_owner = GetWindow(hwnd, GW_OWNER).map(|h| !h.0.is_null()).unwrap_or(false);
                let has_aux_ex = (ex_style & (WS_EX_TOOLWINDOW.0 | WS_EX_NOACTIVATE.0)) != 0;
                if has_owner || has_aux_ex || is_shadow_like_name {
                    return true;
                }
            }
        }
    }
    false
}

unsafe fn window_title_text(hwnd: HWND) -> String {
    let mut buf = [0u16; 256];
    let len = GetWindowTextW(hwnd, &mut buf);
    if len <= 0 {
        return String::new();
    }
    let n = (len as usize).min(buf.len());
    String::from_utf16_lossy(&buf[..n])
}

unsafe fn window_exe_name(hwnd: HWND) -> String {
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == 0 {
        return String::new();
    }
    let Ok(proc_h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
        return String::new();
    };
    let mut buf = [0u16; 520];
    let mut len = buf.len() as u32;
    let ok = QueryFullProcessImageNameW(
        proc_h,
        PROCESS_NAME_FORMAT(0),
        windows::core::PWSTR(buf.as_mut_ptr()),
        &mut len,
    )
    .is_ok();
    let _ = CloseHandle(proc_h);
    if !ok || len == 0 {
        return String::new();
    }
    let n = (len as usize).min(buf.len());
    let full = String::from_utf16_lossy(&buf[..n]);
    full.rsplit(['\\', '/']).next().unwrap_or(&full).to_string()
}

/// Structured foreground fullscreen probe excluding screenshot/capture/layered overlay masks.
fn probe_foreground_fullscreen(ignore_hwnd_1: isize, ignore_hwnd_2: isize) -> FullscreenProbe {
    let mut probe = FullscreenProbe::default();
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.0.is_null() {
            probe.hwnd = fg.0 as isize;
            probe.class_name = window_class_name(fg);
            probe.title = window_title_text(fg);
            probe.exe_name = window_exe_name(fg);
            probe.style = GetWindowLongW(fg, GWL_STYLE) as u32;
            probe.ex_style = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
            let mut rr = RECT::default();
            let got_rect = DwmGetWindowAttribute(
                fg,
                DWMWA_EXTENDED_FRAME_BOUNDS,
                (&mut rr as *mut RECT) as *mut c_void,
                size_of::<RECT>() as u32,
            )
            .is_ok()
                || GetWindowRect(fg, &mut rr).is_ok();
            if got_rect {
                probe.rect = (rr.left, rr.top, rr.right, rr.bottom);
            }
        }
        if fg.0.is_null() || fg.0 as isize == ignore_hwnd_1 || fg.0 as isize == ignore_hwnd_2 {
            probe.ignored_reason = Some("self_or_null");
            return probe;
        }
        if let Some(reason) =
            should_ignore_fullscreen_window(&probe.exe_name, &probe.class_name, probe.style, probe.ex_style)
        {
            probe.ignored_reason = Some(reason);
            return probe;
        }
        if IsIconic(fg).as_bool() || !IsWindowVisible(fg).as_bool() {
            probe.ignored_reason = Some("hidden_or_iconic");
            return probe;
        }
        if let Ok(state) = SHQueryUserNotificationState() {
            if state == QUNS_RUNNING_D3D_FULL_SCREEN || state == QUNS_PRESENTATION_MODE {
                probe.is_fullscreen = true;
                return probe;
            }
        }
        let hmon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if hmon.0.is_null() {
            return probe;
        }
        let mut mi = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        if !GetMonitorInfoW(hmon, &mut mi).as_bool() {
            return probe;
        }
        let m = mi.rcMonitor;
        let w = mi.rcWork;
        probe.is_fullscreen = is_rect_fullscreen_on_monitor(
            probe.rect,
            (m.left, m.top, m.right, m.bottom),
            (w.left, w.top, w.right, w.bottom),
            probe.style,
        );
        probe
    }
}

#[cfg(test)]
mod fullscreen_tests {
    use super::*;

    #[test]
    fn fullscreen_filter_blocks_screenshot_masks_and_overlay_flags() {
        assert_eq!(
            should_ignore_fullscreen_window("Game.exe", "UnrealWindow", 0, WS_EX_LAYERED.0),
            Some("WS_EX_LAYERED")
        );
        assert_eq!(
            should_ignore_fullscreen_window("App.exe", "SomeWnd", 0, WS_EX_TOOLWINDOW.0),
            Some("WS_EX_TOOLWINDOW")
        );
        assert_eq!(
            should_ignore_fullscreen_window("Snipaste.exe", "Qt5QWindowIcon", 0, 0),
            Some("screenshot_exe")
        );
        assert_eq!(
            should_ignore_fullscreen_window("ScreenClippingHost.exe", "Windows.UI.Core.CoreWindow", 0, 0),
            Some("screenshot_exe")
        );
        assert_eq!(
            should_ignore_fullscreen_window("PixPin.exe", "Qt6QWindowIcon", 0, 0),
            Some("screenshot_exe")
        );
        assert_eq!(
            should_ignore_fullscreen_window("WeChat.exe", "ScreenCaptureWnd", 0, 0),
            Some("screenshot_class")
        );
        assert_eq!(
            should_ignore_fullscreen_window("QQ.exe", "WeChatCaptureMask", 0, 0),
            Some("screenshot_class")
        );
        // Real borderless fullscreen game & non-screenshot apps containing "capture" must NOT be ignored.
        assert_eq!(
            should_ignore_fullscreen_window("eldenring.exe", "ELDEN RING™", 0, 0),
            None
        );
        assert_eq!(
            should_ignore_fullscreen_window("CaptureOne.exe", "MainWindow", 0, 0),
            None
        );
        assert_eq!(
            should_ignore_fullscreen_window("GameCapture.exe", "SDL_app", 0, 0),
            None
        );
        assert_eq!(
            should_ignore_fullscreen_window("obs-capture.exe", "Qt662QWindowIcon", 0, 0),
            None
        );
    }

    #[test]
    fn single_monitor_fullscreen_boundary_distinguishes_maximized_and_borderless() {
        let mon = (1920, 0, 3840, 1080); // Secondary monitor on the right
        let work_with_taskbar = (1920, 0, 3840, 1040);
        let framed = WS_CAPTION.0 | WS_THICKFRAME.0;

        // Borderless fullscreen covering secondary monitor rcMonitor -> fullscreen!
        assert!(is_rect_fullscreen_on_monitor(mon, mon, work_with_taskbar, 0));

        // Normal maximized window stops at work area bottom (1040 < 1080) -> NOT fullscreen!
        assert!(!is_rect_fullscreen_on_monitor(
            work_with_taskbar,
            mon,
            work_with_taskbar,
            framed,
        ));

        // Auto-hidden taskbar (rcWork == rcMonitor): normal framed maximized window -> NOT fullscreen!
        assert!(!is_rect_fullscreen_on_monitor(mon, mon, mon, framed));

        // Framed window covering rcMonitor over a visible taskbar -> fullscreen!
        assert!(is_rect_fullscreen_on_monitor(
            mon,
            mon,
            work_with_taskbar,
            framed,
        ));

        // Partial window -> NOT fullscreen!
        assert!(!is_rect_fullscreen_on_monitor(
            (2000, 100, 3600, 900),
            mon,
            work_with_taskbar,
            0,
        ));
    }

    #[test]
    fn fullscreen_debounce_ignores_brief_flash_and_confirms_after_1_2s() {
        let mut elapsed = 0.0f32;
        let mut hidden = false;
        let (h1, c1) = advance_fullscreen_debounce(&mut elapsed, &mut hidden, true, 0.5);
        assert!(!h1 && !c1);
        let (h2, c2) = advance_fullscreen_debounce(&mut elapsed, &mut hidden, false, 0.25);
        assert!(!h2 && !c2 && elapsed == 0.0);
        advance_fullscreen_debounce(&mut elapsed, &mut hidden, true, 0.5);
        advance_fullscreen_debounce(&mut elapsed, &mut hidden, true, 0.5);
        let (h3, c3) = advance_fullscreen_debounce(&mut elapsed, &mut hidden, true, 0.25);
        assert!(h3 && c3);
        // Leaving fullscreen restores immediately
        let (h4, c4) = advance_fullscreen_debounce(&mut elapsed, &mut hidden, false, 0.05);
        assert!(!h4 && c4);
    }
}

unsafe extern "system" fn enum_win_cb(hwnd: HWND, lparam: LPARAM) -> BOOL {
    if lparam.0 == 0 {
        return BOOL(0);
    }
    if !IsWindowVisible(hwnd).as_bool() || IsIconic(hwnd).as_bool() {
        return BOOL(1);
    }
    let ctx = &mut *(lparam.0 as *mut EnumCtx);

    // Exclude our own overlay window process!
    let mut pid: u32 = 0;
    GetWindowThreadProcessId(hwnd, Some(&mut pid));
    if pid == ctx.self_pid {
        return BOOL(1);
    }

    // Filter desktop shells, tool windows, and transparent shadow shells (1:1 v1).
    if is_shadow_or_overlay_shell(hwnd) {
        return BOOL(1);
    }

    // Filter out cloaked invisible UWP / virtual desktop background windows.
    let mut cloaked: u32 = 0;
    if DwmGetWindowAttribute(
        hwnd,
        DWMWA_CLOAKED,
        (&mut cloaked as *mut u32) as *mut c_void,
        size_of::<u32>() as u32,
    )
    .is_ok()
        && cloaked != 0
    {
        return BOOL(1);
    }

    // Prefer exact visible DWM extended frame bounds over padded shadow rects.
    let mut rect = RECT::default();
    let got_rect = DwmGetWindowAttribute(
        hwnd,
        DWMWA_EXTENDED_FRAME_BOUNDS,
        (&mut rect as *mut RECT) as *mut c_void,
        size_of::<RECT>() as u32,
    )
    .is_ok()
        || GetWindowRect(hwnd, &mut rect).is_ok();

    if got_rect {
        let w = rect.right - rect.left;
        let h = rect.bottom - rect.top;
        if w >= 120 && h >= 80 {
            ctx.list.push(WindowRect {
                left: rect.left,
                top: rect.top,
                right: rect.right,
                bottom: rect.bottom,
                hwnd: hwnd.0 as isize,
            });
        }
    }
    BOOL(1)
}
